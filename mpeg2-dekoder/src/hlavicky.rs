// SPDX-License-Identifier: Apache-2.0
//! Hlavičky sekvencie a obrazu (H.262, 6.2.2 a 6.2.3; bez rozšírení ide o MPEG-1).

use crate::bity::Bity;
use crate::tabulky::{CIKCAK, MATICA_INTRA};
use orchidea_hevc::PopisObrazu;

/// Druh obrazu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Druh {
    I,
    P,
    B,
}

/// Čo platí pre celú sekvenciu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sekvencia {
    pub sirka: usize,
    pub vyska: usize,
    pomer: u32,
    /// MPEG-1 = bez rozšírenia sekvencie
    pub mpeg1: bool,
    /// všetky obrazy sú celé snímky z jedného okamihu
    pub cele: bool,
    /// obrazy B nie sú, netreba na ne čakať
    pub bez_oneskorenia: bool,
    /// colour_primaries, transfer_characteristics, matrix_coefficients
    farby: Option<(u8, u8, u8)>,
    /// matica intra blokov a ostatných, po riadkoch
    pub matice: [[u8; 64]; 2],
}

fn matica(b: &mut Bity) -> [u8; 64] {
    let mut m = [0; 64];
    for i in CIKCAK {
        // nula je zakázaná
        m[usize::from(i)] = (b.citaj(8) as u8).max(1);
    }
    m
}

impl Sekvencia {
    /// Za kódom `B3`. Rozmery sa dajú ešte rozšíriť.
    pub fn citaj(d: &[u8]) -> Option<Self> {
        let b = &mut Bity::nove(d);
        let (sirka, vyska) = (b.citaj(12) as usize, b.citaj(12) as usize);
        let pomer = b.citaj(4);
        // snímková frekvencia, tok, značka, zásobník, obmedzenie
        b.posun(4 + 18 + 1 + 10 + 1);
        let intra = if b.bit() { matica(b) } else { MATICA_INTRA };
        let ine = if b.bit() { matica(b) } else { [16; 64] };
        (sirka > 0 && vyska > 0 && !b.za_koncom()).then_some(Self {
            sirka,
            vyska,
            pomer,
            mpeg1: true,
            cele: true,
            bez_oneskorenia: false,
            farby: None,
            matice: [intra, ine],
        })
    }

    /// Rozšírenie sekvencie (za číslom rozšírenia 1).
    pub fn rozsirenie(&mut self, b: &mut Bity) -> Result<(), String> {
        b.posun(8);
        self.cele = b.bit();
        let farba = b.citaj(2);
        self.sirka |= (b.citaj(2) as usize) << 12;
        self.vyska |= (b.citaj(2) as usize) << 12;
        b.posun(12 + 1 + 8);
        self.bez_oneskorenia = b.bit();
        self.mpeg1 = false;
        match farba {
            // najvyššia úroveň normy má 1920 × 1152
            1 if self.sirka > 4_096 || self.vyska > 4_096 => Err("obraz MPEG-2 je priveľký".into()),
            1 => Ok(()),
            _ => Err("obraz MPEG-2 s farbou 4:2:2 alebo 4:4:4 (štúdiový) program nevie prehrať".into()),
        }
    }

    /// Rozšírenie o zobrazení (číslo 2): farby. Odporúčaný výrez pre staré televízory sa nepoužíva.
    pub fn zobrazenie(&mut self, b: &mut Bity) {
        b.posun(3);
        self.farby = b.bit().then(|| [0; 3].map(|_| b.citaj(8) as u8)).map(|[p, t, m]| (p, t, m));
    }

    /// Nové matice (rozšírenie obrazu číslo 3); matice pre 4:2:2 sa preskočia.
    pub fn nove_matice(&mut self, b: &mut Bity) {
        for m in &mut self.matice {
            if b.bit() {
                *m = matica(b);
            }
        }
    }

    pub fn mb(&self) -> (usize, usize) {
        let vyska = if self.cele { self.vyska.div_ceil(16) } else { self.vyska.div_ceil(32) * 2 };
        (self.sirka.div_ceil(16), vyska)
    }

    pub fn popis(&self) -> PopisObrazu {
        PopisObrazu::nove(self.farby, false, self.pomer_bodu())
    }

    /// Tvar bodu. MPEG-2 uvádza tvar celej obrazovky, MPEG-1 priamo výšku bodu k jeho šírke.
    fn pomer_bodu(&self) -> Option<(u16, u16)> {
        /// v desaťtisícinách, ISO/IEC 11172-2, 2.4.3.2
        const MPEG1: [u16; 14] = [
            10_000, 6_735, 7_031, 7_615, 8_055, 8_437, 8_935, 9_157, 9_815, 10_255, 10_695, 10_950, 11_575,
            12_015,
        ];
        if self.mpeg1 {
            let v = *MPEG1.get((self.pomer as usize).checked_sub(1)?)?;
            return (v != 10_000).then_some((10_000, v));
        }
        let (a, b) = match self.pomer {
            2 => (4, 3),
            3 => (16, 9),
            4 => (221, 100),
            _ => return None,
        };
        let (s, v) = (a * self.vyska as u32, b * self.sirka as u32);
        let mut d = (s, v);
        while d.1 > 0 {
            d = (d.1, d.0 % d.1);
        }
        let zlomok = (u16::try_from(s / d.0).ok()?, u16::try_from(v / d.0).ok()?);
        (zlomok.0 != zlomok.1).then_some(zlomok)
    }
}

/// Ktorá časť snímky sa kóduje.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cast {
    Snimka,
    /// 0 = horné pole, 1 = dolné
    Pole(usize),
}

/// Hlavička obrazu aj s rozšírením.
#[derive(Debug, Clone)]
pub struct HlavickaObrazu {
    pub druh: Druh,
    /// MPEG-1: vektory sú v celých bodoch
    pub cele_body: [bool; 2],
    /// f_code[smer][os]
    pub f: [[u8; 2]; 2],
    pub presnost_dc: u8,
    pub cast: Cast,
    pub horne_skor: bool,
    /// len snímkové vektory a transformácia
    pub len_snimkove: bool,
    pub vektory_intra: bool,
    pub nelinearny_krok: bool,
    /// tabuľka 1 pre intra bloky
    pub tabulka1: bool,
    pub ine_poradie: bool,
    /// obe polia sú z jedného okamihu
    pub jeden_okamih: bool,
}

impl HlavickaObrazu {
    /// Za kódom `00`.
    pub fn citaj(d: &[u8]) -> Result<Self, String> {
        let b = &mut Bity::nove(d);
        b.posun(10);
        let druh = match b.citaj(3) {
            1 => Druh::I,
            2 => Druh::P,
            3 => Druh::B,
            4 => return Err("obrazy D (rýchly náhľad MPEG-1) program nevie prehrať".into()),
            _ => return Err("poškodená hlavička obrazu".into()),
        };
        b.posun(16);
        let mut vektory = |ma: bool| if ma { (b.bit(), b.citaj(3) as u8) } else { (false, 0) };
        let (v, z) = (vektory(druh != Druh::I), vektory(druh == Druh::B));
        Ok(Self {
            druh,
            cele_body: [v.0, z.0],
            f: [[v.1; 2], [z.1; 2]],
            presnost_dc: 0,
            cast: Cast::Snimka,
            horne_skor: true,
            len_snimkove: true,
            vektory_intra: false,
            nelinearny_krok: false,
            tabulka1: false,
            ine_poradie: false,
            jeden_okamih: true,
        })
    }

    /// Rozšírenie obrazu (za číslom rozšírenia 8).
    pub fn rozsirenie(&mut self, b: &mut Bity) -> Result<(), String> {
        self.f = [0; 2].map(|_| [0; 2].map(|_| b.citaj(4) as u8));
        self.cele_body = [false; 2];
        self.presnost_dc = b.citaj(2) as u8;
        self.cast = match b.citaj(2) {
            1 => Cast::Pole(0),
            2 => Cast::Pole(1),
            3 => Cast::Snimka,
            _ => return Err("poškodená hlavička obrazu".into()),
        };
        for p in [
            &mut self.horne_skor,
            &mut self.len_snimkove,
            &mut self.vektory_intra,
            &mut self.nelinearny_krok,
            &mut self.tabulka1,
            &mut self.ine_poradie,
        ] {
            *p = b.bit();
        }
        // opakovanie poľa je v časoch snímok, poloha farby sa neberie do úvahy
        b.posun(2);
        self.jeden_okamih = b.bit();
        Ok(())
    }

    pub fn pole(&self) -> bool {
        self.cast != Cast::Snimka
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod skusky {
    use super::*;

    #[test]
    fn sekvencia_dvd() {
        // 720 × 576, 16 : 9, 25 snímok, bez vlastných matíc; potom rozšírenie Main@Main, prekladané
        let mut s = Sekvencia::citaj(&[0x2d, 0x02, 0x40, 0x33, 0x24, 0x9f, 0x23, 0x80]).unwrap();
        assert_eq!((s.sirka, s.vyska, s.mpeg1, s.mb()), (720, 576, true, (45, 36)));
        assert_eq!(s.pomer_bodu(), Some((10_000, 7_031)), "MPEG-1 má pod rovnakým číslom iný význam");
        let d = [0x48, 0x20, 0x01, 0x00, 0x00];
        s.rozsirenie(&mut Bity::nove(&d)).unwrap();
        assert_eq!((s.mpeg1, s.cele, s.mb(), s.pomer_bodu()), (false, false, (45, 36), Some((64, 45))));
        s.zobrazenie(&mut Bity::nove(&[0b0011_0000, 0b0101_0000, 0b0101_0000, 0b0101_0000]));
        assert_eq!(s.popis().farby, Some((5, 5, 5)));
        assert!(Sekvencia::citaj(&[0x2d, 0x02]).is_none());
        // 4:2:2
        assert!(s.rozsirenie(&mut Bity::nove(&[0x48, 0x40, 0x01, 0x00, 0x00])).is_err());
    }
}
