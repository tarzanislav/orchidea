//! **Odhad reklám a strihu** – porovná dĺžku vysielacieho okna s dĺžkou filmu. Európske vysielanie beží rýchlosťou
//! 25 obrázkov za sekundu, filmy sa natáčajú na 24 – film je v televízii asi o 4 % kratší (zrýchlenie PAL).
//! Overuje vzor Večernice `reklamy.json`.

use crate::model::{Druh, Relacia};

/// Pomer rýchlostí 24 / 25.
const ZRYCHLENIE: f64 = 24.0 / 25.0;

/// Výsledok odhadu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Odhad {
    /// v okne je toľko minút navyše – reklamy
    Reklamy { minuty: i64 },
    /// okno zodpovedá filmu (najviac 8 minút navyše)
    BezReklam,
    /// okno je kratšie o toľko minút – film je skrátený
    Strih { minuty: i64 },
}

/// Odhad pre film so známou dĺžkou (`dlzka_filmu`); iné relácie `None`.
pub fn odhad_reklam(r: &Relacia) -> Option<Odhad> {
    let film = r.dlzka_filmu.filter(|&d| r.druh == Druh::Film && d != 0.0 && !d.is_nan())? * ZRYCHLENIE;
    // zaokrúhlenie polovice nahor (ako Math.round)
    let rozdiel = (r.minuty() - film + 0.5).floor() as i64;
    Some(if rozdiel < -4 {
        Odhad::Strih { minuty: -rozdiel }
    } else if rozdiel <= 8 {
        Odhad::BezReklam
    } else {
        Odhad::Reklamy { minuty: rozdiel }
    })
}
