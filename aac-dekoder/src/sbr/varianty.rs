//! **Varianty SBR na rozhodnutie rozhodcom** – miesta, kde sa zdroje líšia (výťah kap. 14 bod 25, kap. 16.7–16.8).
//! Predvolený variant 0 je ten, ktorý rozhodca potvrdil; ostatné bity zapínajú alternatívy na porovnanie.
//! Rozhodca (`over_aac.py`, časť HE-AAC) spustí `aac_pcm` s premennou prostredia `AAC_SBR_VARIANT` a porovná varianty
//! s FFmpeg a vzormi ISO.
//!
//! **Zmerané (CI AAC, 57 tokov ISO `al_sbr_*` proti FFmpeg):** na 6db28e8 syntéza od podvzorku `tHFAdj`
//! (oneskorenie 962 – SP 8.A.3) posun 0 a pri tokoch `al_sbr_e_*`, `al_sbr_i_*` K 22–24 (N5203 od podvzorku 0:
//! posun 128, K 7–12); `Q_MLim²` v menovateli zosilnenia K 22–24, `Q_M²` (N5203) K 9–15. Na 6ad93f0 `S_M` len
//! v strednom kanáli (`S_IndexMapped`) K 24 pri tokoch `al_sbr_s_*` (N5203 `S_Mapped`: 9); `δ` zosilnenia aj pri
//! `lAPrev` K 18–21 pri tokoch `al_sbr_ps_*`, `al_sbr_sr_*` (N5203: 7–13); doslovná fáza sínusovky horšia (7, 1).
//!
//! Bity (predvolené = potvrdené; bit = alternatíva): **0** – syntéza od podvzorku 0 (N5203, oneskorenie 1090);
//! **1** – v menovateli zosilnenia `Q_M²` (N5203); **2** – `S_M` v celom pásme so sínusovkou (`S_Mapped`, N5203);
//! **3** – `δ` zosilnenia bez `lAPrev` (N5203); **4** – index fázy sínusovky doslovne podľa N5203;
//! **5** – pri resete len index šumu a história vyhladenia (zvyšok `Y` za rámcom, fáza sínusovky, `S′_Index`
//! a `lAPrev` ostanú); **6** – pri resete ostane `bwArray′` a `invf_mode′`; **7** – bez vyhladenia aj pri
//! `lAPrev`; **8** – záplaty: skok na koniec `fMaster`, keď `fMaster(k) − sb < 3` (nielen pri rovnosti).

use std::sync::atomic::{AtomicU16, Ordering};

use crate::tabulky::sbr::T_HF_ADJ;

static VARIANT: AtomicU16 = AtomicU16::new(0);

/// Nastaví variant (bity vyššie); platí pre všetky dekodéry v procese.
pub fn nastav(v: u16) {
    VARIANT.store(v, Ordering::Relaxed);
}

/// Aktuálny variant.
pub fn variant() -> u16 {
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

/// Úroveň sínusovky `S_M` pre celé pásmo (`S_Mapped`, N5203) – len variant (potvrdené: stredný kanál).
pub fn sinusovka_v_celom_pasme() -> bool {
    variant() & 4 != 0
}

/// `δ` v menovateli zosilnenia vynuluje šum aj pri `lAPrev` (potvrdené; N5203 len pri `lA`).
pub fn zosilnenie_bez_sumu_po_prechode() -> bool {
    variant() & 8 == 0
}

/// Index fázy sínusovky doslovne podľa N5203 – len variant.
pub fn faza_sinusovky_doslovne() -> bool {
    variant() & 16 != 0
}

/// Pri resete hlavičky vynulovať len index šumu a históriu vyhladenia – len variant.
pub fn reset_len_sum_a_vyhladenie() -> bool {
    variant() & 32 != 0
}

/// Pri resete hlavičky ponechať `bwArray′` a `invf_mode′` – len variant.
pub fn reset_zachova_chirp() -> bool {
    variant() & 64 != 0
}

/// Bez vyhladenia ziskov aj v obálke `lAPrev` – len variant.
pub fn bez_vyhladenia_po_prechode() -> bool {
    variant() & 128 != 0
}

/// Záplaty: skok na koniec `fMaster`, keď je hranica bližšie ako 3 kanály – len variant.
pub fn zaplaty_blizko_ciela() -> bool {
    variant() & 256 != 0
}
