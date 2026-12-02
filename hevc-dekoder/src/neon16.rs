//! Jadrá SIMD pre vzorky u16 (`b16`: Main 10 a iné hĺbky 9 … 12 bitov) na aarch64. Spätná transformácia
//! a rekonštrukcia pre **10 bitov** je v NEON (spoločné jadro [`crate::neon_transformacia`], to isté ako pre
//! 8 bitov, len bdShift = 10 a Clip1 na 0 … 1023). Ostatné jadrá sú zatiaľ skalárne vzory z `simd_skalarne`
//! (rovnaké rozhranie; miestne definície nižšie majú prednosť pred `pub use skalarne::*`).

use super::obraz::Vzorka;
// pre `super::interpolacia` a `super::obraz` v module `skalarne` (súbor simd_skalarne.rs)
use super::{interpolacia, obraz};

#[allow(dead_code)] // jeho `rekonstruuj_tb` a `HLBKA_TRANSFORMACIE` sú tu nahradené
#[path = "simd_skalarne.rs"]
mod skalarne;

pub use skalarne::*;

/// Hĺbka vzorky, pre ktorú existuje jadro [`rekonstruuj_tb`] (10 bitov – Main 10).
pub const HLBKA_TRANSFORMACIE: u32 = 10;

/// Spätná transformácia už spätne kvantovaných koeficientov `d` a pripočítanie rezíduí k predikcii v `ciel` pre
/// 10 bitov (bdShift = 20 − 10, Clip1 na 0 … 1023) – rozhranie ako `neon::rekonstruuj_tb`.
pub fn rekonstruuj_tb(
    d: &[i16],
    log2_n: u32,
    dst: bool,
    max_x: usize,
    max_y: usize,
    ciel: &mut [Vzorka],
    krok: usize,
) {
    crate::neon_transformacia::rekonstruuj_tb::<Vzorka, 10>(d, log2_n, dst, max_x, max_y, ciel, krok, 1023);
}
