//! Pokusné varianty pre porovnanie A/B priamo na doske (`hevc_meranie --varianty`). Serverový behúň CI nie je
//! Cortex-A53, preto niektoré rozhodnutia (napr. prednačítanie z pamäte) rozhodne len meranie na RPi 3 B+;
//! s variantmi sa dá v jednom meraní porovnať viac možností striedavo (rovnaká teplota a takt).
//!
//! Predvolený variant 0 je vždy doterajšie správanie; každý variant je bitovo rovnaký (mení len rýchlosť).
//! Súčasný pokus – prednačítanie riadkov referencie (`prednacitanie`):
//! - 0 – každá referencia tesne pred čítaním (oblasť interpolácie / kópia), do L1 (PRFM PLDL1KEEP),
//! - 1 – bez prednačítania,
//! - 2 – všetky zložky a referencie PB vopred (medzisnímková predikcia), do L1,
//!
//! Pokus SAO (1. 12., rozhodnutie A – menej prenosov pamäte):
//! - 3 – SAO riadka CTB po riadkoch vzoriek naprieč obrazom (súvislé čítanie aj zápis) a pás bez nulovania
//!   vopred (`sao::sao_riadok_po_riadkoch`); prednačítanie ako 0,
//! - ostatné – ako 0 (voľné pre ďalší pokus; `hevc_meranie --varianty` ich preskočí, pozri [`POCET`]).
//!
//! **Zmerané (03 RPi 3 B+ kovový chladič, 30. 11. 15:45 a 22:00, 6 vlákien, 2 × 3 striedavé behy, E #21
//! 7302960707):** `film1080_tazky` pri čítaní do L1 **23,9 / 24,0** obr./s (mediány), vopred do L1 23,5 / 23,8,
//! bez prednačítania 23,4 / 23,3, vopred do L2 22,7 / 23,0, pri čítaní do L2 23,9 / 23,6; `film1080_10b` pri
//! čítaní 20,6 / 20,7, vopred 20,6 / 20,5, bez 20,3 / 20,3. Prednačítanie do L2 (PLDL2KEEP) bolo horšie – odstránené.

use std::sync::atomic::{AtomicU8, Ordering};

/// Počet zmysluplných variantov súčasného pokusu (0 … POCET − 1); `hevc_meranie --varianty` ostatné preskočí –
/// riadok merania na doske môže ostať rovnaký a nové behy sa nemerajú zbytočne (chladný systém).
pub const POCET: u8 = 4;

static VARIANT: AtomicU8 = AtomicU8::new(0);

/// Nastaví variant pre všetky ďalšie dekódovania (celý proces; len na meranie).
pub fn nastav(v: u8) {
    VARIANT.store(v, Ordering::Relaxed);
}

/// Aktuálny variant.
#[inline(always)]
pub fn variant() -> u8 {
    VARIANT.load(Ordering::Relaxed)
}

/// Prednačítať všetky zložky PB vopred (variant 2)?
#[inline(always)]
pub(crate) fn prednacitat_vopred() -> bool {
    variant() == 2
}

/// SAO po riadkoch vzoriek (variant 3)?
#[inline(always)]
pub(crate) fn sao_po_riadkoch() -> bool {
    variant() == 3
}

/// Prednačítať každú referenciu tesne pred čítaním (predvolené; nie pri variante 1 a 2)?
#[inline(always)]
pub(crate) fn prednacitat_pri_citani() -> bool {
    !matches!(variant(), 1 | 2)
}
