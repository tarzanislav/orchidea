//! **Vlastný dekodér zvuku AAC** (prúd D, časť D4) – MPEG-2/MPEG-4 AAC-LC, neskôr HE-AAC v1 (SBR) a v2 (PS).
//!
//! Cieľ: LÝRA prehrá AAC (MP4/M4A, MPEG-TS, ADTS, internetové rádio) vlastným kódom – bez FFmpeg v krabičke.
//! Kontajnery (ADTS, LATM/LOAS, AudioSpecificConfig z MP4/MKV) ostávajú v balíku `media`; ten tento balík
//! zapojí ako dekodér zvuku pre `Kodek::Aac`.
//!
//! **Zdroje** (len voľné; zdrojový kód iných dekodérov sa neotvára):
//! - **R-AAC-1 (rozhodnutie vlastníka 2. 12. 2026):** tabuľky a syntax AAC podľa verejného pracovného návrhu MPEG
//!   **N2203** (FCD 14496-3, 1998, podčasť 4 „T/F coder“) – obdoba precedensu CD 11172-3 pri MP3. PDF sa len
//!   číta, do repozitára nejde; v kóde sú len vlastné tabuľky s odkazom „N2203 tab. …“. **Text (4. 12. 2026):**
//!   ISO/IEC JTC 1/SC 29 **N 2603** (= WG 11 N2203, 29. 5. 1998, prístup „Open“) z verejného priečinka sekretariátu
//!   SC 29 (ITSCJ), kópia vo webovom archíve; súbor syntaxe (t4tfs) je odrezaný na strane 71 – chýbali pásma 64 a
//!   88,2/96 kHz (tab. 2.12 – 2.15 doplnené 5. 12. z úplného textu FCD a **zmerané** na tokoch ISO/IEC 14496-26 –
//!   plán C, H22), `TNS_MAX_BANDS`/`TNS_MAX_ORDER` (v N2203 nie sú vôbec) a predvolené `channel_configuration`.
//! - 3GPP TS 26.403 (kodér AAC: MDCT, okná, sekvencie okien, kvantovanie), ARIB STD-B32, RFC 6416,
//!   US 5,357,594 (okno KBD), odborné články (Princen–Johnson–Bradley – TDAC).
//! - Overenie: konformančné toky ISO/IEC 14496-26 (ISO PAS) a FFmpeg len ako nezávislý rozhodca v CI.
//!
//! **Moduly** (každá časť v osobitnom súbore, aby sa súbežná práca nezrážala):
//! - [`banka`] – banka filtrov syntézy (D4b-3): IMDCT 2048/256, okná sínus a KBD, sekvencie okien, prekrytie.
//! - [`bity`] – čítačka bitov s kontrolou konca (prúd D).
//! - [`dekoder`] – dekodér `DekoderAac` (raw_data_block → 1024 vzoriek na kanál), rámce ADTS, poradie kanálov.
//! - [`konfiguracia`] – `AudioSpecificConfig` a hlavička ADTS (D4a, prúd D).
//! - [`latm`] – LATM a LOAS (`StreamMuxConfig`, `AudioMuxElement`) pre MPEG-TS a DVB.
//! - [`ps`] – parametrické stereo HE-AAC v2 (D4d, základná úroveň podľa 3GPP SP-040428 a Cor 1): syntax `ps_data`,
//!   34 → 20 pásiem, hybridná banka, dekorelátor, miešanie Ra.
//! - [`sbr`] – SBR pre HE-AAC (D4d): banky QMF (aj 32-pásmová syntéza „downsampled“), frekvenčné tabuľky,
//!   záplaty, obmedzovač, generátor a úprava HF, syntax MPEG (WG11 N5203); sporné miesta rozhodol rozhodca
//!   proti vzorom ISO (`sbr::varianty`); v dekodéri zapnuté (`SBR_OVERENE`, 5. 12. 2026).
//! - [`spektrum`] – nástroje spektra (D4b-2): inverzná kvantizácia, M/S, intenzitné stereo, PNS, filter TNS.
//! - [`syntax`] – syntax AAC-LC (D4b-1): prvky SCE/CPE/LFE, `ics_info`, sekcie, škálovacie faktory, pulzy, TNS,
//!   spektrálne údaje; DSE, FIL a PCE sa preskočia.
//! - [`tabulky`] – tabuľky z N2203 (P3, H14): Huffmanove knihy škálovacích faktorov a spektra 1–11
//!   s dekódovaním, pásma škálovacích faktorov podľa frekvencie, konštanty syntaxe.
//!
//! **Stav (4. 12. 2026, zmerané rozhodcom P1 proti FFmpeg):** AAC-LC 8–48 kHz, 1–8 kanálov, všetky nástroje LC
//! (krátke okná, TNS, PNS, M/S, intensity, pulzy) – zhoda K = 24 (presnosť plávajúcej čiarky), ADTS, M4A, MPEG-TS
//! s ADTS aj LATM. Mimo: 7,35 kHz (pásma v zdroji nie sú), HE-AAC (SBR/PS) – tie hrá vonkajší dekodér. 64–96 kHz: pásma
//! od 5. 12. (FCD N2203 tab. 2.12 – 2.15, zmerané H22).

#![forbid(unsafe_code)]

pub mod banka;
pub mod bity;
pub mod dekoder;
pub mod konfiguracia;
pub mod latm;
pub mod ps;
pub mod sbr;
#[doc(hidden)]
pub mod skusobne;
pub mod spektrum;
pub mod syntax;
pub mod tabulky;
