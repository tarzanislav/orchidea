//! Knihy kódov (Vorbis I, časť 3): Huffmanov strom z dĺžok a tabuľka vektorov.

use super::bity::{Bity, ilog};
use super::zle;
use orchidea_jadro::Vysledok;

/// Kódy do tejto dĺžky sa hľadajú priamo.
const PRIAMO: u32 = 10;

#[derive(Debug, Clone, Default)]
pub(super) struct Kniha {
    pub rozmer: usize,
    pub poloziek: usize,
    /// podľa najbližších bitov (dĺžka, položka); dĺžka 0 = dlhší kód alebo žiadny
    priamo: Vec<(u8, u32)>,
    /// dlhšie kódy zarovnané doľava, zoradené
    dlhe: Vec<(u32, u8, u32)>,
    /// vektory za sebou; prázdne = kniha dáva len čísla
    vektory: Vec<f32>,
}

/// 9.2.2: mantisa 21 bitov, exponent 10 bitov, znamienko.
fn cislo32(x: u32) -> f32 {
    let mantisa = f64::from(x & 0x1F_FFFF);
    let e = (x >> 21 & 0x3FF) as i32 - 788;
    let v = mantisa * f64::from_bits(((1023 + e) as u64) << 52);
    (if x >> 31 == 1 { -v } else { v }) as f32
}

/// 9.2.3: najväčšie `r`, pre ktoré `r^rozmer` nie je viac než `poloziek`.
fn hodnot_na_os(poloziek: usize, rozmer: usize) -> usize {
    let zmesti = |r: usize| {
        let mut v = 1usize;
        (0..rozmer).all(|_| {
            v = v.saturating_mul(r);
            v <= poloziek
        })
    };
    let (mut lo, mut hi) = (0, poloziek + 1);
    while hi - lo > 1 {
        let m = lo + (hi - lo) / 2;
        if zmesti(m) { lo = m } else { hi = m }
    }
    lo
}

/// Každá položka dostane najnižší voľný kód svojej dĺžky; zarovnané doľava. `None` = kódy sa nezmestia.
fn prirad_kody(dlzky: &[u8]) -> Option<Vec<u32>> {
    // voľné podstromy (kód, dĺžka)
    let mut volne = vec![(0u32, 0u32)];
    let mut kody = vec![0; dlzky.len()];
    for (kod, &d) in kody.iter_mut().zip(dlzky).filter(|(_, d)| **d > 0) {
        let d = u32::from(d);
        let vhodne = volne.iter().enumerate().filter(|(_, v)| v.1 <= d);
        let (i, _) = vhodne.min_by_key(|(_, v)| v.0)?;
        let (k, od) = volne.swap_remove(i);
        *kod = k;
        volne.extend((od + 1..=d).map(|j| (k | 1 << (32 - j), j)));
    }
    Some(kody)
}

impl Kniha {
    /// Najviac `poloziek` položiek a `cisel` čísel v tabuľke vektorov.
    pub fn citaj(b: &mut Bity, poloziek: usize, cisel: usize) -> Vysledok<Kniha> {
        Self::rozober(b, poloziek, cisel).ok_or_else(|| zle("kniha kódov"))
    }

    fn rozober(b: &mut Bity, najviac: usize, cisel: usize) -> Option<Kniha> {
        if b.citaj(24)? != 0x56_4342 {
            return None;
        }
        let (rozmer, poloziek) = (b.cislo(16)?, b.cislo(24).filter(|n| *n <= najviac)?);
        let dlzky = Self::dlzky(b, poloziek)?;
        let mut k = Kniha { rozmer, poloziek, ..Kniha::default() };
        k.postav(&dlzky)?;
        match b.citaj(4)? {
            0 => {}
            druh @ 1..=2 => k.vektory = Self::vektory(b, druh, [rozmer, poloziek, cisel])?,
            _ => return None,
        }
        Some(k)
    }

    /// Dĺžky kódov; 0 = položka sa nepoužíva.
    fn dlzky(b: &mut Bity, poloziek: usize) -> Option<Vec<u8>> {
        let mut v = Vec::new();
        if b.bit()? {
            let mut d = b.citaj(5)? as u8 + 1;
            while v.len() < poloziek {
                let n = b.cislo(ilog(poloziek - v.len()))?;
                if n > poloziek - v.len() || d > 32 {
                    return None;
                }
                v.resize(v.len() + n, d);
                d += 1;
            }
        } else {
            let riedke = b.bit()?;
            for _ in 0..poloziek {
                v.push(if riedke && !b.bit()? { 0 } else { b.citaj(5)? as u8 + 1 });
            }
        }
        Some(v)
    }

    fn postav(&mut self, dlzky: &[u8]) -> Option<()> {
        let kody = prirad_kody(dlzky)?;
        self.priamo = vec![(0, 0); 1 << PRIAMO];
        let pouzite = || dlzky.iter().enumerate().filter(|(_, d)| **d > 0);
        if let (1, Some((i, 1))) = (pouzite().count(), pouzite().next().map(|(i, d)| (i, *d))) {
            // jediná položka: číta sa jeden bit a na jeho hodnote nezáleží
            self.priamo.fill((1, i as u32));
            return Some(());
        }
        for (i, &d) in pouzite() {
            let n = u32::from(d);
            if n <= PRIAMO {
                // prvý prečítaný bit je najvyšší bit kódu
                let od = kody[i].reverse_bits() as usize;
                self.priamo[od..].iter_mut().step_by(1 << n).for_each(|z| *z = (d, i as u32));
            } else {
                self.dlhe.push((kody[i], d, i as u32));
            }
        }
        self.dlhe.sort_unstable();
        Some(())
    }

    fn vektory(b: &mut Bity, druh: u32, [rozmer, poloziek, najviac]: [usize; 3]) -> Option<Vec<f32>> {
        let (najmensia, krok) = (cislo32(b.citaj(32)?), cislo32(b.citaj(32)?));
        let bitov = b.citaj(4)? + 1;
        let postupne = b.bit()?;
        let hodnot = poloziek.checked_mul(rozmer).filter(|n| *n <= najviac && *n > 0)?;
        let na_os = hodnot_na_os(poloziek, rozmer);
        let cisla = (0..if druh == 1 { na_os } else { hodnot })
            .map(|_| b.citaj(bitov).map(|x| x as f32))
            .collect::<Option<Vec<_>>>()?;
        let mut v = Vec::with_capacity(hodnot);
        for i in 0..poloziek {
            let (mut posledna, mut zvysok) = (0.0, i);
            for j in 0..rozmer {
                let ktore = if druh == 1 { zvysok % na_os } else { i * rozmer + j };
                zvysok /= na_os.max(1);
                let x = cisla[ktore] * krok + najmensia + posledna;
                if postupne {
                    posledna = x;
                }
                v.push(x);
            }
        }
        Some(v)
    }

    pub fn cisel(&self) -> usize {
        self.vektory.len()
    }

    pub fn ma_vektory(&self) -> bool {
        !self.vektory.is_empty()
    }

    /// Ďalšia položka; `None` = koniec paketu alebo neplatný kód.
    #[inline]
    pub fn polozka(&self, b: &mut Bity) -> Option<usize> {
        let bity = b.pozri();
        let (d, i) = self.priamo[bity as usize & ((1 << PRIAMO) - 1)];
        if d > 0 {
            b.posun(d.into())?;
            return Some(i as usize);
        }
        let kod = bity.reverse_bits();
        let (k, d, i) = *self.dlhe[..self.dlhe.partition_point(|z| z.0 <= kod)].last()?;
        if (kod ^ k) >> (32 - u32::from(d)) != 0 {
            return None;
        }
        b.posun(d.into())?;
        Some(i as usize)
    }

    #[inline]
    pub fn vektor(&self, b: &mut Bity) -> Option<&[f32]> {
        let i = self.polozka(b)? * self.rozmer;
        self.vektory.get(i..i + self.rozmer)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn kody_podla_prikladu_normy() {
        // príklad z časti 3.2.1: dĺžky 2 4 4 4 4 2 3 3
        let k = prirad_kody(&[2, 4, 4, 4, 4, 2, 3, 3]).unwrap();
        let bity: Vec<u32> = k.iter().zip([2, 4, 4, 4, 4, 2, 3, 3]).map(|(k, d)| k >> (32 - d)).collect();
        assert_eq!(bity, [0b00, 0b0100, 0b0101, 0b0110, 0b0111, 0b10, 0b110, 0b111]);
        assert!(prirad_kody(&[1, 1, 1]).is_none());
        assert!(prirad_kody(&[0, 32, 32]).is_some());
    }

    #[test]
    fn dlhe_aj_kratke_kody() {
        // dĺžky 1, 2, … 19, 20, 20: každá položka má jedničky a na konci nulu
        let mut dlzky: Vec<u8> = (1..=20).collect();
        dlzky.push(20);
        let mut k = Kniha::default();
        k.postav(&dlzky).unwrap();
        for (i, d) in dlzky.iter().enumerate() {
            let bity = if i == 20 { u32::MAX } else { (1u32 << i) - 1 }.to_le_bytes();
            let mut b = Bity::nove(&bity);
            assert_eq!(k.polozka(&mut b), Some(i));
            assert_eq!(b.pozri(), u32::from_le_bytes(bity) >> d);
        }
        assert_eq!(k.polozka(&mut Bity::nove(&[0xFF])), None, "koniec uprostred kódu");
        // jediná položka
        let mut k = Kniha::default();
        k.postav(&[0, 1, 0]).unwrap();
        assert_eq!([0, 1].map(|x| k.polozka(&mut Bity::nove(&[x]))), [Some(1); 2]);
    }

    #[test]
    fn cisla() {
        assert_eq!(hodnot_na_os(81, 4), 3);
        assert_eq!((hodnot_na_os(80, 4), hodnot_na_os(5, 1), hodnot_na_os(0, 2)), (2, 5, 0));
        assert_eq!(cislo32(788 << 21 | 5), 5.0);
        assert_eq!(cislo32(1 << 31 | 786 << 21 | 6), -1.5);
    }
}
