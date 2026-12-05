//! **Tabuľky AAC-LC z N2203** (P3, pomocník H14 pre prúd D): Huffmanove knihy škálovacích faktorov a spektra
//! 1–11, pásma škálovacích faktorov (`swb_offset`, `num_swb`) podľa vzorkovacej frekvencie a číselné
//! konštanty syntaxe.
//!
//! **Zdroj (R-AAC-1):** verejný pracovný návrh MPEG N2203 (ISO/IEC JTC1/SC29 N2603, FCD 14496-3, 1998),
//! podčasť 4 „T/F“ – súbory `tfs` (syntax, sémantika, tab. 2.x) a `tft` (nástroje, príloha A). V kóde sú len
//! čísla z tabuliek a vlastné komentáre; odkazy „N2203 tab. …“ a „kap. …“ sú na čísla v tomto texte.
//!
//! **Moduly:**
//! - [`huffman`] – dekódovanie kníh zo [`Bity`](crate::bity::Bity): rozdiel škálovacieho faktora,
//!   index a hodnoty n-tice spektra, bity znamienka a únikové postupnosti knihy ESC,
//! - [`knihy`] – samotné knihy `(dĺžka, kódové slovo)` – N2203 tab. A.1 – A.12,
//! - [`pasma`] – frekvencie podľa indexu, hranice pásiem dlhých a krátkych okien, počty pásiem.
//!
//! **Čo v dostupnom texte nie je** (a preto ani tu): pásma pre 96, 88,2 a 64 kHz boli len v úplnom texte FCD
//! (doplnené 5. 12. a zmerané na tokoch ISO/IEC 14496-26 – pozri [`pasma`]); hodnoty `TNS_MAX_BANDS` a `TNS_MAX_ORDER` – text ich nazýva parametrami profilu a odkazuje na kapitolu
//! profilov, ktorá v dostupných súboroch chýba; tabuľka predvolených rozložení kanálov
//! (`channel_configuration`) – v texte je na jej mieste len nefunkčný krížový odkaz.

pub mod huffman;
pub mod knihy;
pub mod pasma;
pub mod ps;
pub mod sbr;
#[cfg(test)]
mod skusky;

pub use huffman::{
    KNIHY_SPEKTRA, KnihaSpektra, citaj_unik, dekoduj_index_sf, dekoduj_rozdiel_sf, kniha_spektra,
};
pub use pasma::{
    FREKVENCIE_N2203, frekvencia, pocet_pasiem_dlhe, pocet_pasiem_kratke, swb_offset, swb_offset_dlhe,
    swb_offset_kratke,
};

/// Kniha ZERO_HCB – pásmo bez škálovacieho faktora aj spektra (N2203 kap. 3.3.2). Čísla 13–15 (šum,
/// intenzita) sú v [`crate::spektrum`].
pub const KNIHA_NULOVA: u8 = 0;
/// FIRST_PAIR_HCB – knihy od 5 vyššie kódujú dvojice, nižšie štvorice.
pub const PRVA_KNIHA_DVOJIC: u8 = 5;
/// ESC_HCB – kniha s únikovými postupnosťami.
pub const KNIHA_ESC: u8 = 11;
/// Kniha 12 je vyhradená (N2203 kap. 3.3.3).
pub const KNIHA_VYHRADENA: u8 = 12;
/// ESC_FLAG – hodnota zložky knihy 11, za ktorou nasleduje úniková postupnosť.
pub const ESC_HODNOTA: u8 = 16;
/// Index kódového slova knihy škálovacích faktorov mínus tento posun je rozdiel −60 … +60 (N2203 tab. 3.1,
/// „index_offset“).
pub const POSUN_INDEXU_SF: i32 = 60;

/// Bity poľa `sect_len_incr` v `section_data`: dlhé okná 5, krátke 3 (N2203 tab. 1-27); hodnota zo samých
/// jednotiek (31, resp. 7) znamená „pokračuj ďalším poľom“.
pub const BITY_DLZKY_SEKCIE_DLHE: u32 = 5;
/// Bity poľa `sect_len_incr` pri osem krátkych oknách.
pub const BITY_DLZKY_SEKCIE_KRATKE: u32 = 3;
/// Bity poľa `sect_cb` (číslo knihy sekcie).
pub const BITY_KNIHY_SEKCIE: u32 = 4;

/// Dĺžky polí `tns_data` pre jeden typ okna (N2203 tab. 1-29 a kap. 3.8.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BityTns {
    /// `n_filt` – počet filtrov okna
    pub pocet_filtrov: u32,
    /// `length` – dĺžka úseku filtra v pásmach
    pub dlzka: u32,
    /// `order` – rád filtra
    pub rad: u32,
}

/// TNS pri oknách s 1024 koeficientmi (aj štart a stop).
pub const BITY_TNS_DLHE: BityTns = BityTns { pocet_filtrov: 2, dlzka: 6, rad: 5 };
/// TNS pri krátkych oknách so 128 koeficientmi.
pub const BITY_TNS_KRATKE: BityTns = BityTns { pocet_filtrov: 1, dlzka: 4, rad: 3 };
/// Rozlíšenie koeficientu TNS v bitoch je `coef_res + 3` (3 alebo 4); prenáša sa o `coef_compress` bitov
/// menej (N2203 kap. 3.8.2 a 3.8.3).
pub const ZAKLAD_ROZLISENIA_TNS: u32 = 3;

/// Typy prvkov `id_syn_ele` v `raw_data_block` (3 bity, N2203 kap. 2.3.1).
pub mod prvok {
    /// single_channel_element
    pub const SCE: u8 = 0;
    /// channel_pair_element
    pub const CPE: u8 = 1;
    /// coupling_channel_element
    pub const CCE: u8 = 2;
    /// lfe_channel_element
    pub const LFE: u8 = 3;
    /// data_stream_element
    pub const DSE: u8 = 4;
    /// program_config_element
    pub const PCE: u8 = 5;
    /// fill_element
    pub const FIL: u8 = 6;
    /// koniec `raw_data_block` (ID_END)
    pub const END: u8 = 7;
}

/// Mierka zisku kanála väzby (CCE) podľa `gain_element_scale` 0–3 ako exponent dvojky: `cc_scale = 2^e`,
/// teda krok 0,75 / 1,5 / 3 / 6 dB (N2203 kap. 3.7.3.4).
pub const EXPONENT_MIERKY_CCE: [f64; 4] = [0.125, 0.25, 0.5, 1.0];

/// NOISE_OFFSET náhrady šumom (PNS): počiatočná energia DPCM je `global_gain − 90 − 256` a prvé pásmo šumu
/// nesie 9-bitové číslo bez znamienka (N2203 tab. 1-28 a kap. 3.14.3). Porovnaj s hypotézou
/// [`crate::spektrum::POSUN_SUMU`].
pub const POSUN_ENERGIE_SUMU: i32 = 90;
/// Posun 9-bitovej prvej hodnoty energie šumu (pozri [`POSUN_ENERGIE_SUMU`]).
pub const POSUN_PCM_SUMU: i32 = 256;
/// Bity prvej (priamo zapísanej) energie šumu v `scale_factor_data`.
pub const BITY_PCM_SUMU: u32 = 9;
