// SPDX-License-Identifier: Apache-2.0
//! **Ukážky na skúšku dekódovania grafickou kartou:** krátke umelé toky a odtlačky ich snímok.
//!
//! Dekódovanie H.264 a HEVC je dané normou na bit presne, správna karta teda musí dať rovnaké snímky. Odtlačky vyrobil
//! nezávislý dekodér (`nastroje/ukazky_karty.sh`); s vlastným dekodérom H.264 ich porovnáva skúška nižšie.

use crate::karta_vie::{Dopadlo, Skuska};
use orchidea_hevc::odtlacok::{hex, md5_roviny};
use std::fmt;

pub struct Ukazka {
    pub meno: &'static str,
    pub hevc: bool,
    pub desat: bool,
    tok: &'static [u8],
    odtlacky: &'static str,
}

macro_rules! ukazka {
    ($meno:literal, $subor:literal, $hevc:literal, $desat:literal) => {
        Ukazka {
            meno: $meno,
            hevc: $hevc,
            desat: $desat,
            tok: include_bytes!(concat!("../skusky/karta/", $subor)),
            odtlacky: include_str!(concat!("../skusky/karta/", $subor, ".txt")),
        }
    };
}

pub static UKAZKY: [Ukazka; 10] = [
    ukazka!("H.264: bežný film", "obrazy.264", false, false),
    ukazka!("H.264: viac rezov", "rezy.264", false, false),
    ukazka!("H.264: prekladaný obraz", "polia.264", false, false),
    ukazka!("H.264: TV vysielanie", "vysielanie.264", false, false),
    ukazka!("H.264: vlastné matice", "matice.264", false, false),
    ukazka!("HEVC: bežný film", "obrazy.265", true, false),
    ukazka!("HEVC: viac rezov", "rezy.265", true, false),
    ukazka!("HEVC: malé bloky", "bloky.265", true, false),
    ukazka!("HEVC: vlastné matice", "matice.265", true, false),
    ukazka!("HEVC: 10 bitov", "desat.265", true, true),
];

/// Odtlačok jednej snímky.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Odtlacok {
    jas: String,
    farba: String,
    /// priemerný jas × 100; ukáže, či je zlá snímka len poškodená, alebo úplne iná
    priemer: u32,
}

/// Snímka NV12 (pri 10 bitoch P010) v pamäti; `krok` je v bajtoch.
#[derive(Debug, Clone, Copy)]
pub struct Rovina<'a> {
    pub data: &'a [u8],
    pub krok: usize,
}

impl Odtlacok {
    /// `None` = roviny sú kratšie, než zodpovedá rozmeru.
    pub fn novy(jas: Rovina, farba: Rovina, (sirka, vyska): (usize, usize), desat: bool) -> Option<Self> {
        let b = if desat { 2 } else { 1 };
        let (s, sf, vf) = (sirka * b, sirka.div_ceil(2) * 2 * b, vyska.div_ceil(2));
        let staci = |r: Rovina, s: usize, v: usize| r.krok >= s && r.data.len() >= r.krok * (v - 1) + s;
        if sirka == 0 || vyska == 0 || !staci(jas, s, vyska) || !staci(farba, sf, vf) {
            return None;
        }
        // pri 10 bitoch je horný bajt vzorky druhý
        let sucet: u64 = jas
            .data
            .chunks(jas.krok)
            .take(vyska)
            .flat_map(|r| r[..s].iter().skip(b - 1).step_by(b))
            .map(|&x| u64::from(x))
            .sum();
        Some(Self {
            jas: hex(&md5_roviny(jas.data, s, vyska, jas.krok)),
            farba: hex(&md5_roviny(farba.data, sf, vf, farba.krok)),
            priemer: (sucet * 100 / (sirka * vyska) as u64) as u32,
        })
    }
}

impl Ukazka {
    /// Pakety, aké dáva kontajner: každý sa začína oddeľovačom obrazov (AUD).
    pub fn pakety(&self) -> Vec<&'static [u8]> {
        let je_aud = |i: usize| match (&self.tok[i..], self.hevc) {
            ([0, 0, 1, h, ..], false) => h & 31 == 9,
            ([0, 0, 1, h, ..], true) => h >> 1 & 63 == 35,
            _ => false,
        };
        let mut zaciatky: Vec<usize> = (0..self.tok.len()).filter(|&i| je_aud(i)).collect();
        if let Some(prvy) = zaciatky.first_mut() {
            // pred úplne prvou značkou býva ešte jedna nula
            *prvy = 0;
        }
        zaciatky.push(self.tok.len());
        zaciatky.windows(2).map(|z| &self.tok[z[0]..z[1]]).collect()
    }

    /// Prvá svojho druhu: na nej sa skúša aj kreslenie, ostatné by to len opakovali.
    pub fn prva_svojho_druhu(&self) -> bool {
        let prva = UKAZKY.iter().find(|u| (u.hevc, u.desat) == (self.hevc, self.desat));
        prva.is_some_and(|u| u.meno == self.meno)
    }

    pub fn odtlacky(&self) -> Vec<Odtlacok> {
        let riadok = |r: &str| {
            let mut c = r.split(' ').map(str::to_owned);
            Some(Odtlacok { jas: c.next()?, farba: c.next()?, priemer: c.next()?.parse().ok()? })
        };
        self.odtlacky.lines().filter_map(riadok).collect()
    }
}

/// Ako karta dopadla pri jednej ukážke.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Vysledok {
    /// všetky snímky na bit presne
    Zhodne {
        snimok: usize,
    },
    /// karta alebo jej ovládač to nevie; nie je to chyba programu
    Nevie(String),
    Nezhodne {
        /// poradie prvej zlej snímky od 1
        prva: usize,
        zlych: usize,
        ma_byt: usize,
        prislo: usize,
        zly_jas: bool,
        zla_farba: bool,
        /// priemerný jas prvej zlej snímky × 100 a aký mal byť
        priemer: Option<(u32, u32)>,
    },
    Chyba(String),
}

impl Vysledok {
    fn dopadlo(&self) -> Dopadlo {
        match self {
            Self::Zhodne { .. } => Dopadlo::VPoriadku,
            Self::Nevie(_) => Dopadlo::Nevie,
            Self::Nezhodne { .. } => Dopadlo::InyObraz,
            Self::Chyba(_) => Dopadlo::Zlyhala,
        }
    }
}

/// O druhu obrazu rozhoduje jeho najhoršia ukážka. `v` = výsledky v poradí [`UKAZKY`].
pub fn zhrn(v: &[Vysledok]) -> Skuska {
    let druh = |hevc: bool, desat: bool| {
        let ma = UKAZKY.iter().zip(v).filter(|(u, _)| (u.hevc, u.desat) == (hevc, desat));
        ma.map(|(_, v)| v.dopadlo()).max().unwrap_or_default()
    };
    if v.len() == UKAZKY.len() {
        Skuska { h264: druh(false, false), hevc: druh(true, false), hevc_desat: druh(true, true) }
    } else {
        Skuska::default()
    }
}

/// Porovná snímky v poradí zobrazenia s tým, čo má vyjsť.
pub fn porovnaj(prislo: &[Odtlacok], ma: &[Odtlacok]) -> Vysledok {
    let zle: Vec<usize> = (0..prislo.len().max(ma.len())).filter(|&i| prislo.get(i) != ma.get(i)).collect();
    let Some(&prva) = zle.first() else { return Vysledok::Zhodne { snimok: ma.len() } };
    let dvojica = prislo.get(prva).zip(ma.get(prva));
    Vysledok::Nezhodne {
        prva: prva + 1,
        zlych: zle.len(),
        ma_byt: ma.len(),
        prislo: prislo.len(),
        zly_jas: dvojica.is_some_and(|(a, b)| a.jas != b.jas),
        zla_farba: dvojica.is_some_and(|(a, b)| a.farba != b.farba),
        priemer: dvojica.map(|(a, b)| (a.priemer, b.priemer)),
    }
}

impl fmt::Display for Vysledok {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Zhodne { snimok } => write!(f, "v poriadku, {snimok} snímok presne"),
            Self::Nevie(e) => write!(f, "karta to nevie ({e})"),
            Self::Chyba(e) => write!(f, "CHYBA: {e}"),
            Self::Nezhodne { prva, zlych, ma_byt, prislo, zly_jas, zla_farba, priemer } => {
                write!(f, "NESEDÍ: {zlych} z {ma_byt} snímok, prvá {prva}.")?;
                if prislo != ma_byt {
                    write!(f, ", prišlo ich {prislo}")?;
                }
                if let Some((je, ma)) = priemer {
                    let jas = if *zly_jas { "zlý" } else { "dobrý" };
                    let farba = if *zla_farba { "zlá" } else { "dobrá" };
                    write!(f, "; jas {jas} (priemer {je}, má byť {ma}), farba {farba}")?;
                }
                Ok(())
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod skusky {
    use super::*;
    use crate::dekodovanie::Dekodovac;
    use crate::karta_vie::KartaVie;
    use crate::softver::SoftverH264;

    #[test]
    fn ukazky_su_cele() {
        for u in &UKAZKY {
            let (p, o) = (u.pakety(), u.odtlacky());
            assert_eq!((p.len(), o.len()), (30, 30), "{}", u.meno);
            assert_eq!(p.iter().map(|p| p.len()).sum::<usize>(), u.tok.len(), "{}: nič nechýba", u.meno);
            assert!(o.windows(2).all(|d| d[0].jas != d[1].jas), "{}: obraz sa hýbe", u.meno);
        }
        assert!(UKAZKY.iter().any(|u| u.desat));
    }

    #[test]
    fn staci_jedna_zla_ukazka() {
        let dobre = vec![Vysledok::Zhodne { snimok: 30 }; UKAZKY.len()];
        assert_eq!(zhrn(&dobre).vie(), KartaVie::VSETKO);
        assert_eq!(zhrn(&[]), Skuska::default());
        let bez = |i: usize| {
            let mut v = dobre.clone();
            v[i] = Vysledok::Nevie("skúška".into());
            zhrn(&v).vie()
        };
        assert_eq!(bez(2), KartaVie { h264: false, ..KartaVie::VSETKO });
        assert_eq!(bez(6), KartaVie { h264: true, ..KartaVie::default() });
        assert_eq!(bez(9), KartaVie { hevc_desat: false, ..KartaVie::VSETKO });
        // jedna ukážka zlyhá a inú karta nevie: platí to horšie
        let mut v = dobre;
        (v[0], v[1]) = (Vysledok::Chyba("skúška".into()), Vysledok::Nevie("skúška".into()));
        assert_eq!(zhrn(&v).h264, Dopadlo::Zlyhala);
    }

    /// Vlastný softvérový dekodér H.264 musí dať snímky, ktorých odtlačky spravil nezávislý dekodér.
    #[test]
    fn vlastny_dekoder_h264_sedi() {
        for u in UKAZKY.iter().filter(|u| !u.hevc) {
            let mut d = SoftverH264::default();
            let mut prislo = Vec::new();
            let mut von = Vec::new();
            let pakety = u.pakety();
            for i in 0..=pakety.len() {
                match pakety.get(i) {
                    Some(p) => d.paket(p, i as u64, false, &mut von).unwrap(),
                    None => d.koniec(&mut von).unwrap(),
                }
                prislo.extend(von.drain(..).map(|(_, s)| {
                    let r = |data| Rovina { data, krok: s.krok() };
                    let rozmer = (s.sirka as usize, s.vyska as usize);
                    let prekladane = u.meno.contains("prekladaný") || u.meno.contains("TV");
                    assert_eq!(s.polia.is_some(), prekladane, "{}", u.meno);
                    Odtlacok::novy(r(s.jas()), r(s.farba()), rozmer, false).unwrap()
                }));
            }
            assert_eq!(porovnaj(&prislo, &u.odtlacky()), Vysledok::Zhodne { snimok: 30 }, "{}", u.meno);
        }
    }

    #[test]
    fn nezhoda_povie_kde() {
        let ma = UKAZKY[0].odtlacky();
        let mut je = ma.clone();
        je[4].farba = String::new();
        je[7].jas = String::new();
        let v = porovnaj(&je, &ma);
        assert!(v.to_string().starts_with("NESEDÍ: 2 z 30 snímok, prvá 5.; jas dobrý"), "{v}");
        assert!(v.to_string().ends_with("farba zlá"), "{v}");
        je.truncate(4);
        assert_eq!(porovnaj(&je, &ma).to_string(), "NESEDÍ: 26 z 30 snímok, prvá 5., prišlo ich 4");
        // kratšia pamäť nespôsobí pád
        let r = Rovina { data: &[0; 10], krok: 4 };
        assert_eq!(Odtlacok::novy(r, r, (4, 4), false), None);
    }
}
