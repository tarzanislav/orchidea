//! **LÝRA – sťahovanie** (H465): jadro sťahovača IPTV, ktoré beží na krabičke ORCHIDEA aj vo Windows.
//!
//! Prvá časť – zápis záznamu:
//! - [`ebml`] – zápis a čítanie prvkov EBML (RFC 8794), neznáma dĺžka pre živý zápis,
//! - [`mkv`] – zapisovač Matroska (RFC 9559) nad `Write + Seek`: hlavička, SeekHead, Info, Tracks, klastre so
//!   SimpleBlock, Cues pre kľúčové snímky videa, na konci prepísanie Duration, SeekHead a dĺžky segmentu,
//! - [`kodeky`] – prevod rámcov MPEG-TS na tvar Matroska (Annex B → dĺžky NAL, ADTS → surové AAC, segmenty
//!   titulkov DVB) a `CodecPrivate` (AVC, HEVC, AudioSpecificConfig, titulky DVB, MPEG-2),
//! - [`prebalenie`] – MPEG-TS po kúskoch → MKV so všetkými zvukovými stopami a titulkami DVB, jazyk z PMT,
//!   predvolená stopa podľa preferovaných jazykov, časy od 0 a voliteľné orezanie,
//! - [`citanie`] – jednoduchý rozbor MKV (skúšky, pokračovanie prerušeného sťahovania),
//! - [`jazyky`], [`psi`], [`id`] – kódy jazykov, sonda PAT/PMT a ID prvkov Matroska.
//!
//! Vlastný kód podľa noriem (RFC 8794, RFC 9559, ISO/IEC 13818-1, ISO/IEC 14496-15, ISO/IEC 14496-3,
//! ETSI EN 300 743, ETSI EN 300 468), bez cudzích knižníc; demultiplexer MPEG-TS je z balíka orchidea-media.
//! Balík nepoužíva nič viazané na Linux (len `std::io`), aby sa dal preložiť aj pre Windows.

pub mod citanie;
pub mod ebml;
pub mod id;
pub mod jazyky;
pub mod kodeky;
pub mod mkv;
pub mod prebalenie;
pub mod psi;

pub use mkv::{DruhMkv, PopisStopy, VolbyMkv, ZapisovacMkv};
pub use prebalenie::{Prebalovac, StavStopy, Suhrn, VolbyPrebalenia, ZaznamStopy, prebal};
