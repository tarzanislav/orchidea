//! Hlavičky Vorbis (Vorbis I, časť 4): základné údaje a nastavenie, ktoré si nesie každý súbor.

use super::bity::{Bity, ilog};
use super::kniha::Kniha;
use super::podlaha::Podlaha;
use super::zle;
use super::zvysok::Zvysok;
use orchidea_jadro::{Chyba, Vysledok};

/// Viac kanálov nemá v norme určené poradie.
const NAJVIAC_KANALOV: usize = 8;
/// Najviac položiek a čísel vo všetkých knihách spolu, aby pokazený súbor nevzal priveľa pamäte.
const NAJVIAC_POLOZIEK: usize = 1 << 19;
const NAJVIAC_CISEL: usize = 1 << 21;

/// Prvá hlavička.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zaklad {
    pub kanalov: usize,
    pub frekvencia: u32,
    /// dĺžka krátkeho a dlhého bloku
    pub bloky: [usize; 2],
}

/// Časť mapovania: skupina kanálov s jednou podlahou a zvyškom.
#[derive(Debug, Clone, Copy)]
pub(super) struct Skupina {
    pub podlaha: usize,
    pub zvysok: usize,
}

#[derive(Debug, Clone)]
pub(super) struct Mapovanie {
    /// dvojice (veľkosť, uhol) v poradí toku
    pub dvojice: Vec<(usize, usize)>,
    /// skupina každého kanála
    pub kanaly: Vec<usize>,
    pub skupiny: Vec<Skupina>,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Rezim {
    pub dlhy: bool,
    pub mapovanie: usize,
}

/// Tretia hlavička.
#[derive(Debug, Clone)]
pub(super) struct Nastavenie {
    pub knihy: Vec<Kniha>,
    pub podlahy: Vec<Podlaha>,
    pub zvysky: Vec<Zvysok>,
    pub mapovania: Vec<Mapovanie>,
    pub rezimy: Vec<Rezim>,
}

impl Zaklad {
    pub fn z_paketu(d: &[u8]) -> Vysledok<Zaklad> {
        let telo = d.strip_prefix(b"\x01vorbis").filter(|t| t.len() >= 23);
        let telo = telo.ok_or_else(|| zle("prvá hlavička"))?;
        let cislo = |i: usize| u32::from_le_bytes([telo[i], telo[i + 1], telo[i + 2], telo[i + 3]]);
        let (kanalov, frekvencia) = (usize::from(telo[4]), cislo(5));
        let bloky = [telo[21] & 15, telo[21] >> 4];
        let dobre = (6..=13).contains(&bloky[0]) && (bloky[0]..=13).contains(&bloky[1]);
        if cislo(0) != 0 || kanalov == 0 || frekvencia == 0 || !dobre || telo[22] & 1 == 0 {
            return Err(zle("prvá hlavička"));
        }
        if kanalov > NAJVIAC_KANALOV {
            return Err(Chyba::MimoRozsahu(format!("Vorbis: {kanalov} kanálov")));
        }
        Ok(Zaklad { kanalov, frekvencia, bloky: bloky.map(|b| 1 << b) })
    }
}

impl Nastavenie {
    pub fn z_paketu(d: &[u8], z: &Zaklad) -> Vysledok<Nastavenie> {
        let telo = d.strip_prefix(b"\x05vorbis").ok_or_else(|| zle("tretia hlavička"))?;
        let mut b = Bity::nove(telo);
        let koniec = || zle("tretia hlavička je krátka");
        let mut knihy = Vec::new();
        let (mut poloziek, mut cisel) = (0, 0);
        for _ in 0..b.cislo(8).ok_or_else(koniec)? + 1 {
            let k = Kniha::citaj(&mut b, NAJVIAC_POLOZIEK - poloziek, NAJVIAC_CISEL - cisel)?;
            poloziek += k.poloziek;
            cisel += k.cisel();
            knihy.push(k);
        }
        // zástupné hodnoty bez významu, musia byť nulové
        for _ in 0..b.citaj(6).ok_or_else(koniec)? + 1 {
            if b.citaj(16) != Some(0) {
                return Err(zle("tretia hlavička"));
            }
        }
        let podlah = b.citaj(6).ok_or_else(koniec)? + 1;
        let podlahy = (0..podlah)
            .map(|_| Podlaha::citaj(&mut b, &knihy, z.frekvencia, z.bloky))
            .collect::<Vysledok<Vec<_>>>()?;
        let zvyskov = b.citaj(6).ok_or_else(koniec)? + 1;
        let zvysky = (0..zvyskov).map(|_| Zvysok::citaj(&mut b, &knihy)).collect::<Vysledok<Vec<_>>>()?;
        let mapovani = b.citaj(6).ok_or_else(koniec)? + 1;
        let mapovania = (0..mapovani)
            .map(|_| Mapovanie::citaj(&mut b, z.kanalov, podlahy.len(), zvysky.len()))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| zle("mapovanie"))?;
        let rezimov = b.citaj(6).ok_or_else(koniec)? + 1;
        let rezimy = (0..rezimov).map(|_| Rezim::citaj(&mut b, mapovania.len())).collect::<Option<Vec<_>>>();
        match (rezimy, b.bit()) {
            (Some(rezimy), Some(true)) => Ok(Nastavenie { knihy, podlahy, zvysky, mapovania, rezimy }),
            _ => Err(zle("režimy")),
        }
    }

    /// Režim zvukového paketu a čítač za ním; `None` = paket nenesie zvuk.
    pub fn rezim<'a>(&self, paket: &'a [u8]) -> Option<(Rezim, Bity<'a>)> {
        let mut b = Bity::nove(paket);
        if b.bit()? {
            return None;
        }
        let r = *self.rezimy.get(b.cislo(ilog(self.rezimy.len() - 1))?)?;
        Some((r, b))
    }
}

impl Mapovanie {
    fn citaj(b: &mut Bity, kanalov: usize, podlah: usize, zvyskov: usize) -> Option<Self> {
        if b.citaj(16)? != 0 {
            return None;
        }
        let skupin = if b.bit()? { b.cislo(4)? + 1 } else { 1 };
        let dvojic = if b.bit()? { b.cislo(8)? + 1 } else { 0 };
        let bitov = ilog(kanalov - 1);
        let mut dvojice = Vec::new();
        for _ in 0..dvojic {
            let (m, a) = (b.cislo(bitov)?, b.cislo(bitov)?);
            if m == a || m >= kanalov || a >= kanalov {
                return None;
            }
            dvojice.push((m, a));
        }
        if b.citaj(2)? != 0 {
            return None;
        }
        let mut kanaly = vec![0; kanalov];
        if skupin > 1 {
            for k in &mut kanaly {
                *k = b.cislo(4).filter(|s| *s < skupin)?;
            }
        }
        let mut skupiny = Vec::new();
        for _ in 0..skupin {
            b.citaj(8)?;
            let podlaha = b.cislo(8).filter(|p| *p < podlah)?;
            skupiny.push(Skupina { podlaha, zvysok: b.cislo(8).filter(|z| *z < zvyskov)? });
        }
        Some(Self { dvojice, kanaly, skupiny })
    }
}

impl Rezim {
    fn citaj(b: &mut Bity, mapovani: usize) -> Option<Self> {
        let dlhy = b.bit()?;
        if b.citaj(32)? != 0 {
            return None;
        }
        Some(Self { dlhy, mapovanie: b.cislo(8).filter(|m| *m < mapovani)? })
    }
}

/// Tri hlavičky v jednom bloku, ako ich nesie Matroska: počet − 1, dĺžky prvých dvoch po 255, údaje.
pub fn zabal(hlavicky: [&[u8]; 3]) -> Vec<u8> {
    let mut v = vec![2];
    for h in &hlavicky[..2] {
        v.resize(v.len() + h.len() / 255, 255);
        v.push((h.len() % 255) as u8);
    }
    hlavicky.iter().for_each(|h| v.extend_from_slice(h));
    v
}

pub fn rozbal(d: &[u8]) -> Option<[&[u8]; 3]> {
    let (&2, mut zvysok) = d.split_first()? else { return None };
    let mut dlzky = [0usize; 2];
    for dlzka in &mut dlzky {
        loop {
            let (&x, dalej) = zvysok.split_first()?;
            zvysok = dalej;
            *dlzka += usize::from(x);
            if x < 255 {
                break;
            }
        }
    }
    let (prva, zvysok) = zvysok.split_at_checked(dlzky[0])?;
    let (druha, tretia) = zvysok.split_at_checked(dlzky[1])?;
    Some([prva, druha, tretia])
}

/// Dĺžky blokov paketov: čítačka súboru z nich počíta čas bez dekódovania.
#[derive(Debug, Clone)]
pub struct Dlzky {
    bloky: [usize; 2],
    dlhe: Vec<bool>,
}

impl Dlzky {
    pub fn z_konfiguracie(k: &[u8]) -> Option<Dlzky> {
        let [prva, _, tretia] = rozbal(k)?;
        let z = Zaklad::z_paketu(prva).ok()?;
        let n = Nastavenie::z_paketu(tretia, &z).ok()?;
        Some(Dlzky { bloky: z.bloky, dlhe: n.rezimy.iter().map(|r| r.dlhy).collect() })
    }

    /// Dĺžka bloku paketu; z dvoch susedných blokov vyjde štvrtina ich súčtu vzoriek.
    pub fn blok(&self, paket: &[u8]) -> Option<usize> {
        let mut b = Bity::nove(paket);
        if b.bit()? {
            return None;
        }
        self.dlhe.get(b.cislo(ilog(self.dlhe.len() - 1))?).map(|d| self.bloky[usize::from(*d)])
    }

    pub fn najdlhsi(&self) -> usize {
        self.bloky[1]
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn balenie_troch_hlaviciek() {
        let (a, b, c) = (vec![1; 30], vec![2; 510], vec![3; 7]);
        let v = zabal([&a, &b, &c]);
        assert_eq!(v[..5], [2, 30, 255, 255, 0]);
        assert_eq!(rozbal(&v), Some([&a[..], &b[..], &c[..]]));
        assert!(rozbal(&v[..100]).is_none() && rozbal(&[]).is_none() && rozbal(&[1, 0, 0]).is_none());
    }

    #[test]
    fn prva_hlavicka() {
        let mut h = b"\x01vorbis\0\0\0\0\x02\x44\xAC\0\0".to_vec();
        h.extend([0; 12]);
        h.extend([0xB8, 1]);
        let z = Zaklad::z_paketu(&h).unwrap();
        assert_eq!(z, Zaklad { kanalov: 2, frekvencia: 44_100, bloky: [256, 2048] });
        for (i, x) in [(7, 1), (11, 0), (11, 9), (28, 0x8B), (28, 0xE8), (28, 0x85), (29, 0)] {
            let mut zla = h.clone();
            zla[i] = x;
            assert!(Zaklad::z_paketu(&zla).is_err(), "bajt {i} = {x}");
        }
    }
}
