//! **Varianty SBR na rozhodnutie rozhodcom** – miesta, kde sa zdroje líšia (výťah kap. 14 bod 25, kap. 16.7–16.8).
//! Predvolený variant 0 je ten, ktorý rozhodca potvrdil; ostatné bity zapínajú alternatívy na porovnanie.
//! Rozhodca (`over_aac.py`, časť HE-AAC) spustí `aac_pcm` s premennou prostredia `AAC_SBR_VARIANT` a porovná varianty
//! s FFmpeg a vzormi ISO.
//!
//! **Zmerané (CI AAC na 6db28e8, 57 tokov ISO `al_sbr_*` proti FFmpeg):** syntéza od podvzorku `tHFAdj`
//! (oneskorenie 962 – SP 8.A.3) dáva posun 0 a pri tokoch `al_sbr_e_*`, `al_sbr_i_*` K 22–24; podľa N5203
//! (od podvzorku 0) posun 128 a K 7–12. V menovateli zosilnenia `Q_MLim²` K 22–24, `Q_M²` (N5203) K 9–15.
//!
//! Bity: **0** – syntéza od podvzorku 0 (N5203, oneskorenie 1090); **1** – v menovateli zosilnenia `Q_M²` (N5203);
//! **2** – úroveň sínusovky `S_M` len v strednom kanáli (`S_IndexMapped`) namiesto celého pásma (`S_Mapped`, N5203
//! kap. 5.7.4); **3** – `δ` v menovateli zosilnenia aj pri `lAPrev` (ako pri zisku a šume); **4** – index fázy
//! sínusovky doslovne podľa N5203 kap. 5.7.6 (`indexSine + i` s absolútnym `i`, ďalej posledná hodnota) namiesto
//! plynulého pokračovania.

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

/// Od ktorého podvzorku zásobníkov berie syntéza (potvrdené: `tHFAdj`).
pub fn posun_syntezy() -> usize {
    if variant() & 1 != 0 { 0 } else { T_HF_ADJ }
}

/// V menovateli zosilnenia obmedzená úroveň šumu `Q_MLim²` (potvrdené).
pub fn zosilnenie_s_obmedzenym_sumom() -> bool {
    variant() & 2 == 0
}

/// Úroveň sínusovky `S_M` pre celé pásmo (`S_Mapped`, N5203); variant: len stredný kanál.
pub fn sinusovka_v_celom_pasme() -> bool {
    variant() & 4 == 0
}

/// `δ` v menovateli zosilnenia vynuluje šum aj pri `lAPrev` – len variant.
pub fn zosilnenie_bez_sumu_po_prechode() -> bool {
    variant() & 8 != 0
}

/// Index fázy sínusovky doslovne podľa N5203 – len variant.
pub fn faza_sinusovky_doslovne() -> bool {
    variant() & 16 != 0
}
