//! **Okno zberača** v programe ORCHIDEA pre Windows (H491) – motor bez okna: číta priečinok meraní, do ktorého zapisuje
//! zberač, a stránke (`pc/rozhranie/src/zberac`) dáva hotové vety a čísla. Zberaču nepridáva žiadnu prácu.
//!
//! - [`citac`] – prírastkové čítanie denníkov, [`udalosti`] – čo z riadkov vyplýva, [`stav`] – pravidlá stavu a úlohy,
//! - [`merania`], [`verzie`], [`nastavenie`] (`zberac.txt`), [`motor`] – všetko spolu, [`stranky`] – obsah stránok,
//! - [`most`] – príkazy stránky, [`system`] – dialógy a povely bežiacemu zberaču.
//!
//! V priečinku meraní sa nič nemaže ani neprepisuje; jediný zápis je riadok zápisníka limitu, ako v starom okne.

pub mod citac;
mod json;
pub mod merania;
pub mod most;
pub mod motor;
pub mod nastavenie;
#[cfg(test)]
mod skusky;
pub mod slova;
pub mod stav;
pub mod stranky;
pub mod system;
pub mod udalosti;
#[cfg(any(test, feature = "ukazky"))]
pub mod ukazka;
pub mod verzie;

pub use most::Most;
