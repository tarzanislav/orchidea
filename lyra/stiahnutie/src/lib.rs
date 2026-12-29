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
//! - [`citanie`] – jednoduchý rozbor MKV (skúšky, pokračovanie prerušeného sťahovania, zoznam stôp pre sondu),
//! - [`jazyky`], [`psi`], [`id`] – kódy jazykov, sonda PAT/PMT a ID prvkov Matroska.
//!
//! Druhá časť (H467) – sťahovanie:
//! - [`plan`] – z čoho sa sťahuje: VOD (film, diel) podľa prípony, archív živej TV podľa relácie EPG (okno,
//!   kontrola archívu, kandidáti `ts` → `timeshift.php` → `m3u8`, orezanie), bezpečné meno súboru,
//! - [`stahovanie`] – vykonávač nad abstraktnou sieťou ([`SietStiahnutia`]): jedno spojenie naraz, Range
//!   a pokračovanie, HLS (RFC 8216), `Retry-After`, zrušenie a pauza, udalosti a riadok čiernej skrinky,
//! - [`stav`] – súbor stavu pokračovania (bez adries), [`http`] – `Content-Range` a `Retry-After`.
//!
//! Tretia časť (H471) – hĺbková analýza a spracovanie podľa pravidiel z projektov Kometa a UNIVERSUM
//! (`docs/stiahnutie-pravidla-stop.md`):
//! - [`sonda`] – sonda stôp pred stiahnutím (MPEG-TS, MKV, MP4) pre Návrh k stiahnutiu,
//! - [`pravidla`] – úloha, poradie, príznaky (`FlagDefault`, `FlagForced` …) a mená stôp,
//! - [`kapitoly`] – automatické kapitoly (každých N minút, zarovnané na kľúčové snímky) a značky archívu,
//! - [`subory`] – prebalenie MKV → MKV a MP4 → MKV s výberom stôp ([`VyberStop`]).
//!
//! Štvrtá časť (H479) – archív a VOD v tvare HLS s fMP4 a samostatnými zvukovými vydaniami a titulkami:
//! - [`hls_vydania`] – výber variantu a vydaní z hlavného zoznamu, jazyky (`org`, `qad`), sonda bez segmentov,
//! - [`webvtt`] – rozbor titulkov WebVTT (`X-TIMESTAMP-MAP`) a prevod na `S_TEXT/UTF8`,
//! - [`zlucenie`] – video, zvuky a titulky zo samostatných súborov do jedného MKV (časová os `tfdt`, orezanie),
//! - [`znacky`] – vlastné značky titulu (`Tags`); zo zdroja sa nepreberá nič.
//!
//! Piata časť (H480) – knižnica ako UNIVERSUM (`docs/stiahnutie-nazvoslovie.md`):
//! - [`kniznica`] – priečinky `MOVIES`, `TVSHOWS\…\Season 01`, `TV archív`, pôvodný názov alebo anglický
//!   s `[tmdbid-…]`, očistenie mena od predpôn poskytovateľa, presun hotového súboru,
//! - [`nazvoslovie`] – meno súboru podľa názvoslovia č. 2 (bodky) alebo č. 1 zo stôp výsledku.
//!
//! Vlastný kód podľa noriem (RFC 8794, RFC 9559, ISO/IEC 13818-1, ISO/IEC 14496-15, ISO/IEC 14496-3,
//! ETSI EN 300 743, ETSI EN 300 468), bez cudzích knižníc; demultiplexer MPEG-TS je z balíka orchidea-media.
//! Balík nepoužíva nič viazané na Linux (len `std::io`), aby sa dal preložiť aj pre Windows.

pub mod citanie;
pub mod ebml;
pub mod hls_vydania;
pub mod http;
pub mod id;
pub mod jazyky;
pub mod kapitoly;
pub mod kniznica;
pub mod kodeky;
pub mod mkv;
pub mod mp4_udaje;
pub mod nazvoslovie;
pub mod oprava;
pub mod os_casu;
pub mod plan;
pub mod pravidla;
pub mod prebalenie;
pub mod psi;
pub mod sonda;
pub mod stahovanie;
pub mod stav;
pub mod strih;
pub mod subory;
pub mod ts_prepis;
pub mod webvtt;
pub mod zlucenie;
pub mod znacky;

pub use kapitoly::{Kapitola, VolbyKapitol};
pub use kniznica::{DruhTitulu, Nazvoslovie, TitulKniznice, VolbyKniznice, uloz_do_kniznice};
pub use mkv::{DruhMkv, PopisStopy, VolbyMkv, ZapisovacMkv};
pub use plan::{
    ChybaPlanu, DruhStiahnutia, Forma, Kandidat, Orezanie, PlanStiahnutia, Spracovanie, VolbyArchivu,
    bezpecne_meno, plan_archivu, plan_dielu, plan_filmu, plan_vod,
};
pub use prebalenie::{Prebalovac, StavStopy, Suhrn, VolbyPrebalenia, VyberStop, ZaznamStopy, prebal};
pub use sonda::{ChybaSondy, FormatZdroja, SondaStop, StopaZdroja, sonda_stop, sonda_stop_casti};
pub use stahovanie::{
    ChybaStiahnutia, DruhChyby, HlavickyOdpovede, Hotove, OdpovedSiete, Rozsah, SietStiahnutia, Udalost,
    VolbyStahovania, Zhrnutie, cas_programu_ms, oprava_pdt, stiahni,
};
pub use subory::prebal_subor;
pub use znacky::ZnackyTitulu;
