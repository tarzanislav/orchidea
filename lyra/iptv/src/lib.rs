//! **LÝRA – IPTV** (úloha I1): zdroje M3U a služby Xtream (živé stanice, filmy, seriály), program EPG (krátky
//! program Xtream a XMLTV), obľúbené a posledná stanica. Vlastný kód podľa noriem (RFC 8216, RFC 3986, RFC 8259,
//! RFC 9110, RFC 1952, W3C XML 1.0) a opisu formátu XMLTV; rozhranie Xtream nemá normu – je to **zaužívaná prax**
//! a nejasné body sú označené **\[H\]**. Bez cudzích knižníc. Vlastník: IPTV a Xtream v LÝRE, 4. 12. 2026.
//!
//! ```text
//! KLÍČ / TV ─▶ ZoznamZdrojov (karta: UlozenieZdrojov) ─▶ Klient ─┬─▶ M3U ─────────────┐
//!                                                               ├─▶ Xtream: účet, kategórie, živé, filmy, seriály
//!                                                               │                     ▼
//!                                                               │            ZoznamIptv (skupiny, stanice, logo,
//!                                                               │            číslo, EPG id, archív) ─▶ obrazovky C
//!                                                               └─▶ program: krátky (Xtream) · XMLTV prúdom
//!                                                                   (gzip po kúskoch, okno, len žiadané stanice)
//! StavIptv: obľúbené, posledná stanica (karta) · TajnaAdresa prúdu ─▶ prehrávač D
//! ```
//!
//! Zásady:
//! - **čisté časti oddelené od siete** – [`xtream`] a [`xmltv`] rozoberajú bajty, [`xml`] je prúdový čítač XML,
//!   [`zdroje`] a [`model`] sú dáta; sieť je za [`Prenos`] a skúšky bežia proti pamäťovému prenosu a vlastnému
//!   skúšobnému serveru (nikdy proti skutočnej službe),
//! - **heslo nikdy do záznamu** – `Debug` zdroja, adresy prúdu ([`TajnaAdresa`]) aj chyby skryjú meno a heslo
//!   ([`orchidea_media::odkaz::bez_hesla`]),
//! - **ohraničená pamäť** – limity tiel odpovedí, program XMLTV prúdom s oknom a filtrom staníc,
//! - **chladne** – žiadne vlákna ani dopytovanie na pozadí; jedna požiadavka = jedno spojenie.
//!
//! Súbory `orchidea-media` (vlákno D: `m3u`, `xtream`, `odkaz`, `json`) sa nemenia – filmy, seriály a program
//! Xtream sú tu ([`xtream`]); gzip pridaný ako rozbaľovanie po kúskoch do existujúceho vlastného dekodéra DEFLATE
//! v `orchidea-formaty`.
#![forbid(unsafe_code)]

pub mod chyba;
pub mod klient;
pub mod model;
pub mod xml;
pub mod xmltv;
pub mod xtream;
pub mod zdroje;

pub use chyba::Chyba;
pub use klient::{BezSiete, Katalog, Klient, Limity, Odpoved, Prekladac, Prenos, PrenosSiete};
pub use model::{KlucStanice, Skupina, StanicaIptv, TajnaAdresa, ZoznamIptv, bez_diakritiky};
pub use xmltv::{
    CitacProgramu, FiltrProgramu, KanalProgramu, LimityProgramu, Program, Relacia, cas_xmltv, rozober_program,
};
pub use xtream::{
    DetailFilmu, DetailSerialu, DielXtream, DruhObsahu, FilmXtream, SerialXtream, SezonaXtream, adresa_dielu,
    adresa_filmu, adresa_xmltv, adresa_zivej, adresy_archivu, cas_archivu,
};
pub use zdroje::{PametZdrojov, StavIptv, UlozenieZdrojov, Zaznam, Zdroj, ZdrojIptv, ZoznamZdrojov};

// typy z orchidea-media, ktoré obrazovky a KLÍČ potrebujú spolu s týmto balíkom
pub use orchidea_media::m3u::Archiv;
pub use orchidea_media::xtream::{KategoriaXtream, PrihlasenieXtream, StanicaXtream, UcetXtream};
