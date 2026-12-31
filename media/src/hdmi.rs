//! **Prevodník zvuku pre HDMI** (R5b, etapa L5) – z dekódovaných blokov alebo z paketov AC-3/E-AC-3 urobí
//! bajty pre ovládač zvuku HDMI a nastavenie výstupu.
//!
//! Cesta sa vyberie raz pri vytvorení (podľa stopy a [`SchopnostiHdmi`]):
//! 1. **priechod IEC 61937** – AC-3 / E-AC-3 ide nedekódovaný do televízora, ak ho vie a je dovolený
//!    (procesor nepracuje – chladný systém),
//! 2. **bitovo presné PCM** – celé vzorky (PCM, FLAC) sa len preložia do poradia CTA-861; hĺbka sa nezaokrúhľuje,
//! 3. **PCM s prevodom** – vzorky `f32` (stratové kodeky) sa zaokrúhlia na hĺbku výstupu; ak sa hĺbka zdroja
//!    nezmestí, zaokrúhli sa; ak rozloženie nejde do HDMI alebo televízor nemá dosť kanálov, **zmieša sa na stereo**
//!    (ITU-R BS.775, LFE sa vynechá; H118: koeficienty normované na výkon – pri 5.1 −3 dB – a špičky nad plný
//!    rozsah stlmí obmedzovač, takže nevznikne orezanie).
//!
//! Frekvencia sa **neprevzorkúva** (R305): ak ju televízor nevie, prevodník vráti chybu a voľbu urobí volajúci.
//!
//! Zdroje (vlastná implementácia podľa textov):
//! - **CTA-861** (InfoFrame zvuku): poradie slotov LPCM FL, FR, LFE1, FC, potom podľa kódu rozloženia CA
//!   (RL/RR, RC, RLC/RRC, FLC/FRC) – kódy 0x00–0x1F,
//! - **IEC 60958-3** – bajty stavu kanála spotrebiteľského formátu (PCM/„nie PCM“, frekvencia, dĺžka slova),
//! - **IEC 61937-1/-3** – dávka (burst): preambuly Pa = 0xF872, Pb = 0x4E1F, Pc = typ údajov (AC-3 = 1 s bsmod
//!   v bitoch 8–10, E-AC-3 = 21), Pd = dĺžka (AC-3 v bitoch, E-AC-3 v bajtoch), údaje ako 16-bitové slová,
//!   výplň nulami do periódy opakovania (AC-3 1536 rámcov, E-AC-3 6144 rámcov pri 4× frekvencii).

use crate::cas::na_ns;
use crate::paket::Paket;
use crate::r5::{DruhPriechodu, FormatVzoriekHdmi, NastavenieHdmi, SchopnostiHdmi, ZvukHdmi};
use crate::ramce;
use crate::stopa::{CisloPcm, Kodek, Stopa};
use crate::zvuk::{BlokZvuku, RozlozenieKanalov, VzorkyZvuku};
use orchidea_jadro::{Chyba, Vysledok, Zlomok};

type R = RozlozenieKanalov;

/// Voľby používateľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VolbyZvuku {
    /// Dovoliť priechod AC-3/E-AC-3 do televízora (inak sa dekóduje).
    pub priechod: bool,
    /// Vždy zmiešať na stereo.
    pub stereo: bool,
    /// **H146 (rozhodnutie vlastníka 9. 12. 2026: „iba pri X96“):** AAC (LC, bez SBR) pri zmiešaní na stereo
    /// zmiešať v dekodéri **pred bankou filtrov** (IMDCT) – menej práce procesora, výstup sa od zmiešania po banke
    /// líši len zaokrúhlením (nie bitovo rovnaký). Predvolene vypnuté – zapína ho KLÍČ len na X96.
    pub aac_pred_bankou: bool,
    /// **H332:** kompresia dynamiky z toku AC-3/E-AC-3 (`dynrng`, A/52 §7.7.1). Predvolene **vypnutá – plná dynamika
    /// nahrávky**: skúška 19. 12. 2026 (vlastník, všetky stopy AC-3 vrátane 2.0): „akoby všetky úrovne zvuku boli na
    /// rovnakej výške“ – jediné spracovanie dynamiky v našej ceste je `dynrng` (obmedzovač zmiešania nezasiahol ani
    /// raz). Norma ju žiada ako predvolenú, poslucháč ju však smie vypnúť; preťaženie zmiešania stráži normovanie
    /// koeficientov a obmedzovač špičiek (H118), nie `dynrng`.
    pub kompresia_dynamiky: bool,
    /// **H332 – hlasitosť pre televízor s 2 reproduktormi:** AC-3 a E-AC-3 hrané ako stereo PCM sa zosilnia podľa
    /// `dialnorm` toku tak, aby reč bola na úrovni televízneho vysielania ([`crate::ac3::CIEL_HLASITOSTI_TV_DB`]) –
    /// skúška 19. 12. 2026: filmy potrebovali hlasitosť TV 60 %, vysielanie 15–25 %. Špičky stlmí obmedzovač
    /// (H118), preto aj stopa 2.0 ide cestou zmiešania (jednotková matica a obmedzovač). Výstup 5.1 a priechod sa
    /// nemenia. Predvolene vypnuté (knižnica a rozhodca) – zapína KLÍČ.
    pub hlasitost_tv: bool,
}

impl Default for VolbyZvuku {
    fn default() -> Self {
        VolbyZvuku {
            priechod: true,
            stereo: false,
            aac_pred_bankou: false,
            kompresia_dynamiky: false,
            hlasitost_tv: false,
        }
    }
}

/// Zvolená cesta zvuku.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CestaZvuku {
    /// Komprimovaný tok do televízora (IEC 61937).
    Priechod(DruhPriechodu),
    /// Celé vzorky bez zmeny hodnoty, len poradie kanálov CTA-861.
    BitovoPresne,
    /// Zaokrúhlenie na hĺbku výstupu (vzorky `f32` alebo hlbší zdroj), poradie CTA-861.
    Pcm,
    /// Zmiešanie na stereo (ITU-R BS.775) a zaokrúhlenie.
    ZmiesanieNaStereo,
}

/// Sloty LPCM podľa CTA-861 a kód rozloženia (CA) pre rozloženie zdroja; `None` = nejde bez zmiešania.
/// Vráti (CA, pre každý slot index kanála zdroja alebo `None` = ticho).
pub fn sloty_cta(r: RozlozenieKanalov) -> Option<(u8, Vec<Option<usize>>)> {
    let maska = r.0;
    // index kanála zdroja = poradie bitu v maske
    let index = |bit: u32| (maska & bit != 0).then(|| (maska & (bit - 1)).count_ones() as usize);
    let znama = R::PREDNY_LAVY
        | R::PREDNY_PRAVY
        | R::PREDNY_STRED
        | R::BASY
        | R::ZADNY_LAVY
        | R::ZADNY_PRAVY
        | R::PREDNY_LAVY_STRED
        | R::PREDNY_PRAVY_STRED
        | R::ZADNY_STRED
        | R::BOCNY_LAVY
        | R::BOCNY_PRAVY;
    if maska == 0 || maska & !znama != 0 {
        return None;
    }
    // mono: stredový kanál do oboch predných slotov (HDMI LPCM má aspoň 2 kanály)
    if maska == R::PREDNY_STRED {
        return Some((0, vec![Some(0), Some(0)]));
    }
    let par = |l: u32, p: u32| -> Option<Option<(usize, usize)>> {
        match (index(l), index(p)) {
            (Some(a), Some(b)) => Some(Some((a, b))),
            (None, None) => Some(None),
            _ => None, // len polovica páru
        }
    };
    let bocne = par(R::BOCNY_LAVY, R::BOCNY_PRAVY)?;
    let zadne = par(R::ZADNY_LAVY, R::ZADNY_PRAVY)?;
    let stredne = par(R::PREDNY_LAVY_STRED, R::PREDNY_PRAVY_STRED)?;
    let rc = index(R::ZADNY_STRED);
    let mut s: Vec<Option<usize>> =
        vec![index(R::PREDNY_LAVY), index(R::PREDNY_PRAVY), index(R::BASY), index(R::PREDNY_STRED)];
    // obvodový pár RL/RR: bočné (7.1 – zadné idú do RLC/RRC), inak zadné
    let (obvod, zadny_par) = match (bocne, zadne) {
        (Some(b), Some(z)) => (Some(b), Some(z)),
        (b, z) => (b.or(z), None),
    };
    let skupina = match (obvod, zadny_par, rc, stredne) {
        (None, None, None, None) => 0,
        (None, None, Some(_), None) => 1,
        (Some(_), None, None, None) => 2,
        (Some(_), None, Some(_), None) => 3,
        (Some(_), Some(_), None, None) => 4,
        (None, None, None, Some(_)) => 5,
        (None, None, Some(_), Some(_)) => 6,
        (Some(_), None, None, Some(_)) => 7,
        _ => return None,
    };
    let mut daj = |slot: usize, k: Option<usize>| {
        if s.len() <= slot {
            s.resize(slot + 1, None);
        }
        s[slot] = k;
    };
    if let Some((l, p)) = obvod {
        daj(4, Some(l));
        daj(5, Some(p));
    }
    match skupina {
        1 | 6 => daj(4, rc),
        3 => daj(6, rc),
        _ => {}
    }
    if let Some((l, p)) = zadny_par {
        daj(6, Some(l));
        daj(7, Some(p));
    }
    if let Some((l, p)) = stredne {
        daj(6, Some(l));
        daj(7, Some(p));
    }
    let ca = (skupina << 2) | (s[3].is_some() as u8) << 1 | s[2].is_some() as u8;
    // posledný použitý slot; počet kanálov párny (ovládače HDMI prijímajú párne počty)
    let pouzite = s.iter().rposition(|x| x.is_some()).map_or(2, |i| i + 1).max(2);
    s.truncate(pouzite);
    s.resize(pouzite.div_ceil(2) * 2, None);
    Some((ca, s))
}

/// Koeficienty zmiešania na stereo (ITU-R BS.775-3, tabuľka 2: `L = L + 0,7071·C + 0,7071·Ls`, stred a obvod
/// −3 dB, LFE sa vynechá) – pre každý kanál zdroja (ľavý, pravý).
///
/// H118 (bod 14, 02 X96 8. 12.: „5.1 → stereo zbytočne tiché“): strana sa normuje na **výkon** (súčet štvorcov
/// koeficientov najviac 1 – nezávislé kanály rovnakej úrovne dajú stereo rovnako hlasné ako jeden kanál zdroja),
/// nie na súčet koeficientov. Pri 5.1: L 0,707 · C 0,5 · Ls 0,5 (doteraz 0,414 · 0,293 · 0,293 = −7,7 dB, dialóg
/// v strede −10,7 dB) – o 4,6 dB hlasnejšie. Súčet koeficientov strany potom môže byť nad 1 (5.1: 1,707), ale
/// najviac 2 (inak sa strana zmenší viac) – špičky nad plný rozsah stlmí obmedzovač v [`PrevodnikZvuku`]
/// (bez orezania), fixný bod má rezervu ([`FIXNY_BOD_DO_BITOV`]).
pub fn zmiesanie_stereo(r: RozlozenieKanalov) -> Vec<[f64; 2]> {
    const C: f64 = std::f64::consts::FRAC_1_SQRT_2;
    let mut k: Vec<[f64; 2]> = (0..32)
        .filter(|b| r.0 & (1 << b) != 0)
        .map(|b| match 1u32 << b {
            R::BASY => [0.0, 0.0],
            R::PREDNY_LAVY => [1.0, 0.0],
            R::PREDNY_PRAVY => [0.0, 1.0],
            R::PREDNY_STRED
            | R::ZADNY_STRED
            | R::HORNY_STRED
            | R::HORNY_PREDNY_STRED
            | R::HORNY_ZADNY_STRED => [C, C],
            R::ZADNY_LAVY
            | R::BOCNY_LAVY
            | R::PREDNY_LAVY_STRED
            | R::HORNY_PREDNY_LAVY
            | R::HORNY_ZADNY_LAVY => [C, 0.0],
            R::ZADNY_PRAVY
            | R::BOCNY_PRAVY
            | R::PREDNY_PRAVY_STRED
            | R::HORNY_PREDNY_PRAVY
            | R::HORNY_ZADNY_PRAVY => [0.0, C],
            _ => [C, C],
        })
        .collect();
    if r.0 == R::PREDNY_STRED {
        k = vec![[1.0, 1.0]];
    }
    for strana in 0..2 {
        let sucet: f64 = k.iter().map(|x| x[strana]).sum();
        let vykon: f64 = k.iter().map(|x| x[strana] * x[strana]).sum::<f64>().sqrt();
        let delitel = vykon.max(sucet / NAJVIAC_SUCET_KOEFICIENTOV);
        if delitel > 1.0 {
            for x in &mut k {
                x[strana] /= delitel;
            }
        }
    }
    k
}

/// H118: najväčší súčet koeficientov strany po normovaní na výkon – špička zmiešania najviac 2× plný rozsah
/// (obmedzovač stlmí najviac o 6 dB; fixný bod: súčet ≤ 2^61).
const NAJVIAC_SUCET_KOEFICIENTOV: f64 = 2.0;

/// H118: čas návratu obmedzovača zmiešania (zosilnenie sa vracia k 1 exponenciálne s touto časovou konštantou).
const NAVRAT_OBMEDZOVACA_S: f64 = 0.2;

/// H118: nábeh obmedzovača – zisk klesá pred špičkou lineárne najviac o celý rozsah (1 → 0) za tento čas, aby
/// nevznikol skok zosilnenia (klik); 1 ms – pokles o 6 dB trvá 0,5 ms.
const NABEH_OBMEDZOVACA_S: f64 = 0.001;

/// H118: držanie obmedzovača – zisk špičky platí už tento čas pred ňou (celý vzostup vlny nad plný rozsah sa
/// zmenší rovnako – tvar vlny ostane; inak by zisk presne sledoval potrebný a vrchol by bol plochý ako pri orezaní).
/// 10 ms pokryje vzostup nad plný rozsah pri 2× prebytku od ~20 Hz.
const DRZANIE_OBMEDZOVACA_S: f64 = 0.01;

/// H118: obmedzovač špičiek po zmiešaní na stereo – zisk (≤ 1) spoločný pre obe strany, počítaný **po bloku**
/// (blok dekodéra je celý naraz – dopredu sa vidí bez oneskorenia zvuku):
/// 1. potrebný zisk rámca `r = min(1, plný rozsah / špička rámca)`,
/// 2. odzadu držanie a nábeh: najmenší potrebný zisk platí [`DRZANIE_OBMEDZOVACA_S`] dozadu, potom
///    `a[i] = min(r[i], a[i+1] + krok)` – zisk klesá k špičke postupne (bez skoku) a vrchol ostane oblý,
/// 3. odpredu návrat `g[i] = min(a[i], 1 − (1 − g[i−1])·navrat)`.
///
/// `g ≤ r` vždy – **nič sa neoreže**. Pri zisku 1 a vzorkách v rozsahu je výstup bit po bite ten istý ako bez
/// obmedzovača. Dopredu sa vidí len do konca bloku (špička na začiatku ďalšieho bloku → zisk tam klesne skokom,
/// ale bez orezania).
#[derive(Debug, Clone)]
struct Obmedzovac {
    zisk: f64,
    navrat: f64,
    krok: f64,
    drzanie: usize,
    /// potrebný a nábehový zisk rámcov bloku (pamäť sa používa znova – bez alokácie v slučke)
    potrebny: Vec<f64>,
    /// rámce, pri ktorých zisk bol pod 1 (štatistika)
    obmedzenych: u64,
}

impl Obmedzovac {
    fn novy(frekvencia: u32) -> Obmedzovac {
        let f = frekvencia.max(1) as f64;
        Obmedzovac {
            zisk: 1.0,
            navrat: (-1.0 / (NAVRAT_OBMEDZOVACA_S * f)).exp(),
            krok: 1.0 / (NABEH_OBMEDZOVACA_S * f).max(1.0),
            drzanie: (DRZANIE_OBMEDZOVACA_S * f) as usize,
            potrebny: Vec::new(),
            obmedzenych: 0,
        }
    }

    /// Blok (ľavá, pravá strana v jednotkách výstupu pred orezaním) → v mieste hodnoty v `hranice` výstupu.
    fn blok(&mut self, lave: &mut [i64], prave: &mut [i64], hranice: (i64, i64)) {
        let max = hranice.1 as f64;
        let n = lave.len();
        self.potrebny.clear();
        let mut nad = false;
        for (l, r) in lave.iter().zip(prave.iter()) {
            let spicka = l.unsigned_abs().max(r.unsigned_abs()) as f64;
            let potrebny = if spicka > max { max / spicka } else { 1.0 };
            nad |= potrebny < 1.0;
            self.potrebny.push(potrebny);
        }
        if !nad && self.zisk >= 1.0 {
            // bežný blok: nič nad plným rozsahom, zisk 1 – bez zmeny
            for x in lave.iter_mut().chain(prave.iter_mut()) {
                *x = (*x).clamp(hranice.0, hranice.1);
            }
            return;
        }
        // odzadu: držanie najmenšieho potrebného zisku (hodnota, koľko rámcov ešte), potom nábeh
        let mut drz = (1.0f64, 0usize);
        let mut a = 1.0f64;
        for p in self.potrebny.iter_mut().rev() {
            if *p <= drz.0 || drz.1 == 0 {
                drz = (*p, self.drzanie);
            } else {
                drz.1 -= 1;
            }
            a = drz.0.min(a + self.krok);
            *p = a;
        }
        for i in 0..n {
            let g = self.potrebny[i].min(self.zisk);
            if g >= 1.0 {
                lave[i] = lave[i].clamp(hranice.0, hranice.1);
                prave[i] = prave[i].clamp(hranice.0, hranice.1);
                continue;
            }
            self.obmedzenych += 1;
            lave[i] = zaokruhli(lave[i] as f64 * g, hranice.0, hranice.1);
            prave[i] = zaokruhli(prave[i] as f64 * g, hranice.0, hranice.1);
            self.zisk = 1.0 - (1.0 - g) * self.navrat;
            if self.zisk > 1.0 - 1e-9 {
                self.zisk = 1.0;
            }
        }
    }
}

/// Kód frekvencie v bajte 3 stavu kanála IEC 60958-3 (bity 24–27, prvý prenášaný bit je najnižší).
fn kod_frekvencie(f: u32) -> u8 {
    match f {
        44_100 => 0x00,
        48_000 => 0x02,
        32_000 => 0x03,
        22_050 => 0x04,
        24_000 => 0x06,
        88_200 => 0x08,
        768_000 => 0x09,
        96_000 => 0x0A,
        176_400 => 0x0C,
        192_000 => 0x0E,
        _ => 0x01, // neuvedená
    }
}

/// Bajty stavu kanála IEC 60958-3 (spotrebiteľský formát): PCM alebo „nie PCM“ (IEC 61937), kopírovanie
/// povolené, bez predzdôraznenia, kategória všeobecná, frekvencia, dĺžka slova (16, 20 alebo 24 bitov).
pub fn stav_kanala(pcm: bool, frekvencia: u32, bitov: u8) -> [u8; 24] {
    let mut c = [0u8; 24];
    c[0] = 0b0000_0100 | if pcm { 0 } else { 0b10 };
    c[3] = kod_frekvencie(frekvencia);
    if pcm {
        // bajt 4: bit 0 = najviac 24 bitov; bity 1–3 dĺžka slova (IEC 60958-3 tabuľka „word length“)
        c[4] = match bitov {
            0..=16 => 0b0010,  // najviac 20, 16 bitov
            17..=20 => 0b1010, // najviac 20, 20 bitov
            _ => 0b1011,       // najviac 24, 24 bitov
        };
    }
    c
}

/// Plávajúca vzorka na celé číslo s `bitov` bitmi (zaokrúhlenie polovicou nahor, orezanie, NaN → 0).
fn f_na_cele(x: f64, bitov: u32) -> i64 {
    let m = 1i64 << (bitov - 1);
    zaokruhli(x * m as f64, -m, m - 1)
}

/// H81: už zmenšená vzorka `z` (v jednotkách výstupu) na celé číslo – zaokrúhlenie polovicou nahor a orezanie na
/// `od..=po` bez vetvenia (`floor` je jedna inštrukcia; pretypovanie v Ruste je saturované, NaN → 0). Pre každé
/// `z` rovnaké ako pôvodné `f_na_cele` (orezanie pred zaokrúhlením a po ňom dá to isté – skúška `zaokruhlenie_*`).
#[inline]
fn zaokruhli(z: f64, od: i64, po: i64) -> i64 {
    ((z + 0.5).floor() as i64).clamp(od, po)
}

/// H81: zmiešanie na stereo sa počíta po kúskoch s takýmto počtom rámcov (sčítače na zásobníku – bez alokácie).
const KUS_ZMIESANIA: usize = 256;

/// H81: fixný bod pre celé vzorky do 24 bitov – koeficient má `61 − bitov` desatinných bitov. Súčin s vzorkou
/// (najviac 2^(bitov−1)) a súčet koeficientov strany ≤ 2 (H118: [`NAJVIAC_SUCET_KOEFICIENTOV`]) sa zmestia do i64
/// (≤ 2^61). Chyba
/// koeficientov je pod 2^−10 najnižšieho bitu výstupu – výsledok sa od výpočtu v `f64` líši najviac o 1 najnižší
/// bit, a to len tesne pri hranici zaokrúhlenia (skúška `media/tests/zmiesanie.rs`).
const FIXNY_BOD_DO_BITOV: u8 = 24;

/// H81 (A, 8. 12. 2026): koeficienty zmiešania pripravené na výpočet po blokoch – pre každú stranu (ľavá, pravá)
/// len **nenulové** koeficienty (LFE vypadne) v poradí kanálov zdroja. Súčet v tom istom poradí bez nulových členov
/// je ten istý (pripočítanie ±0 hodnotu nemení), takže výsledok pre `f32` a celé vzorky nad 24 bitov je bit po bite
/// rovnaký ako doterajší výpočet (`k · x` po vzorke s vetvením podľa druhu vzoriek pri každej vzorke a delením
/// `x / 2^(b−1)` pri celých vzorkách). Jediný rozdiel: vzorka NaN/∞ v kanáli s nulovým koeficientom (LFE) už
/// stranu nevynuluje.
#[derive(Debug, Clone, Default)]
struct ClenyZmiesania {
    strany: [Vec<(usize, f64)>; 2],
}

impl ClenyZmiesania {
    fn z_koeficientov(k: &[[f64; 2]]) -> ClenyZmiesania {
        let strana =
            |s: usize| k.iter().enumerate().filter(|(_, x)| x[s] != 0.0).map(|(c, x)| (c, x[s])).collect();
        ClenyZmiesania { strany: [strana(0), strana(1)] }
    }
}

/// H81: súčet členov jednej strany pre `m` rámcov od `od` (planárne údaje, `n` rámcov na kanál) v `f64` a
/// zaokrúhlenie na výstup. `mierka` = 2^(o−1) / 2^(b−1) (celé vzorky) alebo 2^(o−1) (`f32`) – mocnina dvoch, preto
/// `(k · mierka) · x` je presne `mierka · (k · x)` a súčet presne `mierka ·` doterajší súčet.
#[allow(clippy::too_many_arguments)]
fn strana_f64<T: Copy>(
    cleny: &[(usize, f64)],
    mierka: f64,
    data: &[T],
    n: usize,
    od: usize,
    vystup: &mut [i64],
    hranice: (i64, i64),
    na_f64: impl Fn(T) -> f64,
) {
    let m = vystup.len();
    let mut sucet = [0.0f64; KUS_ZMIESANIA];
    let sucet = &mut sucet[..m];
    for &(c, k) in cleny {
        let k = k * mierka;
        for (s, &x) in sucet.iter_mut().zip(&data[c * n + od..c * n + od + m]) {
            *s += k * na_f64(x);
        }
    }
    for (v, &s) in vystup.iter_mut().zip(sucet.iter()) {
        *v = zaokruhli(s, hranice.0, hranice.1);
    }
}

/// H81: tá istá strana pre celé vzorky do 24 bitov vo fixnom bode ([`FIXNY_BOD_DO_BITOV`]). Vzorka mimo rozsahu
/// `bitov` sa oreže (ako pri `cele_na`).
#[allow(clippy::too_many_arguments)]
fn strana_cela(
    cleny: &[(usize, f64)],
    bitov: u32,
    na: u32,
    data: &[i32],
    n: usize,
    od: usize,
    vystup: &mut [i64],
    hranice: (i64, i64),
) {
    let m = vystup.len();
    let q = 61 - bitov;
    let (xmin, xmax) = (-(1i32 << (bitov - 1)), (1i32 << (bitov - 1)) - 1);
    let mut sucet = [0i64; KUS_ZMIESANIA];
    let sucet = &mut sucet[..m];
    for &(c, k) in cleny {
        let kq = (k * (1u64 << q) as f64).round() as i64;
        for (s, &x) in sucet.iter_mut().zip(&data[c * n + od..c * n + od + m]) {
            *s += kq * x.clamp(xmin, xmax) as i64;
        }
    }
    // hodnota = súčet / 2^(q + bitov − 1) plného rozsahu; výstup = hodnota · 2^(na − 1) → posun o q + bitov − na
    let posun = q + bitov - na;
    let polovica = 1i64 << (posun - 1);
    for (v, &s) in vystup.iter_mut().zip(sucet.iter()) {
        *v = ((s + polovica) >> posun).clamp(hranice.0, hranice.1);
    }
}

/// Celá vzorka so `z` bitmi na `na` bitov (zúženie zaokrúhlením polovicou nahor a orezaním).
fn cele_na(v: i32, z: u32, na: u32) -> i64 {
    let v = (v as i64).clamp(-(1i64 << (z - 1)), (1i64 << (z - 1)) - 1);
    if z <= na {
        v << (na - z)
    } else {
        let s = z - na;
        ((v + (1i64 << (s - 1))) >> s).clamp(-(1i64 << (na - 1)), (1i64 << (na - 1)) - 1)
    }
}

/// Prebiehajúca dávka priechodu E-AC-3 (rámce do 6 blokov).
#[derive(Debug, Clone, Default)]
struct Davka {
    data: Vec<u8>,
    blokov: u32,
    pts_ns: Option<i64>,
}

/// Prevodník zvuku jednej stopy pre HDMI.
#[derive(Debug, Clone)]
pub struct PrevodnikZvuku {
    nastavenie: NastavenieHdmi,
    cesta: CestaZvuku,
    frekvencia: u32,
    rozlozenie: RozlozenieKanalov,
    /// Sloty CTA-861 → kanál zdroja (pri zmiešaní nepoužité).
    sloty: Vec<Option<usize>>,
    zmiesanie: Vec<[f64; 2]>,
    /// H81: nenulové členy zmiešania po stranách (výpočet po blokoch).
    cleny: ClenyZmiesania,
    /// H118: obmedzovač špičiek zmiešania (stav medzi blokmi) a súčty strán bloku pred ním (pamäť sa používa znova)
    obmedzovac: Obmedzovac,
    surove: [Vec<i64>; 2],
    /// H146: zmiešanie na stereo robí dekodér ([`PrevodnikZvuku::zmiesane_v_dekoderi`])
    v_dekoderi: bool,
    /// Účinné bity zvuku a bajty kontajnera vzorky (2 alebo 4).
    bitov: u32,
    bajtov: usize,
    zakladna: Zlomok,
    davka: Davka,
}

impl PrevodnikZvuku {
    /// Vyberie cestu a nastavenie pre stopu.
    pub fn novy(stopa: &Stopa, schopnosti: &SchopnostiHdmi, volby: VolbyZvuku) -> Vysledok<PrevodnikZvuku> {
        let z = stopa.zvuk.ok_or_else(|| Chyba::Chybajuce("stopa nemá parametre zvuku".into()))?;
        let ma = |f: FormatVzoriekHdmi| schopnosti.formaty.contains(&f);
        let s32 =
            [FormatVzoriekHdmi::S32Le, FormatVzoriekHdmi::Iec958PodramecLe].into_iter().find(|&f| ma(f));
        if !ma(FormatVzoriekHdmi::S16Le) && s32.is_none() {
            return Err(Chyba::MimoRozsahu("ovládač HDMI neprijíma žiadny známy formát vzoriek".into()));
        }
        let mut p = PrevodnikZvuku {
            nastavenie: NastavenieHdmi {
                format: FormatVzoriekHdmi::S16Le,
                frekvencia: z.frekvencia,
                kanalov: 2,
                pridelenie_cta: 0,
                stav_kanala: [0; 24],
                priechod: None,
            },
            cesta: CestaZvuku::Pcm,
            frekvencia: z.frekvencia,
            rozlozenie: z.rozlozenie,
            sloty: Vec::new(),
            zmiesanie: Vec::new(),
            cleny: ClenyZmiesania::default(),
            obmedzovac: Obmedzovac::novy(z.frekvencia),
            surove: [Vec::new(), Vec::new()],
            v_dekoderi: false,
            bitov: 16,
            bajtov: 2,
            zakladna: stopa.zakladna,
            davka: Davka::default(),
        };
        // 1. priechod
        let priechod = match stopa.kodek {
            Kodek::Ac3 if volby.priechod && schopnosti.priechod_ac3 => Some(DruhPriechodu::Ac3),
            Kodek::Eac3 if volby.priechod && schopnosti.priechod_eac3 => Some(DruhPriechodu::Eac3),
            _ => None,
        };
        if let Some(druh) = priechod {
            let linka = match druh {
                DruhPriechodu::Ac3 => z.frekvencia,
                DruhPriechodu::Eac3 => z.frekvencia.saturating_mul(4),
            };
            let (format, bajtov) = if ma(FormatVzoriekHdmi::S16Le) {
                (FormatVzoriekHdmi::S16Le, 2)
            } else {
                (s32.unwrap_or(FormatVzoriekHdmi::S32Le), 4)
            };
            p.nastavenie = NastavenieHdmi {
                format,
                frekvencia: linka,
                kanalov: 2,
                pridelenie_cta: 0,
                stav_kanala: stav_kanala(false, linka, 16),
                priechod: Some(druh),
            };
            p.cesta = CestaZvuku::Priechod(druh);
            p.bajtov = bajtov;
            return Ok(p);
        }
        // 2. a 3. PCM
        if !schopnosti.frekvencie.is_empty() && !schopnosti.frekvencie.contains(&z.frekvencia) {
            return Err(Chyba::MimoRozsahu(format!(
                "televízor neprijme {} Hz; prevzorkovanie len na výslovnú voľbu (R305)",
                z.frekvencia
            )));
        }
        let max_kanalov =
            if schopnosti.max_kanalov == 0 { 2 } else { schopnosti.max_kanalov.max(2) } as usize;
        // H332: stopa AC-3/E-AC-3 2.0 (aj mono) pri hlasitosti pre TV ide cestou zmiešania – zosilnenie potrebuje
        // obmedzovač špičiek
        let zosilnena = volby.hlasitost_tv
            && matches!(stopa.kodek, Kodek::Ac3 | Kodek::Eac3)
            && (z.rozlozenie == R::STEREO || z.rozlozenie.0 == R::PREDNY_STRED);
        let sloty = if volby.stereo || zosilnena {
            None
        } else {
            sloty_cta(z.rozlozenie).filter(|s| s.1.len() <= max_kanalov)
        };
        let max_bitov = if schopnosti.max_bitov == 0 { 24 } else { schopnosti.max_bitov } as u32;
        let cele = match stopa.kodek {
            Kodek::Pcm(p) => p.cislo != CisloPcm::Plavajuce,
            Kodek::Flac => true,
            _ => false,
        } && z.bitov.is_some();
        let zdroj = if cele { z.bitov.unwrap_or(24) as u32 } else { 24 };
        let mut bitov = zdroj.min(max_bitov).clamp(16, 24);
        // kontajner: 16 bitov, ak stačí, inak 32 (24 bitov hore; podrámce IEC 60958 nesú najviac 24)
        if bitov <= 16 && ma(FormatVzoriekHdmi::S16Le) {
            p.nastavenie.format = FormatVzoriekHdmi::S16Le;
            p.bajtov = 2;
        } else if let Some(f) = s32 {
            p.nastavenie.format = f;
            p.bajtov = 4;
        } else {
            p.nastavenie.format = FormatVzoriekHdmi::S16Le;
            p.bajtov = 2;
            bitov = 16;
        }
        // 32-bitový celý zdroj do formátu S32Le bez zaokrúhlenia, ak televízor nemá obmedzenie pod 24 bitov
        if cele && zdroj > 24 && p.nastavenie.format == FormatVzoriekHdmi::S32Le && max_bitov >= 24 {
            bitov = zdroj.min(32);
        }
        p.bitov = bitov;
        match sloty {
            Some((ca, s)) => {
                p.nastavenie.kanalov = s.len() as u8;
                p.nastavenie.pridelenie_cta = ca;
                p.sloty = s;
                p.cesta = if cele && zdroj <= bitov { CestaZvuku::BitovoPresne } else { CestaZvuku::Pcm };
            }
            None => {
                p.zmiesanie = zmiesanie_stereo(z.rozlozenie);
                p.cleny = ClenyZmiesania::z_koeficientov(&p.zmiesanie);
                p.cesta = CestaZvuku::ZmiesanieNaStereo;
            }
        }
        p.nastavenie.stav_kanala = stav_kanala(true, z.frekvencia, bitov.min(24) as u8);
        Ok(p)
    }

    pub fn nastavenie(&self) -> &NastavenieHdmi {
        &self.nastavenie
    }

    /// Vzorky prídu po úprave zvuku. Po stíšení majú aj zo 16-bitového zdroja viac platných bitov; v 32-bitovom výstupe
    /// sa zachová, koľko výstup prijme, najviac 24. Neupravené vzorky ostanú presne rovnaké.
    pub fn po_uprave(&mut self, max_bitov: u32) {
        if self.bajtov == 4 && !matches!(self.cesta, CestaZvuku::Priechod(_)) {
            self.bitov = self.bitov.max(max_bitov.min(24));
        }
    }

    pub fn cesta(&self) -> CestaZvuku {
        self.cesta
    }

    /// Bajtov na jeden rámec výstupu.
    pub fn bajtov_na_ramec(&self) -> usize {
        self.bajtov * self.nastavenie.kanalov as usize
    }

    /// Po posune v súbore: rozpracovaná dávka priechodu sa zahodí (H118: obmedzovač zmiešania začne odznova).
    pub fn prerusenie(&mut self) {
        self.davka = Davka::default();
        self.obmedzovac.zisk = 1.0;
    }

    /// H118: rámce, pri ktorých obmedzovač zmiešania na stereo stlmil zvuk (špička by inak bola orezaná).
    pub fn obmedzenych_ramcov(&self) -> u64 {
        self.obmedzovac.obmedzenych
    }

    /// H124: koeficienty zmiešania na stereo (ľavý, pravý) pre kanály zdroja; prázdne, ak sa nezmiešava.
    pub fn koeficienty_zmiesania(&self) -> &[[f64; 2]] {
        &self.zmiesanie
    }

    /// H124: dekodér zmiešava na stereo sám týmito koeficientmi ([`Self::koeficienty_zmiesania`]) – prevodník
    /// odteraz prijíma bloky stereo a robí len obmedzovač, zaokrúhlenie a zápis (hlasitosť a obmedzovač rovnaké).
    pub fn zmiesane_v_dekoderi(&mut self) {
        if self.cesta == CestaZvuku::ZmiesanieNaStereo {
            self.rozlozenie = RozlozenieKanalov::STEREO;
            self.cleny = ClenyZmiesania::z_koeficientov(&[[1.0, 0.0], [0.0, 1.0]]);
            self.v_dekoderi = true;
        }
    }

    /// H146: na stereo zmiešava dekodér (pred bankou filtrov – AC-3 H124, AAC H146), nie tento prevodník.
    pub fn zmiesava_dekoder(&self) -> bool {
        self.v_dekoderi
    }

    fn zapis(&self, v: i64, ciel: &mut Vec<u8>) {
        if self.bajtov == 2 {
            ciel.extend_from_slice(&(v as i16).to_le_bytes());
        } else {
            ciel.extend_from_slice(&((v << (32 - self.bitov)) as i32).to_le_bytes());
        }
    }

    /// Dekódovaný blok → prekladané rámce v poradí CTA-861 (alebo stereo zo zmiešania).
    pub fn pcm(&mut self, blok: &BlokZvuku) -> Vysledok<ZvukHdmi> {
        let mut data = Vec::new();
        self.pcm_do(blok, &mut data)?;
        Ok(ZvukHdmi { data, ramcov: blok.ramcov, pts_ns: blok.pts_ns })
    }

    /// H81: ako [`PrevodnikZvuku::pcm`], ale bajty idú do `ciel` (najprv sa vyprázdni) – prehrávač vracia
    /// zapísané buffre (`Prehravanie::vrat_zvuk`), takže pri stálom formáte sa v slučke nealokuje nič.
    pub fn pcm_do(&mut self, blok: &BlokZvuku, ciel: &mut Vec<u8>) -> Vysledok<()> {
        if matches!(self.cesta, CestaZvuku::Priechod(_)) {
            return Err(Chyba::MimoRozsahu("pri priechode sa posielajú pakety, nie vzorky".into()));
        }
        blok.over()?;
        if blok.frekvencia != self.frekvencia || blok.rozlozenie != self.rozlozenie {
            return Err(Chyba::MimoRozsahu(format!(
                "zmena formátu zvuku ({} Hz, {} kanálov) – treba nový prevodník a nové nastavenie výstupu",
                blok.frekvencia,
                blok.kanalov()
            )));
        }
        let n = blok.ramcov;
        ciel.clear();
        ciel.reserve(n * self.bajtov_na_ramec());
        if self.cesta == CestaZvuku::ZmiesanieNaStereo {
            self.zmiesaj(blok, ciel);
            return Ok(());
        }
        for i in 0..n {
            for s in &self.sloty {
                let v = match (s, &blok.vzorky) {
                    (None, _) => 0,
                    (Some(c), VzorkyZvuku::Cele { bitov, data }) => {
                        cele_na(data[c * n + i], *bitov as u32, self.bitov)
                    }
                    (Some(c), VzorkyZvuku::F32(d)) => f_na_cele(d[c * n + i] as f64, self.bitov),
                };
                self.zapis(v, ciel);
            }
        }
        Ok(())
    }

    /// H81 (A, 8. 12. 2026): zmiešanie na stereo (ITU-R BS.775) **po kúskoch** [`KUS_ZMIESANIA`] rámcov: pre každý
    /// člen strany sa prejde súvislý úsek kanála (planárne vzorky – bez vetvenia pri vzorke), sčítače na zásobníku,
    /// potom zaokrúhlenie a zápis prekladaných rámcov naraz za kúsok. Celé vzorky do 24 bitov vo fixnom bode
    /// (bez prevodu na `f64` a delenia pri každej vzorke), `f32` a celé nad 24 bitov v `f64` bit po bite ako predtým.
    /// H118: súčet ide najprv do širších hraníc (špička zmiešania najviac 2× plný rozsah, rezerva 4×) pre celý
    /// blok, potom [`Obmedzovac`] a zápis – výstup bez orezania.
    fn zmiesaj(&mut self, blok: &BlokZvuku, ciel: &mut Vec<u8>) {
        let n = blok.ramcov;
        let na = self.bitov;
        let hranice = (-(1i64 << (na - 1)), (1i64 << (na - 1)) - 1);
        let siroke = (-(1i64 << (na + 1)), (1i64 << (na + 1)) - 1);
        let mierka_vystupu = (1u64 << (na - 1)) as f64;
        let [lave, prave] = &mut self.surove;
        lave.resize(n, 0);
        prave.resize(n, 0);
        let mut od = 0;
        while od < n {
            let m = (n - od).min(KUS_ZMIESANIA);
            for (strana, vystup) in [&mut *lave, &mut *prave].into_iter().enumerate() {
                let cleny = &self.cleny.strany[strana];
                let vystup = &mut vystup[od..od + m];
                match &blok.vzorky {
                    VzorkyZvuku::Cele { bitov, data } if *bitov <= FIXNY_BOD_DO_BITOV => {
                        strana_cela(cleny, *bitov as u32, na, data, n, od, vystup, siroke)
                    }
                    VzorkyZvuku::Cele { bitov, data } => {
                        let mierka = mierka_vystupu / (1u64 << (*bitov - 1)) as f64;
                        strana_f64(cleny, mierka, data, n, od, vystup, siroke, |x: i32| x as f64)
                    }
                    VzorkyZvuku::F32(d) => {
                        strana_f64(cleny, mierka_vystupu, d, n, od, vystup, siroke, |x: f32| x as f64)
                    }
                }
            }
            od += m;
        }
        // H118: obmedzovač špičiek (pri zisku 1 a vzorkách v rozsahu bez zmeny)
        self.obmedzovac.blok(lave, prave, hranice);
        // prekladané rámce po kúskoch (2 strany × najviac 4 bajty)
        let mut od = 0;
        while od < n {
            let m = (n - od).min(KUS_ZMIESANIA);
            let mut bajty = [0u8; KUS_ZMIESANIA * 2 * 4];
            let mut k = 0;
            for i in od..od + m {
                for v in [lave[i], prave[i]] {
                    if self.bajtov == 2 {
                        bajty[k..k + 2].copy_from_slice(&(v as i16).to_le_bytes());
                        k += 2;
                    } else {
                        bajty[k..k + 4].copy_from_slice(&((v << (32 - na)) as i32).to_le_bytes());
                        k += 4;
                    }
                }
            }
            ciel.extend_from_slice(&bajty[..k]);
            od += m;
        }
    }

    /// Paket AC-3/E-AC-3 → dávky IEC 61937 (môže byť prázdne, kým E-AC-3 nenazbiera 6 blokov).
    pub fn priechod(&mut self, paket: &Paket) -> Vysledok<ZvukHdmi> {
        let CestaZvuku::Priechod(druh) = self.cesta else {
            return Err(Chyba::MimoRozsahu("stopa nejde priechodom".into()));
        };
        if paket.prerusenie {
            self.prerusenie();
        }
        let mut vystup = ZvukHdmi::default();
        let mut o = 0;
        let mut vzoriek_od_zaciatku = 0u64;
        let pts_paketu = paket.pts.and_then(|t| na_ns(t, self.zakladna));
        while o < paket.data.len() {
            let h = ramce::ac3(&paket.data[o..])
                .filter(|h| h.dlzka >= 8 && o + h.dlzka <= paket.data.len())
                .ok_or_else(|| {
                    Chyba::PoskodeneData(format!("paket {} nie je celý rámec AC-3/E-AC-3", druh_meno(druh)))
                })?;
            let ramec = &paket.data[o..o + h.dlzka];
            // H229: závislý podtok alebo nezávislý podtok iného programu E-AC-3 – patrí do dávky programu 0 (bloky
            // a čas len podľa programu 0)
            let pokracovanie = druh == DruhPriechodu::Eac3 && ramce::pokracovanie_eac3(&h, ramec);
            let pts = pts_paketu.map(|t| {
                t.saturating_add((vzoriek_od_zaciatku as i64 * 1_000_000_000) / h.frekvencia.max(1) as i64)
            });
            match druh {
                DruhPriechodu::Ac3 => {
                    let bsmod = (ramec[5] & 7) as u16;
                    self.davka_von(
                        0x0001 | (bsmod << 8),
                        ramec,
                        (ramec.len() * 8) as u16,
                        1536,
                        pts,
                        &mut vystup,
                    );
                }
                DruhPriechodu::Eac3 => {
                    if !pokracovanie && self.davka.blokov >= 6 {
                        let d = std::mem::take(&mut self.davka);
                        self.davka_eac3(d, &mut vystup);
                    }
                    if self.davka.data.is_empty() {
                        self.davka.pts_ns = pts;
                    }
                    if !pokracovanie {
                        self.davka.blokov += h.vzoriek / 256;
                    }
                    self.davka.data.extend_from_slice(ramec);
                    if self.davka.data.len() > 6144 * 4 - 8 {
                        // viac ako sa zmestí do periódy – poškodený tok
                        self.davka = Davka::default();
                        return Err(Chyba::PoskodeneData("dávka E-AC-3 presahuje periódu IEC 61937".into()));
                    }
                }
            }
            if !pokracovanie {
                vzoriek_od_zaciatku += h.vzoriek as u64;
            }
            o += h.dlzka;
        }
        // úplná dávka E-AC-3 ide von hneď (nečaká na ďalší paket)
        if druh == DruhPriechodu::Eac3 && self.davka.blokov >= 6 {
            let d = std::mem::take(&mut self.davka);
            self.davka_eac3(d, &mut vystup);
        }
        Ok(vystup)
    }

    fn davka_eac3(&self, d: Davka, vystup: &mut ZvukHdmi) {
        self.davka_von(0x0015, &d.data, d.data.len() as u16, 6144, d.pts_ns, vystup);
    }

    /// Jedna dávka IEC 61937: preambuly, údaje ako 16-bitové slová, nuly do periódy `perioda` rámcov.
    fn davka_von(
        &self,
        pc: u16,
        udaje: &[u8],
        pd: u16,
        perioda: usize,
        pts: Option<i64>,
        vystup: &mut ZvukHdmi,
    ) {
        if vystup.ramcov == 0 {
            vystup.pts_ns = pts;
        }
        let slov = perioda * 2;
        let mut slova = [0xF872u16, 0x4E1F, pc, pd].to_vec();
        slova.extend(udaje.chunks(2).map(|c| u16::from_be_bytes([c[0], *c.get(1).unwrap_or(&0)])));
        slova.resize(slov.max(slova.len()), 0);
        for w in slova {
            if self.bajtov == 2 {
                vystup.data.extend_from_slice(&w.to_le_bytes());
            } else {
                vystup.data.extend_from_slice(&((w as u32) << 16).to_le_bytes());
            }
        }
        vystup.ramcov += perioda;
    }
}

fn druh_meno(d: DruhPriechodu) -> &'static str {
    match d {
        DruhPriechodu::Ac3 => "AC-3",
        DruhPriechodu::Eac3 => "E-AC-3",
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::cas::zakladna_z_frekvencie;
    use crate::stopa::{ParametreZvuku, PopisPcm, PoradieBajtov};

    fn stopa(kodek: Kodek, frekvencia: u32, rozlozenie: RozlozenieKanalov, bitov: Option<u8>) -> Stopa {
        let mut s = Stopa::nova(1, kodek, zakladna_z_frekvencie(frekvencia as u64).unwrap());
        s.zvuk = Some(ParametreZvuku { frekvencia, kanalov: rozlozenie.kanalov() as u8, rozlozenie, bitov });
        s
    }

    fn tv(formaty: &[FormatVzoriekHdmi], kanalov: u8) -> SchopnostiHdmi {
        SchopnostiHdmi {
            formaty: formaty.to_vec(),
            max_kanalov: kanalov,
            frekvencie: vec![32_000, 44_100, 48_000, 96_000, 192_000],
            max_bitov: 24,
            priechod_ac3: true,
            priechod_eac3: true,
            oneskorenie_tv_ns: None,
        }
    }

    #[test]
    fn sloty_a_kody_cta() {
        let x = |m: u32| sloty_cta(RozlozenieKanalov(m)).unwrap();
        assert_eq!(x(R::STEREO.0), (0x00, vec![Some(0), Some(1)]));
        assert_eq!(x(R::PREDNY_STRED), (0x00, vec![Some(0), Some(0)]));
        // 5.1 (FL FR FC LFE BL BR) → FL FR LFE FC RL RR, CA 0x0B
        assert_eq!(x(R::S5_1_ZADNE.0), (0x0B, vec![Some(0), Some(1), Some(3), Some(2), Some(4), Some(5)]));
        // 5.1 s bočnými (FL FR FC LFE SL SR)
        assert_eq!(x(R::S5_1.0), (0x0B, vec![Some(0), Some(1), Some(3), Some(2), Some(4), Some(5)]));
        // 7.1 (FL FR FC LFE BL BR SL SR) → bočné do RL/RR, zadné do RLC/RRC, CA 0x13
        assert_eq!(
            x(R::S7_1.0),
            (0x13, vec![Some(0), Some(1), Some(3), Some(2), Some(6), Some(7), Some(4), Some(5)])
        );
        // 3.0 → 4 kanály (LFE ticho), CA 0x02
        assert_eq!(x(R::STEREO.0 | R::PREDNY_STRED), (0x02, vec![Some(0), Some(1), None, Some(2)]));
        // 2.1 → CA 0x01; 4.0 (L R BL BR) → CA 0x08
        assert_eq!(x(R::STEREO.0 | R::BASY).0, 0x01);
        assert_eq!(
            x(R::STEREO.0 | R::ZADNY_LAVY | R::ZADNY_PRAVY),
            (0x08, vec![Some(0), Some(1), None, None, Some(2), Some(3)])
        );
        // 6.1 (5.1 bočné + zadný stred) → RC v slote 7, CA 0x0F
        let (ca, s) = x(R::S5_1.0 | R::ZADNY_STRED);
        assert_eq!((ca, s[6]), (0x0F, Some(4)));
        // nemožné bez zmiešania: horné kanály, polovica páru
        assert!(sloty_cta(RozlozenieKanalov(R::STEREO.0 | R::HORNY_STRED)).is_none());
        assert!(sloty_cta(RozlozenieKanalov(R::STEREO.0 | R::BOCNY_LAVY)).is_none());
    }

    #[test]
    fn stav_kanala_iec60958() {
        // zhodný so zapisovačom prúdu A (R226): 48 kHz, 24 bitov
        assert_eq!(&stav_kanala(true, 48_000, 24)[..5], &[0x04, 0, 0, 0x02, 0x0B]);
        assert_eq!(&stav_kanala(true, 44_100, 16)[..5], &[0x04, 0, 0, 0x00, 0x02]);
        assert_eq!(&stav_kanala(false, 192_000, 16)[..5], &[0x06, 0, 0, 0x0E, 0]);
    }

    #[test]
    fn bitovo_presne_pcm_v_poradi_cta() {
        let s = stopa(Kodek::Flac, 48_000, R::S5_1_ZADNE, Some(24));
        let mut p = PrevodnikZvuku::novy(
            &s,
            &tv(&[FormatVzoriekHdmi::S32Le, FormatVzoriekHdmi::S16Le], 8),
            VolbyZvuku::default(),
        )
        .unwrap();
        assert_eq!(p.cesta(), CestaZvuku::BitovoPresne);
        let n = p.nastavenie();
        assert_eq!(
            (n.format, n.kanalov, n.pridelenie_cta, n.frekvencia),
            (FormatVzoriekHdmi::S32Le, 6, 0x0B, 48_000)
        );
        let mut b = BlokZvuku::cele(48_000, R::S5_1_ZADNE, 24);
        b.ramcov = 2;
        b.vzorky = VzorkyZvuku::Cele {
            bitov: 24,
            data: vec![1, 2, 10, 20, 100, 200, 1000, 2000, -1, -2, 8_388_607, -8_388_608],
        };
        let z = p.pcm(&b).unwrap();
        let v: Vec<i32> = z.data.chunks(4).map(|c| i32::from_le_bytes(c.try_into().unwrap()) >> 8).collect();
        assert_eq!(v, [1, 10, 1000, 100, -1, 8_388_607, 2, 20, 2000, 200, -2, -8_388_608]);
        assert_eq!(z.ramcov, 2);
        // 16-bitový zdroj → S16Le
        let pcm16 = PopisPcm {
            bitov: 16,
            bajtov: 2,
            poradie: PoradieBajtov::MaloKoncove,
            cislo: CisloPcm::SoZnamienkom,
        };
        let s = stopa(Kodek::Pcm(pcm16), 44_100, R::STEREO, Some(16));
        let p = PrevodnikZvuku::novy(
            &s,
            &tv(&[FormatVzoriekHdmi::S32Le, FormatVzoriekHdmi::S16Le], 2),
            VolbyZvuku::default(),
        )
        .unwrap();
        assert_eq!((p.cesta(), p.nastavenie().format), (CestaZvuku::BitovoPresne, FormatVzoriekHdmi::S16Le));
        // len podrámce IEC 60958 (vc4): S32 s 24 bitmi hore, A zabalí
        let p =
            PrevodnikZvuku::novy(&s, &tv(&[FormatVzoriekHdmi::Iec958PodramecLe], 2), VolbyZvuku::default())
                .unwrap();
        assert_eq!(
            (p.cesta(), p.nastavenie().format, p.bajtov_na_ramec()),
            (CestaZvuku::BitovoPresne, FormatVzoriekHdmi::Iec958PodramecLe, 8)
        );
    }

    #[test]
    fn zmiesanie_a_obmedzenia_televizora() {
        let s = stopa(Kodek::Flac, 48_000, R::S5_1_ZADNE, Some(16));
        // televízor len 2 kanály → zmiešanie
        let mut p =
            PrevodnikZvuku::novy(&s, &tv(&[FormatVzoriekHdmi::S16Le], 2), VolbyZvuku::default()).unwrap();
        assert_eq!((p.cesta(), p.nastavenie().kanalov), (CestaZvuku::ZmiesanieNaStereo, 2));
        let mut b = BlokZvuku::cele(48_000, R::S5_1_ZADNE, 16);
        b.ramcov = 1;
        // plný rozsah na všetkých kanáloch: H118 – súčet 32767·(0,707 + 2·0,5) stlmí obmedzovač presne na plný rozsah
        b.vzorky = VzorkyZvuku::Cele { bitov: 16, data: vec![32_767; 6] };
        let z = p.pcm(&b).unwrap();
        assert_eq!(z.data, [0xFF, 0x7F, 0xFF, 0x7F]);
        assert_eq!(p.obmedzenych_ramcov(), 1);
        // iný blok ako stopa → chyba
        let b2 = BlokZvuku::cele(44_100, R::S5_1_ZADNE, 16);
        assert!(p.pcm(&b2).is_err());
        // frekvencia, ktorú televízor nevie – bez prevzorkovania chyba
        let s = stopa(Kodek::Flac, 88_200, R::STEREO, Some(16));
        assert!(
            PrevodnikZvuku::novy(&s, &tv(&[FormatVzoriekHdmi::S16Le], 2), VolbyZvuku::default()).is_err()
        );
        // televízor 16 bitov, zdroj 24 → zaokrúhlenie (cesta Pcm)
        let s = stopa(Kodek::Flac, 48_000, R::STEREO, Some(24));
        let mut t = tv(&[FormatVzoriekHdmi::S16Le, FormatVzoriekHdmi::S32Le], 2);
        t.max_bitov = 16;
        let mut p = PrevodnikZvuku::novy(&s, &t, VolbyZvuku::default()).unwrap();
        assert_eq!((p.cesta(), p.nastavenie().format), (CestaZvuku::Pcm, FormatVzoriekHdmi::S16Le));
        let mut b = BlokZvuku::cele(48_000, R::STEREO, 24);
        b.ramcov = 1;
        b.vzorky = VzorkyZvuku::Cele { bitov: 24, data: vec![0x7F_FFFF, -0x80] };
        // 0x7FFFFF → 0x7FFF (orezanie po zaokrúhlení), −128 → −0,5 → 0 (polovicou nahor)
        assert_eq!(p.pcm(&b).unwrap().data, [0xFF, 0x7F, 0, 0]);
        // f32 zdroj (stratový kodek) → 24 bitov, cesta Pcm
        let s = stopa(Kodek::Opus, 48_000, R::STEREO, None);
        let mut p =
            PrevodnikZvuku::novy(&s, &tv(&[FormatVzoriekHdmi::S32Le], 2), VolbyZvuku::default()).unwrap();
        assert_eq!(p.cesta(), CestaZvuku::Pcm);
        let mut b = BlokZvuku::f32(48_000, R::STEREO);
        b.ramcov = 1;
        b.vzorky = VzorkyZvuku::F32(vec![0.5, -1.0]);
        let v: Vec<i32> =
            p.pcm(&b).unwrap().data.chunks(4).map(|c| i32::from_le_bytes(c.try_into().unwrap())).collect();
        assert_eq!(v, [0x4000_0000, i32::MIN]);
    }

    /// **H118 (bod 14):** 5.1 → stereo normované na výkon (−3 dB): L 0,707, C a Ls 0,5 (doteraz súčet ≤ 1: 0,414
    /// a 0,293 – o 4,6 dB tichšie); stereo a mono bez zmeny; súčet koeficientov strany najviac 2.
    #[test]
    fn h118_zmiesanie_normovane_na_vykon() {
        let k = zmiesanie_stereo(R::S5_1);
        let blizko = |a: f64, b: f64| (a - b).abs() < 1e-12;
        // S5_1: FL FR FC LFE SL SR (poradie bitov rozloženia)
        let lave: Vec<f64> = k.iter().map(|x| x[0]).collect();
        let c = std::f64::consts::FRAC_1_SQRT_2;
        assert!(blizko(lave.iter().map(|x| x * x).sum::<f64>(), 1.0), "{lave:?}");
        assert!(lave.iter().any(|&x| blizko(x, c)) && lave.iter().filter(|&&x| blizko(x, 0.5)).count() == 2);
        assert_eq!(zmiesanie_stereo(R::STEREO), vec![[1.0, 0.0], [0.0, 1.0]]);
        assert_eq!(zmiesanie_stereo(RozlozenieKanalov(R::PREDNY_STRED)), vec![[1.0, 1.0]]);
        for r in [R::S5_1, R::S5_1_ZADNE, R::S7_1, RozlozenieKanalov(u32::MAX)] {
            for strana in 0..2 {
                let s: f64 = zmiesanie_stereo(r).iter().map(|x| x[strana]).sum();
                assert!(s <= 2.0 + 1e-12, "{:#x}: súčet {s}", r.0);
            }
        }
    }

    /// **H118:** obmedzovač – hlasný 5.1 (všetky kanály ±0,9 naraz) sa neoreže: výstup v rozsahu a nie plochý
    /// (pomer zachovaný – obe strany rovnako), potom tichý zvuk: zisk sa vráti k 1 a výstup je presne ako bez
    /// obmedzovača; dialóg v strede 0,5 → 0,25 na každej strane (doteraz 0,146).
    #[test]
    fn h118_obmedzovac_bez_orezania() {
        let s = stopa(Kodek::Opus, 48_000, R::S5_1, None);
        let mut p =
            PrevodnikZvuku::novy(&s, &tv(&[FormatVzoriekHdmi::S16Le], 2), VolbyZvuku::default()).unwrap();
        let n = 48_000;
        let mut b = BlokZvuku::f32(48_000, R::S5_1);
        b.ramcov = n;
        // sínus 100 Hz s amplitúdou 0,9 vo všetkých kanáloch: súčet strany 0,9·1,707 = 1,54 plného rozsahu
        let sinus: Vec<f32> = (0..n)
            .map(|i| 0.9 * (2.0 * std::f64::consts::PI * 100.0 * i as f64 / 48_000.0).sin() as f32)
            .collect();
        b.vzorky = VzorkyZvuku::F32((0..6).flat_map(|_| sinus.iter().copied()).collect());
        let z = p.pcm(&b).unwrap();
        let v: Vec<i16> = z.data.chunks(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
        let najviac = v.iter().map(|x| x.unsigned_abs()).max().unwrap();
        assert!(najviac <= 32_767 && najviac > 30_000, "špička {najviac}");
        // orezanie by dalo dlhé plochy na plnom rozsahu – obmedzovač najviac pár rámcov za sebou
        let mut plocha = 0;
        let mut najdlhsia = 0;
        for w in v.chunks(2) {
            plocha = if w[0].unsigned_abs() >= 32_760 { plocha + 1 } else { 0 };
            najdlhsia = najdlhsia.max(plocha);
        }
        // orezaný sínus by bol na plnom rozsahu ~40 % periódy (~190 rámcov)
        assert!(najdlhsia <= 5, "plochý vrchol {najdlhsia} rámcov – orezanie");
        assert!(p.obmedzenych_ramcov() > 0);
        // tichý dialóg v strede po 2 s ticha: zisk späť na 1 → 0,5·0,5 = 0,25 plného rozsahu
        let mut ticho = BlokZvuku::f32(48_000, R::S5_1);
        ticho.ramcov = 2 * n;
        ticho.vzorky = VzorkyZvuku::F32(vec![0.0; 6 * 2 * n]);
        p.pcm(&ticho).unwrap();
        let mut d = BlokZvuku::f32(48_000, R::S5_1);
        d.ramcov = 1;
        d.vzorky = VzorkyZvuku::F32(vec![0.0, 0.0, 0.5, 0.0, 0.0, 0.0]);
        let z = p.pcm(&d).unwrap();
        assert_eq!(z.data, (8192i16).to_le_bytes().repeat(2));
    }

    /// Doterajšie `f_na_cele` (do H81) – vzor pre skúšku zaokrúhlenia bez vetvenia.
    fn f_na_cele_povodne(x: f64, bitov: u32) -> i64 {
        let mierka = (1u64 << (bitov - 1)) as f64;
        let y = x * mierka;
        if y.is_nan() {
            return 0;
        }
        let y = y.clamp(-mierka, mierka) + 0.5;
        let t = y as i64;
        let t = if (t as f64) > y { t - 1 } else { t };
        t.clamp(-(mierka as i64), mierka as i64 - 1)
    }

    #[test]
    fn zaokruhlenie_bez_vetvenia_ako_povodne() {
        let mut hodnoty = vec![
            0.0,
            -0.0,
            0.5,
            -0.5,
            1.0,
            -1.0,
            1.5,
            -1.5,
            2.0,
            -2.0,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::MIN_POSITIVE,
            1e300,
            -1e300,
        ];
        // hranice polovice v jednotkách 16 a 24 bitov (± jeden krok f64) a pseudonáhodné hodnoty
        for b in [16u32, 24, 32] {
            let lsb = 1.0 / (1u64 << (b - 1)) as f64;
            for j in -3i64..=3 {
                let x = (j as f64 + 0.5) * lsb;
                hodnoty.extend([x, f64::from_bits(x.to_bits() + 1), f64::from_bits(x.to_bits() - 1)]);
            }
        }
        let mut s = 0x1234_5678_9ABC_DEF0u64;
        for _ in 0..20_000 {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            hodnoty.push((s >> 11) as f64 / (1u64 << 52) as f64 * 2.5 - 1.25);
        }
        for &x in &hodnoty {
            for b in [8u32, 16, 20, 24, 32] {
                assert_eq!(f_na_cele(x, b), f_na_cele_povodne(x, b), "x={x:e} bitov={b}");
            }
        }
    }

    fn ac3_ramec(bsmod: u8) -> Vec<u8> {
        let mut r = vec![0x0B, 0x77, 0x12, 0x34, 0x14, 0x40 | bsmod, 0x40, 0x00];
        r.resize(768, 0x5A);
        r
    }

    #[test]
    fn priechod_ac3_iec61937() {
        let s = stopa(Kodek::Ac3, 48_000, R::S5_1, None);
        let mut p =
            PrevodnikZvuku::novy(&s, &tv(&[FormatVzoriekHdmi::S16Le], 8), VolbyZvuku::default()).unwrap();
        assert_eq!(p.cesta(), CestaZvuku::Priechod(DruhPriechodu::Ac3));
        let n = p.nastavenie();
        assert_eq!((n.kanalov, n.frekvencia, n.stav_kanala[0]), (2, 48_000, 0x06));
        let paket = Paket {
            stopa: 0,
            data: [ac3_ramec(2), ac3_ramec(2)].concat(),
            pts: Some(48_000),
            ..Paket::default()
        };
        let z = p.priechod(&paket).unwrap();
        assert_eq!((z.ramcov, z.data.len()), (3072, 12_288));
        assert_eq!(z.pts_ns, Some(1_000_000_000));
        // Pa, Pb, Pc = 1 | bsmod 2 << 8, Pd = 768·8 bitov; slová malokoncovo, údaje po 16-bitových slovách
        assert_eq!(&z.data[..12], &[0x72, 0xF8, 0x1F, 0x4E, 0x01, 0x02, 0x00, 0x18, 0x77, 0x0B, 0x34, 0x12]);
        assert!(z.data[8 + 768..6144].iter().all(|&b| b == 0));
        assert_eq!(&z.data[6144..6148], &[0x72, 0xF8, 0x1F, 0x4E]);
        // televízor bez AC-3 alebo zakázaný priechod → dekódovanie (PCM)
        let mut t = tv(&[FormatVzoriekHdmi::S16Le], 8);
        t.priechod_ac3 = false;
        assert_eq!(PrevodnikZvuku::novy(&s, &t, VolbyZvuku::default()).unwrap().cesta(), CestaZvuku::Pcm);
        let v = VolbyZvuku { priechod: false, ..VolbyZvuku::default() };
        assert_ne!(
            PrevodnikZvuku::novy(&s, &tv(&[FormatVzoriekHdmi::S16Le], 8), v).unwrap().cesta(),
            CestaZvuku::Priechod(DruhPriechodu::Ac3)
        );
        // poškodený paket
        assert!(p.priechod(&Paket { data: vec![0x0B, 0x77, 0, 0], ..Paket::default() }).is_err());
    }

    #[test]
    fn priechod_eac3_davky_po_6_blokoch() {
        let s = stopa(Kodek::Eac3, 48_000, R::STEREO, None);
        let mut p =
            PrevodnikZvuku::novy(&s, &tv(&[FormatVzoriekHdmi::Iec958PodramecLe], 2), VolbyZvuku::default())
                .unwrap();
        let n = p.nastavenie();
        assert_eq!(
            (n.frekvencia, n.stav_kanala[3], n.format),
            (192_000, 0x0E, FormatVzoriekHdmi::Iec958PodramecLe)
        );
        // rámce po 3 blokoch (numblkscod 2) so závislým podtokom: dávka = 2 nezávislé + 2 závislé rámce
        let r = |zavisly: bool, v: u8| {
            let n = 200usize;
            let frmsiz = n / 2 - 1;
            let mut x = vec![
                0x0B,
                0x77,
                if zavisly { 0x40 } else { 0 } | (frmsiz >> 8) as u8,
                frmsiz as u8,
                0x24,
                0x80,
                0,
                0,
            ];
            x.resize(n, v);
            x
        };
        let z = p
            .priechod(&Paket { data: [r(false, 1), r(true, 2)].concat(), pts: Some(0), ..Paket::default() })
            .unwrap();
        assert_eq!(z.ramcov, 0);
        let z = p
            .priechod(&Paket { data: [r(false, 3), r(true, 4)].concat(), pts: Some(768), ..Paket::default() })
            .unwrap();
        assert_eq!((z.ramcov, z.data.len(), z.pts_ns), (6144, 6144 * 2 * 4, Some(0)));
        let slovo =
            |i: usize| (u32::from_le_bytes(z.data[i * 4..i * 4 + 4].try_into().unwrap()) >> 16) as u16;
        assert_eq!([slovo(0), slovo(1), slovo(2), slovo(3), slovo(4)], [0xF872, 0x4E1F, 0x0015, 800, 0x0B77]);
        // H229: nezávislý podtok programu 1 (substreamid 1) ide do dávky programu 0 – bloky a čas len podľa programu 0
        let program1 = |v: u8| {
            let mut x = r(false, v);
            x[2] |= 1 << 3;
            x
        };
        let z = p
            .priechod(&Paket {
                data: [r(false, 5), program1(6)].concat(),
                pts: Some(1536),
                ..Paket::default()
            })
            .unwrap();
        assert_eq!(z.ramcov, 0, "3 bloky programu 0 – dávka ešte nie je úplná");
        let z = p
            .priechod(&Paket {
                data: [r(false, 7), program1(8)].concat(),
                pts: Some(2304),
                ..Paket::default()
            })
            .unwrap();
        assert_eq!((z.ramcov, z.pts_ns), (6144, Some(32_000_000)));
        let pd = (u32::from_le_bytes(z.data[12..16].try_into().unwrap()) >> 16) as u16;
        assert_eq!(pd, 800, "Pd = 4 rámce po 200 B");
    }
}
