//! **Pohyb šípkami** (H473) – dohoda s Večernicou (`03-data/zobrazenie/ovladanie.json`, vzory
//! `vektory/pohyb.json`): šípka zameria **najbližší prvok v danom smere**. Vlastné pravidlo overené vzorom:
//!
//! 1. kandidát leží celý v smere pohybu (jeho bližší okraj nie je za okrajom zameraného prvku),
//! 2. prednosť majú prvky, ktoré sa so zameraným prekrývajú v kolmom smere (rovnaký riadok alebo stĺpec),
//! 3. potom menšia medzera v smere pohybu, potom menší odstup stredov v kolmom smere,
//! 4. prvok bez plochy (šírka alebo výška 0) sa preskočí – nikam sa z neho nejde a nikto naň nepríde.
//!
//! Obrazovky TV programu z toho robia pohyb vo všetkých zobrazeniach (krabička aj Windows); osobitné pravidlá
//! Prehľadu (posun času za okrajom, susedná stanica v tom istom čase) majú obrazovky samy.

use crate::ovladac::Smer;

/// Obdĺžnik prvku (body obrazovky, x a y od ľavého horného rohu).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Plocha {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Plocha {
    pub fn nova(x: f32, y: f32, w: f32, h: f32) -> Plocha {
        Plocha { x, y, w, h }
    }

    /// Má plochu (prvok bez plochy sa preskočí)?
    pub fn ma_plochu(&self) -> bool {
        self.w > 0.0 && self.h > 0.0
    }

    /// Obsahuje bod?
    pub fn obsahuje(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

/// Poradie kandidáta (menšie = bližšie): (bez prekrytia, medzera, odstup stredov).
fn poradie(a: &Plocha, b: &Plocha, smer: Smer) -> Option<(bool, f32, f32)> {
    let (medzera, prekrytie, odstup) = match smer {
        Smer::Vpravo | Smer::Vlavo => (
            if smer == Smer::Vpravo { b.x - (a.x + a.w) } else { a.x - (b.x + b.w) },
            (a.y + a.h).min(b.y + b.h) - a.y.max(b.y),
            ((a.y + a.h / 2.0) - (b.y + b.h / 2.0)).abs(),
        ),
        Smer::Dole | Smer::Hore => (
            if smer == Smer::Dole { b.y - (a.y + a.h) } else { a.y - (b.y + b.h) },
            (a.x + a.w).min(b.x + b.w) - a.x.max(b.x),
            ((a.x + a.w / 2.0) - (b.x + b.w / 2.0)).abs(),
        ),
    };
    // malá tolerancia na zaokrúhlenie (prvky tesne pri sebe)
    (medzera >= -0.01).then_some((prekrytie <= 0.0, medzera.max(0.0), odstup))
}

/// Najbližší prvok v smere `smer` od prvku `z` (`None` = nikam).
pub fn najblizsi(prvky: &[Plocha], z: usize, smer: Smer) -> Option<usize> {
    let a = prvky.get(z).filter(|a| a.ma_plochu())?;
    let mut naj: Option<(usize, (bool, f32, f32))> = None;
    for (i, b) in prvky.iter().enumerate() {
        if i == z || !b.ma_plochu() {
            continue;
        }
        let Some(p) = poradie(a, b, smer) else { continue };
        let lepsi = naj.as_ref().is_none_or(|(_, q)| {
            (p.0, p.1, p.2).partial_cmp(&(q.0, q.1, q.2)) == Some(std::cmp::Ordering::Less)
        });
        if lepsi {
            naj = Some((i, p));
        }
    }
    naj.map(|x| x.0)
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn mriezka() {
        let p = [
            Plocha::nova(0.0, 0.0, 10.0, 10.0),
            Plocha::nova(20.0, 0.0, 10.0, 10.0),
            Plocha::nova(0.0, 20.0, 30.0, 10.0),
            Plocha::nova(50.0, 50.0, 0.0, 0.0),
        ];
        assert_eq!(najblizsi(&p, 0, Smer::Vpravo), Some(1));
        assert_eq!(najblizsi(&p, 1, Smer::Dole), Some(2));
        assert_eq!(najblizsi(&p, 2, Smer::Hore), Some(0), "rovnaké prekrytie – bližší stred");
        assert_eq!(najblizsi(&p, 0, Smer::Vlavo), None);
        assert_eq!(najblizsi(&p, 3, Smer::Hore), None, "prvok bez plochy");
    }
}
