//! **Varianty SBR na rozhodnutie rozhodcom** – miesta, kde sa zdroje líšia (výťah kap. 14 bod 25, kap. 16.7–16.8).
//! Predvolený variant 0 = N5203; rozhodca (`over_aac.py`, časť HE-AAC) spustí `aac_pcm` s premennou prostredia
//! `AAC_SBR_VARIANT` a porovná všetky varianty so vzormi ISO. Po rozhodnutí sa vybraný variant stane pevným.
//!
//! Bity: **0** – syntéza od podvzorku `tHFAdj` (SP 8.A.3, oneskorenie 962) namiesto 0 (N5203, 1090);
//! **1** – v menovateli zosilnenia neobmedzená úroveň šumu `Q_M²` (N5203) namiesto `Q_MLim²`.

use std::sync::atomic::{AtomicU8, Ordering};

use crate::tabulky::sbr::T_HF_ADJ;

static VARIANT: AtomicU8 = AtomicU8::new(0);

/// Nastaví variant (bity vyššie); platí pre všetky dekodéry v procese.
pub fn nastav(v: u8) {
    VARIANT.store(v, Ordering::Relaxed);
}

/// Aktuálny variant.
pub fn variant() -> u8 {
    VARIANT.load(Ordering::Relaxed)
}

/// Od ktorého podvzorku zásobníkov berie syntéza.
pub fn posun_syntezy() -> usize {
    if variant() & 1 != 0 { T_HF_ADJ } else { 0 }
}

/// V menovateli zosilnenia obmedzená úroveň šumu `Q_MLim²`.
pub fn zosilnenie_s_obmedzenym_sumom() -> bool {
    variant() & 2 == 0
}
