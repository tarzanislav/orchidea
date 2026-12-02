//! Prevod farieb Y'CbCr → R'G'B' podľa odporúčaní ITU-R BT.601 a BT.709 v obmedzenom rozsahu (jas 16–235,
//! farebné rozdiely 16–240 pri 8 bitoch) – rovnaké vzorce v shaderi (OpenGL ES 2.0) aj v referenčnom výpočte
//! na procesore, ktorým sa shader overuje.
//!
//! Z koeficientov Kr, Kb (Kg = 1 − Kr − Kb):
//! R' = Y' + 2(1 − Kr)·Cr, G' = Y' − (2Kb(1 − Kb)/Kg)·Cb − (2Kr(1 − Kr)/Kg)·Cr, B' = Y' + 2(1 − Kb)·Cb,
//! kde Y' = (Y − 16)/219 a Cb, Cr = (C − 128)/224.

/// Odporúčanie ITU-R pre farby videa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Norma {
    /// SD (ITU-R BT.601): Kr = 0,299, Kb = 0,114.
    Bt601,
    /// HD (ITU-R BT.709): Kr = 0,2126, Kb = 0,0722.
    Bt709,
}

impl Norma {
    /// Keď tok farby neudáva: od 720 riadkov HD (BT.709), inak SD (BT.601) – bežná dohoda prehrávačov.
    pub fn podla_vysky(vyska: u32) -> Norma {
        if vyska >= 720 { Norma::Bt709 } else { Norma::Bt601 }
    }

    fn kr_kb(self) -> (f32, f32) {
        match self {
            Norma::Bt601 => (0.299, 0.114),
            Norma::Bt709 => (0.2126, 0.0722),
        }
    }

    /// Riadky matice pre R', G', B' – každý sa násobí vektorom (Y', Cb, Cr) (skalárny súčin v shaderi).
    pub fn riadky(self) -> [[f32; 3]; 3] {
        let (kr, kb) = self.kr_kb();
        let kg = 1.0 - kr - kb;
        [
            [1.0, 0.0, 2.0 * (1.0 - kr)],
            [1.0, -2.0 * kb * (1.0 - kb) / kg, -2.0 * kr * (1.0 - kr) / kg],
            [1.0, 2.0 * (1.0 - kb), 0.0],
        ]
    }
}

/// Posun a mierka jasu (16/255, 255/219) a farebných rozdielov (128/255, 255/224) pre hodnoty textúry 0–1.
pub const JAS_POSUN: f32 = 16.0 / 255.0;
pub const JAS_MIERKA: f32 = 255.0 / 219.0;
pub const FARBA_POSUN: f32 = 128.0 / 255.0;
pub const FARBA_MIERKA: f32 = 255.0 / 224.0;

/// Referenčný prevod jedného bodu (8 bitov) – rovnaký výpočet ako shader (overenie kreslenia v CI).
pub fn na_rgb(y: u8, cb: u8, cr: u8, n: Norma) -> [u8; 3] {
    let yy = (f32::from(y) / 255.0 - JAS_POSUN) * JAS_MIERKA;
    let b = (f32::from(cb) / 255.0 - FARBA_POSUN) * FARBA_MIERKA;
    let r = (f32::from(cr) / 255.0 - FARBA_POSUN) * FARBA_MIERKA;
    let m = n.riadky();
    let k = |i: usize| -> u8 {
        let v = m[i][0] * yy + m[i][1] * b + m[i][2] * r;
        (v.clamp(0.0, 1.0) * 255.0).round() as u8
    };
    [k(0), k(1), k(2)]
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn blizko(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
        a.iter().zip(b).all(|(&x, y)| (i32::from(x) - i32::from(y)).abs() <= tol)
    }

    #[test]
    fn cierna_biela_seda() {
        for n in [Norma::Bt601, Norma::Bt709] {
            assert_eq!(na_rgb(16, 128, 128, n), [0, 0, 0]);
            assert_eq!(na_rgb(235, 128, 128, n), [255, 255, 255]);
            assert!(blizko(na_rgb(126, 128, 128, n), [128, 128, 128], 1));
        }
    }

    #[test]
    fn zakladne_farby_podla_noriem() {
        // 100 % farebné pruhy v obmedzenom rozsahu (hodnoty z tabuliek odporúčaní, zaokrúhlené)
        assert!(
            blizko(na_rgb(63, 102, 240, Norma::Bt709), [255, 0, 0], 2),
            "{:?}",
            na_rgb(63, 102, 240, Norma::Bt709)
        );
        assert!(
            blizko(na_rgb(173, 42, 26, Norma::Bt709), [0, 255, 0], 2),
            "{:?}",
            na_rgb(173, 42, 26, Norma::Bt709)
        );
        assert!(
            blizko(na_rgb(32, 240, 118, Norma::Bt709), [0, 0, 255], 2),
            "{:?}",
            na_rgb(32, 240, 118, Norma::Bt709)
        );
        assert!(
            blizko(na_rgb(81, 90, 240, Norma::Bt601), [255, 0, 0], 2),
            "{:?}",
            na_rgb(81, 90, 240, Norma::Bt601)
        );
        assert!(
            blizko(na_rgb(41, 240, 110, Norma::Bt601), [0, 0, 255], 2),
            "{:?}",
            na_rgb(41, 240, 110, Norma::Bt601)
        );
    }

    #[test]
    fn norma_podla_vysky() {
        assert_eq!(Norma::podla_vysky(576), Norma::Bt601);
        assert_eq!(Norma::podla_vysky(720), Norma::Bt709);
        assert_eq!(Norma::podla_vysky(1080), Norma::Bt709);
    }
}
