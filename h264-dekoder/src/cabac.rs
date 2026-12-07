//! Aritmetické dekódovanie CABAC (9.3.1.2, 9.3.3.2): inicializácia kontextov (9.3.1.1), DecodeDecision,
//! DecodeBypass, DecodeTerminate a obnova (RenormD).
//!
//! Tabuľky rangeTabLPS (tab. 9-44) a transIdxLPS (tab. 9-45) sú prepísané z normy a 6. 12. strojovo porovnané
//! s výpisom normy (ručný postup h264-zdroje, strany 302–303) – zhodné; potvrdzuje ich aj bitová zhoda v CI. Hodnoty m, n pre inicializáciu
//! kontextov (tab. 9-12 až 9-33) sú v module [`crate::cabac_init`].

use orchidea_jadro::{Chyba, Vysledok};

/// rangeTabLPS[pStateIdx][qCodIRangeIdx] (tab. 9-44).
const RANGE_LPS: [[u8; 4]; 64] = [
    [128, 176, 208, 240],
    [128, 167, 197, 227],
    [128, 158, 187, 216],
    [123, 150, 178, 205],
    [116, 142, 169, 195],
    [111, 135, 160, 185],
    [105, 128, 152, 175],
    [100, 122, 144, 166],
    [95, 116, 137, 158],
    [90, 110, 130, 150],
    [85, 104, 123, 142],
    [81, 99, 117, 135],
    [77, 94, 111, 128],
    [73, 89, 105, 122],
    [69, 85, 100, 116],
    [66, 80, 95, 110],
    [62, 76, 90, 104],
    [59, 72, 86, 99],
    [56, 69, 81, 94],
    [53, 65, 77, 89],
    [51, 62, 73, 85],
    [48, 59, 69, 80],
    [46, 56, 66, 76],
    [43, 53, 63, 72],
    [41, 50, 59, 69],
    [39, 48, 56, 65],
    [37, 45, 54, 62],
    [35, 43, 51, 59],
    [33, 41, 48, 56],
    [32, 39, 46, 53],
    [30, 37, 43, 50],
    [29, 35, 41, 48],
    [27, 33, 39, 45],
    [26, 31, 37, 43],
    [24, 30, 35, 41],
    [23, 28, 33, 39],
    [22, 27, 32, 37],
    [21, 26, 30, 35],
    [20, 24, 29, 33],
    [19, 23, 27, 31],
    [18, 22, 26, 30],
    [17, 21, 25, 28],
    [16, 20, 23, 27],
    [15, 19, 22, 25],
    [14, 18, 21, 24],
    [14, 17, 20, 23],
    [13, 16, 19, 22],
    [12, 15, 18, 21],
    [12, 14, 17, 20],
    [11, 14, 16, 19],
    [11, 13, 15, 18],
    [10, 12, 15, 17],
    [10, 12, 14, 16],
    [9, 11, 13, 15],
    [9, 11, 12, 14],
    [8, 10, 12, 14],
    [8, 9, 11, 13],
    [7, 9, 11, 12],
    [7, 9, 10, 12],
    [7, 8, 10, 11],
    [6, 8, 9, 11],
    [6, 7, 9, 10],
    [6, 7, 8, 9],
    [2, 2, 2, 2],
];

/// transIdxLPS[pStateIdx] (tab. 9-45); transIdxMPS = min(pStateIdx + 1, 62).
const TRANS_LPS: [u8; 64] = [
    0, 0, 1, 2, 2, 4, 4, 5, 6, 7, 8, 9, 9, 11, 11, 12, 13, 13, 15, 15, 16, 16, 18, 18, 19, 19, 21, 21, 22,
    22, 23, 24, 24, 25, 26, 26, 27, 27, 28, 29, 29, 30, 30, 30, 31, 32, 32, 33, 33, 33, 34, 34, 35, 35, 35,
    36, 36, 36, 37, 37, 37, 38, 38, 63,
];

/// Počet kontextov (ctxIdx 0 … 1023).
pub const POCET_KONTEXTOV: usize = 1024;

/// Stav kontextu: (pStateIdx << 1) | valMPS.
pub type Kontext = u8;

/// Inicializácia kontextu z (m, n) a SliceQPY (9-5): preCtxState → pStateIdx, valMPS.
pub fn inicializuj(m: i32, n: i32, qp: i32) -> Kontext {
    let pre = (((m * qp.clamp(0, 51)) >> 4) + n).clamp(1, 126);
    if pre <= 63 { ((63 - pre) << 1) as u8 } else { (((pre - 64) << 1) | 1) as u8 }
}

/// Aritmetický dekodér nad dátami rezu (RBSP od zarovnanej polohy slice_data).
#[derive(Debug)]
pub struct Cabac<'a> {
    data: &'a [u8],
    /// poloha nasledujúceho bitu
    poz: usize,
    rozsah: u32,
    posun: u32,
}

impl<'a> Cabac<'a> {
    /// Inicializácia dekodéra (9.3.1.2) od bitu `poz` (zarovnaný na bajt).
    pub fn novy(data: &'a [u8], poz: usize) -> Vysledok<Cabac<'a>> {
        let mut c = Cabac { data, poz, rozsah: 510, posun: 0 };
        c.posun = c.bity(9);
        if c.posun >= 510 {
            return Err(Chyba::PoskodeneData("H.264: CABAC – codIOffset 510 alebo 511".into()));
        }
        Ok(c)
    }

    #[inline]
    fn bit(&mut self) -> u32 {
        // za koncom dát nuly (poškodený tok skončí neskôr chybou syntaxe alebo koncom rezu)
        let b = self.data.get(self.poz / 8).map_or(0, |&b| u32::from(b >> (7 - self.poz % 8)) & 1);
        self.poz += 1;
        b
    }

    fn bity(&mut self, n: u32) -> u32 {
        (0..n).fold(0, |v, _| (v << 1) | self.bit())
    }

    /// Prečítané za koncom dát (poškodený tok)?
    pub fn za_koncom(&self) -> bool {
        self.poz > self.data.len() * 8 + 16
    }

    /// Poloha nasledujúceho bitu (pre I_PCM po pcm_flag).
    pub fn pozicia(&self) -> usize {
        self.poz
    }

    /// DecodeDecision (9.3.3.2.1).
    #[inline]
    pub fn rozhodnutie(&mut self, k: &mut Kontext) -> bool {
        let (stav, mps) = (usize::from(*k >> 1), *k & 1);
        let lps = u32::from(RANGE_LPS[stav][((self.rozsah >> 6) & 3) as usize]);
        self.rozsah -= lps;
        let bin = if self.posun >= self.rozsah {
            self.posun -= self.rozsah;
            self.rozsah = lps;
            let novy_mps = if stav == 0 { 1 - mps } else { mps };
            *k = (TRANS_LPS[stav] << 1) | novy_mps;
            1 - mps
        } else {
            *k = ((stav as u8 + 1).min(62) << 1) | mps;
            mps
        };
        while self.rozsah < 256 {
            self.rozsah <<= 1;
            self.posun = (self.posun << 1) | self.bit();
        }
        bin == 1
    }

    /// DecodeBypass (9.3.3.2.3).
    #[inline]
    pub fn obchvat(&mut self) -> bool {
        self.posun = (self.posun << 1) | self.bit();
        if self.posun >= self.rozsah {
            self.posun -= self.rozsah;
            true
        } else {
            false
        }
    }

    /// DecodeTerminate (9.3.3.2.2) – end_of_slice_flag a pcm po mb_type I_PCM.
    pub fn koniec(&mut self) -> bool {
        self.rozsah -= 2;
        if self.posun >= self.rozsah {
            true
        } else {
            while self.rozsah < 256 {
                self.rozsah <<= 1;
                self.posun = (self.posun << 1) | self.bit();
            }
            false
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn tabulky() {
        // rangeTabLPS klesá so stavom a rastie s qCodIRangeIdx; transIdxLPS nikdy nezvyšuje stav (okrem 63)
        for s in 0..63 {
            assert!(RANGE_LPS[s].windows(2).all(|w| w[0] <= w[1]));
            assert!((0..4).all(|q| RANGE_LPS[s + 1][q] <= RANGE_LPS[s][q]));
            assert!(TRANS_LPS[s] as usize <= s);
        }
    }

    #[test]
    fn inicializacia() {
        // m = 0, n = 64 → preCtxState 64 → pStateIdx 0, valMPS 1; n = 63 → pStateIdx 0, valMPS 0
        assert_eq!(inicializuj(0, 64, 26), 1);
        assert_eq!(inicializuj(0, 63, 26), 0);
        assert_eq!(inicializuj(0, 1, 26), 62 << 1);
        assert_eq!(inicializuj(0, 126, 26), (62 << 1) | 1);
    }

    /// Obchvat s rozsahom 510 číta bity: offset 0 a nulové bity → samé nuly.
    #[test]
    fn obchvat_nuly() {
        let d = [0u8; 8];
        let mut c = Cabac::novy(&d, 0).unwrap();
        assert!((0..20).all(|_| !c.obchvat()));
    }
}
