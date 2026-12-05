//! Jadrá SIMD pre vzorky u16 (`b16`: Main 10 a iné hĺbky 9 … 12 bitov) na aarch64:
//! - spätná transformácia a rekonštrukcia pre **10 bitov** – spoločné jadro [`crate::neon_transformacia`]
//!   (to isté ako pre 8 bitov, len bdShift = 10 a Clip1 na 0 … 1023),
//! - interpolácia (prvý stupeň, celočíselná poloha, druhý stupeň) a predvolené váženie – [`crate::neon_u16`]
//!   a druhý stupeň z `b8` (medzivýsledky i16 sú pri každej hĺbke rovnaké),
//! - SAO (hranový a pásmový posun) a odblokovanie jasu – [`crate::neon_u16`],
//! - ostatné (explicitné váženie, odblokovanie farby) zatiaľ skalárne vzory z `simd_skalarne` (rovnaké
//!   rozhranie; miestne definície nižšie majú prednosť pred `pub use skalarne::*`).

use super::obraz::Vzorka;
// pre `super::interpolacia` a `super::obraz` v module `skalarne` (súbor simd_skalarne.rs)
use super::{interpolacia, obraz};

#[allow(dead_code)] // jeho funkcie nahradené nižšie sa nepoužijú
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

/// Vodorovný filter pre shift1 > 0 (`interpolacia::riadok_vodorovne`).
#[inline]
pub fn vodorovne_hlbka<const N: usize>(
    zdroj: &[Vzorka],
    f: &Filter<'_, N>,
    ciel: &mut [i16],
    shift1: u32,
    odcitaj: i32,
) {
    crate::neon_u16::vodorovne(zdroj, f.koef, ciel, shift1, odcitaj);
}

/// Zvislý filter zo vzoriek pre shift1 > 0 (`interpolacia::riadok_zvislo`).
#[inline]
pub fn zvislo_hlbka<const N: usize>(
    riadky: &[&[Vzorka]; N],
    f: &Filter<'_, N>,
    ciel: &mut [i16],
    shift1: u32,
    odcitaj: i32,
) {
    crate::neon_u16::zvislo(riadky, f.koef, ciel, shift1, odcitaj);
}

/// Celočíselná poloha (`interpolacia::riadok_cely`).
#[inline]
pub fn cely(zdroj: &[Vzorka], ciel: &mut [i16], shift3: u32) {
    crate::neon_u16::cely(zdroj, ciel, shift3);
}

/// Druhý stupeň 2D interpolácie – medzivýsledky i16, jadro `b8` (rovnaké pre každú hĺbku).
#[inline]
pub fn zvislo_medzi<const N: usize>(riadky: &[&[i16]; N], koef: &[i16; N], ciel: &mut [i16]) {
    crate::b8::simd::zvislo_medzi(riadky, koef, ciel);
}

/// Predvolené váženie jednej referencie.
#[inline]
pub fn predvolene_jedna(pred: &[i16], ciel: &mut [Vzorka], pridaj: i32, shift: u32, max: i32) {
    crate::neon_u16::predvolene_jedna(pred, ciel, pridaj, shift, max);
}

/// Dve referencie s celočíselnými vektormi, predvolené váženie: (a + b + 1) >> 1.
#[inline]
pub fn priemer_dve(a: &[Vzorka], b: &[Vzorka], ciel: &mut [Vzorka]) {
    crate::neon_u16::priemer_dve(a, b, ciel);
}

/// Predvolené váženie dvoch referencií.
#[inline]
pub fn predvolene_dve(pred0: &[i16], pred1: &[i16], ciel: &mut [Vzorka], pridaj: i32, shift: u32, max: i32) {
    crate::neon_u16::predvolene_dve(pred0, pred1, ciel, pridaj, shift, max);
}

/// SAO hranový posun – začiatok úseku po 8 vzorkách (vráti ich počet, zvyšok skalárne v `sao`).
#[inline]
pub fn sao_hrana(
    ciel: &mut [Vzorka],
    stred: &[Vzorka],
    a: &[Vzorka],
    b: &[Vzorka],
    t: [i16; 5],
    max: i16,
) -> usize {
    crate::neon_u16::sao_hrana(ciel, stred, a, b, t, max)
}

/// SAO pásmový posun – začiatok úseku po 8 vzorkách (vráti ich počet, zvyšok skalárne v `sao`).
#[inline]
pub fn sao_pasmo(
    ciel: &mut [Vzorka],
    stred: &[Vzorka],
    posuny: [i16; 4],
    pasmo: u16,
    posun_pasma: u32,
    max: i16,
) -> usize {
    crate::neon_u16::sao_pasmo(ciel, stred, posuny, pasmo, posun_pasma, max)
}

/// Úsek hrany jasu (4 línie) – rozhodnutia a filter ako pre 8 bitov, Clip1Y na 0 … `max`.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn odblokuj_jas(
    data: &mut [Vzorka],
    i: usize,
    krok: usize,
    zvisla: bool,
    beta: i32,
    tc: i32,
    bez: [bool; 2],
    max: i32,
) -> bool {
    crate::neon_u16::odblokuj_jas(data, i, krok, zvisla, beta, tc, bez, max)
}
