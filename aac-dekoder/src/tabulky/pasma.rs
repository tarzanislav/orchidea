//! **Pásma škálovacích faktorov** (`swb_offset`, `num_swb`) a vzorkovacie frekvencie podľa indexu – N2203
//! podčasť 4, kap. 2.1.1.1 (tabuľka `sampling_frequency_index`), kap. 2.3.4.4 a tab. 2.3 – 2.11.
//!
//! Každá tabuľka je zoznam hraníc: pásmo `swb` tvoria koeficienty `t[swb] … t[swb + 1] − 1`, prvá hranica
//! je 0, posledná 1024 (dlhé okno) alebo 128 (krátke okno); `num_swb = t.len() − 1`. Hodnoty pre okná 1920
//! a 240 (rámec 960, v texte v zátvorkách) tu nie sú – AAC-LC s rámcom 1024 ich nepotrebuje.
//!
//! **64, 88,2 a 96 kHz (index 2, 1, 0)** – FCD 14496-3 (WG11 N2203 = SC29 N2603), podčasť 4,
//! tab. 2.12–2.15, str. 70–71: odrezaný súbor ich mal len začaté (str. 71); úplné PDF FCD (1084 strán) overilo
//! vlákno A 5. 12. 2026 textom aj obrázkom strany (pomocník H23). **Druhý, nezávislý zdroj je meranie**
//! (pomocník H22, plán C, príklad `zmeraj_pasma`) na konformančných tokoch ISO/IEC 14496-26: hranice, ktoré
//! rámce potrebujú, vyplynú z toho, že každý rámec sedí do posledného bitu, ostatné z výstupu proti vzoru PCM
//! ISO – pozri [`SWB_DLHE_64`]. Ďalšie kontroly z dostupného textu: prvé dva riadky stĺpcov tab. 2.12 na
//! str. 71 (`[1] = 4`, `[24] = 172`, `[25] = 192`, `num_swb_long_window` = 47) a tabuľka prediktorov
//! (kap. 3.5.2: 64 kHz `swb_offset[38] = 664`, 88,2 a 96 kHz `swb_offset[33] = 512`).
//!
//! **Čo chýba** (funkcie vrátia `None`): indexy 12–15 sú v N2203 vyhradené (12 = 7350 Hz je z novšej normy).
//!
//! **Pôvod tab. 2.10 a 2.11 (22,05 a 24 kHz):** dostupný súbor PDF je odrezaný – končí uprostred prúdu obsahu
//! str. 71, preto výťah textu končí na str. 70 hlavičkou tab. 2.10. Prúd je komprimovaný LZW, ktorý sa dá
//! dekódovať aj odrezaný: oba stĺpce tab. 2.10 (48 hraníc) a celá tab. 2.11 (16 hraníc) v ňom sú úplné.
//! Kontroly: počty 47 a 15 z hlavičiek tabuliek, šírky pásiem sú násobky 4 a súhlas s tabuľkou prediktorov
//! (N2203 kap. 3.5.2: pri 22,05 a 24 kHz 41 pásiem = 652 koeficientov) – pozri skúšky.

/// Vzorkovacie frekvencie (Hz) podľa `sampling_frequency_index` 0x0–0xb (N2203 kap. 2.1.1.1); 0xc–0xf sú
/// vyhradené.
pub const FREKVENCIE_N2203: [u32; 12] =
    [96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025, 8_000];

/// Frekvencia podľa indexu (0–11), inak `None`.
pub fn frekvencia(index: u8) -> Option<u32> {
    FREKVENCIE_N2203.get(index as usize).copied()
}

/// Dĺžka spektra dlhého okna (počet koeficientov, rámec 1024).
pub const KOEFICIENTY_DLHE: u16 = 1024;
/// Dĺžka spektra krátkeho okna.
pub const KOEFICIENTY_KRATKE: u16 = 128;

/// Bity poľa `max_sfb` v `ics_info`: dlhé okná 6, krátke 4 (N2203 tab. 1-25). Hornou hranicou `max_sfb` je
/// `num_swb` okna ([`pocet_pasiem_dlhe`], [`pocet_pasiem_kratke`]).
pub const BITY_MAX_SFB_DLHE: u32 = 6;
/// Bity poľa `max_sfb` pri osem krátkych oknách.
pub const BITY_MAX_SFB_KRATKE: u32 = 4;

/// Hranice pásiem (`swb_offset`), dlhé okná pri 44,1 a 48 kHz – N2203 tab. 2.3 (49 pásiem).
pub static SWB_DLHE_48: [u16; 50] = [
    0, 4, 8, 12, 16, 20, 24, 28, 32, 36, 40, 48, 56, 64, 72, 80, 88, 96, 108, 120, 132, 144, 160, 176, 196,
    216, 240, 264, 292, 320, 352, 384, 416, 448, 480, 512, 544, 576, 608, 640, 672, 704, 736, 768, 800, 832,
    864, 896, 928, 1024,
];

/// Hranice pásiem, krátke okná pri 32, 44,1 a 48 kHz – N2203 tab. 2.4 (14 pásiem).
pub static SWB_KRATKE_48: [u16; 15] = [0, 4, 8, 12, 16, 20, 28, 36, 44, 56, 68, 80, 96, 112, 128];

/// Hranice pásiem, dlhé okná pri 32 kHz – N2203 tab. 2.5 (51 pásiem).
pub static SWB_DLHE_32: [u16; 52] = [
    0, 4, 8, 12, 16, 20, 24, 28, 32, 36, 40, 48, 56, 64, 72, 80, 88, 96, 108, 120, 132, 144, 160, 176, 196,
    216, 240, 264, 292, 320, 352, 384, 416, 448, 480, 512, 544, 576, 608, 640, 672, 704, 736, 768, 800, 832,
    864, 896, 928, 960, 992, 1024,
];

/// Hranice pásiem, dlhé okná pri 22,05 a 24 kHz – N2203 tab. 2.10 (47 pásiem; str. 70–71, pozri vyššie).
pub static SWB_DLHE_24: [u16; 48] = [
    0, 4, 8, 12, 16, 20, 24, 28, 32, 36, 40, 44, 52, 60, 68, 76, 84, 92, 100, 108, 116, 124, 136, 148, 160,
    172, 188, 204, 220, 240, 260, 284, 308, 336, 364, 396, 432, 468, 508, 552, 600, 652, 704, 768, 832, 896,
    960, 1024,
];

/// Hranice pásiem, krátke okná pri 22,05 a 24 kHz – N2203 tab. 2.11 (15 pásiem; str. 71).
pub static SWB_KRATKE_24: [u16; 16] = [0, 4, 8, 12, 16, 20, 24, 28, 36, 44, 52, 64, 76, 92, 108, 128];

/// Hranice pásiem, dlhé okná pri 11,025, 12 a 16 kHz – N2203 tab. 2.8 (43 pásiem).
pub static SWB_DLHE_16: [u16; 44] = [
    0, 8, 16, 24, 32, 40, 48, 56, 64, 72, 80, 88, 100, 112, 124, 136, 148, 160, 172, 184, 196, 212, 228, 244,
    260, 280, 300, 320, 344, 368, 396, 424, 456, 492, 532, 572, 616, 664, 716, 772, 832, 896, 960, 1024,
];

/// Hranice pásiem, krátke okná pri 11,025, 12 a 16 kHz – N2203 tab. 2.9 (15 pásiem).
pub static SWB_KRATKE_16: [u16; 16] = [0, 4, 8, 12, 16, 20, 24, 28, 32, 40, 48, 60, 72, 88, 108, 128];

/// Hranice pásiem, dlhé okná pri 8 kHz – N2203 tab. 2.6 (v texte chybne očíslovaná „8.6“; 40 pásiem).
pub static SWB_DLHE_8: [u16; 41] = [
    0, 12, 24, 36, 48, 60, 72, 84, 96, 108, 120, 132, 144, 156, 172, 188, 204, 220, 236, 252, 268, 288, 308,
    328, 348, 372, 396, 420, 448, 476, 508, 544, 580, 620, 664, 712, 764, 820, 880, 944, 1024,
];

/// Hranice pásiem, krátke okná pri 8 kHz – N2203 tab. 2.7 (v texte chybne očíslovaná „8.7“; 15 pásiem).
pub static SWB_KRATKE_8: [u16; 16] = [0, 4, 8, 12, 16, 20, 24, 28, 36, 44, 52, 60, 72, 88, 108, 128];

/// Hranice pásiem, dlhé okná pri 64 kHz (47 pásiem). **\[F\]** dva nezávislé zdroje: FCD 14496-3 (WG11 N2203
/// = SC29 N2603), podčasť 4, tab. 2.12–2.15, str. 70–71, a **meranie H22** (plán C, príklad `zmeraj_pasma`,
/// CI 47523774667, 5. 12. 2026) na 15 konformančných tokoch ISO/IEC 14496-26 pri 64 kHz: všetkých 14 183 rámcov
/// sedí do posledného bitu; hranice, ktoré rámce potrebujú – dlhé `[0]…[40]`, krátke `[0]…[10]` – vyšli bez
/// znalosti tabuľky zhodne s FCD a každú inú hodnotu medzi susedmi vylúči aspoň jeden rámec (50 z 50). Skutočný
/// dekodér proti vzorom PCM ISO: K ≥ 16 pri 10 z 11 tokov bez PNS (al14_64 nesedí pri žiadnom `TNS_MAX_BANDS`
/// a FFmpeg rovnako – nie je to tabuľkou). Hranice `[41]…[46]` žiadny rámec nepotrebuje – tie má len FCD.
pub static SWB_DLHE_64: [u16; 48] = [
    0, 4, 8, 12, 16, 20, 24, 28, 32, 36, 40, 44, 48, 52, 56, 64, 72, 80, 88, 100, 112, 124, 140, 156, 172,
    192, 216, 240, 268, 304, 344, 384, 424, 464, 504, 544, 584, 624, 664, 704, 744, 784, 824, 864, 904, 944,
    984, 1024,
];

/// Hranice pásiem, dlhé okná pri 88,2 a 96 kHz (41 pásiem). **\[F\]** FCD 14496-3 (WG11 N2203 = SC29 N2603),
/// podčasť 4, tab. 2.12–2.15, str. 70–71, a meranie H22 ako pri [`SWB_DLHE_64`]: 88,2 kHz 14 tokov, 13 244 rámcov,
/// 96 kHz 15 tokov, 16 663 rámcov – všetky sedia do bitu; rozborom zmerané `[0]…[34]`, `[36]`, `[37]` (88,2) a
/// `[0]…[34]`, `[40]` (96) zhodne s FCD; K ≥ 16 pri 9 z 11 tokov bez PNS na každej frekvencii (al07 s CCE a al14
/// nesedia pri žiadnom `TNS_MAX_BANDS`, FFmpeg rovnako). Ostatné hranice má len FCD.
pub static SWB_DLHE_96: [u16; 42] = [
    0, 4, 8, 12, 16, 20, 24, 28, 32, 36, 40, 44, 48, 52, 56, 64, 72, 80, 88, 96, 108, 120, 132, 144, 156,
    172, 188, 212, 240, 276, 320, 384, 448, 512, 576, 640, 704, 768, 832, 896, 960, 1024,
];

/// Hranice pásiem, krátke okná pri 64, 88,2 a 96 kHz (12 pásiem). **\[F\]** FCD 14496-3 (WG11 N2203 = SC29
/// N2603), podčasť 4, tab. 2.12–2.15, str. 70–71, a meranie H22 ako pri [`SWB_DLHE_64`]: rozborom `[0]…[10]`
/// (64 kHz), `[0]…[9]` (88,2) a `[0]…[8]` (96) zhodne s FCD; `num_swb` 12 pri 88,2 a 96 kHz aj z TNS.
pub static SWB_KRATKE_96: [u16; 13] = [0, 4, 8, 12, 16, 20, 24, 32, 40, 48, 64, 92, 128];

/// `swb_offset_long_window` podľa `sampling_frequency_index` (dlhé okno, štart a stop); `None` pri
/// vyhradených indexoch.
pub fn swb_offset_dlhe(index: u8) -> Option<&'static [u16]> {
    match index {
        0 | 1 => Some(&SWB_DLHE_96),
        2 => Some(&SWB_DLHE_64),
        3 | 4 => Some(&SWB_DLHE_48),
        5 => Some(&SWB_DLHE_32),
        6 | 7 => Some(&SWB_DLHE_24),
        8..=10 => Some(&SWB_DLHE_16),
        11 => Some(&SWB_DLHE_8),
        _ => None,
    }
}

/// `swb_offset_short_window` podľa `sampling_frequency_index` (krátke okno); `None` ako pri
/// [`swb_offset_dlhe`].
pub fn swb_offset_kratke(index: u8) -> Option<&'static [u16]> {
    match index {
        0..=2 => Some(&SWB_KRATKE_96),
        3..=5 => Some(&SWB_KRATKE_48),
        6 | 7 => Some(&SWB_KRATKE_24),
        8..=10 => Some(&SWB_KRATKE_16),
        11 => Some(&SWB_KRATKE_8),
        _ => None,
    }
}

/// Hranice pásiem pre okno: `kratke` = EIGHT_SHORT_SEQUENCE, inak dlhé okno.
pub fn swb_offset(index: u8, kratke: bool) -> Option<&'static [u16]> {
    if kratke { swb_offset_kratke(index) } else { swb_offset_dlhe(index) }
}

/// `num_swb_long_window` – počet pásiem dlhého okna (a najväčšie dovolené `max_sfb`).
pub fn pocet_pasiem_dlhe(index: u8) -> Option<usize> {
    swb_offset_dlhe(index).map(|t| t.len() - 1)
}

/// `num_swb_short_window` – počet pásiem krátkeho okna (a najväčšie dovolené `max_sfb`).
pub fn pocet_pasiem_kratke(index: u8) -> Option<usize> {
    swb_offset_kratke(index).map(|t| t.len() - 1)
}
