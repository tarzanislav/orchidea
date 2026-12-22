//! Plocha okna: obrazovky TV sa kreslia v bodoch **1920 × 1080** (ako na televízore) v mierke podľa okna – výška
//! okna 1080 px = mierka 1, 4K 2, okno 1280 × 720 px 2/3. Iný pomer strán ako 16 : 9 = pruhy okolo vo farbe okolia
//! témy (širšia plocha ako na TV – H130 `sirka_plochy` – je ďalší krok). Myš sa prepočíta z obrazových bodov okna
//! do bodov obrazovky.

/// Šírka a výška návrhu obrazoviek TV v bodoch.
pub const SIRKA_BODOV: f32 = 1920.0;
pub const VYSKA_BODOV: f32 = 1080.0;
/// Najmenšia mierka (veľmi malé okno – písmo by bolo nečitateľné, ďalej sa už nezmenšuje).
const NAJMENSIA_MIERKA: f32 = 0.25;

/// Rozmer okna (obrazové body plochy okna, bez rámu).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plocha {
    pub sirka: usize,
    pub vyska: usize,
}

impl Plocha {
    pub fn nova(sirka: usize, vyska: usize) -> Plocha {
        Plocha { sirka: sirka.max(1), vyska: vyska.max(1) }
    }

    /// Mierka kreslenia obrazoviek (obrazových bodov na bod).
    pub fn mierka(&self) -> f32 {
        (self.sirka as f32 / SIRKA_BODOV).min(self.vyska as f32 / VYSKA_BODOV).max(NAJMENSIA_MIERKA)
    }

    /// Rozmer obrazu obrazovky v obrazových bodoch (ako `Kreslic::novy(1920, 1080, mierka)`).
    pub fn obraz(&self) -> (usize, usize) {
        let m = self.mierka();
        ((SIRKA_BODOV * m).round() as usize, (VYSKA_BODOV * m).round() as usize)
    }

    /// Ľavý horný roh obrazu v okne (pruhy po stranách alebo hore a dole); obraz väčší ako okno = 0.
    pub fn posun(&self) -> (usize, usize) {
        let (w, h) = self.obraz();
        (self.sirka.saturating_sub(w) / 2, self.vyska.saturating_sub(h) / 2)
    }

    /// Bod okna (obrazové body) → bod obrazovky (1920 × 1080).
    pub fn na_body(&self, x: f32, y: f32) -> (f32, f32) {
        let (px, py) = self.posun();
        let m = self.mierka();
        ((x - px as f32) / m, (y - py as f32) / m)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn mierka_a_posun() {
        let p = Plocha::nova(1920, 1080);
        assert_eq!((p.mierka(), p.obraz(), p.posun()), (1.0, (1920, 1080), (0, 0)));
        let p = Plocha::nova(1280, 800);
        assert!((p.mierka() - 2.0 / 3.0).abs() < 1e-6);
        assert_eq!(p.obraz(), (1280, 720));
        assert_eq!(p.posun(), (0, 40));
        assert_eq!(p.na_body(640.0, 400.0), (960.0, 540.0));
        let p = Plocha::nova(3840, 1600);
        assert_eq!(p.obraz(), (2844, 1600));
        assert_eq!(p.posun().1, 0);
        assert_eq!(Plocha::nova(0, 0).mierka(), NAJMENSIA_MIERKA);
    }
}
