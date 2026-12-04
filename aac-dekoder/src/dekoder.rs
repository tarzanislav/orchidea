//! **Rozhranie dekodéra AAC** (D4) – pre `media` (`DekoderZvuku` pre `Kodek::Aac`) a príklad `aac_pcm` (rozhodca P1).
//!
//! Kým nie je syntax (D4b-1 – čaká na text N2203, R-AAC-1), [`DekoderAac::novy`] vracia `Chyba::MimoRozsahu`:
//! `media` potom použije vonkajší dekodér (hybrid, A5) presne ako doteraz. Keď syntax pribudne, prepne sa
//! [`SYNTAX_HOTOVA`] a rozhranie ostane.
//!
//! Rámce ADTS delí [`ramce_adts`] (hlavička rovnaká ako v `media::ramce` a [`KonfiguraciaAac::z_adts`]) – pre
//! príklad `aac_pcm`; v `media` delí rámce kontajner.

use orchidea_jadro::{Chyba, Vysledok};

use crate::konfiguracia::{AOT_LC, KonfiguraciaAac};

/// Syntax `raw_data_block` je hotová (D4b-1). Dovtedy sa dekodér nevytvorí (`MimoRozsahu`) a CI AAC príklad
/// `aac_pcm` rozhodcovi nedá (porovnanie ⏭).
pub const SYNTAX_HOTOVA: bool = false;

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

/// Dekodér jednej stopy AAC.
#[derive(Debug)]
pub struct DekoderAac {
    konf: KonfiguraciaAac,
    pocty: Pocty,
}

impl DekoderAac {
    /// Dekodér pre konfiguráciu (z `AudioSpecificConfig` alebo hlavičky ADTS). Zatiaľ len AAC-LC bez SBR a PS;
    /// iné typy a nástroje → `MimoRozsahu` (príklad `aac_pcm` vráti kód 3).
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
            return Err(Chyba::MimoRozsahu(
                "AAC: vlastný dekodér ešte nie je (syntax D4b-1 čaká na N2203)".into(),
            ));
        }
        Ok(DekoderAac { konf, pocty: Pocty::default() })
    }

    pub fn konfiguracia(&self) -> &KonfiguraciaAac {
        &self.konf
    }

    /// Dekóduje jeden `raw_data_block` do `vystup`: planárne f32 (±1,0), kanály v poradí prvkov, 1024 vzoriek na
    /// kanál (vektory sa použijú znova).
    pub fn dekoduj(&mut self, _blok: &[u8], _vystup: &mut Vec<Vec<f32>>) -> Vysledok<()> {
        Err(Chyba::MimoRozsahu("AAC: syntax (D4b-1) ešte nie je".into()))
    }

    /// Zabudne stav (prekrytie, predošlé okno) – po posune.
    pub fn reset(&mut self) {}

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
    fn kym_nie_je_syntax() {
        let k = hlavicka_adts(&adts(100, false)).unwrap().konfiguracia;
        let e = DekoderAac::novy(k.clone()).unwrap_err();
        assert!(matches!(e, Chyba::MimoRozsahu(_)) && e.to_string().contains("AAC"), "{e}");
        let he = KonfiguraciaAac { sbr: Some(44_100), ..k.clone() };
        assert!(matches!(DekoderAac::novy(he), Err(Chyba::MimoRozsahu(_))));
        let main = KonfiguraciaAac { typ_objektu: 1, ..k };
        assert!(matches!(DekoderAac::novy(main), Err(Chyba::MimoRozsahu(_))));
        assert_eq!(Pocty { tns: 3, ..Pocty::default() }.polozky()[15], ("tns", 3));
    }
}
