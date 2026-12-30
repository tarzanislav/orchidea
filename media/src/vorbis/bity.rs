//! Čítanie bitov Vorbis (Vorbis I, 2.1): od najnižšieho bitu bajtu. Koniec paketu je bežná vec, preto `Option`.

#[derive(Debug, Clone)]
pub(super) struct Bity<'a> {
    d: &'a [u8],
    poz: usize,
}

impl<'a> Bity<'a> {
    pub fn nove(d: &'a [u8]) -> Self {
        Self { d, poz: 0 }
    }

    /// Najbližších 32 bitov, prvý je najnižší; za koncom nuly.
    #[inline]
    pub fn pozri(&self) -> u32 {
        let i = self.poz >> 3;
        let slovo = match self.d.get(i..i + 8).and_then(|x| <[u8; 8]>::try_from(x).ok()) {
            Some(x) => u64::from_le_bytes(x),
            None => {
                let mut x = [0; 8];
                let zvysok = self.d.get(i..).unwrap_or_default();
                x[..zvysok.len()].copy_from_slice(zvysok);
                u64::from_le_bytes(x)
            }
        };
        (slovo >> (self.poz & 7)) as u32
    }

    /// `None` = toľko bitov už v pakete nie je.
    #[inline]
    pub fn posun(&mut self, n: u32) -> Option<()> {
        self.poz += n as usize;
        (self.poz <= self.d.len() * 8).then_some(())
    }

    /// `n` bitov (0 až 32).
    #[inline]
    pub fn citaj(&mut self, n: u32) -> Option<u32> {
        let v = (u64::from(self.pozri()) & ((1 << n) - 1)) as u32;
        self.posun(n)?;
        Some(v)
    }

    pub fn bit(&mut self) -> Option<bool> {
        Some(self.citaj(1)? == 1)
    }

    /// Číslo použité ako index.
    pub fn cislo(&mut self, n: u32) -> Option<usize> {
        self.citaj(n).map(|x| x as usize)
    }
}

/// Počet bitov potrebných na zápis `x` (Vorbis I, 9.2.1).
pub(super) fn ilog(x: usize) -> u32 {
    usize::BITS - x.leading_zeros()
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn od_najnizsieho_bitu() {
        let mut b = Bity::nove(&[0b1010_0110, 0xF0, 0x01]);
        assert_eq!((b.citaj(3), b.bit(), b.citaj(0)), (Some(0b110), Some(false), Some(0)));
        assert_eq!(b.citaj(12), Some(0xF0A));
        assert_eq!((b.pozri(), b.citaj(8), b.citaj(1)), (1, Some(1), None));
        assert_eq!([0, 1, 2, 3, 4, 7].map(ilog), [0, 1, 2, 2, 3, 3]);
    }
}
