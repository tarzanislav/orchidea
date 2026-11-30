//! Pokusné varianty pre porovnanie A/B priamo na doske (`hevc_meranie --varianty`). Serverový behúň CI nie je
//! Cortex-A53, preto niektoré rozhodnutia (napr. prednačítanie z pamäte) rozhodne len meranie na RPi 3 B+;
//! s variantmi sa dá v jednom meraní porovnať viac možností striedavo (rovnaká teplota a takt).
//!
//! Predvolený variant 0 je vždy doterajšie správanie; každý variant je bitovo rovnaký (mení len rýchlosť).
//! Súčasný pokus – prednačítanie riadkov referencie (`prednacitanie`):
//! - 0 – všetky zložky a referencie PB vopred (medzisnímková predikcia), do L1 (PRFM PLDL1KEEP),
//! - 1 – bez prednačítania,
//! - 2 – každá referencia tesne pred čítaním (oblasť interpolácie / kópia), do L1,
//! - 3 – ako 0, ale do L2 (PRFM PLDL2KEEP – nezaberá vyrovnávače L1),
//! - 4 – ako 2, ale do L2.

use std::sync::atomic::{AtomicU8, Ordering};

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

/// Prednačítať všetky zložky PB vopred (variant 0 alebo 3)?
#[inline(always)]
pub(crate) fn prednacitat_vopred() -> bool {
    matches!(variant(), 0 | 3)
}

/// Prednačítať každú referenciu tesne pred čítaním (variant 2 alebo 4)?
#[inline(always)]
pub(crate) fn prednacitat_pri_citani() -> bool {
    matches!(variant(), 2 | 4)
}

/// Prednačítanie do L2 namiesto L1 (variant 3 alebo 4)?
#[inline(always)]
pub(crate) fn do_l2() -> bool {
    matches!(variant(), 3 | 4)
}
