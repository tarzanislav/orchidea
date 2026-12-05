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
//! Na 2cdbf70 proti vzorom ISO dekodéra HQ: bez vyhladenia ziskov aj v obálke `lAPrev` K 22–23 pri tokoch
//! `al_sbr_sr_64/88/96` (vyhladenie pri `lAPrev` ako v N5203: K 6); záplaty so skokom pri `fMaster(k) − sb < 3`
//! nič nezmenili.
//!
//! Bity (predvolené = potvrdené; bit = alternatíva): **0** – syntéza od podvzorku 0 (N5203, oneskorenie 1090);
//! **1** – v menovateli zosilnenia `Q_M²` (N5203); **2** – `S_M` v celom pásme so sínusovkou (`S_Mapped`, N5203);
//! **3** – `δ` zosilnenia bez `lAPrev` (N5203); **4** – index fázy sínusovky doslovne podľa N5203;
//! **5** – pri resete všetko vynulovať (aj zvyšok `Y` za rámcom, fázu sínusovky, `S′_Index`, `lAPrev` – predvolené
//! je vynulovať len index šumu a históriu vyhladenia); **6** – pri resete ostane `bwArray′` a `invf_mode′`; **7** – vyhladenie aj v obálke
//! `lAPrev` (N5203); **8** – záplaty: skok na koniec `fMaster` už pri `fMaster(k) − sb < 3`; **9** – pri resete
//! ostanú predošlé obálky a šumové prahy (delta v čase po resete, napr. šum pri rovnakom `NQ`); **10** – pri
//! resete ostane index šumu; **11** – pri resete ostane história vyhladenia `G_Temp`, `Q_Temp`; **12** – PS:
//! miešanie Rb pri `icc_mode` 3–5 (neobmedzený dekodér; predvolené je vždy Ra ako dekodér základnej úrovne);
//! **13** – PS 34 → 20 (SP tab. 8.20): delenie nadol namiesto odrezania k nule; **14** – zvyšok `Y` predošlého
//! rámca v syntéze od `max(kx′, kx)` namiesto `kx′` (N5203 `kTemp = lsb′`).
//!
//! Na b981d24 (rozbor po rámcoch gh_32_2): pri resete ponechaný zvyšok `Y` za rámcom opraví rámce VARFIX po resete
//! (zlých 244 → 75) → predvolené; zvyšné zlé rámce majú prekrytie a `kx` väčšie ako v predošlom rámci.
//!
//! Na 44fe9fc: režim „downsampled“ ✅ (7 tokov, K 22–23); PS proti vzorom základnej úrovne (`…_bl`): ps_00–02,
//! 04 (IPD/OPD ignorované), 05 ✅, ps_03 (jemná IID a Rb) K 4 (FFmpeg proti nám K 21); varianty resetu 1120 = 96
//! (K 6–7 pri gh_*), ponechaná história vyhladenia (2144, 3680) K 0. Na 1a58f46: PS s miešaním vždy Ra K 23 pri
//! ps_03 proti vzoru základnej úrovne `_bl` (Rb: K 4 proti `_bl`, K 23 proti `_ur`) → predvolené Ra.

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

/// Pri resete hlavičky vynulovať len index šumu a históriu vyhladenia (potvrdené rozbormi gh_*; variant: všetko).
pub fn reset_len_sum_a_vyhladenie() -> bool {
    variant() & 32 == 0
}

/// Pri resete hlavičky ponechať `bwArray′` a `invf_mode′` – len variant.
pub fn reset_zachova_chirp() -> bool {
    variant() & 64 != 0
}

/// Bez vyhladenia ziskov aj v obálke `lAPrev` (potvrdené; N5203 len pri `lA`).
pub fn bez_vyhladenia_po_prechode() -> bool {
    variant() & 128 == 0
}

/// Záplaty: skok na koniec `fMaster`, keď je hranica bližšie ako 3 kanály – len variant (N5203: pri rovnosti).
pub fn zaplaty_blizko_ciela() -> bool {
    variant() & 256 != 0
}

/// Pri resete hlavičky ponechať predošlé obálky a šumové prahy – len variant.
pub fn reset_zachova_obalky() -> bool {
    variant() & 512 != 0
}

/// Pri resete hlavičky ponechať index šumu – len variant (N5203: 0).
pub fn reset_zachova_index_sumu() -> bool {
    variant() & 1024 != 0
}

/// Pri resete hlavičky ponechať históriu vyhladenia – len variant (N5203: naplní sa ziskom prvej obálky).
pub fn reset_zachova_vyhladenie() -> bool {
    variant() & 2048 != 0
}

/// PS: miešanie Ra aj pri `icc_mode` 3–5 – potvrdené proti vzoru základnej úrovne (variant: Rb ako neobmedzený).
pub fn ps_vzdy_ra() -> bool {
    variant() & 4096 == 0
}

/// PS 34 → 20: priemer indexov delením nadol (predvolené ANSI-C odrezanie k nule) – len variant.
pub fn ps_34_nadol() -> bool {
    variant() & 8192 != 0
}

/// Zvyšok `Y` predošlého rámca v syntéze od `max(kx′, kx)` – len variant. Zmerané (beh AAC na 87cafa7): `gh_*`
/// horšie (K 6 → 5, 7 → 5), zlé rámce rovnaké – zlyhávajú rámce, kde `kx` stúpne, aj bez prekrytia (`lTemp` = 0,
/// napr. gh_32_2 rámec 510: kx 11 → 12 po VARFIX); platí teda N5203 (prekrytie od `kx′`).
pub fn prekrytie_od_vacsieho_kx() -> bool {
    variant() & 16384 != 0
}

/// **Predvolene `X_Low` len pod `kx` rámca, v ktorom vznikla analýza** (vyššie pásma nulové); bit 32768 = všetkých 32
/// pásiem. Zmerané (beh AAC na 1da54c5): `gh_32_1`, `gh_32_2`, `gh_44_2`, `gh_48_2` K 6–7 → **23** (gh_32_2 kanál 1:
/// 90 → 0 zlých rámcov), ostatné toky bez zmeny. Rozbor po riadkoch a pásmach (cb9d536) ukázal chybu len v pásmach
/// `kx′ … kx−1` v prvých ≈ 6 riadkoch rámca, kde `kx` stúpne – riadky `X_Low` z predošlého rámca, ktoré syntéza berie
/// od `tHFAdj`. Variant „`lTemp` o `tHFAdj` dlhšie“ bol horší (90 → 440).
pub fn x_low_len_pod_kx() -> bool {
    variant() & 32768 == 0
}
