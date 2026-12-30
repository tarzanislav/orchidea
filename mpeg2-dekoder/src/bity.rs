// SPDX-License-Identifier: Apache-2.0
//! Čítanie bitov od najvyššieho. Za koncom sú nuly; že sa čítalo priveľa, povie [`Bity::za_koncom`].

#[derive(Debug, Clone)]
pub struct Bity<'a> {
    d: &'a [u8],
    /// bitov od začiatku
    poz: usize,
}

impl<'a> Bity<'a> {
    pub fn nove(d: &'a [u8]) -> Self {
        Self { d, poz: 0 }
    }

    /// Najbližších `n` bitov (1 až 32) bez posunu.
    #[inline(always)]
    pub fn pozri(&self, n: u32) -> u32 {
        let i = self.poz >> 3;
        let slovo = match self.d.get(i..i + 8).and_then(|x| <[u8; 8]>::try_from(x).ok()) {
            Some(x) => u64::from_be_bytes(x),
            None => {
                let mut x = [0; 8];
                let zvysok = self.d.get(i..).unwrap_or_default();
                x[..zvysok.len()].copy_from_slice(zvysok);
                u64::from_be_bytes(x)
            }
        };
        (slovo << (self.poz & 7) >> (64 - n)) as u32
    }

    #[inline(always)]
    pub fn posun(&mut self, n: u32) {
        self.poz += n as usize;
    }

    #[inline(always)]
    pub fn citaj(&mut self, n: u32) -> u32 {
        let v = self.pozri(n);
        self.posun(n);
        v
    }

    #[inline(always)]
    pub fn bit(&mut self) -> bool {
        self.citaj(1) == 1
    }

    /// Číslo so znamienkom v doplnkovom kóde.
    pub fn so_znamienkom(&mut self, n: u32) -> i32 {
        (self.citaj(n) << (32 - n)).cast_signed() >> (32 - n)
    }

    /// Koľko bitov chýba po začiatok ďalšieho bajtu (1 až 8).
    pub fn do_bajtu(&self) -> u32 {
        8 - (self.poz & 7) as u32
    }

    /// Bitov od začiatku.
    pub fn poloha(&self) -> usize {
        self.poz
    }

    pub fn za_koncom(&self) -> bool {
        self.poz > self.d.len() * 8
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn citanie() {
        let mut b = Bity::nove(&[0b1010_0101, 0xff, 0x01]);
        assert_eq!((b.citaj(3), b.bit(), b.pozri(8)), (0b101, false, 0b0101_1111));
        b.posun(4);
        assert_eq!((b.so_znamienkom(8), b.za_koncom()), (-1, false));
        assert_eq!((b.pozri(32), b.citaj(8), b.za_koncom()), (0x0100_0000, 1, false));
        assert_eq!((b.citaj(32), b.za_koncom()), (0, true));
    }
}
