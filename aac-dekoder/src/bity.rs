//! Čítačka bitov (najvyšší bit bajtu prvý – ISO/IEC 14496-3 „bslbf/uimsbf“) s kontrolou konca: čítanie za koncom
//! vráti chybu, nie nuly – poškodený tok tak skončí chybou rámca, nie tichým nesprávnym zvukom.

use orchidea_jadro::{Chyba, Vysledok};

/// Čítačka bitov nad bajtmi.
#[derive(Debug, Clone)]
pub struct Bity<'a> {
    d: &'a [u8],
    /// poloha v bitoch od začiatku
    p: usize,
}

impl<'a> Bity<'a> {
    pub fn nove(d: &'a [u8]) -> Bity<'a> {
        Bity { d, p: 0 }
    }

    /// Poloha v bitoch.
    pub fn poloha(&self) -> usize {
        self.p
    }

    /// Zostáva bitov.
    pub fn zostava(&self) -> usize {
        (self.d.len() * 8).saturating_sub(self.p)
    }

    fn koniec(&self) -> Chyba {
        Chyba::PoskodeneData(format!("AAC: koniec údajov na bite {}", self.p))
    }

    /// `n` bitov (0–32) ako číslo bez znamienka.
    pub fn citaj(&mut self, n: u32) -> Vysledok<u32> {
        debug_assert!(n <= 32);
        if n == 0 {
            return Ok(0);
        }
        if self.zostava() < n as usize {
            return Err(self.koniec());
        }
        // H128: jedno načítanie najviac 8 bajtov namiesto slučky po bajtoch (n ≤ 32, posun v bajte ≤ 7 → stačí
        // 5 bajtov; za koncom údajov nuly, ktoré sa pri zostava() ≥ n nepoužijú)
        let v = (self.slovo() << (self.p % 8)) >> (64 - n);
        self.p += n as usize;
        Ok(v as u32)
    }

    /// Najviac 8 bajtov od bajtu s polohou `p` ako číslo (bajty za koncom údajov sú nuly).
    #[inline]
    fn slovo(&self) -> u64 {
        let bajt = self.p / 8;
        let mut w = [0u8; 8];
        if let Some(zvysok) = self.d.get(bajt..) {
            let k = zvysok.len().min(8);
            w[..k].copy_from_slice(&zvysok[..k]);
        }
        u64::from_be_bytes(w)
    }

    /// H128: najbližších 32 bitov bez posunu, ak ich toľko ostáva (rýchla cesta Huffmanových stromov – najdlhšie
    /// kódové slovo AAC má 19 bitov); inak `None`.
    #[inline]
    pub(crate) fn pozri32(&self) -> Option<u32> {
        (self.zostava() >= 32).then(|| ((self.slovo() << (self.p % 8)) >> 32) as u32)
    }

    /// H128: posun o `n` bitov, ktoré volajúci už overil cez [`Bity::pozri32`] (`n` ≤ 32).
    #[inline]
    pub(crate) fn posun_overeny(&mut self, n: usize) {
        debug_assert!(n <= 32 && n <= self.zostava());
        self.p += n;
    }

    /// Jeden bit ako `bool`.
    pub fn bit(&mut self) -> Vysledok<bool> {
        Ok(self.citaj(1)? == 1)
    }

    /// Pozrie `n` bitov bez posunu.
    pub fn pozri(&self, n: u32) -> Vysledok<u32> {
        self.clone().citaj(n)
    }

    /// Preskočí `n` bitov.
    pub fn preskoc(&mut self, n: usize) -> Vysledok<()> {
        if self.zostava() < n {
            return Err(self.koniec());
        }
        self.p += n;
        Ok(())
    }

    /// Zarovná na začiatok bajtu (`byte_alignment()`).
    pub fn zarovnaj(&mut self) {
        self.p = self.p.div_ceil(8) * 8;
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn citanie_cez_hranice_bajtov() {
        let d = [0b1010_1100, 0b0101_0011, 0xFF, 0x00, 0x12, 0x34, 0x56, 0x78, 0x9A];
        let mut b = Bity::nove(&d);
        assert_eq!(b.citaj(3).unwrap(), 0b101);
        assert_eq!(b.citaj(7).unwrap(), 0b011_0001);
        assert_eq!(b.pozri(6).unwrap(), 0b01_0011);
        assert!(!b.bit().unwrap());
        b.zarovnaj();
        assert_eq!(b.poloha(), 16);
        assert_eq!(b.citaj(32).unwrap(), 0xFF00_1234);
        assert_eq!(b.citaj(0).unwrap(), 0);
        b.preskoc(4).unwrap();
        assert_eq!(b.citaj(12).unwrap(), 0x678);
        assert_eq!(b.zostava(), 8);
        assert!(b.citaj(9).is_err(), "za koncom chyba, nie nuly");
        assert_eq!(b.citaj(8).unwrap(), 0x9A);
        assert!(b.bit().is_err());
    }

    /// H128: čítanie jedným načítaním slova = pôvodné čítanie po bitoch (aj chyba za koncom, `pozri32`).
    #[test]
    fn citanie_slovom_ako_po_bitoch() {
        fn po_bitoch(d: &[u8], p: &mut usize, n: u32) -> Option<u32> {
            if d.len() * 8 < *p + n as usize {
                return None;
            }
            let mut v = 0u32;
            for _ in 0..n {
                v = (v << 1) | ((d[*p / 8] >> (7 - *p % 8)) & 1) as u32;
                *p += 1;
            }
            Some(v)
        }
        let mut x = 0x2545_f491u32;
        let mut nahodne = || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x
        };
        for dlzka in 0..20usize {
            let d: Vec<u8> = (0..dlzka).map(|_| nahodne() as u8).collect();
            for _ in 0..40 {
                let mut b = Bity::nove(&d);
                let mut p = 0usize;
                loop {
                    let n = nahodne() % 33;
                    let mut q = p;
                    let cakane32 = po_bitoch(&d, &mut q, 32);
                    assert_eq!(b.pozri32(), cakane32, "dĺžka {dlzka}, poloha {p}");
                    match po_bitoch(&d, &mut p, n) {
                        Some(v) => assert_eq!(b.citaj(n).unwrap(), v, "dĺžka {dlzka}, n = {n}"),
                        None => {
                            assert!(b.citaj(n).is_err());
                            break;
                        }
                    }
                    assert_eq!(b.poloha(), p);
                }
            }
        }
    }
}
