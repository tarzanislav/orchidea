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
//! Druhá časť (H467) – sťahovanie:
//! - [`plan`] – z čoho sa sťahuje: VOD (film, diel) podľa prípony, archív živej TV podľa relácie EPG (okno,
//!   kontrola archívu, kandidáti `ts` → `timeshift.php` → `m3u8`, orezanie), bezpečné meno súboru,
//! - [`stahovanie`] – vykonávač nad abstraktnou sieťou ([`SietStiahnutia`]): jedno spojenie naraz, Range
//!   a pokračovanie, HLS (RFC 8216), `Retry-After`, zrušenie a pauza, udalosti a riadok čiernej skrinky,
//! - [`stav`] – súbor stavu pokračovania (bez adries), [`http`] – `Content-Range` a `Retry-After`.
//!
//! Vlastný kód podľa noriem (RFC 8794, RFC 9559, ISO/IEC 13818-1, ISO/IEC 14496-15, ISO/IEC 14496-3,
//! ETSI EN 300 743, ETSI EN 300 468), bez cudzích knižníc; demultiplexer MPEG-TS je z balíka orchidea-media.
//! Balík nepoužíva nič viazané na Linux (len `std::io`), aby sa dal preložiť aj pre Windows.

pub mod citanie;
pub mod ebml;
pub mod http;
pub mod id;
pub mod jazyky;
pub mod kodeky;
pub mod mkv;
pub mod plan;
pub mod prebalenie;
pub mod psi;
pub mod stahovanie;
pub mod stav;

pub use mkv::{DruhMkv, PopisStopy, VolbyMkv, ZapisovacMkv};
pub use plan::{
    ChybaPlanu, DruhStiahnutia, Forma, Kandidat, Orezanie, PlanStiahnutia, Spracovanie, VolbyArchivu,
    bezpecne_meno, plan_archivu, plan_dielu, plan_filmu, plan_vod,
};
pub use prebalenie::{Prebalovac, StavStopy, Suhrn, VolbyPrebalenia, ZaznamStopy, prebal};
pub use stahovanie::{
    ChybaStiahnutia, DruhChyby, HlavickyOdpovede, Hotove, OdpovedSiete, Rozsah, SietStiahnutia, Udalost,
    VolbyStahovania, Zhrnutie, stiahni,
};
