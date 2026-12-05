//! `zmeraj_pasma` – **H22, plán C**: chýbajúce tabuľky AAC-LC (pásma `swb_offset` pri 64, 88,2 a 96 kHz,
//! `TNS_MAX_BANDS`, `TNS_MAX_ORDER` krátkeho okna) **zmerané** na konformančných tokoch ISO/IEC 14496-26.
//! Čísla sa odnikiaľ nepreberajú – odvodia sa z tokov a overia proti vzorom PCM ISO.
//!
//! ```text
//! zmeraj_pasma <zoznam.tsv> [--cas <s>] [--nezname <index>]
//! ```
//! Zoznam pripraví `nastroje/zmeraj_pasma.py` (riadok: meno, `aul`|`adts`, cesta, ASC v hex alebo `-`, vzory WAV
//! oddelené `|`). `--nezname` pridá index frekvencie, ktorého tabuľky sa merajú, akoby neboli známe (kontrola metódy;
//! 48 kHz sa tak kontroluje vždy). Výstup je Markdown pre súhrn CI – **len odvodené čísla** (hranice, počty, zhody),
//! nikdy obsah tokov ani PCM.
//!
//! # Metóda
//! 1. **Rozbor s neznámou tabuľkou.** Počet kódových slov behu sekcií s knihou 1–11 je
//!    `(swb_offset[koniec] − swb_offset[začiatok]) · dĺžka skupiny / rozmer n-tice`; nič iné v syntaxi od hraníc
//!    pásiem nezávisí (okrem horného `max_sfb`). Pri zlej hranici sa čítanie rozsynchronizuje a `ID_END` nepríde
//!    presne na koniec prístupovej jednotky (jej dĺžka je známa z MP4 alebo ADTS). Každá hranica je premenná
//!    s doménou (násobky 4, rastú aspoň o 4, prvá 0, posledná 1024 alebo 128 – N2203 kap. 3.3.1). Pre rámec sa
//!    s návratom prehľadajú všetky hodnoty hraníc, ktoré rámec potrebuje (len začiatky a konce behov rovnakej
//!    spektrálnej knihy), a domény sa zúžia na hodnoty, s ktorými rámec **sedí do posledného bitu**; rast tabuľky
//!    sa šíri na susedov. Opakuje sa, kým sa domény menia (najprv rámce s jednou neznámou, potom s dvomi …).
//! 2. **Hranice vnútri sekcií** rozbor nepotrebuje – tie určí výstup: vlastný dekodér (syntax a nástroje balíka)
//!    proti vzoru ISO s najmenšou chybou (susedné pásma majú iné škálovacie faktory).
//! 3. **Overenie:** každý rámec každého toku danej frekvencie sedí do posledného bitu; výstup proti vzoru ISO
//!    s presnosťou K ≥ 16 (ISO/IEC 14496-4 Cor. 2, 3GPP TS 26.406 §5.1); **citlivosť** – každá iná hodnota hranice
//!    rozbije rozbor aspoň jedného rámca.
//! 4. **TNS:** toky s TNS sa dekódujú pri každej kandidátnej hodnote `TNS_MAX_BANDS` (a rádu); zmeraná je hodnota,
//!    pri ktorej výstup sedí so vzorom ISO a pri susedných nie. Ak tok hodnotu neodlíši, ostáva \[H\]. Keď rozbor
//!    neurčí `num_swb` (najvyššie pásmo nepotrebuje žiadny rámec), meria sa spolu s `TNS_MAX_BANDS`: úseky filtrov
//!    idú od `num_swb` nadol, takže zlé `num_swb` posunie úsek a výstup nesedí (dve kolá – druhé okno už so
//!    zmeranými hodnotami). Na výber kandidáta sa syntetizujú len rámce, ktoré TNS mení.
//! 5. **Porovnanie s tabuľkami knižnice** (až po meraní, do neho nevstupujú): 48 kHz proti N2203 tab. 2.3 a 2.4 –
//!    **kontrola metódy**; 64–96 kHz proti FCD 14496-3 (WG11 N2203 = SC29 N2603), podčasť 4, tab. 2.12–2.15 –
//!    druhý, nezávislý zdroj. Pri zhode sa overenie rozborom, výstupom a TNS robí s úplnou tabuľkou knižnice.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::process::ExitCode;
use std::rc::Rc;
use std::time::{Duration, Instant};

use orchidea_aac_dekoder::banka::{BankaFiltrov, DLZKA_RAMCA};
use orchidea_aac_dekoder::bity::Bity;
use orchidea_aac_dekoder::dekoder::{DekoderAac, Pocty, ramce_adts};
use orchidea_aac_dekoder::konfiguracia::KonfiguraciaAac;
use orchidea_aac_dekoder::spektrum::{
    GeneratorSumu, KNIHA_SUM, LimityTns, MsMaska, OknoTns, Pasmo, Rozlozenie, dopln_sum, dopln_sum_par,
    inverzne_kvantuj, pasma_z_knih, stereo, tns,
};
use orchidea_aac_dekoder::syntax::{self, IcsInfo, KROK, Kanal, Pasma, SKUPIN};
use orchidea_aac_dekoder::tabulky::{self, prvok};

/// Najväčší index hranice dlhého okna (`max_sfb` má 6 bitov) a krátkeho (4 bity).
const MAX_DLHE: usize = 63;
const MAX_KRATKE: usize = 15;
/// Hranica presnosti (ISO/IEC 14496-4 Cor. 2).
const K_MIN: u32 = 16;
/// `TNS_MAX_BANDS` dekodéra (vlákno D, `dekoder.rs`, \[H\]) – východisko merania TNS.
const TNS_DLHE_H: [u16; 12] = [31, 31, 34, 40, 42, 51, 46, 46, 42, 42, 42, 39];
const TNS_KRATKE_H: [u16; 12] = [9, 9, 10, 14, 14, 14, 14, 14, 14, 14, 14, 14];

// ------------------------------------------------------------------------------------------------ načítanie

struct Tok {
    meno: String,
    konf: KonfiguraciaAac,
    jednotky: Vec<Vec<u8>>,
    vzory: Vec<String>,
}

fn hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

fn rozdel_aul(d: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    let mut v = Vec::new();
    let mut p = 0usize;
    while p < d.len() {
        let n = d
            .get(p..p + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .ok_or("AUL: dĺžka")?;
        v.push(d.get(p + 4..p + 4 + n).ok_or("AUL: orezaná AU")?.to_vec());
        p += 4 + n;
    }
    Ok(v)
}

fn nacitaj_tok(riadok: &str) -> Result<Tok, String> {
    let p: Vec<&str> = riadok.split('\t').collect();
    let [meno, forma, cesta, asc, vzory] = p[..] else {
        return Err(format!("zlý riadok zoznamu ({} polí)", p.len()));
    };
    let data = std::fs::read(cesta).map_err(|e| format!("{meno}: {e}"))?;
    let (konf, jednotky) = match forma {
        "aul" => {
            let asc = hex(asc).ok_or_else(|| format!("{meno}: ASC"))?;
            (KonfiguraciaAac::z_asc(&asc).map_err(|e| format!("{meno}: {e}"))?, rozdel_aul(&data)?)
        }
        "adts" => {
            let mut konf = None;
            let mut v = Vec::new();
            for r in ramce_adts(&data) {
                let (h, telo) = r.map_err(|e| format!("{meno}: {e}"))?;
                if h.blokov != 1 {
                    return Err(format!("{meno}: ADTS s viac blokmi"));
                }
                konf.get_or_insert(h.konfiguracia);
                v.push(telo.to_vec());
            }
            (konf.ok_or_else(|| format!("{meno}: prázdny ADTS"))?, v)
        }
        _ => return Err(format!("{meno}: forma {forma}")),
    };
    let vzory = if vzory == "-" { Vec::new() } else { vzory.split('|').map(String::from).collect() };
    Ok(Tok { meno: meno.to_string(), konf, jednotky, vzory })
}

/// Vlastné čítanie RIFF/WAVE (PCM 16/24/32 b, IEEE float 32/64 b, WAVE_FORMAT_EXTENSIBLE) → kanály v ±1,0.
fn nacitaj_wav(cesta: &str) -> Result<Vec<Vec<f32>>, String> {
    let d = std::fs::read(cesta).map_err(|e| e.to_string())?;
    if d.len() < 12 || &d[0..4] != b"RIFF" || &d[8..12] != b"WAVE" {
        return Err("nie je RIFF/WAVE".into());
    }
    let u16_ = |i: usize| u16::from_le_bytes([d[i], d[i + 1]]);
    let u32_ = |i: usize| u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]);
    let (mut i, mut fmt, mut data) = (12usize, None, None);
    while i + 8 <= d.len() {
        let n = u32_(i + 4) as usize;
        let telo = i + 8..(i + 8 + n).min(d.len());
        if &d[i..i + 4] == b"fmt " && n >= 16 {
            let mut tag = u16_(i + 8);
            if tag == 0xFFFE && n >= 26 {
                tag = u16_(i + 8 + 24);
            }
            fmt = Some((tag, u16_(i + 10) as usize, u16_(i + 22) as usize));
        } else if &d[i..i + 4] == b"data" {
            data = Some(telo);
        }
        i += 8 + n + (n & 1);
    }
    let (tag, kanalov, bitov) = fmt.ok_or("chýba fmt")?;
    let data = &d[data.ok_or("chýba data")?];
    let bajtov = bitov / 8;
    if kanalov == 0 || bajtov == 0 {
        return Err("zlý formát WAV".into());
    }
    let ramcov = data.len() / (bajtov * kanalov);
    let mut von = vec![Vec::with_capacity(ramcov); kanalov];
    for r in 0..ramcov {
        for (c, k) in von.iter_mut().enumerate() {
            let x = &data[(r * kanalov + c) * bajtov..][..bajtov];
            k.push(match (tag, bitov) {
                (1, 16) => i16::from_le_bytes([x[0], x[1]]) as f32 / 32_768.0,
                (1, 24) => {
                    ((i32::from(x[0]) << 8 | i32::from(x[1]) << 16 | i32::from(x[2]) << 24) >> 8) as f32
                        / 8_388_608.0
                }
                (1, 32) => i32::from_le_bytes([x[0], x[1], x[2], x[3]]) as f32 / 2_147_483_648.0,
                (3, 32) => f32::from_le_bytes([x[0], x[1], x[2], x[3]]),
                (3, 64) => f64::from_le_bytes([x[0], x[1], x[2], x[3], x[4], x[5], x[6], x[7]]) as f32,
                _ => return Err(format!("formát WAV {tag}/{bitov} b")),
            });
        }
    }
    Ok(von)
}

// ------------------------------------------------------------------------------------------------ domény hraníc

/// Premenná merania: hranica `swb_offset[j]` dlhého (`kratke = false`) alebo krátkeho okna.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Prem {
    kratke: bool,
    j: u8,
}

/// Domény hraníc jedného okna: `d[j][v / 4]` = hodnota `v` je ešte možná.
#[derive(Clone)]
struct Okno {
    dlzka: u16,
    d: Vec<Vec<bool>>,
    /// `num_swb` je aspoň toľko (najväčšie pozorované `max_sfb`)
    n_min: usize,
}

impl Okno {
    fn nove(dlzka: u16, max: usize) -> Okno {
        let h = dlzka as usize / 4 + 1;
        let d = (0..=max).map(|j| (0..h).map(|i| if j == 0 { i == 0 } else { i >= j }).collect()).collect();
        Okno { dlzka, d, n_min: 0 }
    }

    fn hodnoty(&self, j: usize) -> impl Iterator<Item = u16> + '_ {
        self.d[j].iter().enumerate().filter(|x| *x.1).map(|(i, _)| 4 * i as u16)
    }

    fn min(&self, j: usize) -> Option<u16> {
        self.hodnoty(j).next()
    }

    fn max(&self, j: usize) -> Option<u16> {
        self.d[j].iter().rposition(|&x| x).map(|i| 4 * i as u16)
    }

    fn velkost(&self, j: usize) -> usize {
        self.d[j].iter().filter(|&&x| x).count()
    }

    fn jedina(&self, j: usize) -> Option<u16> {
        if self.velkost(j) == 1 { self.min(j) } else { None }
    }

    /// `num_swb`, ak je niektorá hranica určená na koniec okna – len do `n_min`: hranice nad najväčším pozorovaným
    /// `max_sfb` nemusia existovať (koniec okna tam „vyrobí“ len šírenie rastu, nie rámec).
    fn koniec(&self) -> Option<usize> {
        (1..=self.n_min.min(self.d.len() - 1)).find(|&j| self.jedina(j) == Some(self.dlzka))
    }

    /// Ponechá hodnoty v `od..=po`; vráti, či sa doména zmenila.
    fn obmedz(&mut self, j: usize, od: u16, po: u16) -> bool {
        let mut zmena = false;
        for (i, x) in self.d[j].iter_mut().enumerate() {
            let v = 4 * i as u16;
            if *x && (v < od || v > po) {
                *x = false;
                zmena = true;
            }
        }
        zmena
    }

    fn prienik(&mut self, j: usize, povolene: &BTreeSet<u16>) -> bool {
        let mut zmena = false;
        for (i, x) in self.d[j].iter_mut().enumerate() {
            if *x && !povolene.contains(&(4 * i as u16)) {
                *x = false;
                zmena = true;
            }
        }
        zmena
    }

    /// Šírenie rastu (každé pásmo aspoň 4 koeficienty); vráti zmenené indexy. Nadol sa šíri od `num_swb`, ak je
    /// známy, inak od `n_min` (tie hranice určite existujú).
    fn sirit(&mut self) -> BTreeSet<usize> {
        // len hranice, ktoré určite existujú (po num_swb, ak je známy, inak po najväčšie pozorované max_sfb)
        let horny = self.koniec().unwrap_or(self.n_min).min(self.d.len() - 1);
        let existuju = horny;
        let mut zmenene = BTreeSet::new();
        loop {
            let mut zmena = false;
            for j in 1..=horny {
                if let Some(lo) = self.min(j - 1)
                    && self.obmedz(j, lo + 4, self.dlzka)
                {
                    zmenene.insert(j);
                    zmena = true;
                }
            }
            for j in (0..existuju).rev() {
                if let Some(hi) = self.max(j + 1)
                    && self.obmedz(j, 0, hi.saturating_sub(4))
                {
                    zmenene.insert(j);
                    zmena = true;
                }
            }
            if !zmena {
                return zmenene;
            }
        }
    }

    fn prazdna(&self) -> Option<usize> {
        let horny = self.koniec().unwrap_or(self.n_min).min(self.d.len() - 1);
        (0..=horny).find(|&j| self.velkost(j) == 0)
    }
}

/// Tabuľka na rozbor: určené a pridelené hodnoty, inak najmenšie možné (pásma s neznámou hranicou rozbor
/// nepotrebuje; najmenšia hodnota nezhorší ani polohu pulzov). Pri určenom konci okna sa tabuľka skončí.
fn zostav(okno: &Okno, kratke: bool, pridelene: &[(Prem, u16)]) -> (Vec<u16>, [bool; MAX_DLHE + 1]) {
    let mut t: Vec<u16> = Vec::with_capacity(okno.d.len());
    let mut urcene = [false; MAX_DLHE + 1];
    for (j, u) in urcene.iter_mut().enumerate().take(okno.d.len()) {
        let pridelena = pridelene.iter().find(|x| x.0.kratke == kratke && x.0.j as usize == j).map(|x| x.1);
        let urcena = pridelena.or_else(|| okno.jedina(j));
        let v = match urcena {
            Some(v) => v,
            None => {
                let lo = okno.min(j).unwrap_or(okno.dlzka);
                lo.max(t.last().map_or(0, |&x| x + 4)).min(okno.dlzka)
            }
        };
        *u = urcena.is_some();
        t.push(v);
        if urcena == Some(okno.dlzka) {
            break;
        }
    }
    (t, urcene)
}

/// Kandidátne hodnoty premennej pri pridelení (rast voči najbližším určeným susedom, `num_swb ≥ n_min`).
fn kandidati(okno: &Okno, p: Prem, pridelene: &[(Prem, u16)]) -> Vec<u16> {
    let j = p.j as usize;
    let hodnota = |i: usize| {
        pridelene
            .iter()
            .find(|x| x.0.kratke == p.kratke && x.0.j as usize == i)
            .map(|x| x.1)
            .or_else(|| okno.jedina(i))
    };
    let mut lo = okno.min(j).unwrap_or(u16::MAX);
    let mut hi = okno.max(j).unwrap_or(0);
    if let Some((i, v)) = (0..j).rev().find_map(|i| hodnota(i).map(|v| (i, v))) {
        lo = lo.max(v + 4 * (j - i) as u16);
    }
    if let Some((i, v)) = (j + 1..okno.d.len()).find_map(|i| hodnota(i).map(|v| (i, v))) {
        hi = hi.min(v.saturating_sub(4 * (i - j) as u16));
    }
    if okno.n_min > j {
        hi = hi.min(okno.dlzka.saturating_sub(4 * (okno.n_min - j) as u16));
    }
    okno.hodnoty(j).filter(|&v| v >= lo && v <= hi).collect()
}

// ------------------------------------------------------------------------------------------------ rozbor rámca

enum Rozbor {
    /// rámec sedí do posledného bitu
    Sedi,
    /// rámec s týmito hranicami nesedí
    Rozpor,
    /// beh sekcie potrebuje hranicu, ktorá ešte nie je určená
    Potrebuje(Prem),
}

/// Spektrálne behy kanála (rovnaká kniha 1–11 za sebou) → hranice, ktoré rozbor potrebuje.
fn potrebne(ics: &IcsInfo, knihy: &[u8], von: &mut Vec<Prem>) {
    von.clear();
    let kratke = ics.kratke();
    for g in 0..ics.pocet_skupin {
        let mut sfb = 0;
        while sfb < ics.max_sfb {
            let kniha = knihy[g * KROK + sfb];
            let mut koniec = sfb;
            while koniec < ics.max_sfb && knihy[g * KROK + koniec] == kniha {
                koniec += 1;
            }
            if (1..=11).contains(&kniha) {
                von.push(Prem { kratke, j: sfb as u8 });
                von.push(Prem { kratke, j: koniec as u8 });
            }
            sfb = koniec;
        }
    }
}

/// Čo sa o rámci zistí pri úspešnom rozbore (štatistika a citlivosť).
#[derive(Default, Clone)]
struct Pozorovanie {
    kanalov: usize,
    /// rámec sedel len s nulovou výplňou za `ID_END`
    vyplne: usize,
    max_sfb: [usize; 2],
    tns: [usize; 2],
    pns: usize,
    cce: usize,
    pouzite: BTreeSet<Prem>,
}

struct Rozoberac {
    k: Box<Kanal>,
    ms: Box<[bool; SKUPIN * KROK]>,
    potrebne: Vec<Prem>,
    poz: Pozorovanie,
}

impl Rozoberac {
    fn novy() -> Rozoberac {
        Rozoberac {
            k: Box::default(),
            ms: Box::new([false; SKUPIN * KROK]),
            potrebne: Vec::new(),
            poz: Pozorovanie::default(),
        }
    }

    fn kanal(
        &mut self,
        b: &mut Bity,
        spolocne: Option<&IcsInfo>,
        pasma: &Pasma<'_>,
        urcene: &dyn Fn(Prem) -> bool,
    ) -> Result<(), Rozbor> {
        let mut hlava = b.clone();
        syntax::citaj_hlavu_kanala(&mut hlava, spolocne, pasma, &mut self.k).map_err(|_| Rozbor::Rozpor)?;
        potrebne(&self.k.ics, &self.k.knihy, &mut self.potrebne);
        if let Some(&p) = self.potrebne.iter().find(|p| !urcene(**p)) {
            return Err(Rozbor::Potrebuje(p));
        }
        syntax::citaj_kanal_s(b, spolocne, pasma, &mut self.k).map_err(|_| Rozbor::Rozpor)?;
        let kr = self.k.ics.kratke() as usize;
        let poz = &mut self.poz;
        poz.kanalov += 1;
        poz.max_sfb[kr] = poz.max_sfb[kr].max(self.k.ics.max_sfb);
        poz.tns[kr] += self.k.tns.is_some() as usize;
        poz.pns += self.k.knihy.contains(&KNIHA_SUM) as usize;
        poz.pouzite.extend(self.potrebne.iter().copied());
        Ok(())
    }

    /// Celý `raw_data_block` s danými hranicami; `urcene` = hranica je známa (rozbor smie pokračovať).
    fn rozober(&mut self, au: &[u8], pasma: &Pasma<'_>, urcene: &dyn Fn(Prem) -> bool) -> Rozbor {
        self.poz = Pozorovanie::default();
        let mut b = Bity::nove(au);
        let vysledok = (|| -> Result<(), Rozbor> {
            let r = |_| Rozbor::Rozpor;
            loop {
                match b.citaj(3).map_err(r)? as u8 {
                    prvok::SCE | prvok::LFE => {
                        b.citaj(4).map_err(r)?;
                        self.kanal(&mut b, None, pasma, urcene)?;
                    }
                    prvok::CPE => {
                        b.citaj(4).map_err(r)?;
                        let spolocne = if b.bit().map_err(r)? {
                            let i = syntax::citaj_ics_info_s(&mut b, pasma).map_err(r)?;
                            syntax::citaj_ms(&mut b, &i, &mut self.ms).map_err(r)?;
                            Some(i)
                        } else {
                            None
                        };
                        self.kanal(&mut b, spolocne.as_ref(), pasma, urcene)?;
                        self.kanal(&mut b, spolocne.as_ref(), pasma, urcene)?;
                    }
                    prvok::CCE => {
                        let h = syntax::citaj_hlavicku_vazby(&mut b).map_err(r)?;
                        self.kanal(&mut b, None, pasma, urcene)?;
                        syntax::citaj_zisky_vazby(&mut b, &h, &self.k).map_err(r)?;
                        self.poz.cce += 1;
                    }
                    prvok::DSE => syntax::preskoc_dse(&mut b).map_err(r)?,
                    prvok::PCE => syntax::preskoc_pce(&mut b).map_err(r)?,
                    prvok::FIL => syntax::preskoc_fil(&mut b).map_err(r)?,
                    _ => {
                        // ID_END a zarovnanie na bajt musia skončiť presne na konci AU; nulová výplň za ním sa
                        // pripustí, ale započíta (výstup ju ukáže)
                        b.zarovnaj();
                        let koniec = b.poloha() / 8;
                        if koniec == au.len() {
                            return Ok(());
                        }
                        if koniec < au.len() && au[koniec..].iter().all(|&x| x == 0) {
                            self.poz.vyplne += 1;
                            return Ok(());
                        }
                        return Err(Rozbor::Rozpor);
                    }
                }
            }
        })();
        match vysledok {
            Ok(()) => Rozbor::Sedi,
            Err(e) => e,
        }
    }
}

/// Hranice prvého kanála rámca bez tabuľky (hlavička kanála od hraníc nezávisí) – odhad zložitosti rámca.
fn prve_potrebne(au: &[u8], rozb: &mut Rozoberac) -> (Vec<Prem>, Option<IcsInfo>) {
    let dl: Vec<u16> = (0..=MAX_DLHE as u16).map(|j| 4 * j).collect();
    let kr: Vec<u16> = (0..=MAX_KRATKE as u16).map(|j| 4 * j).collect();
    let pasma = Pasma { dlhe: &dl, kratke: &kr };
    let mut b = Bity::nove(au);
    let Ok(id) = b.citaj(3) else { return (Vec::new(), None) };
    let ok = match id as u8 {
        prvok::SCE | prvok::LFE => b.citaj(4).is_ok(),
        prvok::CPE => {
            b.citaj(4).is_ok()
                && match b.bit() {
                    Ok(true) => match syntax::citaj_ics_info_s(&mut b, &pasma) {
                        Ok(i) => {
                            if syntax::citaj_ms(&mut b, &i, &mut rozb.ms).is_err() {
                                return (Vec::new(), None);
                            }
                            let mut h = b.clone();
                            let ok =
                                syntax::citaj_hlavu_kanala(&mut h, Some(&i), &pasma, &mut rozb.k).is_ok();
                            if ok {
                                let mut v = Vec::new();
                                potrebne(&rozb.k.ics, &rozb.k.knihy, &mut v);
                                return (v, Some(rozb.k.ics));
                            }
                            return (Vec::new(), None);
                        }
                        Err(_) => false,
                    },
                    Ok(false) => true,
                    Err(_) => false,
                }
        }
        _ => false,
    };
    if !ok {
        return (Vec::new(), None);
    }
    let mut h = b.clone();
    if syntax::citaj_hlavu_kanala(&mut h, None, &pasma, &mut rozb.k).is_err() {
        return (Vec::new(), None);
    }
    let mut v = Vec::new();
    potrebne(&rozb.k.ics, &rozb.k.knihy, &mut v);
    (v, Some(rozb.k.ics))
}

// ------------------------------------------------------------------------------------------------ prehľadávanie

#[derive(Default)]
struct Skumanie {
    listy: Vec<Vec<(Prem, u16)>>,
    zapojene: BTreeSet<Prem>,
    preruseny: bool,
    parsov: usize,
}

struct Prehladavanie<'a> {
    dl: &'a Okno,
    kr: &'a Okno,
    rozpocet: usize,
    rozb: &'a mut Rozoberac,
}

impl Prehladavanie<'_> {
    fn okno(&self, kratke: bool) -> &Okno {
        if kratke { self.kr } else { self.dl }
    }

    fn rozober(&mut self, au: &[u8], pridelene: &[(Prem, u16)]) -> Rozbor {
        let (t_dl, u_dl) = zostav(self.dl, false, pridelene);
        let (t_kr, u_kr) = zostav(self.kr, true, pridelene);
        let pasma = Pasma { dlhe: &t_dl, kratke: &t_kr };
        let urcene = |p: Prem| if p.kratke { u_kr[p.j as usize] } else { u_dl[p.j as usize] };
        self.rozb.rozober(au, &pasma, &urcene)
    }

    fn dfs(&mut self, au: &[u8], pridelene: &mut Vec<(Prem, u16)>, s: &mut Skumanie) {
        if s.parsov >= self.rozpocet {
            s.preruseny = true;
            return;
        }
        s.parsov += 1;
        match self.rozober(au, pridelene) {
            Rozbor::Sedi => s.listy.push(pridelene.clone()),
            Rozbor::Rozpor => {}
            Rozbor::Potrebuje(p) => {
                s.zapojene.insert(p);
                for v in kandidati(self.okno(p.kratke), p, pridelene) {
                    pridelene.push((p, v));
                    self.dfs(au, pridelene, s);
                    pridelene.pop();
                    if s.preruseny {
                        return;
                    }
                }
            }
        }
    }
}

#[derive(Default, Clone)]
struct StavRamca {
    overeny: bool,
    rozpor: bool,
    epocha: u64,
    rozpocet: usize,
    zapojene: Vec<Prem>,
}

#[derive(Default)]
struct VysledokCsp {
    ramcov: usize,
    overenych: usize,
    rozporov: usize,
    nevyriesenych: usize,
    skumani: usize,
    parsov: usize,
    cas: f64,
    zuzenia: usize,
}

/// Šírenie obmedzení z rámcov (plán C, krok 1): rámce v poradí odhadu zložitosti (súčin veľkostí domén hraníc,
/// ktoré potrebuje prvý kanál), najprv s malým rozpočtom rozborov na rámec, pri zastavení s väčším.
fn csp(ramce: &[&[u8]], dl: &mut Okno, kr: &mut Okno, koniec: Instant) -> VysledokCsp {
    let t0 = Instant::now();
    let mut v = VysledokCsp { ramcov: ramce.len(), ..VysledokCsp::default() };
    let mut stav = vec![StavRamca::default(); ramce.len()];
    let mut epocha = 1u64;
    let mut zmena = [vec![0u64; dl.d.len()], vec![0u64; kr.d.len()]];
    let mut rozb = Rozoberac::novy();
    let prve: Vec<Vec<Prem>> = ramce.iter().map(|au| prve_potrebne(au, &mut rozb).0).collect();
    let rozpocty = [300usize, 3_000, 40_000];
    let mut uroven = 0usize;
    while uroven < rozpocty.len() && Instant::now() < koniec {
        let rozpocet = rozpocty[uroven];
        // poradie: najmenší odhad (súčin veľkostí domén neurčených hraníc prvého kanála) najprv
        let odhad = |f: usize| -> f64 {
            prve[f]
                .iter()
                .collect::<BTreeSet<_>>()
                .iter()
                .map(|p| {
                    let o = if p.kratke { &*kr } else { &*dl };
                    o.velkost(p.j as usize).max(1) as f64
                })
                .product()
        };
        let mut poradie: Vec<(f64, usize)> = (0..ramce.len())
            .filter(|&f| !stav[f].overeny && !stav[f].rozpor)
            .map(|f| (odhad(f), f))
            .collect();
        poradie.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut pokrok = false;
        let koniec_urovne = Instant::now() + Duration::from_secs(if uroven == 2 { 40 } else { 600 });
        for (o, f) in poradie {
            if Instant::now() >= koniec || Instant::now() >= koniec_urovne {
                break;
            }
            if o > rozpocet as f64 * 4.0 {
                break;
            }
            let s = &stav[f];
            let bez_zmeny =
                s.epocha > 0 && s.zapojene.iter().all(|p| zmena[p.kratke as usize][p.j as usize] < s.epocha);
            if bez_zmeny && rozpocet <= s.rozpocet {
                continue;
            }
            let mut sk = Skumanie::default();
            Prehladavanie { dl, kr, rozpocet, rozb: &mut rozb }.dfs(ramce[f], &mut Vec::new(), &mut sk);
            v.skumani += 1;
            v.parsov += sk.parsov;
            stav[f].epocha = epocha;
            stav[f].rozpocet = rozpocet;
            stav[f].zapojene = sk.zapojene.iter().copied().collect();
            if sk.preruseny {
                continue;
            }
            if sk.listy.is_empty() {
                stav[f].rozpor = true;
                continue;
            }
            if sk.zapojene.is_empty() {
                stav[f].overeny = true;
                continue;
            }
            // priemet na premenné, ktoré sú v každom liste
            let mut spolocne: BTreeSet<Prem> = sk.listy[0].iter().map(|x| x.0).collect();
            for l in &sk.listy[1..] {
                let m: BTreeSet<Prem> = l.iter().map(|x| x.0).collect();
                spolocne = spolocne.intersection(&m).copied().collect();
            }
            for p in spolocne {
                let povolene: BTreeSet<u16> =
                    sk.listy.iter().filter_map(|l| l.iter().find(|x| x.0 == p).map(|x| x.1)).collect();
                let o = if p.kratke { &mut *kr } else { &mut *dl };
                if o.prienik(p.j as usize, &povolene) {
                    epocha += 1;
                    zmena[p.kratke as usize][p.j as usize] = epocha;
                    pokrok = true;
                    v.zuzenia += 1;
                }
            }
            for (o, z) in [(&mut *dl, 0usize), (&mut *kr, 1)] {
                for j in o.sirit() {
                    epocha += 1;
                    zmena[z][j] = epocha;
                }
            }
        }
        uroven = if pokrok { 0 } else { uroven + 1 };
    }
    v.overenych = stav.iter().filter(|s| s.overeny).count();
    v.rozporov = stav.iter().filter(|s| s.rozpor).count();
    v.nevyriesenych = v.ramcov - v.overenych - v.rozporov;
    v.cas = t0.elapsed().as_secs_f64();
    v
}

// ------------------------------------------------------------------------------------------------ dekodér

/// Medze TNS pri dekódovaní: `TNS_MAX_BANDS` a `TNS_MAX_ORDER` (index 0 = dlhé okno, 1 = krátke).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Limity {
    pasma: [u16; 2],
    rad: [u8; 2],
}

/// Kanál jedného rámca pred TNS: spektrum po inverznej kvantizácii, PNS a stereu; okná a údaje TNS.
struct KanalRamca {
    spektrum: Box<[f32; DLZKA_RAMCA]>,
    ics: IcsInfo,
    tns: Option<[OknoTns; SKUPIN]>,
}

/// Tok dekódovaný po TNS – táto časť od `TNS_MAX_BANDS`, rádu TNS ani `num_swb` nezávisí.
struct Predspracovany {
    ramce: Vec<Vec<KanalRamca>>,
    kanalov: usize,
    /// kanálov-rámcov s PNS a s TNS (dlhé, krátke); najväčší prenesený rád TNS (dlhé, krátke)
    pns: usize,
    tns: [usize; 2],
    max_rad: [u8; 2],
}

fn chyba<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn rozlozenie<'t>(ics: &IcsInfo, t: &'t [u16]) -> Result<Rozlozenie<'t>, String> {
    Rozlozenie::nove(ics.skupiny().map_err(chyba)?, t, ics.max_sfb)
        .and_then(|r| r.s_krokom(KROK))
        .map_err(chyba)
}

/// Prvá fáza vlastného dekodéra merania (SCE, CPE, LFE; CCE nie) z verejných častí balíka: syntax s hranicami
/// zvonka, inverzná kvantizácia, PNS a stereo v rovnakom poradí ako `DekoderAac`.
fn predspracuj(tok: &Tok, pasma: &Pasma<'_>) -> Result<Predspracovany, String> {
    let mut l = Box::<Kanal>::default();
    let mut r = Box::<Kanal>::default();
    let mut ms = Box::new([false; SKUPIN * KROK]);
    let mut pasma_l = vec![Pasmo::Nulove; SKUPIN * KROK];
    let mut pasma_r = vec![Pasmo::Nulove; SKUPIN * KROK];
    let mut sumy: Vec<GeneratorSumu> = Vec::new();
    let mut p = Predspracovany {
        ramce: Vec::with_capacity(tok.jednotky.len()),
        kanalov: 0,
        pns: 0,
        tns: [0; 2],
        max_rad: [0; 2],
    };
    for (n, au) in tok.jednotky.iter().enumerate() {
        let mut b = Bity::nove(au);
        let mut ramec: Vec<KanalRamca> = Vec::new();
        let generator = |ch: usize, sumy: &mut Vec<GeneratorSumu>| {
            while sumy.len() <= ch {
                sumy.push(GeneratorSumu::pre_kanal(sumy.len() as u32));
            }
        };
        let vysledok = (|| -> Result<(), String> {
            loop {
                match b.citaj(3).map_err(chyba)? as u8 {
                    prvok::SCE | prvok::LFE => {
                        b.citaj(4).map_err(chyba)?;
                        syntax::citaj_kanal_s(&mut b, None, pasma, &mut l).map_err(chyba)?;
                        let ch = ramec.len();
                        generator(ch, &mut sumy);
                        let mut sp = Box::new([0.0f32; DLZKA_RAMCA]);
                        let roz = rozlozenie(&l.ics, pasma.okna(l.ics.kratke()))?;
                        pasma_z_knih(&roz, &l.knihy, &l.hodnoty, &mut pasma_l).map_err(chyba)?;
                        inverzne_kvantuj(&l.kvanty, &roz, &pasma_l, &mut sp).map_err(chyba)?;
                        dopln_sum(&mut sp, &roz, &pasma_l, &mut sumy[ch]).map_err(chyba)?;
                        p.pns += l.knihy.contains(&KNIHA_SUM) as usize;
                        ramec.push(KanalRamca { spektrum: sp, ics: l.ics, tns: l.tns });
                    }
                    prvok::CPE => {
                        b.citaj(4).map_err(chyba)?;
                        let spolocne = if b.bit().map_err(chyba)? {
                            let i = syntax::citaj_ics_info_s(&mut b, pasma).map_err(chyba)?;
                            let m = syntax::citaj_ms(&mut b, &i, &mut ms).map_err(chyba)?;
                            Some((i, m))
                        } else {
                            None
                        };
                        let ics = spolocne.as_ref().map(|x| &x.0);
                        syntax::citaj_kanal_s(&mut b, ics, pasma, &mut l).map_err(chyba)?;
                        syntax::citaj_kanal_s(&mut b, ics, pasma, &mut r).map_err(chyba)?;
                        let ch = ramec.len();
                        generator(ch + 1, &mut sumy);
                        let (mut sl, mut sr) =
                            (Box::new([0.0f32; DLZKA_RAMCA]), Box::new([0.0f32; DLZKA_RAMCA]));
                        let roz_l = rozlozenie(&l.ics, pasma.okna(l.ics.kratke()))?;
                        let roz_r = rozlozenie(&r.ics, pasma.okna(r.ics.kratke()))?;
                        pasma_z_knih(&roz_l, &l.knihy, &l.hodnoty, &mut pasma_l).map_err(chyba)?;
                        pasma_z_knih(&roz_r, &r.knihy, &r.hodnoty, &mut pasma_r).map_err(chyba)?;
                        inverzne_kvantuj(&l.kvanty, &roz_l, &pasma_l, &mut sl).map_err(chyba)?;
                        inverzne_kvantuj(&r.kvanty, &roz_r, &pasma_r, &mut sr).map_err(chyba)?;
                        let (gl, gr) = sumy.split_at_mut(ch + 1);
                        match spolocne {
                            Some((_, m)) => {
                                let maska = MsMaska::z_bitov(m, &ms[..]).map_err(chyba)?;
                                dopln_sum_par(
                                    &mut sl,
                                    &mut sr,
                                    &roz_l,
                                    &pasma_l,
                                    &pasma_r,
                                    maska,
                                    &mut gl[ch],
                                    &mut gr[0],
                                )
                                .map_err(chyba)?;
                                stereo(&mut sl, &mut sr, &roz_l, &pasma_l, &pasma_r, maska).map_err(chyba)?;
                            }
                            None => {
                                dopln_sum(&mut sl, &roz_l, &pasma_l, &mut gl[ch]).map_err(chyba)?;
                                dopln_sum(&mut sr, &roz_r, &pasma_r, &mut gr[0]).map_err(chyba)?;
                            }
                        }
                        p.pns +=
                            l.knihy.contains(&KNIHA_SUM) as usize + r.knihy.contains(&KNIHA_SUM) as usize;
                        ramec.push(KanalRamca { spektrum: sl, ics: l.ics, tns: l.tns });
                        ramec.push(KanalRamca { spektrum: sr, ics: r.ics, tns: r.tns });
                    }
                    prvok::CCE => return Err("CCE (dekodér merania ho nemá)".into()),
                    prvok::DSE => syntax::preskoc_dse(&mut b).map_err(chyba)?,
                    prvok::PCE => syntax::preskoc_pce(&mut b).map_err(chyba)?,
                    prvok::FIL => syntax::preskoc_fil(&mut b).map_err(chyba)?,
                    _ => return Ok(()),
                }
            }
        })();
        vysledok.map_err(|e| format!("rámec {n}: {e}"))?;
        if ramec.is_empty() || (p.kanalov != 0 && ramec.len() != p.kanalov) {
            return Err(format!("rámec {n}: {} kanálov", ramec.len()));
        }
        p.kanalov = ramec.len();
        for k in &ramec {
            if let Some(okna) = &k.tns {
                let kr = k.ics.kratke() as usize;
                p.tns[kr] += 1;
                for o in okna.iter().take(if kr == 1 { 8 } else { 1 }) {
                    for f in o.filtre.iter().take(o.pocet_filtrov as usize) {
                        p.max_rad[kr] = p.max_rad[kr].max(f.rad);
                    }
                }
            }
        }
        p.ramce.push(ramec);
    }
    Ok(p)
}

/// Druhá fáza: TNS s danými medzami a hranicami (aj `num_swb` – od neho idú úseky filtrov) a banka filtrov.
fn syntetizuj(p: &Predspracovany, t_dl: &[u16], t_kr: &[u16], lim: &Limity) -> Result<Vec<Vec<f32>>, String> {
    let mut banky = vec![BankaFiltrov::novy(); p.kanalov];
    let mut von: Vec<Vec<f32>> =
        (0..p.kanalov).map(|_| Vec::with_capacity(p.ramce.len() * DLZKA_RAMCA)).collect();
    let mut sp = Box::new([0.0f32; DLZKA_RAMCA]);
    let mut pcm = Box::new([0.0f32; DLZKA_RAMCA]);
    for ramec in &p.ramce {
        for (c, k) in ramec.iter().enumerate() {
            sp.copy_from_slice(&k.spektrum[..]);
            if let Some(okna) = k.tns {
                let kr = k.ics.kratke() as usize;
                let roz = rozlozenie(&k.ics, if kr == 1 { t_kr } else { t_dl })?;
                let limity = LimityTns {
                    max_rad: lim.rad[kr],
                    max_filtrov: if kr == 1 { 1 } else { 3 },
                    max_pasiem: lim.pasma[kr],
                };
                // N2203 kap. 3.8.3: rád = min(order, TNS_MAX_ORDER) – rovnako ako `DekoderAac`
                let okna = okna.map(|mut o| {
                    for f in o.filtre.iter_mut() {
                        f.rad = f.rad.min(limity.max_rad);
                    }
                    o
                });
                tns(&mut sp, &roz, limity, &okna).map_err(chyba)?;
            }
            banky[c].syntetizuj(&sp, k.ics.sekvencia, k.ics.tvar, &mut pcm);
            von[c].extend(pcm.iter().map(|x| x * (1.0 / 32_768.0)));
        }
    }
    Ok(von)
}

/// `TNS_MAX_BANDS` od tejto hodnoty vyššie výstup nemení: najvyššie `min(vrch, max_sfb)` neprázdnych filtrov
/// okna pri `num_swb = n`.
fn nasycenie(p: &Predspracovany, kr: usize, n: usize) -> usize {
    let mut s = 0;
    for k in p.ramce.iter().flatten() {
        let Some(okna) = &k.tns else { continue };
        if k.ics.kratke() as usize != kr {
            continue;
        }
        for o in okna.iter().take(if kr == 1 { 8 } else { 1 }) {
            let mut vrch = n;
            for f in o.filtre.iter().take(o.pocet_filtrov as usize) {
                if f.rad > 0 && f.dlzka > 0 {
                    s = s.max(vrch.min(k.ics.max_sfb));
                }
                vrch = vrch.saturating_sub(f.dlzka as usize);
            }
        }
    }
    s
}

// ------------------------------------------------------------------------------------------------ porovnanie

/// Zarovnanie a priradenie kanálov k vzoru (raz pre tok).
#[derive(Clone, Debug)]
struct Zarovnanie {
    posun: i64,
    poradie: Vec<usize>,
}

#[derive(Clone, Copy, Debug)]
struct Zhoda {
    k: u32,
    stvorce: f64,
}

/// Najväčšie K, pri ktorom RMS < 2^-(K-1)/√12 a max ≤ 2^-(K-2) (ISO/IEC 14496-4 Cor. 2); strop 24.
fn presnost_k(rms: f64, max: f64) -> u32 {
    (1..=24u32)
        .rev()
        .find(|&k| rms < 2f64.powi(-(k as i32 - 1)) / 12f64.sqrt() && max <= 2f64.powi(-(k as i32 - 2)))
        .unwrap_or(0)
}

fn useky(posun: i64, n_nas: usize, n_vzor: usize) -> (usize, usize, usize) {
    let (a, b) = if posun >= 0 { (posun as usize, 0) } else { (0, posun.unsigned_abs() as usize) };
    (a, b, n_nas.saturating_sub(a).min(n_vzor.saturating_sub(b)))
}

/// Posun (násobky 1024 – konvencia vzorov ISO sa meria, nehádže) a priradenie kanálov podľa najmenšej chyby.
fn zarovnaj(nas: &[Vec<f32>], vzor: &[Vec<f32>]) -> Option<Zarovnanie> {
    if nas.len() != vzor.len() || nas.is_empty() {
        return None;
    }
    let chyba_kanala = |a: &[f32], b: &[f32], posun: i64| -> f64 {
        let (x, y, n) = useky(posun, a.len(), b.len());
        if n < 4096 {
            return f64::INFINITY;
        }
        (0..n).map(|i| (f64::from(a[x + i]) - f64::from(b[y + i])).powi(2)).sum::<f64>() / n as f64
    };
    let posun = [0i64, 1024, 2048, 3072, -1024, -2048]
        .iter()
        .map(|&p| {
            let s: f64 = nas
                .iter()
                .map(|a| vzor.iter().map(|b| chyba_kanala(a, b, p)).fold(f64::INFINITY, f64::min))
                .sum();
            (p, s)
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))?
        .0;
    let mut dvojice: Vec<(f64, usize, usize)> = Vec::new();
    for (c, a) in nas.iter().enumerate() {
        for (d, b) in vzor.iter().enumerate() {
            dvojice.push((chyba_kanala(a, b, posun), c, d));
        }
    }
    dvojice.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut poradie = vec![usize::MAX; nas.len()];
    let mut pouzite = vec![false; vzor.len()];
    for (_, c, d) in dvojice {
        if poradie[c] == usize::MAX && !pouzite[d] {
            poradie[c] = d;
            pouzite[d] = true;
        }
    }
    Some(Zarovnanie { posun, poradie })
}

fn porovnaj(nas: &[Vec<f32>], vzor: &[Vec<f32>], z: &Zarovnanie) -> Option<Zhoda> {
    if nas.len() != vzor.len() {
        return None;
    }
    let (mut stvorce, mut max, mut spolu) = (0f64, 0f64, 0usize);
    for (c, a) in nas.iter().enumerate() {
        let b = &vzor[z.poradie[c]];
        let (x, y, n) = useky(z.posun, a.len(), b.len());
        for i in 0..n {
            let d = (f64::from(a[x + i]) - f64::from(b[y + i])).abs();
            stvorce += d * d;
            max = max.max(d);
        }
        spolu += n;
    }
    (spolu > 0).then(|| Zhoda { k: presnost_k((stvorce / spolu as f64).sqrt(), max), stvorce })
}

/// Tok pripravený na porovnanie so vzorom ISO.
struct Porovnatelny<'a> {
    tok: &'a Tok,
    pred: Predspracovany,
    vzor: Rc<Vec<Vec<f32>>>,
    zarovnanie: Zarovnanie,
}

/// Tok dekódovaný skutočným dekodérom balíka (`DekoderAac`, aj CCE) – vzor ISO, zarovnanie, počty nástrojov.
struct Skutocny<'a> {
    tok: &'a Tok,
    vzor: Rc<Vec<Vec<f32>>>,
    zarovnanie: Zarovnanie,
    pocty: Pocty,
    zakladna: Zhoda,
}

/// Skutočný dekodér balíka; `tns` = háčik merania `TNS_MAX_BANDS` (dlhé, krátke), inak tabuľka dekodéra.
fn dekoduj_skutocnym(tok: &Tok, tns: Option<[u16; 2]>) -> Result<(Vec<Vec<f32>>, Pocty), String> {
    let mut d = DekoderAac::novy(tok.konf.clone()).map_err(chyba)?;
    if let Some([a, b]) = tns {
        d.nastav_tns_max_pasiem(a, b);
    }
    let mut planar: Vec<Vec<f32>> = Vec::new();
    let mut von: Vec<Vec<f32>> = Vec::new();
    for (n, au) in tok.jednotky.iter().enumerate() {
        d.dekoduj(au, &mut planar).map_err(|e| format!("rámec {n}: {e}"))?;
        if von.is_empty() {
            von = (0..planar.len()).map(|_| Vec::with_capacity(tok.jednotky.len() * DLZKA_RAMCA)).collect();
        }
        if planar.len() != von.len() {
            return Err(format!("rámec {n}: {} kanálov", planar.len()));
        }
        for (v, k) in von.iter_mut().zip(&planar) {
            v.extend_from_slice(k);
        }
    }
    Ok((von, d.pocty()))
}

fn nacitaj_vzor(t: &Tok) -> Result<Vec<Vec<f32>>, String> {
    let mut vzor = Vec::new();
    for v in &t.vzory {
        vzor.extend(nacitaj_wav(v)?);
    }
    let n = vzor.iter().map(Vec::len).min().unwrap_or(0);
    vzor.iter_mut().for_each(|k| k.truncate(n));
    Ok(vzor)
}

/// Toky so vzorom ISO (do 8 kanálov) dekódované skutočným dekodérom: zarovnanie a K s tabuľkami knižnice.
fn skutocne_toky<'a>(toky: &[&'a Tok]) -> (Vec<Skutocny<'a>>, Vec<String>) {
    let mut von = Vec::new();
    let mut vynechane = Vec::new();
    for t in toky {
        if t.vzory.is_empty() || t.konf.kanalov().is_none_or(|k| k > 8) {
            continue;
        }
        let (nas, pocty) = match dekoduj_skutocnym(t, None) {
            Ok(x) => x,
            Err(e) => {
                vynechane.push(format!("{} ({})", t.meno, e.chars().take(60).collect::<String>()));
                continue;
            }
        };
        let vzor = match nacitaj_vzor(t) {
            Ok(v) if v.len() == nas.len() => v,
            Ok(v) => {
                vynechane.push(format!("{} (vzor {} kanálov)", t.meno, v.len()));
                continue;
            }
            Err(e) => {
                vynechane.push(format!("{} (vzor: {e})", t.meno));
                continue;
            }
        };
        let Some(zarovnanie) = zarovnaj(&nas, &vzor) else { continue };
        let Some(zakladna) = porovnaj(&nas, &vzor, &zarovnanie) else { continue };
        von.push(Skutocny { tok: t, vzor: Rc::new(vzor), zarovnanie, pocty, zakladna });
    }
    (von, vynechane)
}

/// Súčet štvorcov chýb a najmenšie K cez toky (nekonečno, ak niektorý nejde).
fn chyba_tokov(toky: &[&Porovnatelny<'_>], t_dl: &[u16], t_kr: &[u16], lim: &Limity) -> (f64, u32) {
    let (mut s, mut k) = (0f64, 24u32);
    for p in toky {
        match syntetizuj(&p.pred, t_dl, t_kr, lim).ok().and_then(|nas| porovnaj(&nas, &p.vzor, &p.zarovnanie))
        {
            Some(z) => {
                s += z.stvorce;
                k = k.min(z.k);
            }
            None => return (f64::INFINITY, 0),
        }
    }
    (s, k)
}

/// Úseky po sebe idúcich rámcov s TNS okna `kr` (aspoň v jednom kanáli), `[od, po]` vrátane.
fn useky_tns(p: &Predspracovany, kr: usize) -> Vec<(usize, usize)> {
    let mut v: Vec<(usize, usize)> = Vec::new();
    for (f, ramec) in p.ramce.iter().enumerate() {
        if ramec.iter().any(|k| k.tns.is_some() && k.ics.kratke() as usize == kr) {
            match v.last_mut() {
                Some(u) if u.1 + 1 == f => u.1 = f,
                _ => v.push((f, f)),
            }
        }
    }
    v
}

/// Súčet štvorcov chýb len na výstupných rámcoch, ktoré mení TNS okna `kr` (rámec s TNS a nasledujúci) – zvyšok
/// výstupu je pri všetkých kandidátoch `TNS_MAX_BANDS`, rádu a `num_swb` rovnaký, takže na výber kandidáta stačí.
/// Úsek sa syntetizuje od predošlého rámca novou bankou (jeho výstup sa zahodí, ďalšie už sedia).
fn chyba_tns(p: &Porovnatelny<'_>, useky: &[(usize, usize)], t: [&[u16]; 2], lim: &Limity) -> f64 {
    let (n, kanalov) = (p.pred.ramce.len(), p.pred.kanalov);
    let mut sp = Box::new([0.0f32; DLZKA_RAMCA]);
    let mut pcm = Box::new([0.0f32; DLZKA_RAMCA]);
    let mut s = 0f64;
    for &(od, po) in useky {
        let (zac, kon) = (od.saturating_sub(1), (po + 1).min(n - 1));
        let mut banky = vec![BankaFiltrov::novy(); kanalov];
        for f in zac..=kon {
            for (c, k) in p.pred.ramce[f].iter().enumerate() {
                sp.copy_from_slice(&k.spektrum[..]);
                if let Some(okna) = k.tns {
                    let kr = k.ics.kratke() as usize;
                    let Ok(roz) = rozlozenie(&k.ics, t[kr]) else { return f64::INFINITY };
                    let limity = LimityTns {
                        max_rad: lim.rad[kr],
                        max_filtrov: if kr == 1 { 1 } else { 3 },
                        max_pasiem: lim.pasma[kr],
                    };
                    let okna = okna.map(|mut o| {
                        for fi in o.filtre.iter_mut() {
                            fi.rad = fi.rad.min(limity.max_rad);
                        }
                        o
                    });
                    if tns(&mut sp, &roz, limity, &okna).is_err() {
                        return f64::INFINITY;
                    }
                }
                banky[c].syntetizuj(&sp, k.ics.sekvencia, k.ics.tvar, &mut pcm);
                if f == zac && zac != od {
                    continue;
                }
                let vzor = &p.vzor[p.zarovnanie.poradie[c]];
                for (i, &x) in pcm.iter().enumerate() {
                    let r = (f * DLZKA_RAMCA + i) as i64 - p.zarovnanie.posun;
                    if r >= 0 && (r as usize) < vzor.len() {
                        let d = f64::from(x * (1.0 / 32_768.0)) - f64::from(vzor[r as usize]);
                        s += d * d;
                    }
                }
            }
        }
    }
    s
}

/// Toky pre vlastný dekodér merania (bez CCE): spektrá pred TNS s danými hranicami; vzor a zarovnanie zo
/// skutočného dekodéra.
fn porovnatelne_toky<'a>(
    sk: &[Skutocny<'a>],
    ciste: &[bool],
    t_dl: &[u16],
    t_kr: &[u16],
) -> (Vec<Porovnatelny<'a>>, Vec<String>) {
    let pasma = Pasma { dlhe: t_dl, kratke: t_kr };
    let mut von = Vec::new();
    let mut vynechane = Vec::new();
    for (s, _) in sk.iter().zip(ciste).filter(|x| *x.1) {
        match predspracuj(s.tok, &pasma) {
            Ok(pred) if pred.kanalov == s.vzor.len() => von.push(Porovnatelny {
                tok: s.tok,
                pred,
                vzor: Rc::clone(&s.vzor),
                zarovnanie: s.zarovnanie.clone(),
            }),
            Ok(_) => vynechane.push(format!("{} (počet kanálov)", s.tok.meno)),
            Err(e) => vynechane.push(format!("{} ({})", s.tok.meno, e.chars().take(60).collect::<String>())),
        }
    }
    (von, vynechane)
}

// ------------------------------------------------------------------------------------------------ skupina frekvencie

fn h_limity(index: u8) -> Limity {
    let i = (index as usize).min(11);
    Limity {
        pasma: [TNS_DLHE_H[i], TNS_KRATKE_H[i]],
        rad: [LimityTns::MAX_RAD_LC_DLHE, LimityTns::MAX_RAD_LC_KRATKE],
    }
}

fn fs_text(index: u8) -> String {
    match tabulky::frekvencia(index) {
        Some(f) if f.is_multiple_of(1000) => format!("{} kHz", f / 1000),
        Some(f) => format!("{:.3}", f as f64 / 1000.0).trim_end_matches('0').replace('.', ",") + " kHz",
        None => format!("index {index}"),
    }
}

fn zoznam_hodnot(t: &[Option<u16>]) -> String {
    t.iter().map(|x| x.map_or("?".to_string(), |v| v.to_string())).collect::<Vec<_>>().join(", ")
}

const DLZKA: [u16; 2] = [1024, 128];
const OKNO: [&str; 2] = ["dlhé", "krátke"];

/// Z domén → určené hranice po `num_swb` (ak je určený) alebo po najvyššie pozorované `max_sfb`.
fn z_domen(o: &Okno) -> Vec<Option<u16>> {
    (0..=o.koniec().unwrap_or(o.n_min)).map(|j| o.jedina(j)).collect()
}

/// Úplná tabuľka s `num_swb = n`: určené hranice, neurčené rovnomerne medzi susedmi (rozbor ani výstup ich
/// nepotrebuje), posledná = dĺžka okna.
fn vypln(t: &[Option<u16>], n: usize, dlzka: u16) -> Vec<u16> {
    let mut x: Vec<Option<u16>> = (0..=n).map(|j| t.get(j).copied().flatten()).collect();
    x[0] = Some(0);
    x[n] = Some(dlzka);
    let mut von = vec![0u16; n + 1];
    let mut i = 0;
    for k in 1..=n {
        if let Some(b) = x[k] {
            let (ua, ub) = (x[i].unwrap_or(0) as usize / 4, b as usize / 4);
            for (m, v) in von.iter_mut().enumerate().take(k + 1).skip(i) {
                *v = (4 * (ua + ub.saturating_sub(ua) * (m - i) / (k - i))) as u16;
            }
            i = k;
        }
    }
    von
}

/// Najmenšie možné `num_swb` pri určených hraniciach (posledná určená hranica pred koncom okna).
fn najmensi_koniec(t: &[Option<u16>], n_min: usize, dlzka: u16) -> usize {
    match t.get(n_min).copied().flatten() {
        Some(v) if v < dlzka => n_min + 1,
        _ => n_min.max(1),
    }
}

/// Plán C, krok 1: šírenie obmedzení na tokoch frekvencie – najprv do 3 kanálov, potom do 8 kanálov (bez 48).
fn zmeraj_tabulky(toky: &[&Tok], koniec: Instant, von: &mut String) -> (Okno, Okno) {
    let (mut dl, mut kr) = (Okno::nove(1024, MAX_DLHE), Okno::nove(128, MAX_KRATKE));
    let mut rozb = Rozoberac::novy();
    for (faza, kanalov) in [(1, 1..=3u8), (2, 4..=8u8)] {
        let mut vybrane: Vec<&Tok> =
            toky.iter().copied().filter(|t| t.konf.kanalov().is_some_and(|k| kanalov.contains(&k))).collect();
        vybrane.sort_by_key(|t| (t.konf.kanalov(), t.meno.clone()));
        let mut ramce: Vec<&[u8]> = Vec::new();
        let mut stat = [0usize; 4];
        for t in &vybrane {
            for au in &t.jednotky {
                if let (p, Some(i)) = prve_potrebne(au, &mut rozb) {
                    let k = i.kratke() as usize;
                    let o = if k == 1 { &mut kr } else { &mut dl };
                    o.n_min = o.n_min.max(i.max_sfb);
                    stat[k] += 1;
                    match p.iter().filter(|x| x.j != 0).collect::<BTreeSet<_>>().len() {
                        0 | 1 => stat[2] += 1,
                        2 => stat[3] += 1,
                        _ => {}
                    }
                }
                ramce.push(au);
            }
        }
        if ramce.is_empty() {
            continue;
        }
        dl.sirit();
        kr.sirit();
        let v = csp(&ramce, &mut dl, &mut kr, koniec);
        let _ = writeln!(
            von,
            "- rozbor, fáza {faza} ({kanalov:?} kanály): tokov {}, rámcov {}; prvý kanál dlhé okno {}×, krátke {}×; bez tabuľky \
             potrebuje ≤ 1 neznámu hranicu {} rámcov, 2 neznáme {}; **sedí s určenými hranicami {}**, rozpor {}, nevyriešené {}; \
             skúmaní {}, rozborov {}, zúžení domén {}, {:.1} s",
            vybrane.len(),
            v.ramcov,
            stat[0],
            stat[1],
            stat[2],
            stat[3],
            v.overenych,
            v.rozporov,
            v.nevyriesenych,
            v.skumani,
            v.parsov,
            v.zuzenia,
            v.cas
        );
    }
    if let Some(j) = dl.prazdna() {
        let _ = writeln!(von, "- **rozpor: prázdna doména dlhého okna pri hranici {j}** – meranie neplatí");
    }
    if let Some(j) = kr.prazdna() {
        let _ = writeln!(von, "- **rozpor: prázdna doména krátkeho okna pri hranici {j}** – meranie neplatí");
    }
    for (meno, o) in [("dlhé", &dl), ("krátke", &kr)] {
        let t = z_domen(o);
        let neurcene: Vec<String> = (1..t.len())
            .filter(|&j| t[j].is_none())
            .map(|j| format!("{j}: {}–{}", o.min(j).unwrap_or(0), o.max(j).unwrap_or(0)))
            .collect();
        let _ = writeln!(
            von,
            "- {meno} okno z rozboru: num_swb {}; swb_offset = [{}]{}",
            o.koniec()
                .map_or(format!("≥ {} (posledné pásmo nepotrebuje žiadny rámec)", o.n_min), |n| format!(
                    "= {n}"
                )),
            zoznam_hodnot(&t),
            if neurcene.is_empty() {
                String::new()
            } else {
                format!("; neurčené: {}", neurcene.join(", "))
            }
        );
    }
    (dl, kr)
}

/// Citlivosť rozboru: pre každú hranicu, ktorú rámce potrebujú, najmenší počet rámcov (z najviac 40), ktoré
/// rozbije iná hodnota medzi susedmi; `(najmenej, alternatív)`.
fn citlivost(
    ramce: &[&[u8]],
    t: [&[u16]; 2],
    pouzite: &BTreeMap<Prem, Vec<usize>>,
) -> BTreeMap<Prem, (usize, usize)> {
    let mut rozb = Rozoberac::novy();
    let mut von = BTreeMap::new();
    let vsetko = |_: Prem| true;
    for (p, ramce_p) in pouzite {
        let kr = p.kratke as usize;
        let j = p.j as usize;
        if j == 0 || j + 1 >= t[kr].len() {
            continue;
        }
        let (lo, hi) = (t[kr][j - 1] + 4, t[kr][j + 1] - 4);
        let (mut najmenej, mut alternativ) = (usize::MAX, 0usize);
        for v in (lo..=hi).step_by(4).filter(|&v| v != t[kr][j]) {
            alternativ += 1;
            let mut zmenena = t[kr].to_vec();
            zmenena[j] = v;
            let pasma = if kr == 1 {
                Pasma { dlhe: t[0], kratke: &zmenena }
            } else {
                Pasma { dlhe: &zmenena, kratke: t[1] }
            };
            let zle = ramce_p
                .iter()
                .filter(|&&f| !matches!(rozb.rozober(ramce[f], &pasma, &vsetko), Rozbor::Sedi))
                .count();
            najmenej = najmenej.min(zle);
        }
        von.insert(*p, (najmenej, alternativ));
    }
    von
}

/// Plán C, krok 2: hranice, ktoré rozbor nepotrebuje (vnútri sekcií), z najmenšej chyby výstupu proti vzoru ISO.
fn dourci_z_vystupu(
    por: &[Porovnatelny<'_>],
    tab: &mut [Vec<Option<u16>>; 2],
    n: [usize; 2],
    domeny: &[Okno; 2],
    lim: &Limity,
    von: &mut String,
) {
    let bez_pns: Vec<&Porovnatelny> = por.iter().filter(|p| p.pred.pns == 0).collect();
    for kr in [0usize, 1] {
        for j in 1..tab[kr].len() {
            if tab[kr][j].is_some() {
                continue;
            }
            let t = &tab[kr];
            let (Some(i), Some(k)) =
                ((0..j).rev().find(|&i| t[i].is_some()), (j + 1..t.len()).find(|&k| t[k].is_some()))
            else {
                continue;
            };
            let (a, b) = (t[i].unwrap_or(0), t[k].unwrap_or(0));
            let (lo, hi) = (a + 4 * (j - i) as u16, b.saturating_sub(4 * (k - j) as u16));
            let kandidati: Vec<u16> = domeny[kr].hodnoty(j).filter(|&v| v >= lo && v <= hi).collect();
            if kandidati.len() == 1 {
                tab[kr][j] = Some(kandidati[0]);
                continue;
            }
            let mut chyby: Vec<(f64, u16, u32)> = Vec::new();
            for &v in &kandidati {
                let mut skusobna = tab.clone();
                skusobna[kr][j] = Some(v);
                let t_dl = vypln(&skusobna[0], n[0], 1024);
                let t_kr = vypln(&skusobna[1], n[1], 128);
                let pasma = Pasma { dlhe: &t_dl, kratke: &t_kr };
                let (mut s, mut kmin) = (0f64, 24u32);
                for p in &bez_pns {
                    match predspracuj(p.tok, &pasma)
                        .ok()
                        .and_then(|pred| syntetizuj(&pred, &t_dl, &t_kr, lim).ok())
                        .and_then(|nas| porovnaj(&nas, &p.vzor, &p.zarovnanie))
                    {
                        Some(z) => {
                            s += z.stvorce;
                            kmin = kmin.min(z.k);
                        }
                        None => {
                            s = f64::INFINITY;
                            kmin = 0;
                        }
                    }
                }
                chyby.push((s, v, kmin));
            }
            chyby.sort_by(|x, y| x.0.total_cmp(&y.0));
            let (najlepsia, druha) = (chyby[0], chyby.get(1).copied());
            let rozlisene = druha.is_some_and(|d| d.0 > najlepsia.0 * 1.000_001 + 1e-30);
            let _ = writeln!(
                von,
                "  - {} okno, hranica {j} (rozbor ju nepotrebuje): z výstupu {} (K {}; ďalšia {}){}",
                OKNO[kr],
                najlepsia.1,
                najlepsia.2,
                druha.map_or("–".into(), |d| format!("{} s K {}", d.1, d.2)),
                if rozlisene { "" } else { " – **výstup ju neodlíši**, ostáva neurčená" }
            );
            if rozlisene {
                tab[kr][j] = Some(najlepsia.1);
            }
        }
    }
}

/// Výsledok hľadania `num_swb` a `TNS_MAX_BANDS` jedného okna.
#[derive(Clone, Default)]
struct VysledokTns {
    num_swb: Option<usize>,
    /// num_swb s najmenšou chybou (aj keď nie je jednoznačné) – pre ďalšie kolo
    najlepsie_n: Option<usize>,
    pasma: Option<u16>,
    /// `TNS_MAX_BANDS` je zmerané jednoznačne (pri susedných hodnotách výstup nesedí)
    zmerane: bool,
    /// `num_swb` zmerané z TNS (len ak nevyplynul z rozboru)
    zmerany_num_swb: bool,
}

/// Plán C, krok 4: `TNS_MAX_BANDS` okna (a `num_swb`, ak ho rozbor neurčil – úseky filtrov idú od `num_swb`) na tokoch
/// s TNS bez PNS: kandidát s najmenšou chybou proti vzoru ISO, ktorý jediný dáva tento výstup.
#[allow(clippy::too_many_arguments)]
fn hladaj_tns(
    kr: usize,
    por: &[Porovnatelny<'_>],
    kandidati_n: &[usize],
    tab: &[Option<u16>],
    ina: &[u16],
    zaklad: Limity,
    koniec: Instant,
    von: &mut String,
) -> VysledokTns {
    let toky: Vec<&Porovnatelny> = por.iter().filter(|p| p.pred.tns[kr] > 0 && p.pred.pns == 0).collect();
    let h = zaklad.pasma[kr];
    if toky.is_empty() {
        let _ = writeln!(
            von,
            "- TNS_MAX_BANDS {} okno: toky bez PNS nemajú TNS – neodlíši sa (ostáva [H] {h})",
            OKNO[kr]
        );
        return VysledokTns::default();
    }
    let mut riadky: Vec<(usize, u16, f64, u32)> = Vec::new();
    let useky: Vec<Vec<(usize, usize)>> = toky.iter().map(|p| useky_tns(&p.pred, kr)).collect();
    let tabulka_n = |n: usize| -> (Vec<u16>, Vec<u16>) {
        let t = vypln(tab, n, DLZKA[kr]);
        if kr == 1 { (ina.to_vec(), t) } else { (t, ina.to_vec()) }
    };
    for &n in kandidati_n {
        let (t_dl, t_kr) = tabulka_n(n);
        let s = toky.iter().map(|p| nasycenie(&p.pred, kr, n)).max().unwrap_or(0).min(n);
        for c in 0..=s as u16 {
            if Instant::now() > koniec {
                break;
            }
            let mut lim = zaklad;
            lim.pasma[kr] = c;
            let chyba: f64 =
                toky.iter().zip(&useky).map(|(p, u)| chyba_tns(p, u, [&t_dl, &t_kr], &lim)).sum();
            riadky.push((n, c, chyba, 0));
        }
    }
    // K (celý výstup) pre víťaza a susedov
    if let Some(&(n0, c0, _, _)) = riadky.iter().min_by(|a, b| a.2.total_cmp(&b.2)) {
        for r in riadky.iter_mut() {
            let blizko = (r.0 == n0 && (i32::from(r.1) - i32::from(c0)).abs() <= 1)
                || (r.1 == c0 && r.0.abs_diff(n0) <= 1);
            if blizko {
                let (t_dl, t_kr) = tabulka_n(r.0);
                let mut lim = zaklad;
                lim.pasma[kr] = r.1;
                r.3 = chyba_tokov(&toky, &t_dl, &t_kr, &lim).1;
            }
        }
    }
    let Some(&najlepsia) = riadky.iter().min_by(|a, b| a.2.total_cmp(&b.2)) else {
        return VysledokTns::default();
    };
    let rovnake: Vec<(usize, u16)> =
        riadky.iter().filter(|r| r.2 <= najlepsia.2 * 1.000_001 + 1e-30).map(|r| (r.0, r.1)).collect();
    let jedno_n = rovnake.iter().all(|r| r.0 == najlepsia.0);
    let jedno_t = rovnake.iter().all(|r| r.1 == najlepsia.1);
    let nas_n = toky.iter().map(|p| nasycenie(&p.pred, kr, najlepsia.0)).max().unwrap_or(0) as u16;
    let k_pri = |n: usize, c: i32| {
        riadky.iter().find(|r| r.0 == n && i32::from(r.1) == c).map_or("–".to_string(), |r| r.3.to_string())
    };
    let zmerane = jedno_t && najlepsia.1 < nas_n && najlepsia.3 >= K_MIN;
    let viac_n = kandidati_n.len() > 1;
    let _ = writeln!(
        von,
        "- TNS {} okno: tokov s TNS {} (kanálov-rámcov {}, najväčší rád {}){}; najmenšia chyba pri {}TNS_MAX_BANDS **{}** \
         (K {}); rovnaký výstup pri {} kandidátoch{}; K pri TNS_MAX_BANDS −1/+1: {}/{}{}; [H] {h} → {}",
        OKNO[kr],
        toky.len(),
        toky.iter().map(|p| p.pred.tns[kr]).sum::<usize>(),
        toky.iter().map(|p| p.pred.max_rad[kr]).max().unwrap_or(0),
        if viac_n {
            format!(", num_swb skúšané {}–{}", kandidati_n[0], kandidati_n[kandidati_n.len() - 1])
        } else {
            String::new()
        },
        if viac_n { format!("num_swb **{}**, ", najlepsia.0) } else { String::new() },
        najlepsia.1,
        najlepsia.3,
        rovnake.len(),
        if rovnake.len() > 1 && rovnake.len() < 8 { format!(" ({rovnake:?})") } else { String::new() },
        k_pri(najlepsia.0, i32::from(najlepsia.1) - 1),
        k_pri(najlepsia.0, i32::from(najlepsia.1) + 1),
        if viac_n {
            format!(
                "; K pri num_swb −1/+1: {}/{}",
                k_pri(najlepsia.0.wrapping_sub(1), i32::from(najlepsia.1)),
                k_pri(najlepsia.0 + 1, i32::from(najlepsia.1))
            )
        } else {
            String::new()
        },
        if zmerane {
            "**[F – zmerané]**".to_string()
        } else if najlepsia.1 >= nas_n {
            format!("tok neodlíši hodnoty ≥ {nas_n} (ostáva [H])")
        } else {
            "nejednoznačné (ostáva [H])".to_string()
        }
    );
    VysledokTns {
        num_swb: (jedno_n && najlepsia.3 >= K_MIN).then_some(najlepsia.0),
        najlepsie_n: Some(najlepsia.0),
        pasma: Some(najlepsia.1),
        zmerane,
        zmerany_num_swb: viac_n && jedno_n && najlepsia.3 >= K_MIN,
    }
}

/// Kandidáti `num_swb` okna: známy, alebo od najmenšieho možného po najväčší, ktorý ešte pripustia určené hranice.
fn kandidati_num_swb(tab: &[Option<u16>], n_zname: Option<usize>, n_prac: usize, kr: usize) -> Vec<usize> {
    if let Some(n) = n_zname {
        return vec![n];
    }
    let posledna = (0..tab.len()).rev().find(|&j| tab[j].is_some()).unwrap_or(0);
    let v = tab[posledna].unwrap_or(0);
    let max = (posledna + ((DLZKA[kr] - v) / 4) as usize).min(if kr == 1 { MAX_KRATKE } else { MAX_DLHE });
    (n_prac..=max).take(24).collect()
}

/// Hľadanie TNS v dvoch kolách (dlhé, krátke okno): v druhom kole má druhé okno už `num_swb` a `TNS_MAX_BANDS`
/// z prvého, takže K celého výstupu zodpovedá meraným hodnotám. Vypíše sa len druhé kolo. Vráti výsledky,
/// pracovné tabuľky a medze.
fn tns_dve_kola(
    por: &[Porovnatelny<'_>],
    tab: &[Vec<Option<u16>>; 2],
    n_zname: [Option<usize>; 2],
    n_prac: [usize; 2],
    zaklad: Limity,
    koniec: Instant,
    von: &mut String,
) -> ([VysledokTns; 2], [Vec<u16>; 2], Limity) {
    let mut prac = [vypln(&tab[0], n_prac[0], 1024), vypln(&tab[1], n_prac[1], 128)];
    let mut lim = zaklad;
    let mut vysledky: [VysledokTns; 2] = Default::default();
    for kolo in 0..2 {
        let mut zahod = String::new();
        for kr in [0usize, 1] {
            let kandidati = kandidati_num_swb(&tab[kr], n_zname[kr], n_prac[kr], kr);
            let ina = prac[1 - kr].clone();
            let ciel = if kolo == 1 { &mut *von } else { &mut zahod };
            let v = hladaj_tns(kr, por, &kandidati, &tab[kr], &ina, lim, koniec, ciel);
            if let Some(n) = v.najlepsie_n {
                prac[kr] = vypln(&tab[kr], n, DLZKA[kr]);
            }
            if let Some(c) = v.pasma {
                lim.pasma[kr] = c;
            }
            vysledky[kr] = v;
        }
    }
    (vysledky, prac, lim)
}

/// `TNS_MAX_ORDER` okna: K pri kandidátnych stropoch rádu (odlíši len rády nad stropom, ktoré tok naozaj má).
fn hladaj_rad(kr: usize, por: &[Porovnatelny<'_>], t: [&[u16]; 2], zaklad: Limity, von: &mut String) {
    let toky: Vec<&Porovnatelny> = por.iter().filter(|p| p.pred.tns[kr] > 0 && p.pred.pns == 0).collect();
    if toky.is_empty() {
        return;
    }
    let max_rad = toky.iter().map(|p| p.pred.max_rad[kr]).max().unwrap_or(0);
    let kandidati: Vec<u8> = if kr == 1 { (1..=7).collect() } else { (6..=20).collect() };
    let mut riadky = Vec::new();
    for c in kandidati {
        let mut lim = zaklad;
        lim.rad[kr] = c;
        riadky.push((c, chyba_tokov(&toky, t[0], t[1], &lim)));
    }
    let najlepsia = riadky.iter().map(|r| r.1.0).fold(f64::INFINITY, f64::min);
    let rovnake: Vec<u8> =
        riadky.iter().filter(|r| r.1.0 <= najlepsia * 1.000_001 + 1e-30).map(|r| r.0).collect();
    let _ = writeln!(
        von,
        "- TNS_MAX_ORDER {} okno: najväčší prenesený rád {max_rad}; najmenšia chyba pri stropoch {}; K: {}",
        OKNO[kr],
        match (rovnake.first(), rovnake.last()) {
            (Some(a), Some(b)) if a == b => a.to_string(),
            (Some(a), Some(b)) => format!("{a}–{b}"),
            _ => "–".into(),
        },
        riadky.iter().map(|r| format!("{}: {}", r.0, r.1.1)).collect::<Vec<_>>().join(", ")
    );
}

/// Súhrn skupiny pre záverečnú tabuľku.
#[derive(Clone, Default)]
struct Suhrn {
    index: u8,
    tns: [VysledokTns; 2],
    k_dobre: usize,
    k_spolu: usize,
    ramcov_sedi: usize,
    ramcov: usize,
    tokov: usize,
    /// (zhodných, zmeraných, num_swb knižnice) pri porovnaní s knižnicou
    zhoda: [(usize, usize, usize); 2],
    num_swb_z_tns: [Option<usize>; 2],
    citlivost: (usize, usize),
}

/// Súvislé úseky hodnôt („3–7, 9“).
fn useky_hodnot(v: &BTreeSet<u16>) -> String {
    let mut casti: Vec<String> = Vec::new();
    let mut it = v.iter().copied().peekable();
    while let Some(a) = it.next() {
        let mut b = a;
        while it.peek() == Some(&(b + 1)) {
            b = it.next().unwrap_or(b);
        }
        casti.push(if a == b { a.to_string() } else { format!("{a}–{b}") });
    }
    if casti.is_empty() { "–".into() } else { casti.join(", ") }
}

/// Plán C, krok 4 – skutočný dekodér, **po tokoch**: pre každý tok s TNS v okne `kr` chyba proti vzoru ISO pri
/// `TNS_MAX_BANDS` = 0 … `num_swb` (druhé okno pevne). Zmeraná hodnota = spoločná hodnota s najmenšou chybou všetkých
/// tokov, ktoré hodnotu odlíšia a pri nej sedia (K ≥ 16); toky, ktoré pri žiadnej hodnote nesedia, sa vypíšu zvlášť.
fn tns_po_tokoch(
    kr: usize,
    sk: &[Skutocny<'_>],
    tns_toku: &BTreeMap<String, [usize; 2]>,
    num_swb: usize,
    zaklad: [u16; 2],
    koniec: Instant,
    von: &mut String,
) -> VysledokTns {
    let h = zaklad[kr];
    let toky: Vec<&Skutocny> =
        sk.iter().filter(|s| tns_toku.get(&s.tok.meno).is_some_and(|t| t[kr] > 0)).collect();
    if toky.is_empty() {
        let _ = writeln!(
            von,
            "- TNS_MAX_BANDS {} okno: žiadny tok so vzorom nemá TNS v tomto okne – ostáva [H] {h}",
            OKNO[kr]
        );
        return VysledokTns::default();
    }
    let mut spolocne: Option<BTreeSet<u16>> = None;
    let mut riadky = Vec::new();
    let mut nesedia = Vec::new();
    for s in &toky {
        let mut e: Vec<(u16, f64, u32)> = Vec::new();
        for c in 0..=num_swb as u16 {
            if Instant::now() > koniec {
                break;
            }
            let mut t = zaklad;
            t[kr] = c;
            let z = dekoduj_skutocnym(s.tok, Some(t))
                .ok()
                .and_then(|(nas, _)| porovnaj(&nas, &s.vzor, &s.zarovnanie));
            e.push(z.map_or((c, f64::INFINITY, 0), |z| (c, z.stvorce, z.k)));
        }
        let emin = e.iter().map(|x| x.1).fold(f64::INFINITY, f64::min);
        let najlepsie: BTreeSet<u16> =
            e.iter().filter(|x| x.1 <= emin * 1.000_001 + 1e-30).map(|x| x.0).collect();
        let k_naj = e.iter().find(|x| najlepsie.contains(&x.0)).map_or(0, |x| x.2);
        let k_h = e.iter().find(|x| x.0 == h).map_or("–".into(), |x| x.2.to_string());
        let odlisi = najlepsie.len() < e.len();
        riadky.push(format!(
            "{} ({} kan.-rámcov): {} → K {k_naj} (pri [H] {h}: K {k_h}){}",
            s.tok.meno,
            tns_toku.get(&s.tok.meno).map_or(0, |t| t[kr]),
            useky_hodnot(&najlepsie),
            if odlisi { "" } else { " – neodlíši" }
        ));
        if !odlisi {
            continue;
        }
        if k_naj < K_MIN {
            nesedia.push(s.tok.meno.clone());
            continue;
        }
        spolocne = Some(match spolocne {
            None => najlepsie,
            Some(x) => x.intersection(&najlepsie).copied().collect(),
        });
    }
    let (pasma, zmerane, text) = match &spolocne {
        Some(c) if c.len() == 1 => {
            let v = *c.iter().next().unwrap_or(&h);
            (Some(v), true, format!("**{v} [F – zmerané]**"))
        }
        Some(c) if !c.is_empty() => (
            c.contains(&h).then_some(h),
            false,
            format!(
                "spoločné hodnoty {} – toky ich neodlíšia ({})",
                useky_hodnot(c),
                if c.contains(&h) {
                    format!("[H] {h} v nich je")
                } else {
                    format!("**[H] {h} v nich nie je**")
                }
            ),
        ),
        Some(_) => (None, false, "**toky sa nezhodnú na žiadnej hodnote**".into()),
        None => (None, false, "žiadny tok hodnotu neodlíši pri K ≥ 16 (ostáva [H])".into()),
    };
    let _ = writeln!(
        von,
        "- TNS_MAX_BANDS {} okno (skutočný dekodér, po tokoch, num_swb {num_swb}): {text}{}\n  - {}",
        OKNO[kr],
        if nesedia.is_empty() {
            String::new()
        } else {
            format!("; pri žiadnej hodnote nesedí: {}", nesedia.join(", "))
        },
        riadky.join("\n  - ")
    );
    VysledokTns { num_swb: None, najlepsie_n: None, pasma, zmerane, zmerany_num_swb: false }
}

/// Porovnanie zmeraných hraníc s tabuľkou knižnice (N2203; pri 64–96 kHz úplný text FCD): (zhodných, odlišných
/// s popisom).
fn porovnaj_s_kniznicou(tab: &[Option<u16>], znama: &[u16]) -> (usize, Vec<String>) {
    let mut zhoda = 0;
    let mut ine = Vec::new();
    for (j, x) in tab.iter().enumerate() {
        if let Some(v) = x {
            match znama.get(j) {
                Some(z) if z == v => zhoda += 1,
                z => ine.push(format!("[{j}] {v}/{}", z.map_or("–".into(), |z| z.to_string()))),
            }
        }
    }
    (zhoda, ine)
}

fn spracuj_skupinu(index: u8, toky: Vec<&Tok>, merat: bool, koniec: Instant) -> (String, Suhrn) {
    let mut von = String::new();
    let mut suhrn = Suhrn { index, ..Suhrn::default() };
    let t0 = Instant::now();
    let _ = writeln!(
        von,
        "\n#### {} (index {index}){}\n",
        fs_text(index),
        if merat { " – meranie tabuliek" } else { "" }
    );
    let h = h_limity(index);
    let kniznica = Pasma::pre_index(index).ok();
    // skutočný dekodér (tabuľky knižnice): zarovnanie so vzorom ISO, počty nástrojov, K
    let (sk, vynechane_sk) = skutocne_toky(&toky);
    // toky pre dekodér merania (hranice a num_swb zvonka): bez CCE, skutočný dekodér sedí so vzorom (K ≥ 16) a dekodér
    // merania dáva s tabuľkami knižnice presne jeho výstup – inak by meranie skreslil tok, ktorý nesedí z iného dôvodu
    let ciste: Vec<bool> = sk
        .iter()
        .map(|s| {
            s.pocty.cce == 0
                && s.zakladna.k >= K_MIN
                && kniznica.is_some_and(|p| {
                    let mini = predspracuj(s.tok, &p)
                        .ok()
                        .and_then(|pred| syntetizuj(&pred, p.dlhe, p.kratke, &h).ok());
                    let real = dekoduj_skutocnym(s.tok, None).ok().map(|x| x.0);
                    mini.zip(real).is_some_and(|(a, b)| {
                        a.len() == b.len()
                            && a.iter().zip(&b).all(|(x, y)| {
                                x.len() == y.len() && x.iter().zip(y).all(|(u, v)| (u - v).abs() <= 1e-6)
                            })
                    })
                })
        })
        .collect();
    let _ = writeln!(
        von,
        "- toky pre dekodér merania (bez CCE, skutočný dekodér K ≥ {K_MIN}, dekodér merania = skutočný): {} z {}; vynechané: {}",
        ciste.iter().filter(|&&c| c).count(),
        sk.len(),
        sk.iter()
            .zip(&ciste)
            .filter(|x| !*x.1)
            .map(|x| format!(
                "{} (K {}{})",
                x.0.tok.meno,
                x.0.zakladna.k,
                if x.0.pocty.cce > 0 { ", CCE" } else { "" }
            ))
            .collect::<Vec<_>>()
            .join(", ")
    );
    // 1. hranice pásiem: zmerané (nezávisle od knižnice) alebo z knižnice (N2203)
    let mut tab: [Vec<Option<u16>>; 2];
    let mut n_zname: [Option<usize>; 2];
    let n_min: [usize; 2];
    if merat {
        let (dl, kr) = zmeraj_tabulky(&toky, koniec, &mut von);
        tab = [z_domen(&dl), z_domen(&kr)];
        n_zname = [dl.koniec(), kr.koniec()];
        n_min = [dl.n_min, kr.n_min];
        let domeny = [dl, kr];
        let n_prac =
            [0, 1].map(|kr| n_zname[kr].unwrap_or_else(|| najmensi_koniec(&tab[kr], n_min[kr], DLZKA[kr])));
        let prac = [vypln(&tab[0], n_prac[0], 1024), vypln(&tab[1], n_prac[1], 128)];
        let (por, _) = porovnatelne_toky(&sk, &ciste, &prac[0], &prac[1]);
        // krok 2: hranice vnútri sekcií z výstupu
        dourci_z_vystupu(&por, &mut tab, n_prac, &domeny, &h, &mut von);
        let prac = [vypln(&tab[0], n_prac[0], 1024), vypln(&tab[1], n_prac[1], 128)];
        let (por, _) = porovnatelne_toky(&sk, &ciste, &prac[0], &prac[1]);
        // num_swb, ak ho rozbor neurčil: z TNS (úseky filtrov idú od num_swb) – nezávisle od knižnice
        if n_zname.iter().any(Option::is_none) {
            let _ = writeln!(
                von,
                "- num_swb z TNS (rozbor ho pre okno {} neurčil):",
                if n_zname[0].is_none() { "dlhé" } else { "krátke" }
            );
            let (r, _, _) = tns_dve_kola(&por, &tab, n_zname, n_prac, h, koniec, &mut von);
            for kr in [0usize, 1] {
                if n_zname[kr].is_none() && r[kr].zmerany_num_swb {
                    n_zname[kr] = r[kr].num_swb;
                    suhrn.num_swb_z_tns[kr] = r[kr].num_swb;
                }
            }
        }
        for kr in [0usize, 1] {
            let n = n_zname[kr];
            let t: Vec<Option<u16>> = match n {
                Some(n) => (0..=n)
                    .map(|j| if j == n { Some(DLZKA[kr]) } else { tab[kr].get(j).copied().flatten() })
                    .collect(),
                None => tab[kr].clone(),
            };
            let urcenych = t.iter().filter(|x| x.is_some()).count();
            let _ = writeln!(
                von,
                "- **zmerané – {} okno:** num_swb {}; určených hraníc {urcenych} z {}; swb_offset = [{}]",
                OKNO[kr],
                n.map_or(format!("≥ {}", n_min[kr]), |n| n.to_string()),
                t.len(),
                zoznam_hodnot(&t)
            );
            tab[kr] = t;
        }
        // porovnanie s knižnicou (pri 48 kHz kontrola metódy proti N2203 tab. 2.3 a 2.4; pri 64–96 kHz proti FCD)
        if let Some(p) = kniznica {
            let mut zhoda_vsade = true;
            for kr in [0usize, 1] {
                let znama = p.okna(kr == 1);
                let (zhoda, ine) = porovnaj_s_kniznicou(&tab[kr], znama);
                let n_ok = n_zname[kr].is_none_or(|n| n + 1 == znama.len());
                zhoda_vsade &= ine.is_empty() && n_ok;
                suhrn.zhoda[kr] = (zhoda, tab[kr].iter().filter(|x| x.is_some()).count(), znama.len() - 1);
                let _ = writeln!(
                    von,
                    "- **porovnanie s tabuľkou knižnice ({}), {} okno:** zmeraných hraníc {}, zhodných **{zhoda}** {}{}; num_swb {}",
                    if index == 3 {
                        "N2203 tab. 2.3/2.4 – kontrola metódy"
                    } else {
                        "FCD N2203 tab. 2.12 – 2.15"
                    },
                    OKNO[kr],
                    tab[kr].iter().filter(|x| x.is_some()).count(),
                    if ine.is_empty() { "✅" } else { "❌" },
                    if ine.is_empty() {
                        String::new()
                    } else {
                        format!(" (zmerané/knižnica: {})", ine.join(", "))
                    },
                    match n_zname[kr] {
                        Some(n) => format!("{n} / {} {}", znama.len() - 1, if n_ok { "✅" } else { "❌" }),
                        None => format!("neurčený / {}", znama.len() - 1),
                    }
                );
            }
            if zhoda_vsade {
                // ďalej s úplnou tabuľkou knižnice: overenie rozborom, citlivosť, výstup a TNS
                tab =
                    [p.dlhe.iter().map(|&x| Some(x)).collect(), p.kratke.iter().map(|&x| Some(x)).collect()];
                n_zname = [Some(p.dlhe.len() - 1), Some(p.kratke.len() - 1)];
                let _ = writeln!(
                    von,
                    "- meranie a tabuľka knižnice sa zhodujú – overenie ďalej s úplnou tabuľkou knižnice"
                );
            } else {
                let _ = writeln!(
                    von,
                    "- **meranie sa s tabuľkou knižnice nezhoduje** – overenie ďalej so zmeranou tabuľkou"
                );
            }
        }
    } else {
        let Some(p) = kniznica else {
            let _ = writeln!(von, "- tabuľky pásiem nie sú – preskočené");
            return (von, suhrn);
        };
        tab = [p.dlhe.iter().map(|&x| Some(x)).collect(), p.kratke.iter().map(|&x| Some(x)).collect()];
        n_zname = [Some(p.dlhe.len() - 1), Some(p.kratke.len() - 1)];
        n_min = [p.dlhe.len() - 1, p.kratke.len() - 1];
    }
    // 2. pracovné tabuľky a toky na porovnanie so vzorom
    let n_prac =
        [0, 1].map(|kr| n_zname[kr].unwrap_or_else(|| najmensi_koniec(&tab[kr], n_min[kr], DLZKA[kr])));
    let prac = [vypln(&tab[0], n_prac[0], 1024), vypln(&tab[1], n_prac[1], 128)];
    let (por, mut vynechane) = porovnatelne_toky(&sk, &ciste, &prac[0], &prac[1]);
    vynechane.extend(vynechane_sk);
    // 3. overenie rozborom: každý rámec každého toku (aj viackanálové a CCE)
    let urcene = |p: Prem| {
        let j = p.j as usize;
        tab[p.kratke as usize].get(j).copied().flatten().is_some() || n_zname[p.kratke as usize] == Some(j)
    };
    let pasma = Pasma { dlhe: &prac[0], kratke: &prac[1] };
    let mut rozb = Rozoberac::novy();
    let (mut sedi, mut nesedi, mut potrebuje) = (0usize, BTreeMap::new(), BTreeMap::<Prem, usize>::new());
    let mut vsetky: Vec<&[u8]> = Vec::new();
    let mut pouzite: BTreeMap<Prem, Vec<usize>> = BTreeMap::new();
    let mut pozorovane = Pozorovanie::default();
    let mut tns_toku: BTreeMap<String, [usize; 2]> = BTreeMap::new();
    for t in &toky {
        for au in &t.jednotky {
            match rozb.rozober(au, &pasma, &urcene) {
                Rozbor::Sedi => {
                    sedi += 1;
                    let e = tns_toku.entry(t.meno.clone()).or_insert([0usize; 2]);
                    e[0] += rozb.poz.tns[0];
                    e[1] += rozb.poz.tns[1];
                    for p in &rozb.poz.pouzite {
                        let v = pouzite.entry(*p).or_default();
                        if v.len() < 40 {
                            v.push(vsetky.len());
                        }
                    }
                    pozorovane.max_sfb[0] = pozorovane.max_sfb[0].max(rozb.poz.max_sfb[0]);
                    pozorovane.max_sfb[1] = pozorovane.max_sfb[1].max(rozb.poz.max_sfb[1]);
                    pozorovane.tns[0] += rozb.poz.tns[0];
                    pozorovane.tns[1] += rozb.poz.tns[1];
                    pozorovane.pns += rozb.poz.pns;
                    pozorovane.cce += rozb.poz.cce;
                    pozorovane.kanalov += rozb.poz.kanalov;
                    pozorovane.vyplne += rozb.poz.vyplne;
                }
                Rozbor::Rozpor => *nesedi.entry(t.meno.clone()).or_insert(0usize) += 1,
                Rozbor::Potrebuje(p) => *potrebuje.entry(p).or_insert(0) += 1,
            }
            vsetky.push(au);
        }
    }
    suhrn.ramcov_sedi = sedi;
    suhrn.ramcov = vsetky.len();
    suhrn.tokov = toky.len();
    let _ = writeln!(
        von,
        "- overenie rozborom (všetky toky {}, aj viackanálové a CCE): rámcov {}, **sedí do posledného bitu {}**, nesedí {}{}{}; \
         kanálov-rámcov {}, najväčšie max_sfb dlhé/krátke {}/{}, s TNS dlhé/krátke {}/{}, s PNS {}, CCE {}; \
         s nulovou výplňou za ID_END {}",
        toky.len(),
        vsetky.len(),
        sedi,
        nesedi.values().sum::<usize>(),
        if nesedi.is_empty() { String::new() } else { format!(" ({nesedi:?})") },
        if potrebuje.is_empty() {
            String::new()
        } else {
            format!(
                "; potrebuje neurčenú hranicu {}",
                potrebuje
                    .iter()
                    .map(|(p, n)| format!("{}{}: {n}×", if p.kratke { "k" } else { "d" }, p.j))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        },
        pozorovane.kanalov,
        pozorovane.max_sfb[0],
        pozorovane.max_sfb[1],
        pozorovane.tns[0],
        pozorovane.tns[1],
        pozorovane.pns,
        pozorovane.cce,
        pozorovane.vyplne
    );
    if merat {
        let c = citlivost(&vsetky, [&prac[0], &prac[1]], &pouzite);
        let pevne = c.values().filter(|x| x.0 >= 1).count();
        let slabe: Vec<String> = c
            .iter()
            .filter(|x| x.1.0 == 0)
            .map(|(p, x)| format!("{}{} ({} alternatív)", if p.kratke { "k" } else { "d" }, p.j, x.1))
            .collect();
        let najmenej = c.values().filter(|x| x.1 > 0).map(|x| x.0).min().unwrap_or(0);
        suhrn.citlivost = (pevne, c.len());
        let _ = writeln!(
            von,
            "- citlivosť rozboru: hraníc, ktoré rámce potrebujú, {} (bez prvej a poslednej); každú inú hodnotu medzi susedmi \
             vylúči aspoň jeden rámec pri **{pevne}** (najslabšia: {najmenej} z najviac 40 rámcov){}",
            c.len(),
            if slabe.is_empty() { String::new() } else { format!("; nevylúčené: {}", slabe.join(", ")) }
        );
    }
    if !vynechane.is_empty() {
        let _ = writeln!(von, "- dekodér merania vynechal: {}", vynechane.join(", "));
    }
    // 4. TNS_MAX_BANDS skutočným dekodérom po tokoch (num_swb z tabuľky; pri neznámom tabuľke knižnice nedôverujeme)
    let mut konecne = h.pasma;
    if n_zname.iter().all(Option::is_some) && kniznica.is_some() {
        for kr in [0usize, 1] {
            let n = n_zname[kr].unwrap_or(0);
            let v = tns_po_tokoch(kr, &sk, &tns_toku, n, konecne, koniec, &mut von);
            if let Some(c) = v.pasma
                && v.zmerane
            {
                konecne[kr] = c;
            }
            suhrn.tns[kr] = v;
        }
    } else {
        let _ =
            writeln!(von, "- TNS_MAX_BANDS: tabuľka pásiem nie je úplná – skutočným dekodérom sa nemeria");
    }
    let lim = Limity { pasma: konecne, rad: h.rad };
    for kr in [1usize, 0] {
        hladaj_rad(kr, &por, [&prac[0], &prac[1]], lim, &mut von);
    }
    // 5. výstup skutočného dekodéra proti vzoru ISO so zmeranými hodnotami; kontrola dekodéra merania
    let mut riadky = Vec::new();
    for s in &sk {
        let Ok((nas, _)) = dekoduj_skutocnym(s.tok, Some(konecne)) else { continue };
        let Some(z) = porovnaj(&nas, &s.vzor, &s.zarovnanie) else { continue };
        let sum = s.pocty.pns > 0;
        if !sum {
            suhrn.k_spolu += 1;
            suhrn.k_dobre += (z.k >= K_MIN) as usize;
        }
        // dekodér merania (bez CCE) musí dať ten istý výstup ako skutočný
        let rozdiel = por.iter().find(|p| std::ptr::eq(p.tok, s.tok)).and_then(|p| {
            let mini = syntetizuj(&p.pred, &prac[0], &prac[1], &lim).ok()?;
            let mut prvy = None;
            for (c, (a, b)) in mini.iter().zip(&nas).enumerate() {
                if let Some(i) = a.iter().zip(b).position(|(x, y)| (x - y).abs() > 1e-6) {
                    prvy = Some(prvy.map_or((c, i / DLZKA_RAMCA), |q: (usize, usize)| {
                        if i / DLZKA_RAMCA < q.1 { (c, i / DLZKA_RAMCA) } else { q }
                    }));
                }
            }
            prvy
        });
        riadky.push(format!(
            "{} {}{}{}{}",
            s.tok.meno,
            z.k,
            if z.k != s.zakladna.k { format!(" (pri [H] {})", s.zakladna.k) } else { String::new() },
            if sum { " (PNS)" } else { "" },
            rozdiel.map_or(String::new(), |(c, f)| format!(
                " [dekodér merania ≠ skutočný: kanál {c}, rámec {f}]"
            ))
        ));
    }
    let _ = writeln!(
        von,
        "- **výstup skutočného dekodéra proti vzoru ISO** (TNS_MAX_BANDS {}/{}, aj CCE, do 8 kanálov): **K ≥ {K_MIN} pri {} z {}** \
         tokov bez PNS; K: {}",
        konecne[0],
        konecne[1],
        suhrn.k_dobre,
        suhrn.k_spolu,
        riadky.join(", ")
    );
    let _ = writeln!(von, "- čas {:.1} s", t0.elapsed().as_secs_f64());
    (von, suhrn)
}

fn main() -> ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let Some(zoznam) = a.first() else {
        eprintln!("použitie: zmeraj_pasma <zoznam.tsv> [--cas <s>] [--nezname <index>]");
        return ExitCode::from(2);
    };
    let mut cas = 900u64;
    let mut nezname: BTreeSet<u8> = [0u8, 1, 2, 3].into_iter().collect();
    let mut i = 1;
    while i + 1 < a.len() {
        match a[i].as_str() {
            "--cas" => cas = a[i + 1].parse().unwrap_or(cas),
            "--nezname" => {
                if let Ok(x) = a[i + 1].parse() {
                    nezname.insert(x);
                }
            }
            _ => {}
        }
        i += 2;
    }
    let koniec = Instant::now() + Duration::from_secs(cas);
    let text = match std::fs::read_to_string(zoznam) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{zoznam}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let (mut toky, mut chyby) = (Vec::new(), Vec::new());
    for r in text.lines().filter(|r| !r.trim().is_empty()) {
        match nacitaj_tok(r) {
            Ok(t) => toky.push(t),
            Err(e) => chyby.push(e),
        }
    }
    let mut skupiny: BTreeMap<u8, Vec<&Tok>> = BTreeMap::new();
    for t in &toky {
        if t.konf.typ_objektu == 2
            && t.konf.sbr.is_none()
            && !t.konf.ramec_960
            && t.konf.index_frekvencie <= 11
        {
            skupiny.entry(t.konf.index_frekvencie).or_default().push(t);
        }
    }
    println!(
        "Načítaných tokov {} (AAC-LC podľa frekvencie: {}){}",
        toky.len(),
        skupiny.iter().map(|(i, v)| format!("{} {}", fs_text(*i), v.len())).collect::<Vec<_>>().join(", "),
        if chyby.is_empty() { String::new() } else { format!("; nenačítané: {}", chyby.join("; ")) }
    );
    let vysledky: Vec<(String, Suhrn)> = std::thread::scope(|s| {
        let vlakna: Vec<_> = skupiny
            .iter()
            .map(|(i, v)| {
                let (i, v, merat) = (*i, v.clone(), nezname.contains(i));
                s.spawn(move || spracuj_skupinu(i, v, merat, koniec))
            })
            .collect();
        vlakna
            .into_iter()
            .map(|v| {
                v.join().unwrap_or_else(|_| ("\n- **meranie skupiny spadlo**\n".into(), Suhrn::default()))
            })
            .collect()
    });
    for (v, _) in &vysledky {
        print!("{v}");
    }
    println!("\n#### Súhrn merania (AAC-LC)\n");
    println!(
        "| fs | index | tokov | rámce sedia do bitu | zmerané hranice = knižnica (dlhé; krátke) | citlivosť | TNS_MAX_BANDS dlhé | \
         TNS_MAX_BANDS krátke | K ≥ {K_MIN} (bez PNS) |"
    );
    println!("|---|---|---|---|---|---|---|---|---|");
    for (_, s) in &vysledky {
        let bunka = |kr: usize| {
            let v = &s.tns[kr];
            match (v.pasma, v.zmerane) {
                (Some(c), true) => format!("**{c} [F]**"),
                (Some(c), false) => format!("{c}? ([H] {})", h_limity(s.index).pasma[kr]),
                (None, _) => format!("– ([H] {})", h_limity(s.index).pasma[kr]),
            }
        };
        let zhoda = |kr: usize| {
            let (z, m, n) = s.zhoda[kr];
            if m == 0 {
                "–".to_string()
            } else {
                format!(
                    "{z}/{m} z {}{}",
                    n + 1,
                    s.num_swb_z_tns[kr].map_or(String::new(), |n| format!(", num_swb {n} z TNS"))
                )
            }
        };
        println!(
            "| {} | {} | {} | {}/{} | {}; {} | {} | {} | {} | {}/{} |",
            fs_text(s.index),
            s.index,
            s.tokov,
            s.ramcov_sedi,
            s.ramcov,
            zhoda(0),
            zhoda(1),
            if s.citlivost.1 == 0 {
                "–".to_string()
            } else {
                format!("{}/{}", s.citlivost.0, s.citlivost.1)
            },
            bunka(0),
            bunka(1),
            s.k_dobre,
            s.k_spolu
        );
    }
    ExitCode::SUCCESS
}
