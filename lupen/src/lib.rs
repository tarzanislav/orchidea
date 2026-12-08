//! # Grafické používateľské rozhranie (Lupeň)
//!
//! Spoločné prvky rozhrania suity ORCHIDEA – prehliadač a editor fotografií (Pohľad) ich používa prvý, prehrávač
//! médií LÝRA a ďalšie ateliéry tie isté. Vzhľad prvkov (farby, rozmery, stavy) je v balíku `vzhlad`; Lupeň k nim
//! pridáva **správanie**:
//!
//! - [`Plocha`] – skupina prvkov s rozložením v stĺpci a riadkoch na mriežke 4 bodov (všetko v bodoch, mierka
//!   prostredia HiDPI je len v kresliči),
//! - [`Prvok`] – tlačidlo s ikonou a bublinou, posuvník, prepínač, pole, štítok, nadpis,
//! - [`Vstup`] → [`Akcia`] – myš (pod myšou, stlačenie, ťahanie posuvníka) a klávesnica so zameraním (Tab,
//!   šípky, Enter, medzera, Esc, písanie do poľa); vypnutý prvok nič neurobí,
//! - **chladné prekreslenie (R208):** žiadny časovač, žiadna animácia; každá zmena zapíše len oblasť, ktorej sa
//!   týka ([`Plocha::zmeny`]), a [`Plocha::kresli_oblast`] nakreslí len ju – bod po bode rovnako ako celé
//!   kreslenie ([`Plocha::kresli`]).
//!
//! Kreslenie ide dnes cez `vzhlad::Kreslic` (procesor); kreslenie na GPU (balík `gpu`) príde ako ďalší krok bez
//! zmeny rozhrania prvkov. Vlastný kód bez cudzích knižníc.

#![deny(unsafe_code)]

mod plocha;
mod prvok;
mod vstup;

pub use plocha::{Kurzor, Obdlznik, Odozva, Plocha, Pozadie, StavPlochy, Stlpec};
pub use prvok::Prvok;
pub use vstup::{Akcia, Klaves, Modifikatory, TlacidloMysi, Vstup};
