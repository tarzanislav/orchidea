//! **Rozhranie dekodéra AAC** (D4) – pre `media` (`DekoderZvuku` pre `Kodek::Aac`) a príklad `aac_pcm` (rozhodca P1).
//!
//! Jeden `raw_data_block` → syntax ([`crate::syntax`]) → nástroje spektra ([`crate::spektrum`]: inverzná
//! kvantizácia, PNS, M/S a intenzitné stereo, TNS) → banka filtrov ([`crate::banka`]) → 1024 vzoriek na kanál.
//! Kanály sú v poradí PCE, inak v poradí prvkov (SCE, CPE, LFE); kanály väzby (CCE) sa pripočítajú k cieľom.
//! Čo dekodér nevie (iný typ objektu ako LC, SBR/PS, rámec 960, frekvencie bez tabuliek v zdroji, predikcia,
//! viac ako 64 kanálov), vráti `Chyba::MimoRozsahu` – `media` potom použije vonkajší dekodér (hybrid, A5).
//!
//! Rámce ADTS delí [`ramce_adts`] (hlavička rovnaká ako v `media::ramce` a [`KonfiguraciaAac::z_adts`]) – pre
//! príklad `aac_pcm`; v `media` delí rámce kontajner.

use orchidea_jadro::{Chyba, Vysledok};

use crate::banka::{BankaFiltrov, DLZKA_RAMCA, SekvenciaOkien, TvarOkna};
use crate::bity::Bity;
use crate::konfiguracia::{AOT_LC, KonfiguraciaAac};
use crate::spektrum::{
    GeneratorSumu, LimityTns, MsMaska, OknoTns, Pasmo, Rozlozenie, dopln_sum, dopln_sum_par,
    inverzne_kvantuj, pasma_z_knih, stereo, tns,
};
use crate::syntax::{self, HlavickaVazby, IcsInfo, KROK, Kanal, SKUPIN};
use crate::tabulky::prvok;

/// Syntax `raw_data_block` je hotová (D4b-1): CI AAC dá príklad `aac_pcm` rozhodcovi (P1).
pub const SYNTAX_HOTOVA: bool = true;

/// Počty prvkov a nástrojov – riadok `AAC …` príkladu `aac_pcm` (rozhodca P1 kontroluje, že nástroj sa naozaj použil).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pocty {
    pub sce: u32,
    pub cpe: u32,
    pub lfe: u32,
    pub cce: u32,
    pub pce: u32,
    pub dse: u32,
    pub fil: u32,
    pub dlhe: u32,
    pub start: u32,
    pub kratke: u32,
    pub stop: u32,
    pub kbd: u32,
    pub ms: u32,
    pub is: u32,
    pub pns: u32,
    pub tns: u32,
    pub pulz: u32,
}

impl Pocty {
    /// Pripočíta počty ďalšieho rámca.
    pub fn pripocitaj(&mut self, o: &Pocty) {
        let mut a = self.polozky();
        for (x, (_, y)) in a.iter_mut().zip(o.polozky()) {
            x.1 = x.1.saturating_add(y);
        }
        let v: Vec<u32> = a.iter().map(|x| x.1).collect();
        *self = Pocty {
            sce: v[0],
            cpe: v[1],
            lfe: v[2],
            cce: v[3],
            pce: v[4],
            dse: v[5],
            fil: v[6],
            dlhe: v[7],
            start: v[8],
            kratke: v[9],
            stop: v[10],
            kbd: v[11],
            ms: v[12],
            is: v[13],
            pns: v[14],
            tns: v[15],
            pulz: v[16],
        };
    }

    /// Mená a hodnoty v poradí riadku `AAC …` zmluvy P1.
    pub fn polozky(&self) -> [(&'static str, u32); 17] {
        [
            ("sce", self.sce),
            ("cpe", self.cpe),
            ("lfe", self.lfe),
            ("cce", self.cce),
            ("pce", self.pce),
            ("dse", self.dse),
            ("fil", self.fil),
            ("dlhe", self.dlhe),
            ("start", self.start),
            ("kratke", self.kratke),
            ("stop", self.stop),
            ("kbd", self.kbd),
            ("ms", self.ms),
            ("is", self.is),
            ("pns", self.pns),
            ("tns", self.tns),
            ("pulz", self.pulz),
        ]
    }
}

/// Hlavička rámca ADTS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HlavickaAdts {
    pub konfiguracia: KonfiguraciaAac,
    /// celý rámec vrátane hlavičky (B)
    pub dlzka_ramca: usize,
    /// hlavička vrátane CRC (7 alebo 9 B)
    pub dlzka_hlavicky: usize,
    /// počet `raw_data_block` v rámci (1–4)
    pub blokov: usize,
}

/// Rozloží hlavičku ADTS na začiatku `d`: dĺžka rámca 13 b od bitu 30, `protection_absent` v najnižšom bite
/// 2. bajtu, počet blokov − 1 v najnižších 2 b 7. bajtu.
pub fn hlavicka_adts(d: &[u8]) -> Vysledok<HlavickaAdts> {
    let konfiguracia = KonfiguraciaAac::z_adts(d)?;
    let dlzka_ramca = (((d[3] & 3) as usize) << 11) | ((d[4] as usize) << 3) | (d[5] >> 5) as usize;
    let dlzka_hlavicky = if d[1] & 1 != 0 { 7 } else { 9 };
    if dlzka_ramca < dlzka_hlavicky {
        return Err(Chyba::PoskodeneData(format!("ADTS: dĺžka rámca {dlzka_ramca} B")));
    }
    Ok(HlavickaAdts { konfiguracia, dlzka_ramca, dlzka_hlavicky, blokov: (d[6] & 3) as usize + 1 })
}

/// Rámce ADTS za sebou (súbor `.aac`): hlavička a telo bez hlavičky. Chyba ukončí rozdeľovanie.
pub fn ramce_adts(d: &[u8]) -> impl Iterator<Item = Vysledok<(HlavickaAdts, &[u8])>> {
    let mut poz = 0usize;
    let mut koniec = false;
    std::iter::from_fn(move || {
        if koniec || poz >= d.len() {
            return None;
        }
        let r = hlavicka_adts(&d[poz..]).and_then(|h| {
            let telo = d
                .get(poz + h.dlzka_hlavicky..poz + h.dlzka_ramca)
                .ok_or_else(|| Chyba::PoskodeneData(format!("ADTS: rámec na {poz} presahuje súbor")))?;
            Ok((h, telo))
        });
        match &r {
            Ok((h, _)) => poz += h.dlzka_ramca,
            Err(_) => koniec = true,
        }
        Some(r)
    })
}

/// Poradie kanálov: dekodér dáva kanály v poradí prvkov `raw_data_block` (C, L, R, Ls, Rs, LFE …), `media` chce
/// poradie WAVE (FL FR FC LFE …). `poradie[i]` = index kanála dekodéra pre i-ty výstupný kanál. Pre 1–6 podľa
/// tabuľky rozložení kanálov (ARIB STD-B32 časť 2); 7 (7.1) je **[H – overiť v N2203]**.
pub fn poradie_kanalov(konfiguracia: u8) -> Option<&'static [usize]> {
    Some(match konfiguracia {
        1 => &[0],
        2 => &[0, 1],
        // C, L, R → L, R, C
        3 => &[1, 2, 0],
        // C, L, R, S (zadný stred) → L, R, C, S
        4 => &[1, 2, 0, 3],
        // C, L, R, Ls, Rs → L, R, C, Ls, Rs
        5 => &[1, 2, 0, 3, 4],
        // C, L, R, Ls, Rs, LFE → L, R, C, LFE, Ls, Rs
        6 => &[1, 2, 0, 5, 3, 4],
        // C, Lc, Rc, L, R, Ls, Rs, LFE → L, R, C, LFE, Ls, Rs, Lc, Rc [H]
        7 => &[3, 4, 0, 7, 5, 6, 1, 2],
        _ => return None,
    })
}

/// `TNS_MAX_BANDS` AAC-LC podľa indexu frekvencie (dlhé, krátke okno). N2203 ich nedáva („závisia od profilu“) –
/// hodnoty z rozšíreného opisu profilu LC **\[H – overí rozhodca na tokoch s TNS\]**; najviac `num_swb`.
fn tns_max_pasiem(index: u8, kratke: bool) -> u16 {
    const DLHE: [u16; 12] = [31, 31, 34, 40, 42, 51, 46, 46, 42, 42, 42, 39];
    const KRATKE: [u16; 12] = [9, 9, 10, 14, 14, 14, 14, 14, 14, 14, 14, 14];
    let t = if kratke { &KRATKE } else { &DLHE };
    t.get(index as usize).copied().unwrap_or(0)
}

/// Stav kanála medzi rámcami (banka filtrov, generátor šumu) a jeho spektrum v bloku medzi fázami dekódovania
/// (prvky → väzby → TNS → banka).
#[derive(Debug)]
struct StavKanala {
    banka: BankaFiltrov,
    sum: GeneratorSumu,
    spektrum: Box<[f32; DLZKA_RAMCA]>,
    ics: IcsInfo,
    tns: Option<[OknoTns; SKUPIN]>,
    /// kanál bol v práve dekódovanom bloku
    v_bloku: bool,
}

/// Kanál väzby (CCE) z bloku: hlavička, okná, spektrum (už s vlastným TNS) a zisky.
#[derive(Debug)]
struct Vazba {
    tns_popis: String,
    hlavicka: HlavickaVazby,
    ics: IcsInfo,
    spektrum: Box<[f32; DLZKA_RAMCA]>,
    zisky: Vec<[f32; SKUPIN * KROK]>,
}

/// Stav kanála väzby medzi rámcami (podľa značky): banka (nezávislá väzba) a generátor šumu.
#[derive(Debug)]
struct StavVazby {
    znacka: u8,
    banka: BankaFiltrov,
    sum: GeneratorSumu,
}

/// Najviac výstupných kanálov (konformančný tok ISO al08 má 48).
const NAJVIAC_KANALOV: usize = 64;

/// Dekodér jednej stopy AAC.
#[derive(Debug)]
pub struct DekoderAac {
    konf: KonfiguraciaAac,
    pocty: Pocty,
    kanaly: Vec<StavKanala>,
    /// rozloženie: (`id_syn_ele`, značka, prvý kanál) v poradí kanálov
    mapa: Vec<(u8, u8, usize)>,
    /// rozloženie z PCE (prvky podľa značky), inak podľa poradia prvkov rovnakého typu z prvého bloku
    mapa_z_pce: bool,
    kanalov: usize,
    /// výskyty (typ, značka) a typov v bloku – rovnaká značka smie byť viackrát
    vyskyty: Vec<(u8, u8, usize)>,
    vazby: Vec<Vazba>,
    stav_vazieb: Vec<StavVazby>,
    lavy: Box<Kanal>,
    pravy: Box<Kanal>,
    ms: Box<[bool; SKUPIN * KROK]>,
    pasma_l: Vec<Pasmo>,
    pasma_r: Vec<Pasmo>,
    pcm: Box<[f32; DLZKA_RAMCA]>,
    /// POKUS (vetva d/pokus-cce2)
    pub pokus_cce: u8,
    blok_c: u32,
    tns_cce: bool,
    knihy_cce: String,
    ladenie_cpe: String,
}

fn popis_tns(t: Option<&[OknoTns; SKUPIN]>) -> String {
    let Some(t) = t else { return "-".into() };
    let o = &t[0];
    let mut s = format!("r{} n{}", o.rozlisenie, o.pocet_filtrov);
    for f in &o.filtre[..o.pocet_filtrov as usize] {
        s += &format!(
            " (d{} o{} {} c{} k{:?})",
            f.dlzka,
            f.rad,
            if f.nadol { "v" } else { "^" },
            f.kompresia as u8,
            &f.koeficienty[..f.rad as usize]
        );
    }
    s
}

fn chyba_spektra(e: crate::spektrum::ChybaSpektra) -> Chyba {
    Chyba::PoskodeneData(format!("AAC: {e}"))
}

fn rozlozenie(i: &IcsInfo, idx: u8) -> Vysledok<Rozlozenie<'static>> {
    Rozlozenie::nove(i.skupiny()?, i.hranice(idx)?, i.max_sfb)
        .and_then(|r| r.s_krokom(KROK))
        .map_err(chyba_spektra)
}

/// Mierka výstupu banky (±32768 pri 16 bitoch) na ±1,0.
const NA_JEDNOTKU: f32 = 1.0 / 32768.0;

impl DekoderAac {
    /// Dekodér pre konfiguráciu (z `AudioSpecificConfig` alebo hlavičky ADTS). Len AAC-LC bez SBR a PS
    /// s rámcom 1024 a frekvenciou, ktorej pásma má zdroj (8–48 kHz); inak `MimoRozsahu` (príklad `aac_pcm`
    /// vráti kód 3).
    pub fn novy(konf: KonfiguraciaAac) -> Vysledok<DekoderAac> {
        if konf.typ_objektu != AOT_LC {
            return Err(Chyba::MimoRozsahu(format!(
                "AAC: typ objektu {} zatiaľ nie (len AAC-LC)",
                konf.typ_objektu
            )));
        }
        if konf.sbr.is_some() || konf.ps {
            return Err(Chyba::MimoRozsahu("AAC: SBR a PS (HE-AAC) zatiaľ nie".into()));
        }
        if konf.ramec_960 {
            return Err(Chyba::MimoRozsahu("AAC: rámec 960 vzoriek zatiaľ nie".into()));
        }
        if !SYNTAX_HOTOVA {
            return Err(Chyba::MimoRozsahu("AAC: vlastný dekodér ešte nie je".into()));
        }
        if crate::tabulky::swb_offset_dlhe(konf.index_frekvencie).is_none() {
            return Err(Chyba::MimoRozsahu(format!(
                "AAC: pásma pre {} Hz v zdroji nie sú (vonkajší dekodér)",
                konf.frekvencia
            )));
        }
        if crate::konfiguracia::sirka_prvkov(&konf.pce) > NAJVIAC_KANALOV {
            return Err(Chyba::MimoRozsahu(format!("AAC: viac ako {NAJVIAC_KANALOV} kanálov")));
        }
        let mut d = DekoderAac {
            konf,
            pocty: Pocty::default(),
            kanaly: Vec::new(),
            mapa: Vec::new(),
            mapa_z_pce: false,
            kanalov: 0,
            vyskyty: Vec::new(),
            vazby: Vec::new(),
            stav_vazieb: Vec::new(),
            lavy: Box::default(),
            pravy: Box::default(),
            ms: Box::new([false; SKUPIN * KROK]),
            pasma_l: vec![Pasmo::Nulove; SKUPIN * KROK],
            pasma_r: vec![Pasmo::Nulove; SKUPIN * KROK],
            pcm: Box::new([0.0; DLZKA_RAMCA]),
            pokus_cce: 0,
            blok_c: 0,
            tns_cce: false,
            knihy_cce: String::new(),
            ladenie_cpe: String::new(),
        };
        let pce = d.konf.pce.clone();
        d.nastav_mapu(&pce);
        Ok(d)
    }

    pub fn konfiguracia(&self) -> &KonfiguraciaAac {
        &self.konf
    }

    /// Rozloženie kanálov z PCE (kap. 2.2.2.1: predné, bočné, zadné, LFE).
    fn nastav_mapu(&mut self, prvky: &[(u8, u8)]) {
        if prvky.is_empty() || crate::konfiguracia::sirka_prvkov(prvky) > NAJVIAC_KANALOV {
            return;
        }
        self.mapa.clear();
        self.kanalov = 0;
        for &(typ, znacka) in prvky {
            self.mapa.push((typ, znacka, self.kanalov));
            self.kanalov += if typ == prvok::CPE { 2 } else { 1 };
        }
        self.mapa_z_pce = true;
    }

    /// Dekóduje jeden `raw_data_block` do `vystup`: planárne f32 (±1,0), 1024 vzoriek na kanál (vektory sa použijú
    /// znova). Kanály idú v poradí PCE, inak v poradí prvkov prvého bloku; prvok sa priradí kanálu podľa značky
    /// (PCE), inak podľa poradia prvkov rovnakého typu v bloku. Dekódovanie má fázy: prvky (spektrum po PNS a
    /// stereu) → väzby CCE pred TNS → TNS → väzby po TNS → banka filtrov → nezávislé väzby v časovej oblasti. Pri
    /// chybe v bloku sa banky filtrov nezmenia (ďalší rámec pokračuje).
    pub fn dekoduj(&mut self, blok: &[u8], vystup: &mut Vec<Vec<f32>>) -> Vysledok<()> {
        let idx = self.konf.index_frekvencie;
        let mut b = Bity::nove(blok);
        let mut p = Pocty::default();
        for k in &mut self.kanaly {
            k.v_bloku = false;
        }
        self.vyskyty.clear();
        self.vazby.clear();
        let nova_mapa = !self.mapa_z_pce && self.kanalov == 0;
        if nova_mapa {
            // rozloženie podľa poradia prvkov sa tvorí znova, kým prvý blok neprejde bez chyby
            self.mapa.clear();
        }
        loop {
            let id = b.citaj(3)? as u8;
            match id {
                prvok::SCE | prvok::LFE => {
                    let znacka = b.citaj(4)? as u8;
                    syntax::citaj_kanal(&mut b, None, idx, &mut self.lavy)?;
                    if id == prvok::LFE {
                        p.lfe += 1
                    } else {
                        p.sce += 1
                    }
                    let ch = self.kanal_prvku(id, znacka)?;
                    self.sce(ch, &mut p)?;
                }
                prvok::CPE => {
                    let znacka = b.citaj(4)? as u8;
                    let spolocne = if b.bit()? {
                        let i = syntax::citaj_ics_info(&mut b, idx)?;
                        let ms = syntax::citaj_ms(&mut b, &i, &mut self.ms)?;
                        Some((i, ms))
                    } else {
                        None
                    };
                    let ics = spolocne.as_ref().map(|(i, _)| i);
                    syntax::citaj_kanal(&mut b, ics, idx, &mut self.lavy)?;
                    syntax::citaj_kanal(&mut b, ics, idx, &mut self.pravy)?;
                    p.cpe += 1;
                    let ch = self.kanal_prvku(id, znacka)?;
                    self.cpe(ch, spolocne.map(|(_, ms)| ms), &mut p)?;
                }
                prvok::CCE => {
                    self.cce(&mut b)?;
                    p.cce += 1;
                }
                prvok::DSE => {
                    syntax::preskoc_dse(&mut b)?;
                    p.dse += 1;
                }
                prvok::PCE => {
                    let prvky = crate::konfiguracia::citaj_pce(&mut b)?;
                    if self.mapa.is_empty() {
                        self.nastav_mapu(&prvky);
                    }
                    p.pce += 1;
                }
                prvok::FIL => {
                    syntax::preskoc_fil(&mut b)?;
                    p.fil += 1;
                }
                _ => break, // ID_END
            }
        }
        if nova_mapa && !self.mapa_z_pce {
            // rozloženie podľa poradia prvkov platí od prvého úspešného bloku
            self.kanalov = self
                .mapa
                .iter()
                .map(|&(t, _, ch)| ch + if t == prvok::CPE { 2 } else { 1 })
                .max()
                .unwrap_or(0);
        }
        self.blok_c += 1;
        let r = self.blok_c - 1;
        if (176..=194).contains(&r) && std::env::var_os("AAC_LADENIE").is_some() {
            let mut ttt = String::new();
            for v in &self.vazby {
                ttt += &format!(" CCE-TNS[{}]", v.tns_popis);
            }
            eprintln!("r{r} CPE0 {}{ttt}", self.ladenie_cpe);
            for v in &self.vazby {
                let h = &v.hlavicka;
                let mut riadok = format!(
                    "r{r} tns{} dom{} zn{} m{} ics {:?}/{:?}/g{} max{} knihy {} zoz{}:",
                    self.tns_cce as u8,
                    h.po_tns as u8,
                    h.znamienko as u8,
                    h.mierka,
                    v.ics.sekvencia,
                    v.ics.tvar,
                    v.ics.pocet_skupin,
                    v.ics.max_sfb,
                    self.knihy_cce,
                    h.zoznamov
                );
                for z in &v.zisky {
                    riadok += &format!(" [{:.3} {:.3}]", z[0], z[20]);
                }
                for c in &h.ciele {
                    let typ = if c.cpe { prvok::CPE } else { prvok::SCE };
                    if let Some(ch) = self.mapa.iter().find(|m| m.0 == typ && m.1 == c.znacka).map(|m| m.2) {
                        for (o, z) in [(0, c.zoznam_l), (1, c.zoznam_r)] {
                            let k = &self.kanaly[ch + o];
                            riadok += &format!(
                                " | ch{} z{:?} {:?}/{:?}/g{} max{} tns{}",
                                ch + o,
                                z,
                                k.ics.sekvencia,
                                k.ics.tvar,
                                k.ics.pocet_skupin,
                                k.ics.max_sfb,
                                k.tns.is_some() as u8
                            );
                        }
                    }
                }
                eprintln!("{riadok}");
            }
        }
        if self.pokus_cce & 8 == 0 {
            self.pridaj_vazby(false)?;
        }
        for st in self.kanaly.iter_mut().filter(|k| k.v_bloku) {
            Self::tns_kanala(&st.ics, st.tns.as_ref(), idx, &mut st.spektrum)?;
        }
        self.pridaj_vazby(true)?;
        vystup.resize_with(self.kanalov, Vec::new);
        vystup.truncate(self.kanalov);
        for (ch, v) in vystup.iter_mut().enumerate() {
            v.clear();
            match self.kanaly.get_mut(ch).filter(|k| k.v_bloku) {
                Some(st) => {
                    st.banka.syntetizuj(&st.spektrum, st.ics.sekvencia, st.ics.tvar, &mut self.pcm);
                    v.extend(self.pcm.iter().map(|x| x * NA_JEDNOTKU));
                }
                None => v.resize(DLZKA_RAMCA, 0.0),
            }
        }
        self.pridaj_nezavisle(vystup)?;
        self.pocty.pripocitaj(&p);
        Ok(())
    }

    /// Poradie výskytu kľúča (typ, značka) v bloku.
    fn vyskyt(&mut self, typ: u8, znacka: u8) -> usize {
        match self.vyskyty.iter_mut().find(|v| v.0 == typ && v.1 == znacka) {
            Some(v) => {
                v.2 += 1;
                v.2 - 1
            }
            None => {
                self.vyskyty.push((typ, znacka, 1));
                0
            }
        }
    }

    /// Prvý kanál prvku v bloku podľa rozloženia: pri PCE podľa značky (ak značka v PCE nie je, podľa poradia
    /// prvkov rovnakého typu), inak podľa poradia prvkov rovnakého typu; v prvom bloku bez PCE rozloženie vytvára.
    fn kanal_prvku(&mut self, typ: u8, znacka: u8) -> Vysledok<usize> {
        let n_znacky = self.vyskyt(typ, znacka);
        let n_typu = self.vyskyt(typ, u8::MAX);
        let sirka = if typ == prvok::CPE { 2 } else { 1 };
        let podla_znacky = || self.mapa.iter().filter(|m| m.0 == typ && m.1 == znacka).nth(n_znacky);
        let podla_typu = || self.mapa.iter().filter(|m| m.0 == typ).nth(n_typu);
        let najdeny = if self.mapa_z_pce { podla_znacky().or_else(podla_typu) } else { podla_typu() };
        let ch = match najdeny.map(|m| m.2) {
            Some(ch) => ch,
            None if !self.mapa_z_pce && self.kanalov == 0 => {
                let ch = self
                    .mapa
                    .iter()
                    .map(|&(t, _, c)| c + if t == prvok::CPE { 2 } else { 1 })
                    .max()
                    .unwrap_or(0);
                if ch + sirka > NAJVIAC_KANALOV {
                    return Err(Chyba::MimoRozsahu(format!("AAC: viac ako {NAJVIAC_KANALOV} kanálov")));
                }
                self.mapa.push((typ, znacka, ch));
                ch
            }
            None => {
                return Err(Chyba::PoskodeneData(format!(
                    "AAC: prvok {typ} so značkou {znacka} nie je v rozložení kanálov"
                )));
            }
        };
        while self.kanaly.len() < ch + sirka {
            let i = self.kanaly.len() as u32;
            self.kanaly.push(StavKanala {
                banka: BankaFiltrov::novy(),
                sum: GeneratorSumu::pre_kanal(i),
                spektrum: Box::new([0.0; DLZKA_RAMCA]),
                ics: IcsInfo::default(),
                tns: None,
                v_bloku: false,
            });
        }
        if self.kanaly[ch..ch + sirka].iter().any(|k| k.v_bloku) {
            return Err(Chyba::PoskodeneData("AAC: kanál dvakrát v jednom bloku".into()));
        }
        Ok(ch)
    }

    fn pocitaj_ics(i: &IcsInfo, k: &Kanal, p: &mut Pocty) {
        match i.sekvencia {
            SekvenciaOkien::LenDlhe => p.dlhe += 1,
            SekvenciaOkien::DlheStart => p.start += 1,
            SekvenciaOkien::OsemKratkych => p.kratke += 1,
            SekvenciaOkien::DlheStop => p.stop += 1,
        }
        if i.tvar == TvarOkna::Kbd {
            p.kbd += 1;
        }
        if k.tns.is_some() {
            p.tns += 1;
        }
        if k.pulzy {
            p.pulz += 1;
        }
        if k.knihy.contains(&crate::spektrum::KNIHA_SUM) {
            p.pns += 1;
        }
    }

    /// Spektrum kanála po PNS (bez TNS): pásma, inverzná kvantizácia, šum.
    fn spektrum(k: &Kanal, idx: u8, pasma: &mut [Pasmo], spektrum: &mut [f32; DLZKA_RAMCA]) -> Vysledok<()> {
        let r = rozlozenie(&k.ics, idx)?;
        pasma_z_knih(&r, &k.knihy, &k.hodnoty, pasma).map_err(chyba_spektra)?;
        inverzne_kvantuj(&k.kvanty, &r, pasma, spektrum).map_err(chyba_spektra)
    }

    /// TNS kanála (N2203 kap. 3.8.3: rád = min(order, TNS_MAX_ORDER) – koeficienty nad ním sa nepoužijú).
    fn tns_kanala(
        ics: &IcsInfo,
        okna: Option<&[OknoTns; SKUPIN]>,
        idx: u8,
        spektrum: &mut [f32; DLZKA_RAMCA],
    ) -> Vysledok<()> {
        let Some(okna) = okna else { return Ok(()) };
        let skupiny = ics.skupiny()?;
        let r = rozlozenie(ics, idx)?;
        let limity = LimityTns::lc(skupiny, tns_max_pasiem(idx, ics.kratke()));
        let okna = okna.map(|mut o| {
            for f in o.filtre.iter_mut() {
                f.rad = f.rad.min(limity.max_rad);
            }
            o
        });
        tns(spektrum, &r, limity, &okna).map_err(chyba_spektra)
    }

    fn sce(&mut self, ch: usize, p: &mut Pocty) -> Vysledok<()> {
        let idx = self.konf.index_frekvencie;
        let k = &*self.lavy;
        Self::pocitaj_ics(&k.ics, k, p);
        let st = &mut self.kanaly[ch];
        Self::spektrum(k, idx, &mut self.pasma_l, &mut st.spektrum)?;
        dopln_sum(&mut st.spektrum, &rozlozenie(&k.ics, idx)?, &self.pasma_l, &mut st.sum)
            .map_err(chyba_spektra)?;
        (st.ics, st.tns, st.v_bloku) = (k.ics, k.tns, true);
        Ok(())
    }

    fn cpe(&mut self, ch: usize, ms: Option<u8>, p: &mut Pocty) -> Vysledok<()> {
        let idx = self.konf.index_frekvencie;
        let (l, r) = (&*self.lavy, &*self.pravy);
        if ch == 1 {
            let msb = self.ms.iter().filter(|x| **x).count();
            let is = r.knihy.iter().filter(|k| **k == 14 || **k == 15).count();
            let isl = l.knihy.iter().filter(|k| **k == 14 || **k == 15).count();
            self.ladenie_cpe = format!(
                "ms{:?}/{msb} isR{is} isL{isl} L[{}] R[{}]",
                ms,
                popis_tns(l.tns.as_ref()),
                popis_tns(r.tns.as_ref())
            );
        }
        Self::pocitaj_ics(&l.ics, l, p);
        Self::pocitaj_ics(&r.ics, r, p);
        let (stav_l, stav_r) = {
            let (a, b) = self.kanaly.split_at_mut(ch + 1);
            (&mut a[ch], &mut b[0])
        };
        Self::spektrum(l, idx, &mut self.pasma_l, &mut stav_l.spektrum)?;
        Self::spektrum(r, idx, &mut self.pasma_r, &mut stav_r.spektrum)?;
        match ms {
            Some(ms_pritomne) => {
                // spoločné okno: PNS páru (spoločný šum pri M/S), potom M/S a intenzitné stereo
                let roz = rozlozenie(&l.ics, idx)?;
                let maska = MsMaska::z_bitov(ms_pritomne, &self.ms[..]).map_err(chyba_spektra)?;
                if ms_pritomne > 0 {
                    p.ms += 1;
                }
                if self.pasma_r.iter().any(|x| matches!(x, Pasmo::Intenzita { .. })) {
                    p.is += 1;
                }
                dopln_sum_par(
                    &mut stav_l.spektrum,
                    &mut stav_r.spektrum,
                    &roz,
                    &self.pasma_l,
                    &self.pasma_r,
                    maska,
                    &mut stav_l.sum,
                    &mut stav_r.sum,
                )
                .map_err(chyba_spektra)?;
                stereo(&mut stav_l.spektrum, &mut stav_r.spektrum, &roz, &self.pasma_l, &self.pasma_r, maska)
                    .map_err(chyba_spektra)?;
            }
            None => {
                for (k, pasma, st) in [(l, &self.pasma_l, &mut *stav_l), (r, &self.pasma_r, &mut *stav_r)] {
                    dopln_sum(&mut st.spektrum, &rozlozenie(&k.ics, idx)?, pasma, &mut st.sum)
                        .map_err(chyba_spektra)?;
                }
            }
        }
        (stav_l.ics, stav_l.tns, stav_l.v_bloku) = (l.ics, l.tns, true);
        (stav_r.ics, stav_r.tns, stav_r.v_bloku) = (r.ics, r.tns, true);
        Ok(())
    }

    /// `coupling_channel_element`: hlavička, vložený kanál (spektrum po PNS a vlastnom TNS) a zisky. Pripočíta sa
    /// po dekódovaní všetkých prvkov bloku.
    fn cce(&mut self, b: &mut Bity) -> Vysledok<()> {
        let idx = self.konf.index_frekvencie;
        let hlavicka = syntax::citaj_hlavicku_vazby(b)?;
        syntax::citaj_kanal(b, None, idx, &mut self.lavy)?;
        let zisky = syntax::citaj_zisky_vazby(b, &hlavicka, &self.lavy)?;
        let k = &*self.lavy;
        let i = match self.stav_vazieb.iter().position(|s| s.znacka == hlavicka.znacka) {
            Some(i) => i,
            None => {
                self.stav_vazieb.push(StavVazby {
                    znacka: hlavicka.znacka,
                    banka: BankaFiltrov::novy(),
                    sum: GeneratorSumu::pre_kanal(NAJVIAC_KANALOV as u32 + u32::from(hlavicka.znacka)),
                });
                self.stav_vazieb.len() - 1
            }
        };
        let mut spektrum = Box::new([0.0f32; DLZKA_RAMCA]);
        Self::spektrum(k, idx, &mut self.pasma_l, &mut spektrum)?;
        dopln_sum(&mut spektrum, &rozlozenie(&k.ics, idx)?, &self.pasma_l, &mut self.stav_vazieb[i].sum)
            .map_err(chyba_spektra)?;
        // vlastné TNS kanála väzby vždy (aj pri väzbe pred TNS cieľa) – zmerané na tokoch ISO al07 (4. 12.):
        // bez neho K 7–8, s ním al07_16 K 24
        self.tns_cce = k.tns.is_some();
        self.knihy_cce = (0..k.ics.pocet_skupin)
            .map(|g| (0..k.ics.max_sfb).map(|b| format!("{:x}", k.knihy[g * KROK + b])).collect::<String>())
            .collect::<Vec<_>>()
            .join("/");
        if !(self.pokus_cce & 2 != 0 && hlavicka.po_tns) {
            if self.pokus_cce & 1 != 0 {
                let skupiny = k.ics.skupiny()?;
                let r = rozlozenie(&k.ics, idx)?;
                if let Some(okna) = k.tns.as_ref() {
                    let limity = LimityTns::lc(skupiny, 64);
                    let okna = okna.map(|mut o| {
                        for f in o.filtre.iter_mut() {
                            f.rad = f.rad.min(limity.max_rad);
                        }
                        o
                    });
                    tns(&mut spektrum, &r, limity, &okna).map_err(chyba_spektra)?;
                }
            } else {
                Self::tns_kanala(&k.ics, k.tns.as_ref(), idx, &mut spektrum)?;
            }
        }
        let tns_popis = popis_tns(k.tns.as_ref());
        self.vazby.push(Vazba { tns_popis, hlavicka, ics: k.ics, spektrum, zisky });
        Ok(())
    }

    /// Kanály cieľa väzby a ich zoznamy ziskov.
    fn ciele(&self, v: &Vazba) -> Vysledok<Vec<(usize, usize)>> {
        let mut von = Vec::new();
        for c in &v.hlavicka.ciele {
            let typ = if c.cpe { prvok::CPE } else { prvok::SCE };
            let Some(&(_, _, ch)) = self.mapa.iter().find(|m| m.0 == typ && m.1 == c.znacka) else {
                return Err(Chyba::PoskodeneData(format!("AAC: cieľ väzby {typ}/{} chýba", c.znacka)));
            };
            for (posun, zoznam) in [(0, c.zoznam_l), (1, c.zoznam_r)] {
                if let Some(z) = zoznam
                    && self.kanaly.get(ch + posun).is_some_and(|k| k.v_bloku)
                {
                    von.push((ch + posun, z));
                }
            }
        }
        Ok(von)
    }

    /// Závislé väzby v spektre: cieľ += zisk pásma · spektrum väzby (pásma podľa okien väzby).
    fn pridaj_vazby(&mut self, po_tns: bool) -> Vysledok<()> {
        let idx = self.konf.index_frekvencie;
        let vazby = std::mem::take(&mut self.vazby);
        let vysledok = (|| {
            let vsetky = self.pokus_cce & 8 != 0 && po_tns;
            for v in vazby.iter().filter(|v| !v.hlavicka.nezavisla && (vsetky || v.hlavicka.po_tns == po_tns))
            {
                let roz = rozlozenie(&v.ics, idx)?;
                for (ch, z) in self.ciele(v)? {
                    let (zisky, ciel) = (&v.zisky[z], &mut self.kanaly[ch].spektrum);
                    roz.pre_kazde(|i, rozsah| {
                        for x in rozsah {
                            ciel[x] += zisky[i] * v.spektrum[x];
                        }
                    });
                }
            }
            Ok(())
        })();
        self.vazby = vazby;
        vysledok
    }

    /// Nezávislé väzby: vlastná banka filtrov a pripočítanie k výstupu cieľa so spoločným ziskom zoznamu.
    fn pridaj_nezavisle(&mut self, vystup: &mut [Vec<f32>]) -> Vysledok<()> {
        let vazby = std::mem::take(&mut self.vazby);
        let vysledok = (|| {
            for v in vazby.iter().filter(|v| v.hlavicka.nezavisla) {
                let ciele = self.ciele(v)?;
                let Some(st) = self.stav_vazieb.iter_mut().find(|s| s.znacka == v.hlavicka.znacka) else {
                    continue;
                };
                st.banka.syntetizuj(&v.spektrum, v.ics.sekvencia, v.ics.tvar, &mut self.pcm);
                for (ch, z) in ciele {
                    let zisk = v.zisky[z][0] * NA_JEDNOTKU;
                    for (y, x) in vystup[ch].iter_mut().zip(self.pcm.iter()) {
                        *y += zisk * x;
                    }
                }
            }
            Ok(())
        })();
        self.vazby = vazby;
        vysledok
    }

    /// Zabudne stav (prekrytie, predošlé okno) – po posune.
    pub fn reset(&mut self) {
        for k in &mut self.kanaly {
            k.banka.vynuluj();
        }
        for v in &mut self.stav_vazieb {
            v.banka.vynuluj();
        }
    }

    /// Súčet počtov prvkov a nástrojov od vytvorenia.
    pub fn pocty(&self) -> Pocty {
        self.pocty
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Rámec ADTS: LC, 44,1 kHz, 2 kanály, `n` B spolu s hlavičkou.
    fn adts(n: usize, crc: bool) -> Vec<u8> {
        let mut v = vec![
            0xFF,
            if crc { 0xF0 } else { 0xF1 },
            (1 << 6) | (4 << 2),
            (2 << 6) | ((n >> 11) as u8 & 3),
            (n >> 3) as u8,
            ((n as u8 & 7) << 5) | 0x1F,
            0xFC,
        ];
        v.resize(n, 0xAA);
        v
    }

    #[test]
    fn hlavicka() {
        let h = hlavicka_adts(&adts(300, false)).unwrap();
        assert_eq!((h.dlzka_ramca, h.dlzka_hlavicky, h.blokov), (300, 7, 1));
        assert_eq!(h.konfiguracia.typ_objektu, AOT_LC);
        assert_eq!((h.konfiguracia.frekvencia, h.konfiguracia.konfiguracia_kanalov), (44_100, 2));
        assert_eq!(hlavicka_adts(&adts(300, true)).unwrap().dlzka_hlavicky, 9);
        assert!(hlavicka_adts(&[0xFF, 0xF1]).is_err());
        assert!(hlavicka_adts(&[0x12; 9]).is_err());
        assert!(hlavicka_adts(&adts(8, true)[..8]).is_err(), "rámec 8 B je kratší než hlavička s CRC");
    }

    #[test]
    fn rozdelenie_ramcov() {
        let mut d = adts(100, false);
        d.extend(adts(150, true));
        d.extend(adts(80, false));
        let r: Vec<_> = ramce_adts(&d).collect::<Vysledok<Vec<_>>>().unwrap();
        assert_eq!(r.iter().map(|(_, t)| t.len()).collect::<Vec<_>>(), vec![93, 141, 73]);
        d.truncate(d.len() - 10);
        let r: Vec<_> = ramce_adts(&d).collect();
        assert_eq!(r.len(), 3);
        assert!(r[2].is_err(), "orezaný posledný rámec");
    }

    #[test]
    fn poradie() {
        for k in 1..=7u8 {
            let p = poradie_kanalov(k).unwrap();
            let mut s = p.to_vec();
            s.sort_unstable();
            assert_eq!(s, (0..p.len()).collect::<Vec<_>>(), "permutácia pre {k}");
        }
        assert!(poradie_kanalov(0).is_none() && poradie_kanalov(8).is_none());
    }

    #[test]
    fn co_dekoder_nevie() {
        let k = hlavicka_adts(&adts(100, false)).unwrap().konfiguracia;
        assert!(DekoderAac::novy(k.clone()).is_ok(), "AAC-LC 44,1 kHz");
        let he = KonfiguraciaAac { sbr: Some(44_100), ..k.clone() };
        assert!(matches!(DekoderAac::novy(he), Err(Chyba::MimoRozsahu(_))));
        let main = KonfiguraciaAac { typ_objektu: 1, ..k.clone() };
        assert!(matches!(DekoderAac::novy(main), Err(Chyba::MimoRozsahu(_))));
        let f96 = KonfiguraciaAac { index_frekvencie: 0, frekvencia: 96_000, ..k };
        let e = DekoderAac::novy(f96).unwrap_err();
        assert!(matches!(e, Chyba::MimoRozsahu(_)) && e.to_string().contains("96000"), "{e}");
        let mut p = Pocty { sce: 1, ..Pocty::default() };
        p.pripocitaj(&Pocty { sce: 2, tns: 3, ..Pocty::default() });
        assert_eq!((p.sce, p.polozky()[15]), (3, ("tns", 3)));
    }

    /// Najmenší rámec: SCE s tichom (global_gain 100, dlhé okno, max_sfb 0, bez nástrojov) a END → 1024 núl.
    #[test]
    fn ticho_sce() {
        let mut z = Vec::new();
        let mut n = 0usize;
        let mut pis = |h: u32, bitov: u32| {
            for i in (0..bitov).rev() {
                if n.is_multiple_of(8) {
                    z.push(0u8);
                }
                if (h >> i) & 1 == 1 {
                    *z.last_mut().unwrap() |= 0x80 >> (n % 8);
                }
                n += 1;
            }
        };
        // SCE, tag, global_gain, ics_info (vyhradený, ONLY_LONG, sínus, max_sfb 0, predikcia 0),
        // pulzy 0, TNS 0, gain control 0, END
        for (h, b) in
            [(0, 3), (0, 4), (100, 8), (0, 1), (0, 2), (0, 1), (0, 6), (0, 1), (0, 1), (0, 1), (0, 1), (7, 3)]
        {
            pis(h, b);
        }
        let k = hlavicka_adts(&adts(100, false)).unwrap().konfiguracia;
        let mut d = DekoderAac::novy(k).unwrap();
        let mut v = Vec::new();
        d.dekoduj(&z, &mut v).unwrap();
        assert_eq!(v.len(), 1);
        assert!(v[0].len() == 1024 && v[0].iter().all(|&x| x == 0.0));
        assert_eq!((d.pocty().sce, d.pocty().dlhe), (1, 1));
        // useknutý CCE → chyba, nie pád
        assert!(d.dekoduj(&[0b0100_0000], &mut v).is_err());
    }

    /// SCE a závislý CCE (cieľ SCE 0, ticho) → 1 kanál núl, CCE započítaný; CCE s neznámym cieľom → chyba.
    #[test]
    fn ticho_s_vazbou() {
        let bity = |polia: &[(u32, u32)]| {
            let mut z = Vec::new();
            for (n, bit) in
                polia.iter().flat_map(|&(h, b)| (0..b).rev().map(move |i| (h >> i) & 1)).enumerate()
            {
                if n.is_multiple_of(8) {
                    z.push(0u8);
                }
                *z.last_mut().unwrap() |= (bit as u8) << (7 - n % 8);
            }
            z
        };
        // individual_channel_stream: global_gain 100, ONLY_LONG, max_sfb 0, bez nástrojov
        let ics = [(100, 8), (0, 1), (0, 2), (0, 1), (0, 6), (0, 1), (0, 1), (0, 1), (0, 1)];
        let mut blok = vec![(0, 3), (0, 4)];
        blok.extend(ics);
        // CCE: značka 0, závislý, 1 cieľ SCE 0, pred TNS, bez znamienka, mierka 0, vložený kanál
        blok.extend([(2, 3), (0, 4), (0, 1), (0, 3), (0, 1), (0, 4), (0, 1), (0, 1), (0, 2)]);
        blok.extend(ics);
        blok.push((7, 3));
        let k = hlavicka_adts(&adts(100, false)).unwrap().konfiguracia;
        let mut d = DekoderAac::novy(k).unwrap();
        let mut v = Vec::new();
        d.dekoduj(&bity(&blok), &mut v).unwrap();
        assert_eq!(v.len(), 1);
        assert!(v[0].len() == 1024 && v[0].iter().all(|&x| x == 0.0));
        assert_eq!((d.pocty().sce, d.pocty().cce), (1, 1));
        // cieľ SCE so značkou 5 v rozložení nie je
        blok[2 + ics.len() + 5] = (5, 4);
        assert!(matches!(d.dekoduj(&bity(&blok), &mut v), Err(Chyba::PoskodeneData(_))));
    }

    /// Poškodené údaje nesmú dekodér zhodiť: náhodné bloky aj bloky so začiatkom platného prvku.
    #[test]
    fn nahodne_bloky_bez_padu() {
        let k = hlavicka_adts(&adts(100, false)).unwrap().konfiguracia;
        let mut d = DekoderAac::novy(k).unwrap();
        let mut v = Vec::new();
        let mut x = 0x1234_5678u32;
        let mut nahodny = || {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (x >> 24) as u8
        };
        for i in 0..3000 {
            let n = 1 + (nahodny() as usize * 7 + i) % 900;
            let mut b: Vec<u8> = (0..n).map(|_| nahodny()).collect();
            // každý druhý začína SCE alebo CPE s rozumným global_gain
            if i % 2 == 0 {
                b[0] = if i % 4 == 0 { 0x00 } else { 0x20 } | (b[0] & 0x0F);
            }
            let _ = d.dekoduj(&b, &mut v);
            assert!(v.iter().all(|c| c.len() == 1024 && c.iter().all(|s| s.is_finite())) || v.is_empty());
        }
    }
}
