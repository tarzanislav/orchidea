//! **Rozsah dekodéra H.264 – „plot“ (H322, rozhodnutie vlastníka 18. 12. 2026).** Dekodér zámerne robí len jadro
//! normy **ITU-T H.264 (03/2005)**: profily Baseline (66), Main (77) a High (100), 8 bitov, 4:2:0. Neskoršie
//! doplnky normy vedome nerobí; zoznam a technické dôvody sú v dokumente `h264-dekoder/ROZSAH.md`.
//!
//! - **SEI (príloha D)** – obsah sa nečíta nikde. Prehrávač jednotky NAL typu 6 do dekodéra nepošle ([`bez_sei`],
//!   [`Plot::prepusti`]); softvérový dekodér z nich číta len prvý bajt hlavičky NAL (hranica prístupovej jednotky
//!   podľa 7.4.1.2.3). Norma (D.1, vydanie 03/2005): SEI nie sú potrebné na výpočet vzoriek jasu a farby.
//! - **VUI (príloha E)** – opis farieb len s hodnotami z tabuliek E-3, E-4 a E-5 vydania 03/2005 ([`over_vui`]);
//!   neskôr pridané hodnoty (napr. prenosová krivka 16 a 18, farby 9) = tok mimo rozsahu.
//! - **Jednotky NAL 14–18 a 20–23** (tab. 7-1 vydania 03/2005: rezervované; neskôr SVC, MVC a 3D) = tok mimo rozsahu
//!   ([`nal_v_rozsahu`]).
//! - **Profil** ([`profil_v_rozsahu`]), **bitová hĺbka 8** a **chroma_format_idc 1** (4:2:0) – [`over_sps`].
//!
//! Tok mimo rozsahu sa nedekóduje: prehrávač ponúkne inú verziu filmu, dekodér vráti chybu
//! [`Chyba::MimoRozsahu`] (nie čierny obraz ani pád).

use crate::parametre::{Sps, Vui};
use orchidea_jadro::Chyba;
use std::fmt;

/// Vydanie normy, ktoré určuje rozsah dekodéra.
pub const VYDANIE: &str = "ITU-T H.264 (03/2005)";

/// colour_primaries definované v tab. E-3 vydania 03/2005 (0, 3 a 9–255 rezervované).
pub const PRIMARNE_2005: [u8; 7] = [1, 2, 4, 5, 6, 7, 8];
/// transfer_characteristics definované v tab. E-4 vydania 03/2005 (0, 3 a 11–255 rezervované).
pub const PRENOS_2005: [u8; 9] = [1, 2, 4, 5, 6, 7, 8, 9, 10];
/// matrix_coefficients definované v tab. E-5 vydania 03/2005 (3 a 9–255 rezervované).
pub const MATICA_2005: [u8; 8] = [0, 1, 2, 4, 5, 6, 7, 8];

/// Prvok opisu farieb vo VUI (E.2.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrvokVui {
    /// colour_primaries (tab. E-3)
    Primarne,
    /// transfer_characteristics (tab. E-4)
    Prenos,
    /// matrix_coefficients (tab. E-5)
    Matica,
}

impl PrvokVui {
    fn slovo(self) -> &'static str {
        match self {
            PrvokVui::Primarne => "primarne",
            PrvokVui::Prenos => "prenos",
            PrvokVui::Matica => "matica",
        }
    }
}

/// Prečo je tok mimo rozsahu dekodéra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mimo {
    /// jednotka NAL typu 14–18 alebo 20–23 (SVC, MVC, 3D – neskoršie prílohy normy)
    Nal(u8),
    /// profile_idc mimo 66, 77, 100 (a 88 bez zhody s Baseline alebo Main); `obmedzenia` = constraint_set0…5_flag
    Profil { profil: u8, obmedzenia: u8 },
    /// bitová hĺbka jasu a farby iná ako 8
    Hlbka { jas: u32, farba: u32 },
    /// chroma_format_idc iný ako 1 (4:2:0)
    Farba(u32),
    /// hodnota opisu farieb VUI, ktorá vo vydaní 03/2005 nebola
    Vui { prvok: PrvokVui, hodnota: u8 },
}

impl Mimo {
    /// Krátke slovo do riadkov záznamu (`dovod=profil_110`, `vui_prenos_16`, `nal_20` …).
    pub fn slovo(&self) -> String {
        match *self {
            Mimo::Nal(t) => format!("nal_{t}"),
            Mimo::Profil { profil, .. } => format!("profil_{profil}"),
            Mimo::Hlbka { jas, farba } => format!("bity_{jas}_{farba}"),
            Mimo::Farba(c) => format!("chroma_format_{c}"),
            Mimo::Vui { prvok, hodnota } => format!("vui_{}_{hodnota}", prvok.slovo()),
        }
    }
}

impl fmt::Display for Mimo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "H.264 – rozsah dekodéra {VYDANIE}: ")?;
        match *self {
            Mimo::Nal(t) => write!(f, "jednotka NAL typu {t} (SVC, MVC alebo 3D – neskoršie prílohy normy)"),
            Mimo::Profil { profil, .. } => write!(f, "profil {profil} (dekodér robí Baseline, Main a High)"),
            Mimo::Hlbka { jas, farba } => write!(f, "bitová hĺbka {jas}/{farba} (dekodér robí 8 bitov)"),
            Mimo::Farba(c) => write!(f, "chroma_format_idc {c} (dekodér robí 4:2:0)"),
            Mimo::Vui { prvok, hodnota } => {
                let (meno, tab) = match prvok {
                    PrvokVui::Primarne => ("základné farby", "E-3"),
                    PrvokVui::Prenos => ("prenosová krivka", "E-4"),
                    PrvokVui::Matica => ("matica farieb", "E-5"),
                };
                write!(f, "{meno} VUI {hodnota} (tab. {tab} vydania 03/2005 túto hodnotu nemá)")
            }
        }
    }
}

impl From<Mimo> for Chyba {
    fn from(m: Mimo) -> Chyba {
        Chyba::MimoRozsahu(m.to_string())
    }
}

/// Typ jednotky NAL je v rozsahu: 14–18 a 20–23 boli vo vydaní 03/2005 rezervované (tab. 7-1) a neskôr ich použili
/// SVC (príloha G), MVC (príloha H) a 3D – tok s nimi je mimo rozsahu. Ostatné typy (aj 13 a 19 – pomocný obraz
/// alfa z vydania 2005, ktorý dekodér nevydáva, a nešpecifikované 0, 24–31) v rozsahu sú.
pub fn nal_v_rozsahu(typ: u8) -> Result<(), Mimo> {
    if matches!(typ, 14..=18 | 20..=23) { Err(Mimo::Nal(typ)) } else { Ok(()) }
}

/// Profil v rozsahu (príloha A vydania 03/2005): Baseline 66, Main 77, High 100; Extended 88 len s príznakom zhody
/// s Baseline alebo Main (`constraint_set0_flag`, `constraint_set1_flag` – A.2.1, A.2.2: dekodér Baseline a Main
/// musí taký tok dekódovať). `obmedzenia` – bit i = constraint_set{i}_flag ([`Sps::obmedzenia`]).
pub fn profil_v_rozsahu(profil: u8, obmedzenia: u8) -> bool {
    match profil {
        66 | 77 | 100 => true,
        88 => obmedzenia & 0b11 != 0,
        _ => false,
    }
}

/// Opis farieb VUI (E.2.1) len s hodnotami z tab. E-3, E-4 a E-5 vydania 03/2005. Bez opisu farieb = v poriadku.
pub fn over_vui(v: &Vui) -> Result<(), Mimo> {
    let Some((p, t, m)) = v.farby else { return Ok(()) };
    for (prvok, hodnota, povolene) in [
        (PrvokVui::Primarne, p, &PRIMARNE_2005[..]),
        (PrvokVui::Prenos, t, &PRENOS_2005[..]),
        (PrvokVui::Matica, m, &MATICA_2005[..]),
    ] {
        if !povolene.contains(&hodnota) {
            return Err(Mimo::Vui { prvok, hodnota });
        }
    }
    Ok(())
}

/// Sekvenčná sada v rozsahu dekodéra: profil, 8 bitov, 4:2:0 a VUI.
pub fn over_sps(s: &Sps) -> Result<(), Mimo> {
    if !profil_v_rozsahu(s.profil, s.obmedzenia) {
        return Err(Mimo::Profil { profil: s.profil, obmedzenia: s.obmedzenia });
    }
    if s.bity_jasu != 8 || s.bity_farby != 8 {
        return Err(Mimo::Hlbka { jas: s.bity_jasu, farba: s.bity_farby });
    }
    if s.chroma_format_idc != 1 {
        return Err(Mimo::Farba(s.chroma_format_idc));
    }
    s.vui.as_ref().map_or(Ok(()), over_vui)
}

/// Jednotky NAL toku Annex B: (začiatok počiatočného kódu vrátane núl pred ním, začiatok obsahu jednotky). Nuly pred
/// kódom `00 00 01` patria kódu (zero_byte, trailing_zero_8bits – obsah jednotky NAL nulou nekončí, B.2).
fn jednotky(d: &[u8]) -> Vec<(usize, usize)> {
    let mut v: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i + 3 <= d.len() {
        if d[i + 2] > 1 {
            i += 3;
        } else if d[i] == 0 && d[i + 1] == 0 && d[i + 2] == 1 {
            let dolu = v.last().map_or(0, |&(_, obsah)| obsah);
            let mut z = i;
            while z > dolu && d[z - 1] == 0 {
                z -= 1;
            }
            v.push((z, i + 3));
            i += 3;
        } else {
            i += 1;
        }
    }
    v
}

/// Odstráni z prístupovej jednotky Annex B všetky jednotky NAL typu 6 (SEI) aj s ich počiatočným kódom. Z každej
/// jednotky sa číta len prvý bajt (hlavička NAL) – obsah SEI nie. Jednotka, ktorá sa po odstránení stane prvou
/// v prístupovej jednotke, alebo sada parametrov (typ 7, 8) si ponechá zero_byte (štvorbajtový kód – B.1.2).
/// Vráti počet odstránených jednotiek; bez SEI sa pamäť nemení.
pub fn bez_sei(au: &mut Vec<u8>) -> u32 {
    let j = jednotky(au);
    let typ = |k: usize| au.get(j[k].1).map(|b| b & 0x1F);
    if !(0..j.len()).any(|k| typ(k) == Some(6)) {
        return 0;
    }
    let typy: Vec<Option<u8>> = (0..j.len()).map(typ).collect();
    let mut w = j[0].0;
    let mut odstranenych = 0;
    let mut nula = false;
    for k in 0..j.len() {
        let (od, obsah) = j[k];
        let po = j.get(k + 1).map_or(au.len(), |x| x.0);
        if typy[k] == Some(6) {
            odstranenych += 1;
            nula = true;
            continue;
        }
        // zero_byte: prvá jednotka prístupovej jednotky a sady parametrov (B.1.2) – z odstráneného kódu SEI
        let prva = w == j[0].0;
        if std::mem::take(&mut nula) && obsah - od == 3 && (prva || matches!(typy[k], Some(7 | 8))) {
            au[w] = 0;
            w += 1;
        }
        au.copy_within(od..po, w);
        w += po - od;
    }
    au.truncate(w);
    odstranenych
}

/// Súhrn overenej sekvenčnej sady (do riadkov záznamu).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SuhrnSps {
    pub profil: u8,
    /// constraint_set0…5_flag (bit i = set i)
    pub obmedzenia: u8,
    pub uroven: u8,
    pub bity: u32,
    pub chroma_format_idc: u32,
    /// opis farieb VUI (colour_primaries, transfer_characteristics, matrix_coefficients)
    pub farby: Option<(u8, u8, u8)>,
}

impl SuhrnSps {
    fn z(s: &Sps) -> SuhrnSps {
        SuhrnSps {
            profil: s.profil,
            obmedzenia: s.obmedzenia,
            uroven: s.uroven,
            bity: s.bity_jasu,
            chroma_format_idc: s.chroma_format_idc,
            farby: s.vui.as_ref().and_then(|v| v.farby),
        }
    }
}

/// Plot pre prehrávač: prístupové jednotky pred dekodérom (hardvérovým aj softvérovým) – SEI preč, jednotky NAL
/// a sekvenčné sady v rozsahu. Prvý nález mimo rozsahu ostáva ([`Plot::mimo`]) a každá ďalšia jednotka ho vráti.
#[derive(Debug, Clone, Default)]
pub struct Plot {
    /// odstránené jednotky NAL typu 6 (SEI)
    pub sei_preskocene: u64,
    /// overené rôzne sekvenčné sady (opakovaná rovnaká SPS sa neráta)
    pub sps_overenych: u32,
    /// posledná overená sekvenčná sada
    pub sps: Option<SuhrnSps>,
    /// prvý dôvod mimo rozsahu
    pub mimo: Option<Mimo>,
    /// overené SPS (celá jednotka NAL) – rovnaká sa znova nerozoberá
    videne: Vec<Vec<u8>>,
}

/// Najviac zapamätaných rôznych SPS (32 identifikátorov × zmena v toku).
const NAJVIAC_VIDENYCH: usize = 64;

impl Plot {
    pub fn novy() -> Plot {
        Plot::default()
    }

    /// Sekvenčná sada (celá jednotka NAL aj s hlavičkou, bez počiatočného kódu). Profil sa overí z pevných bajtov
    /// (profile_idc, constraint_set*_flag – 7.3.2.1) vždy; SPS, ktorá sa ďalej nedá rozobrať (poškodená), zvyšok
    /// rozsahu neurčuje – rozhodne dekodér. `Ok(true)` = nová sada v rozsahu.
    pub fn sps(&mut self, nal: &[u8]) -> Result<bool, Mimo> {
        if let Some(m) = self.mimo {
            return Err(m);
        }
        if self.videne.iter().any(|v| v == nal) {
            return Ok(false);
        }
        let r = orchidea_hevc::rbsp(nal.get(1..).unwrap_or_default());
        if let [profil, b, ..] = r[..] {
            let obmedzenia = (0..6).fold(0u8, |a, i| a | (((b >> (7 - i)) & 1) << i));
            if !profil_v_rozsahu(profil, obmedzenia) {
                let m = Mimo::Profil { profil, obmedzenia };
                self.mimo = Some(m);
                return Err(m);
            }
        }
        let Ok(s) = Sps::citaj(&r) else {
            return Ok(false);
        };
        if let Err(m) = over_sps(&s) {
            self.sps = Some(SuhrnSps::z(&s));
            self.mimo = Some(m);
            return Err(m);
        }
        self.sps = Some(SuhrnSps::z(&s));
        self.sps_overenych += 1;
        if self.videne.len() >= NAJVIAC_VIDENYCH {
            self.videne.remove(0);
        }
        self.videne.push(nal.to_vec());
        Ok(true)
    }

    /// Prístupová jednotka Annex B pred dekodérom: jednotky SEI odstráni ([`bez_sei`]), typy jednotiek NAL a nové
    /// sekvenčné sady overí. `Err` = tok mimo rozsahu – jednotka nesmie ísť do dekodéra.
    pub fn prepusti(&mut self, au: &mut Vec<u8>) -> Result<(), Mimo> {
        if let Some(m) = self.mimo {
            return Err(m);
        }
        let j = jednotky(au);
        let mut sei = false;
        for (k, &(_, obsah)) in j.iter().enumerate() {
            let Some(&h) = au.get(obsah) else { continue };
            let typ = h & 0x1F;
            sei |= typ == crate::nal::typ::SEI;
            if let Err(m) = nal_v_rozsahu(typ) {
                self.mimo = Some(m);
                return Err(m);
            }
            if typ == crate::nal::typ::SPS {
                let mut po = j.get(k + 1).map_or(au.len(), |x| x.0);
                while po > obsah && au[po - 1] == 0 {
                    po -= 1;
                }
                self.sps(&au[obsah..po])?;
            }
        }
        // chladný systém: druhý prechod a presun pamäte len pri jednotke so SEI
        if sei {
            self.sei_preskocene += u64::from(bez_sei(au));
        }
        Ok(())
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// SPS High 48 × 32 z x264 (skúšky rozboru) – profil 100, úroveň 1.0, bez VUI farieb.
    const SPS_HIGH: &[u8] = &[
        0x67, 0x64, 0x00, 0x0A, 0xAC, 0xD9, 0x4D, 0x6C, 0x04, 0x40, 0x00, 0x00, 0x03, 0x00, 0x40, 0x00, 0x00,
        0x0C, 0x83, 0xC4, 0x89, 0x65, 0x80,
    ];

    fn sps(profil: u8, obmedzenia: u8) -> Sps {
        let mut s = Sps::citaj(&orchidea_hevc::rbsp(&SPS_HIGH[1..])).unwrap();
        s.profil = profil;
        s.obmedzenia = obmedzenia;
        s
    }

    #[test]
    fn profily_2005() {
        for p in [66, 77, 100] {
            assert!(over_sps(&sps(p, 0)).is_ok(), "{p}");
        }
        // Extended len so zhodou s Baseline alebo Main
        assert!(over_sps(&sps(88, 0b01)).is_ok());
        assert!(over_sps(&sps(88, 0b10)).is_ok());
        assert_eq!(over_sps(&sps(88, 0b100)), Err(Mimo::Profil { profil: 88, obmedzenia: 0b100 }));
        // neskoršie a „profesionálne“ profily – aj s príznakmi obmedzení
        for p in [110, 122, 144, 244, 44, 83, 86, 118, 128, 138, 139, 134, 135, 0, 255] {
            assert!(matches!(over_sps(&sps(p, 0b11)), Err(Mimo::Profil { .. })), "{p}");
        }
        let mut s = sps(100, 0);
        s.bity_jasu = 10;
        s.bity_farby = 10;
        assert_eq!(over_sps(&s), Err(Mimo::Hlbka { jas: 10, farba: 10 }));
        let mut s = sps(100, 0);
        s.chroma_format_idc = 0;
        assert_eq!(over_sps(&s), Err(Mimo::Farba(0)));
        assert_eq!(Mimo::Profil { profil: 110, obmedzenia: 0 }.slovo(), "profil_110");
    }

    #[test]
    fn vui_2005() {
        let mut s = sps(100, 0);
        let mut v = Vui::default();
        s.vui = Some(v.clone());
        assert!(over_sps(&s).is_ok(), "bez opisu farieb");
        v.farby = Some((1, 1, 1));
        s.vui = Some(v.clone());
        assert!(over_sps(&s).is_ok(), "BT.709");
        for (f, m) in [
            ((9, 16, 9), Mimo::Vui { prvok: PrvokVui::Primarne, hodnota: 9 }),
            ((1, 16, 1), Mimo::Vui { prvok: PrvokVui::Prenos, hodnota: 16 }),
            ((1, 18, 1), Mimo::Vui { prvok: PrvokVui::Prenos, hodnota: 18 }),
            ((1, 11, 1), Mimo::Vui { prvok: PrvokVui::Prenos, hodnota: 11 }),
            ((1, 14, 1), Mimo::Vui { prvok: PrvokVui::Prenos, hodnota: 14 }),
            ((1, 0, 1), Mimo::Vui { prvok: PrvokVui::Prenos, hodnota: 0 }),
            ((1, 1, 9), Mimo::Vui { prvok: PrvokVui::Matica, hodnota: 9 }),
            ((1, 1, 3), Mimo::Vui { prvok: PrvokVui::Matica, hodnota: 3 }),
        ] {
            v.farby = Some(f);
            s.vui = Some(v.clone());
            assert_eq!(over_sps(&s), Err(m), "{f:?}");
        }
        // všetky hodnoty tabuliek 2005
        for p in PRIMARNE_2005 {
            for t in PRENOS_2005 {
                for m in MATICA_2005 {
                    assert!(over_vui(&Vui { farby: Some((p, t, m)), ..Vui::default() }).is_ok());
                }
            }
        }
        assert_eq!(Mimo::Vui { prvok: PrvokVui::Prenos, hodnota: 16 }.slovo(), "vui_prenos_16");
        assert!(Mimo::Vui { prvok: PrvokVui::Prenos, hodnota: 16 }.to_string().contains("E-4"));
    }

    #[test]
    fn nal_typy() {
        for t in [1, 5, 6, 7, 8, 9, 10, 11, 12, 13, 19, 0, 24, 31] {
            assert!(nal_v_rozsahu(t).is_ok(), "{t}");
        }
        for t in [14, 15, 16, 17, 18, 20, 21, 22, 23] {
            assert_eq!(nal_v_rozsahu(t), Err(Mimo::Nal(t)));
        }
        assert!(matches!(Chyba::from(Mimo::Nal(20)), Chyba::MimoRozsahu(_)));
    }

    fn au(casti: &[&[u8]]) -> Vec<u8> {
        casti.concat()
    }

    #[test]
    fn sei_prec_bez_citania() {
        // AUD, SPS, PPS, dve SEI (rozhoduje len hlavička NAL, obsah sa nečíta), rez IDR
        let mut d = au(&[
            &[0, 0, 0, 1, 0x09, 0xF0],
            &[0, 0, 0, 1],
            SPS_HIGH,
            &[0, 0, 0, 1, 0x68, 0xEB, 0xEF, 0x2C],
            &[0, 0, 1, 0x06, 0x05, 0x02, 0xAA, 0xBB, 0x80],
            &[0, 0, 0, 1, 0x06, 0x06, 0x01, 0x84, 0x80],
            &[0, 0, 1, 0x65, 0x88, 0x84, 0x00],
        ]);
        let ocakavane = au(&[
            &[0, 0, 0, 1, 0x09, 0xF0],
            &[0, 0, 0, 1],
            SPS_HIGH,
            &[0, 0, 0, 1, 0x68, 0xEB, 0xEF, 0x2C],
            &[0, 0, 1, 0x65, 0x88, 0x84, 0x00],
        ]);
        assert_eq!(bez_sei(&mut d), 2);
        assert_eq!(d, ocakavane);
        // bez SEI sa nič nemení
        assert_eq!(bez_sei(&mut d), 0);
        assert_eq!(d, ocakavane);
        // SEI na začiatku: rez sa stane prvou jednotkou – dostane zero_byte (štvorbajtový kód)
        let mut d = au(&[&[0, 0, 0, 1, 0x06, 0x05, 0x01, 0x00, 0x80], &[0, 0, 1, 0x41, 0x9A]]);
        assert_eq!(bez_sei(&mut d), 1);
        assert_eq!(d, [0, 0, 0, 1, 0x41, 0x9A]);
        // len SEI
        let mut d = au(&[&[0, 0, 1, 0x06, 0x01, 0x01, 0x10, 0x80]]);
        assert_eq!(bez_sei(&mut d), 1);
        assert!(d.is_empty());
        // SEI za rezom (koniec), trailing_zero_8bits pred ďalším kódom
        let mut d = au(&[&[0, 0, 0, 1, 0x41, 0x9A, 0x01], &[0, 0, 0, 0, 1, 0x06, 0x00, 0x01, 0x00, 0x80]]);
        assert_eq!(bez_sei(&mut d), 1);
        assert_eq!(d, [0, 0, 0, 1, 0x41, 0x9A, 0x01]);
    }

    #[test]
    fn plot_prepusti() {
        let mut p = Plot::novy();
        let mut d =
            au(&[&[0, 0, 0, 1], SPS_HIGH, &[0, 0, 1, 0x06, 0x05, 0x01, 0x00, 0x80], &[0, 0, 1, 0x65, 0x88]]);
        assert_eq!(p.prepusti(&mut d), Ok(()));
        assert_eq!((p.sei_preskocene, p.sps_overenych), (1, 1));
        assert_eq!(p.sps.map(|s| (s.profil, s.bity, s.chroma_format_idc)), Some((100, 8, 1)));
        // tá istá SPS znova – nerozoberá sa, nepočíta
        let mut d = au(&[&[0, 0, 0, 1], SPS_HIGH, &[0, 0, 1, 0x65, 0x88]]);
        assert_eq!(p.prepusti(&mut d), Ok(()));
        assert_eq!(p.sps_overenych, 1);
        // rez rozšírenia (MVC/SVC) – mimo rozsahu, ostáva
        let mut d = au(&[&[0, 0, 0, 1, 0x41, 0x9A], &[0, 0, 1, 0x74, 0x80, 0x00]]);
        assert_eq!(p.prepusti(&mut d), Err(Mimo::Nal(20)));
        let mut d = au(&[&[0, 0, 0, 1, 0x41, 0x9A]]);
        assert_eq!(p.prepusti(&mut d), Err(Mimo::Nal(20)));
        assert_eq!(p.mimo, Some(Mimo::Nal(20)));
        // SPS s profilom 110 (High 10) – prvý bajt profile_idc za hlavičkou
        let mut s = SPS_HIGH.to_vec();
        s[1] = 110;
        let mut p = Plot::novy();
        let mut d = au(&[&[0, 0, 0, 1], &s, &[0, 0, 1, 0x65, 0x88]]);
        assert!(matches!(p.prepusti(&mut d), Err(Mimo::Profil { profil: 110, .. })));
        // profil sa overí aj zo SPS, ktorá sa ďalej nedá rozobrať
        let mut p = Plot::novy();
        assert_eq!(p.sps(&[0x67, 122, 0x00, 0x28]), Err(Mimo::Profil { profil: 122, obmedzenia: 0 }));
        // SPS s VUI PQ (prenos 16) – mimo rozsahu, súhrn ostáva pre záznam
        let mut p = Plot::novy();
        assert_eq!(p.sps(&sps_s_farbami(1, 16, 1)), Err(Mimo::Vui { prvok: PrvokVui::Prenos, hodnota: 16 }));
        assert_eq!(p.sps.and_then(|s| s.farby), Some((1, 16, 1)));
        let mut p = Plot::novy();
        assert_eq!(p.sps(&sps_s_farbami(1, 1, 1)), Ok(true));
        assert_eq!(p.sps.and_then(|s| s.farby), Some((1, 1, 1)));
    }

    /// Zapisovač bitov (len pre skúšky): u(n) a ue(v).
    #[derive(Default)]
    struct Bity {
        b: Vec<u8>,
        n: u32,
    }

    impl Bity {
        fn u(&mut self, bitov: u32, v: u32) {
            for i in (0..bitov).rev() {
                if self.n.is_multiple_of(8) {
                    self.b.push(0);
                }
                let bit = ((v >> i) & 1) as u8;
                *self.b.last_mut().unwrap() |= bit << (7 - self.n % 8);
                self.n += 1;
            }
        }

        fn ue(&mut self, v: u32) {
            let x = v + 1;
            let dlzka = 32 - x.leading_zeros();
            self.u(dlzka - 1, 0);
            self.u(dlzka, x);
        }
    }

    /// SPS High 1920 × 1088 s VUI: video_signal_type s opisom farieb (p, t, m), bez ostatného (jednotka NAL s
    /// hlavičkou, bajty ochrany proti emulácii vložené).
    pub(super) fn sps_s_farbami(p: u8, t: u8, m: u8) -> Vec<u8> {
        let mut w = Bity::default();
        w.u(8, 100); // profile_idc
        w.u(8, 0); // constraint_set*_flag
        w.u(8, 40); // level_idc
        w.ue(0); // seq_parameter_set_id
        w.ue(1); // chroma_format_idc
        w.ue(0); // bit_depth_luma_minus8
        w.ue(0); // bit_depth_chroma_minus8
        w.u(1, 0); // qpprime_y_zero_transform_bypass_flag
        w.u(1, 0); // seq_scaling_matrix_present_flag
        w.ue(0); // log2_max_frame_num_minus4
        w.ue(2); // pic_order_cnt_type
        w.ue(1); // max_num_ref_frames
        w.u(1, 0); // gaps_in_frame_num_value_allowed_flag
        w.ue(119); // pic_width_in_mbs_minus1
        w.ue(67); // pic_height_in_map_units_minus1
        w.u(1, 1); // frame_mbs_only_flag
        w.u(1, 1); // direct_8x8_inference_flag
        w.u(1, 0); // frame_cropping_flag
        w.u(1, 1); // vui_parameters_present_flag
        w.u(1, 0); // aspect_ratio_info_present_flag
        w.u(1, 0); // overscan_info_present_flag
        w.u(1, 1); // video_signal_type_present_flag
        w.u(3, 5); // video_format
        w.u(1, 0); // video_full_range_flag
        w.u(1, 1); // colour_description_present_flag
        w.u(8, u32::from(p));
        w.u(8, u32::from(t));
        w.u(8, u32::from(m));
        w.u(1, 0); // chroma_loc_info_present_flag
        w.u(1, 0); // timing_info_present_flag
        w.u(1, 0); // nal_hrd_parameters_present_flag
        w.u(1, 0); // vcl_hrd_parameters_present_flag
        w.u(1, 0); // pic_struct_present_flag
        w.u(1, 0); // bitstream_restriction_flag
        w.u(1, 1); // rbsp_stop_one_bit
        while !w.n.is_multiple_of(8) {
            w.u(1, 0);
        }
        let mut nal = vec![0x67];
        let mut nul = 0;
        for b in w.b {
            if nul >= 2 && b <= 3 {
                nal.push(3);
                nul = 0;
            }
            nal.push(b);
            nul = if b == 0 { nul + 1 } else { 0 };
        }
        nal
    }
}
