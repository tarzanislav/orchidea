//! **Tabuľky PS – parametrické stereo pre HE-AAC v2** (H21 pre prúd D): desať Huffmanových kníh `ps_data`
//! s dekódovaním, kvantizačné mriežky IID, ICC a IPD/OPD, konfigurácie režimov, prototypy hybridnej banky
//! a konštanty dekorelátora.
//!
//! **Zdroj:** verejný dokument 3GPP SP-040428 = návrh 3GPP TS 26.401 V1.0.0 (2004-06), kap. 8 (nástroj PS)
//! a príloha 8.B (Huffmanove tabuľky). V kóde sú len čísla z tabuliek a vlastné komentáre; odkazy
//! „tab. 8.x“ a „kap. 8.x“ sú na čísla v tomto texte. Kde neskoršia oprava ISO/IEC 14496-3 Amd 2/Cor 1:2005
//! (verejná ukážka) hodnotu zmenila alebo potvrdila, je to pri konštante uvedené („Cor 1“).
//!
//! **Prepis:** strojovo z dvoch výťahov textu PDF (rozloženie strany a surové poradie) – zhodujú sa v každej
//! položke; všetkých 242 kódových slov a všetky čísla mriežok, prototypov a dekorelátora sú navyše
//! porovnané s OCR obrázkov strán (300 dpi) a náhodnými vzorkami na obrázku strany.
//!
//! **[!] Označenie kníh IID:** príloha 8.B menuje knihy s 61 slovami (hodnoty −30 … 30, tab. 8.B.3)
//! `huff_iid_df[0]`/`huff_iid_dt[0]`, hoci index `[0]` je v syntaxi predvolená (hrubá) mriežka −7 … 7, ktorej
//! rozdiely majú len rozsah −14 … 14. Rozhoduje rozsah (a text kap. 8.5.1): hrubá mriežka používa tab. 8.B.4,
//! jemná tab. 8.B.3. Tu sú knihy pomenované podľa mriežky.
//!
//! **[H]** Zhoda s konečnou normou (Amd 2 a Cor 1) sa overí FFmpeg ako rozhodcom v CI (HE-AAC v2).

use super::huffman::{Uzol, postav_strom};
use crate::bity::Bity;
use orchidea_jadro::Vysledok;

// -----------------------------------------------------------------------------------------------------------
// Huffmanove knihy PS (príloha 8.B, tab. 8.B.3 – 8.B.7)
// -----------------------------------------------------------------------------------------------------------

/// IID, hrubá mriežka (`iid_quant = 0`), rozdiel vo frekvencii – tab. 8.B.4 „`huff_iid_df[1]`“,
/// hodnoty −14 … 14.
#[rustfmt::skip]
pub static KODY_IID_DF_HRUBA: [(u8, u32); 29] = [
    (17, 0x1fffb), (17, 0x1fffc), (17, 0x1fffd), (17, 0x1fffa), (16, 0xfffc), (15, 0x7ffc),         // -14…-9
    (13, 0x1ffd), (10, 0x3fe), (9, 0x1fe), (7, 0x7e), (6, 0x3c), (5, 0x1d),                         // -8…-3
    (4, 0xd), (3, 0x5), (1, 0x0), (3, 0x4), (4, 0xc), (5, 0x1c),                                    // -2…3
    (6, 0x3d), (6, 0x3e), (8, 0xfe), (11, 0x7fe), (13, 0x1ffc), (14, 0x3ffc),                       // 4…9
    (14, 0x3ffd), (15, 0x7ffd), (17, 0x1fffe), (18, 0x3fffe), (18, 0x3ffff),                        // 10…14
];

/// IID, hrubá mriežka, rozdiel v čase – tab. 8.B.4 „`huff_iid_dt[1]`“, hodnoty −14 … 14.
#[rustfmt::skip]
pub static KODY_IID_DT_HRUBA: [(u8, u32); 29] = [
    (19, 0x7fff9), (19, 0x7fffa), (19, 0x7fffb), (20, 0xffff8), (20, 0xffff9), (20, 0xffffa),       // -14…-9
    (17, 0x1fffd), (15, 0x7ffe), (12, 0xffe), (10, 0x3fe), (8, 0xfe), (6, 0x3e),                    // -8…-3
    (4, 0xe), (2, 0x2), (1, 0x0), (3, 0x6), (5, 0x1e), (7, 0x7e),                                   // -2…3
    (9, 0x1fe), (11, 0x7fe), (13, 0x1ffe), (14, 0x3ffe), (17, 0x1fffc), (19, 0x7fff8),              // 4…9
    (20, 0xffffb), (20, 0xffffc), (20, 0xffffd), (20, 0xffffe), (20, 0xfffff),                      // 10…14
];

/// IID, jemná mriežka (`iid_quant = 1`), rozdiel vo frekvencii – tab. 8.B.3 „`huff_iid_df[0]`“,
/// hodnoty −30 … 30.
#[rustfmt::skip]
pub static KODY_IID_DF_JEMNA: [(u8, u32); 61] = [
    (18, 0x1feb4), (18, 0x1feb5), (18, 0x1fd76), (18, 0x1fd77), (18, 0x1fd74), (18, 0x1fd75),       // -30…-25
    (18, 0x1fe8a), (18, 0x1fe8b), (18, 0x1fe88), (17, 0xfe80), (18, 0x1feb6), (17, 0xfe82),         // -24…-19
    (17, 0xfeb8), (16, 0x7f42), (16, 0x7fae), (15, 0x3faf), (14, 0x1fd1), (14, 0x1fe9),             // -18…-13
    (13, 0xfe9), (12, 0x7ea), (12, 0x7fb), (11, 0x3fb), (10, 0x1fb), (10, 0x1ff),                   // -12…-7
    (8, 0x7c), (7, 0x3c), (6, 0x1c), (5, 0xc), (4, 0x0), (3, 0x1),                                  // -6…-1
    (1, 0x1), (3, 0x2), (4, 0x1), (5, 0xd), (6, 0x1d), (7, 0x3d),                                   // 0…5
    (8, 0x7d), (9, 0xfc), (10, 0x1fc), (11, 0x3fc), (11, 0x3f4), (12, 0x7eb),                       // 6…11
    (13, 0xfea), (14, 0x1fea), (14, 0x1fd6), (15, 0x3fd0), (16, 0x7faf), (16, 0x7f43),              // 12…17
    (17, 0xfeb9), (17, 0xfe83), (18, 0x1feb7), (17, 0xfe81), (18, 0x1fe89), (18, 0x1fe8e),          // 18…23
    (18, 0x1fe8f), (18, 0x1fe8c), (18, 0x1fe8d), (18, 0x1feb2), (18, 0x1feb3), (18, 0x1feb0),       // 24…29
    (18, 0x1feb1),                                                                                  // 30…30
];

/// IID, jemná mriežka, rozdiel v čase – tab. 8.B.3 „`huff_iid_dt[0]`“, hodnoty −30 … 30.
#[rustfmt::skip]
pub static KODY_IID_DT_JEMNA: [(u8, u32); 61] = [
    (16, 0x4ed4), (16, 0x4ed5), (16, 0x4ece), (16, 0x4ecf), (16, 0x4ecc), (16, 0x4ed6),             // -30…-25
    (16, 0x4ed8), (16, 0x4f46), (16, 0x4f60), (15, 0x2718), (15, 0x2719), (15, 0x2764),             // -24…-19
    (15, 0x2765), (15, 0x276d), (15, 0x27b1), (14, 0x13b7), (14, 0x13d6), (13, 0x9c7),              // -18…-13
    (13, 0x9e9), (13, 0x9ed), (12, 0x4ee), (12, 0x4f7), (11, 0x278), (10, 0x139),                   // -12…-7
    (9, 0x9a), (9, 0x9f), (7, 0x20), (6, 0x11), (5, 0xa), (3, 0x3),                                 // -6…-1
    (1, 0x1), (2, 0x0), (5, 0xb), (6, 0x12), (7, 0x21), (8, 0x4c),                                  // 0…5
    (9, 0x9b), (10, 0x13a), (11, 0x279), (11, 0x270), (12, 0x4ef), (12, 0x4e2),                     // 6…11
    (13, 0x9ea), (13, 0x9d8), (14, 0x13d7), (14, 0x13d0), (15, 0x27b2), (15, 0x27a2),               // 12…17
    (15, 0x271a), (15, 0x271b), (16, 0x4f66), (16, 0x4f67), (16, 0x4f61), (16, 0x4f47),             // 18…23
    (16, 0x4ed9), (16, 0x4ed7), (16, 0x4ecd), (16, 0x4ed2), (16, 0x4ed3), (16, 0x4ed0),             // 24…29
    (16, 0x4ed1),                                                                                   // 30…30
];

/// ICC, rozdiel vo frekvencii – tab. 8.B.5 `huff_icc_df`, hodnoty −7 … 7.
#[rustfmt::skip]
pub static KODY_ICC_DF: [(u8, u32); 15] = [
    (14, 0x3fff), (14, 0x3ffe), (12, 0xffe), (10, 0x3fe), (7, 0x7e), (5, 0x1e),                     // -7…-2
    (3, 0x6), (1, 0x0), (2, 0x2), (4, 0xe), (6, 0x3e), (8, 0xfe),                                   // -1…4
    (9, 0x1fe), (11, 0x7fe), (13, 0x1ffe),                                                          // 5…7
];

/// ICC, rozdiel v čase – tab. 8.B.5 `huff_icc_dt`, hodnoty −7 … 7.
#[rustfmt::skip]
pub static KODY_ICC_DT: [(u8, u32); 15] = [
    (14, 0x3ffe), (13, 0x1ffe), (11, 0x7fe), (9, 0x1fe), (7, 0x7e), (5, 0x1e),                      // -7…-2
    (3, 0x6), (1, 0x0), (2, 0x2), (4, 0xe), (6, 0x3e), (8, 0xfe),                                   // -1…4
    (10, 0x3fe), (12, 0xffe), (14, 0x3fff),                                                         // 5…7
];

/// IPD, rozdiel vo frekvencii (modulo 8) – tab. 8.B.6 `huff_ipd_df`, hodnoty 0 … 7.
#[rustfmt::skip]
pub static KODY_IPD_DF: [(u8, u32); 8] = [
    (1, 0x1), (3, 0x0), (4, 0x6), (4, 0x4), (4, 0x2), (4, 0x3),                                     // 0…5
    (4, 0x5), (4, 0x7),                                                                             // 6…7
];

/// IPD, rozdiel v čase (modulo 8) – tab. 8.B.6 `huff_ipd_dt`, hodnoty 0 … 7.
#[rustfmt::skip]
pub static KODY_IPD_DT: [(u8, u32); 8] = [
    (1, 0x1), (3, 0x2), (4, 0x2), (5, 0x3), (5, 0x2), (4, 0x0),                                     // 0…5
    (4, 0x3), (3, 0x3),                                                                             // 6…7
];

/// OPD, rozdiel vo frekvencii (modulo 8) – tab. 8.B.7 `huff_opd_df`, hodnoty 0 … 7.
#[rustfmt::skip]
pub static KODY_OPD_DF: [(u8, u32); 8] = [
    (1, 0x1), (3, 0x1), (4, 0x6), (4, 0x4), (5, 0xf), (5, 0xe),                                     // 0…5
    (4, 0x5), (3, 0x0),                                                                             // 6…7
];

/// OPD, rozdiel v čase (modulo 8) – tab. 8.B.7 `huff_opd_dt`, hodnoty 0 … 7.
#[rustfmt::skip]
pub static KODY_OPD_DT: [(u8, u32); 8] = [
    (1, 0x1), (3, 0x2), (4, 0x1), (5, 0x7), (5, 0x6), (4, 0x0),                                     // 0…5
    (4, 0x2), (3, 0x3),                                                                             // 6…7
];

static STROM_IID_DF_HRUBA: [Uzol; 28] = postav_strom(&KODY_IID_DF_HRUBA);
static STROM_IID_DT_HRUBA: [Uzol; 28] = postav_strom(&KODY_IID_DT_HRUBA);
static STROM_IID_DF_JEMNA: [Uzol; 60] = postav_strom(&KODY_IID_DF_JEMNA);
static STROM_IID_DT_JEMNA: [Uzol; 60] = postav_strom(&KODY_IID_DT_JEMNA);
static STROM_ICC_DF: [Uzol; 14] = postav_strom(&KODY_ICC_DF);
static STROM_ICC_DT: [Uzol; 14] = postav_strom(&KODY_ICC_DT);
static STROM_IPD_DF: [Uzol; 7] = postav_strom(&KODY_IPD_DF);
static STROM_IPD_DT: [Uzol; 7] = postav_strom(&KODY_IPD_DT);
static STROM_OPD_DF: [Uzol; 7] = postav_strom(&KODY_OPD_DF);
static STROM_OPD_DT: [Uzol; 7] = postav_strom(&KODY_OPD_DT);

/// Huffmanova kniha PS: kódy v poradí hodnôt `od … od + n − 1` a rozhodovací strom postavený počas prekladu
/// ([`postav_strom`] zastaví preklad, ak kniha nie je úplná alebo bez predpony).
#[derive(Debug)]
pub struct KnihaPs {
    /// meno knihy v SP-040428 (pri IID s pôvodným, prehodeným indexom – pozri úvod modulu)
    pub meno: &'static str,
    /// číslo tabuľky v prílohe 8.B
    pub tabulka: &'static str,
    /// hodnota prvého kódového slova (−14, −30, −7 alebo 0)
    pub od: i32,
    /// `(dĺžka v bitoch, kódové slovo)` v poradí hodnôt
    pub kody: &'static [(u8, u32)],
    strom: &'static [Uzol],
}

impl KnihaPs {
    /// Index kódového slova z toku (bity po jednom; najdlhší kód má 20 bitov).
    pub fn dekoduj_index(&self, b: &mut Bity) -> Vysledok<u16> {
        // rovnaký prechod stromom ako v `huffman` (tam je funkcia súkromná)
        let mut u = 0usize;
        loop {
            let d = self.strom[u][b.citaj(1)? as usize];
            if d < 0 {
                return Ok((-(d + 1)) as u16);
            }
            u = d as usize;
        }
    }

    /// Hodnota jedného kódového slova (funkcia `ps_huff_dec`, príloha 8.B.1): rozdiel indexu parametra.
    pub fn citaj(&self, b: &mut Bity) -> Vysledok<i32> {
        Ok(self.dekoduj_index(b)? as i32 + self.od)
    }
}

/// IID hrubá, delta vo frekvencii.
pub static IID_DF_HRUBA: KnihaPs = KnihaPs {
    meno: "huff_iid_df[1]",
    tabulka: "8.B.4",
    od: -14,
    kody: &KODY_IID_DF_HRUBA,
    strom: &STROM_IID_DF_HRUBA,
};
/// IID hrubá, delta v čase.
pub static IID_DT_HRUBA: KnihaPs = KnihaPs {
    meno: "huff_iid_dt[1]",
    tabulka: "8.B.4",
    od: -14,
    kody: &KODY_IID_DT_HRUBA,
    strom: &STROM_IID_DT_HRUBA,
};
/// IID jemná, delta vo frekvencii.
pub static IID_DF_JEMNA: KnihaPs = KnihaPs {
    meno: "huff_iid_df[0]",
    tabulka: "8.B.3",
    od: -30,
    kody: &KODY_IID_DF_JEMNA,
    strom: &STROM_IID_DF_JEMNA,
};
/// IID jemná, delta v čase.
pub static IID_DT_JEMNA: KnihaPs = KnihaPs {
    meno: "huff_iid_dt[0]",
    tabulka: "8.B.3",
    od: -30,
    kody: &KODY_IID_DT_JEMNA,
    strom: &STROM_IID_DT_JEMNA,
};
/// ICC, delta vo frekvencii.
pub static ICC_DF: KnihaPs =
    KnihaPs { meno: "huff_icc_df", tabulka: "8.B.5", od: -7, kody: &KODY_ICC_DF, strom: &STROM_ICC_DF };
/// ICC, delta v čase.
pub static ICC_DT: KnihaPs =
    KnihaPs { meno: "huff_icc_dt", tabulka: "8.B.5", od: -7, kody: &KODY_ICC_DT, strom: &STROM_ICC_DT };
/// IPD, delta vo frekvencii.
pub static IPD_DF: KnihaPs =
    KnihaPs { meno: "huff_ipd_df", tabulka: "8.B.6", od: 0, kody: &KODY_IPD_DF, strom: &STROM_IPD_DF };
/// IPD, delta v čase.
pub static IPD_DT: KnihaPs =
    KnihaPs { meno: "huff_ipd_dt", tabulka: "8.B.6", od: 0, kody: &KODY_IPD_DT, strom: &STROM_IPD_DT };
/// OPD, delta vo frekvencii.
pub static OPD_DF: KnihaPs =
    KnihaPs { meno: "huff_opd_df", tabulka: "8.B.7", od: 0, kody: &KODY_OPD_DF, strom: &STROM_OPD_DF };
/// OPD, delta v čase.
pub static OPD_DT: KnihaPs =
    KnihaPs { meno: "huff_opd_dt", tabulka: "8.B.7", od: 0, kody: &KODY_OPD_DT, strom: &STROM_OPD_DT };

/// Všetkých desať kníh PS.
pub static KNIHY_PS: [&KnihaPs; 10] = [
    &IID_DF_HRUBA,
    &IID_DT_HRUBA,
    &IID_DF_JEMNA,
    &IID_DT_JEMNA,
    &ICC_DF,
    &ICC_DT,
    &IPD_DF,
    &IPD_DT,
    &OPD_DF,
    &OPD_DT,
];

/// Kniha pre IID: `cas` = `iid_dt = 1`, `jemna` = `iid_quant = 1` (režimy `iid_mode` 3–5, tab. 8.2).
pub fn kniha_iid(cas: bool, jemna: bool) -> &'static KnihaPs {
    match (jemna, cas) {
        (false, false) => &IID_DF_HRUBA,
        (false, true) => &IID_DT_HRUBA,
        (true, false) => &IID_DF_JEMNA,
        (true, true) => &IID_DT_JEMNA,
    }
}

/// Kniha pre ICC (`icc_dt`).
pub fn kniha_icc(cas: bool) -> &'static KnihaPs {
    if cas { &ICC_DT } else { &ICC_DF }
}

/// Kniha pre IPD (`ipd_dt`); index sa skladá modulo 8.
pub fn kniha_ipd(cas: bool) -> &'static KnihaPs {
    if cas { &IPD_DT } else { &IPD_DF }
}

/// Kniha pre OPD (`opd_dt`); index sa skladá modulo 8.
pub fn kniha_opd(cas: bool) -> &'static KnihaPs {
    if cas { &OPD_DT } else { &OPD_DF }
}

// -----------------------------------------------------------------------------------------------------------
// Režimy a kvantizačné mriežky (kap. 8.5.1, tab. 8.2 – 8.9)
// -----------------------------------------------------------------------------------------------------------

/// `nr_iid_par_tab` pre `iid_mode` 0–5 (6 a 7 vyhradené) – tab. 8.2.
pub const POCET_IID_PAR: [u8; 6] = [10, 20, 34, 10, 20, 34];
/// `nr_ipdopd_par_tab` pre `iid_mode` 0–5 – tab. 8.2 (IPD/OPD len v dolných pásmach).
pub const POCET_IPDOPD_PAR: [u8; 6] = [5, 11, 17, 5, 11, 17];
/// `nr_icc_par_tab` pre `icc_mode` 0–5 – tab. 8.5; režimy 0–2 miešajú postupom Ra, 3–5 postupom Rb.
pub const POCET_ICC_PAR: [u8; 6] = [10, 20, 34, 10, 20, 34];
/// `num_env_tab[frame_class][num_env_idx]` – tab. 8.7 (0 = žiadne nové parametre, podrží sa posledná sada).
pub const POCET_OBALOK: [[u8; 4]; 2] = [[0, 1, 2, 4], [1, 2, 3, 4]];
/// Bity poľa `border_position[e]` (tab. 8.1).
pub const BITY_HRANICE: u32 = 5;

/// IID v dB pre index −7 … 7 (prvok `i + 7`), predvolená mriežka – tab. 8.3.
#[rustfmt::skip]
pub const IID_HRUBA_DB: [f64; 15] = [
    -25.0, -18.0, -14.0, -10.0, -7.0, -4.0, -2.0, 0.0,
    2.0, 4.0, 7.0, 10.0, 14.0, 18.0, 25.0,
];
/// IID v dB pre index −15 … 15 (prvok `i + 15`), jemná mriežka – tab. 8.4.
#[rustfmt::skip]
pub const IID_JEMNA_DB: [f64; 31] = [
    -50.0, -45.0, -40.0, -35.0, -30.0, -25.0, -22.0, -19.0,
    -16.0, -13.0, -10.0, -8.0, -6.0, -4.0, -2.0, 0.0,
    2.0, 4.0, 6.0, 8.0, 10.0, 13.0, 16.0, 19.0,
    22.0, 25.0, 30.0, 35.0, 40.0, 45.0, 50.0,
];
/// Koherencia ρ pre index ICC 0 … 7 – tab. 8.6.
pub const ICC_RHO: [f64; 8] = [1.0, 0.937, 0.84118, 0.60092, 0.36764, 0.0, -0.589, -1.0];
/// IPD a OPD: hodnota indexu `i` (0 … 7) je `i·π/4` – tab. 8.9.
pub const KROK_FAZY: f64 = core::f64::consts::FRAC_PI_4;
/// Pri postupe Rb sa ρ menšie ako táto hodnota nahradí ňou (kap. 8.6.1.6.2.2).
pub const RHO_MIN_RB: f64 = 0.05;

// -----------------------------------------------------------------------------------------------------------
// Hybridná banka (kap. 8.6.1.3, tab. 8.10 – 8.12)
// -----------------------------------------------------------------------------------------------------------

/// Dĺžka prototypov hybridných filtrov (13 koeficientov, lineárna fáza).
pub const DLZKA_PROTOTYPU: usize = 13;
/// Oneskorenie hybridných filtrov v podvzorkoch QMF; nerozdelené pásma sa oneskoria o rovnako veľa.
pub const ONESKORENIE_HYBRIDU: usize = 6;

/// 10/20 pásiem: QMF pásmo 0 na 8 pod-pásiem, typ A (komplexná modulácia) – tab. 8.11 `g0`.
#[rustfmt::skip]
pub const PROTOTYP_20_Q8: [f64; DLZKA_PROTOTYPU] = [
    0.00746082949812, 0.02270420949825, 0.04546865930473, 0.07266113929591,
    0.09885108575264, 0.11793710567217, 0.125, 0.11793710567217,
    0.09885108575264, 0.07266113929591, 0.04546865930473, 0.02270420949825,
    0.00746082949812,
];
/// 10/20 pásiem: QMF pásma 1 a 2 na 2 pod-pásma, typ B (kosínus) – tab. 8.11 `g1,2`.
#[rustfmt::skip]
pub const PROTOTYP_20_Q2: [f64; DLZKA_PROTOTYPU] = [
    0.0, 0.01899487526049, 0.0, -0.07293139167538,
    0.0, 0.30596630545168, 0.5, 0.30596630545168,
    0.0, -0.07293139167538, 0.0, 0.01899487526049,
    0.0,
];
/// 34 pásiem: QMF pásmo 0 na 12 pod-pásiem, typ A – tab. 8.12 `g0`.
#[rustfmt::skip]
pub const PROTOTYP_34_Q12: [f64; DLZKA_PROTOTYPU] = [
    0.04081179924692, 0.03812810994926, 0.05144908135699, 0.06399831151592,
    0.07428313801106, 0.08100347892914, 0.08333333333333, 0.08100347892914,
    0.07428313801106, 0.06399831151592, 0.05144908135699, 0.03812810994926,
    0.04081179924692,
];
/// 34 pásiem: QMF pásmo 1 na 8 pod-pásiem, typ A – tab. 8.12 `g1`.
#[rustfmt::skip]
pub const PROTOTYP_34_Q8: [f64; DLZKA_PROTOTYPU] = [
    0.01565675600122, 0.03752716391991, 0.05417891378782, 0.08417044116767,
    0.10307344158036, 0.12222452249753, 0.125, 0.12222452249753,
    0.10307344158036, 0.08417044116767, 0.05417891378782, 0.03752716391991,
    0.01565675600122,
];
/// 34 pásiem: QMF pásma 2, 3, 4 na 4 pod-pásma, typ A – tab. 8.12 `g2,3,4`.
#[rustfmt::skip]
pub const PROTOTYP_34_Q4: [f64; DLZKA_PROTOTYPU] = [
    -0.05908211155639, -0.04871498374946, 0.0, 0.07778723915851,
    0.16486303567403, 0.23279856662996, 0.25, 0.23279856662996,
    0.16486303567403, 0.07778723915851, 0.0, -0.04871498374946,
    -0.05908211155639,
];

// -----------------------------------------------------------------------------------------------------------
// Dekorelátor (kap. 8.6.1.5, tab. 8.13 – 8.17) – hodnoty po oprave Cor 1 (bez závislosti od Fs)
// -----------------------------------------------------------------------------------------------------------

/// Počet článkov všepriepustného filtra (`NR_ALLPASS_LINKS`).
pub const POCET_CLANKOV: usize = 3;
/// Koeficienty článkov `a(m)` – tab. 8.13 (potvrdené Cor 1, tab. 8.34).
pub const ALLPASS_A: [f64; POCET_CLANKOV] = [0.65143905753106, 0.56471812200776, 0.48954165955695];
/// Oneskorenia článkov `d(m)` v podvzorkoch QMF – tab. 8.13, stĺpec 48 kHz; Cor 1 (tab. 8.34) ponechala
/// len tento.
pub const ALLPASS_D: [usize; POCET_CLANKOV] = [3, 4, 5];
/// Zlomkové oneskorenia článkov `q(m)` – tab. 8.16.
pub const ALLPASS_Q: [f64; POCET_CLANKOV] = [0.43, 0.75, 0.347];
/// Zlomkové oneskorenie `q_φ` celého filtra (kap. 8.6.1.5.2).
pub const Q_FI: f64 = 0.39;
/// Stredy hybridných pásiem `f_center_20(k)`, `k = 0 … 9` – tab. 8.14 (potvrdené Cor 1, tab. 8.35); pre
/// `k ≥ 10` platí `k + 1/2 − 7`.
pub const F_CENTER_20: [f64; 10] = [-0.375, -0.125, 0.125, 0.375, 0.625, 0.875, 1.25, 1.75, 2.25, 2.75];
/// Útlm špičky výkonu pri detekcii prechodov `α` – tab. 8.17 (48 kHz); Cor 1 (tab. 8.36) ponechala len túto.
pub const ALFA_UTLMU_SPICKY: f64 = 0.76592833836465;
/// `DECAY_SLOPE` – sklon útlmu všepriepustného filtra nad `DECAY_CUTOFF`.
pub const SKLON_UTLMU: f64 = 0.05;
/// `γ` – váha prechodu v detektore (kap. 8.6.1.5.3; [!] vzorce zisku opravila Cor 1 – overiť).
pub const GAMA_PRECHODU: f64 = 1.5;
/// `aSmooth` – vyhladenie výkonu v detektore; Cor 1: pevne 0,25 (SP-040428 mal 0,6 pod 32 kHz).
pub const A_SMOOTH: f64 = 0.25;
/// Oneskorenie (podvzorky QMF) pásiem nad všepriepustnými pásmami po `SHORT_DELAY_BAND` (kap. 8.6.1.5.2).
pub const DLHE_ONESKORENIE: usize = 14;
/// Oneskorenie najvyšších pásiem od `SHORT_DELAY_BAND`.
pub const KRATKE_ONESKORENIE: usize = 1;

/// Rozmery podľa konfigurácie (index 0 = 10/20 stereo pásiem, 1 = 34 pásiem).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RozmeryPs {
    /// `NR_PAR_BANDS` – počet pásiem parametrov
    pub pasma_parametrov: usize,
    /// `NR_BANDS` – počet hybridných pod-pásiem
    pub hybridne_pasma: usize,
    /// `DECAY_CUTOFF` – prvé pásmo so sklonom útlmu
    pub zaciatok_utlmu: usize,
    /// `NR_ALLPASS_BANDS` – pásma so všepriepustným filtrom (Cor 1: 30 / 50)
    pub allpass_pasma: usize,
    /// `SHORT_DELAY_BAND` – prvé pásmo s krátkym oneskorením (Cor 1: 42 / 62)
    pub kratke_od: usize,
}

/// Konfigurácia 10/20 stereo pásiem (základná úroveň, príloha 8.A.4).
pub const ROZMERY_20: RozmeryPs = RozmeryPs {
    pasma_parametrov: 20,
    hybridne_pasma: 71,
    zaciatok_utlmu: 10,
    allpass_pasma: 30,
    kratke_od: 42,
};
/// Konfigurácia 34 stereo pásiem.
pub const ROZMERY_34: RozmeryPs = RozmeryPs {
    pasma_parametrov: 34,
    hybridne_pasma: 91,
    zaciatok_utlmu: 32,
    allpass_pasma: 50,
    kratke_od: 62,
};

#[cfg(test)]
mod skusky {
    use super::*;

    /// Zapisovač bitov len pre skúšky (najvyšší bit bajtu prvý, ako [`Bity`]).
    #[derive(Default)]
    struct Zapis {
        d: Vec<u8>,
        n: usize,
    }

    impl Zapis {
        fn kod(&mut self, (dlzka, slovo): (u8, u32)) {
            for i in (0..dlzka as u32).rev() {
                if self.n.is_multiple_of(8) {
                    self.d.push(0);
                }
                if (slovo >> i) & 1 == 1 {
                    *self.d.last_mut().unwrap() |= 0x80 >> (self.n % 8);
                }
                self.n += 1;
            }
        }
    }

    #[test]
    fn pocty_a_rozsahy_knih() {
        let ocakavane = [
            ("huff_iid_df[1]", -14, 29),
            ("huff_iid_dt[1]", -14, 29),
            ("huff_iid_df[0]", -30, 61),
            ("huff_iid_dt[0]", -30, 61),
            ("huff_icc_df", -7, 15),
            ("huff_icc_dt", -7, 15),
            ("huff_ipd_df", 0, 8),
            ("huff_ipd_dt", 0, 8),
            ("huff_opd_df", 0, 8),
            ("huff_opd_dt", 0, 8),
        ];
        for (k, (meno, od, n)) in KNIHY_PS.iter().zip(ocakavane) {
            assert_eq!((k.meno, k.od, k.kody.len()), (meno, od, n));
        }
        // rozsah rozdielov sedí s mriežkou: hrubá −7…7 → ±14, jemná −15…15 → ±30, ICC 0…7 → ±7
        assert_eq!(IID_DF_HRUBA.od, -2 * (IID_HRUBA_DB.len() as i32 / 2));
        assert_eq!(IID_DF_JEMNA.od, -2 * (IID_JEMNA_DB.len() as i32 / 2));
        assert_eq!(ICC_DF.od, -(ICC_RHO.len() as i32 - 1));
    }

    #[test]
    fn knihy_bez_predpony_a_uplne() {
        for k in KNIHY_PS {
            let mut intervaly: Vec<(u64, u64)> = k
                .kody
                .iter()
                .map(|&(dlzka, slovo)| {
                    assert!((1..=20).contains(&dlzka), "{}: dĺžka {dlzka}", k.meno);
                    assert!(slovo >> dlzka == 0, "{}: slovo {slovo:#x} dlhšie ako {dlzka}", k.meno);
                    let sirka = 1u64 << (32 - dlzka);
                    (u64::from(slovo) * sirka, sirka)
                })
                .collect();
            intervaly.sort();
            let mut koniec = 0u64;
            for (zaciatok, sirka) in intervaly {
                assert_eq!(zaciatok, koniec, "{}: medzera alebo predpona", k.meno);
                koniec = zaciatok + sirka;
            }
            assert_eq!(koniec, 1u64 << 32, "{}: Kraftov súčet nie je 1", k.meno);
            // hodnota 0 má najkratší kód (1 bit)
            assert_eq!(k.kody[(-k.od) as usize].0, 1, "{}", k.meno);
        }
    }

    #[test]
    fn kazdy_kod_sa_dekoduje_na_svoju_hodnotu() {
        for k in KNIHY_PS {
            for (i, &kod) in k.kody.iter().enumerate() {
                for zvysok in [(8u8, 0u32), (8, 0xFF)] {
                    let mut z = Zapis::default();
                    z.kod(kod);
                    z.kod(zvysok);
                    let mut b = Bity::nove(&z.d);
                    assert_eq!(k.citaj(&mut b).unwrap(), i as i32 + k.od, "{} index {i}", k.meno);
                    assert_eq!(b.poloha(), kod.0 as usize);
                }
            }
            // dlhý tok všetkých kódov v obrátenom poradí
            let mut z = Zapis::default();
            for &kod in k.kody.iter().rev() {
                z.kod(kod);
            }
            let mut b = Bity::nove(&z.d);
            for i in (0..k.kody.len()).rev() {
                assert_eq!(k.dekoduj_index(&mut b).unwrap() as usize, i, "{}", k.meno);
            }
        }
    }

    #[test]
    fn vyber_knih() {
        assert_eq!(kniha_iid(false, false).meno, "huff_iid_df[1]");
        assert_eq!(kniha_iid(true, false).meno, "huff_iid_dt[1]");
        assert_eq!(kniha_iid(false, true).meno, "huff_iid_df[0]");
        assert_eq!(kniha_iid(true, true).meno, "huff_iid_dt[0]");
        assert_eq!(kniha_icc(true).meno, "huff_icc_dt");
        assert_eq!(kniha_ipd(false).meno, "huff_ipd_df");
        assert_eq!(kniha_opd(true).meno, "huff_opd_dt");
    }

    #[test]
    fn mriezky() {
        for m in [&IID_HRUBA_DB[..], &IID_JEMNA_DB[..]] {
            assert!(m.windows(2).all(|w| w[0] < w[1]), "IID rastie");
            for (a, b) in m.iter().zip(m.iter().rev()) {
                assert_eq!(*a, -*b, "IID je súmerná okolo 0");
            }
        }
        assert_eq!((IID_HRUBA_DB[14], IID_JEMNA_DB[30]), (25.0, 50.0));
        // prahy kodéra 3GPP (TS 126 405, tab. 3) sú stredy medzi susednými hodnotami hrubej mriežky
        let prahy = [-21.5, -16.0, -12.0, -8.5, -5.5, -3.0, -1.0, 1.0, 3.0, 5.5, 8.5, 12.0, 16.0, 21.5];
        for (w, p) in IID_HRUBA_DB.windows(2).zip(prahy) {
            assert_eq!((w[0] + w[1]) / 2.0, p);
        }
        assert_eq!((ICC_RHO[0], ICC_RHO[5], ICC_RHO[7]), (1.0, 0.0, -1.0));
        assert!(ICC_RHO.windows(2).all(|w| w[0] > w[1]), "ρ klesá");
        // režimy: IPD/OPD najviac toľko ako IID
        for (i, o) in POCET_IID_PAR.iter().zip(POCET_IPDOPD_PAR) {
            assert!(o < *i);
        }
        assert_eq!(POCET_IID_PAR, POCET_ICC_PAR);
        assert_eq!(POCET_OBALOK[1][3], 4);
    }

    /// Súčet všetkých pod-pásiem jedného QMF pásma: `Σ_q G_q(n)`.
    fn sucet_podpasiem(g: &[f64; DLZKA_PROTOTYPU], q: usize, typ_b: bool) -> Vec<(f64, f64)> {
        (0..DLZKA_PROTOTYPU)
            .map(|n| {
                let t = n as f64 - ONESKORENIE_HYBRIDU as f64;
                let (mut re, mut im) = (0.0, 0.0);
                for i in 0..q {
                    if typ_b {
                        re += g[n] * (2.0 * core::f64::consts::PI / q as f64 * i as f64 * t).cos();
                    } else {
                        let u = 2.0 * core::f64::consts::PI / q as f64 * (i as f64 + 0.5) * t;
                        re += g[n] * u.cos();
                        im += g[n] * u.sin();
                    }
                }
                (re, im)
            })
            .collect()
    }

    #[test]
    fn prototypy_suhlas_a_dokonala_rekonstrukcia() {
        let vsetky = [
            (&PROTOTYP_20_Q8, 8, false),
            (&PROTOTYP_20_Q2, 2, true),
            (&PROTOTYP_34_Q12, 12, false),
            (&PROTOTYP_34_Q8, 8, false),
            (&PROTOTYP_34_Q4, 4, false),
        ];
        for (g, q, typ_b) in vsetky {
            // lineárna fáza: súmernosť okolo stredu
            for (a, b) in g.iter().zip(g.iter().rev()) {
                assert_eq!(a, b, "Q = {q}: súmernosť");
            }
            assert!((g[ONESKORENIE_HYBRIDU] - 1.0 / q as f64).abs() < 1e-13, "Q = {q}: stred = 1/Q");
            // syntéza je súčet pod-pásiem → súčet filtrov musí byť čisté oneskorenie o 6 podvzorkov
            for (n, (re, im)) in sucet_podpasiem(g, q, typ_b).into_iter().enumerate() {
                let ciel = if n == ONESKORENIE_HYBRIDU { 1.0 } else { 0.0 };
                assert!((re - ciel).abs() < 1e-12 && im.abs() < 1e-12, "Q = {q}, n = {n}: {re} {im}");
            }
        }
    }

    #[test]
    fn dekorelator() {
        assert!(
            ALLPASS_A.windows(2).all(|w| w[0] > w[1]) && ALLPASS_A.iter().all(|a| (0.0..1.0).contains(a))
        );
        assert_eq!(ALLPASS_D, [3, 4, 5]);
        assert!(ALLPASS_Q.iter().all(|q| (0.0..1.0).contains(q)));
        assert!(F_CENTER_20.windows(2).all(|w| w[0] < w[1]));
        // stredy QMF pásiem 1 a 2 rozdelených na dve polovice a nadväznosť na vzorec k + 1/2 − 7 pre k ≥ 10
        assert_eq!(&F_CENTER_20[6..], &[1.25, 1.75, 2.25, 2.75]);
        assert_eq!(F_CENTER_20[9] + 0.75, 10.0 + 0.5 - 7.0);
        assert!((0.0..1.0).contains(&ALFA_UTLMU_SPICKY));
        for r in [ROZMERY_20, ROZMERY_34] {
            assert!(r.zaciatok_utlmu < r.allpass_pasma && r.allpass_pasma < r.kratke_od);
            assert!(r.kratke_od < r.hybridne_pasma);
        }
        // hybridné pásma: 10/20 → 6 + 2 + 2 z troch QMF pásiem a 61 ďalších; 34 → 12 + 8 + 4 + 4 + 4 a 59
        assert_eq!(ROZMERY_20.hybridne_pasma, 10 + 61);
        assert_eq!(ROZMERY_34.hybridne_pasma, 32 + 59);
    }
}
