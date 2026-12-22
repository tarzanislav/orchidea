//! # orchidea-aplikacia – jadro aplikácie **Orchidea** (H368, plán vlastníka H341)
//!
//! Aplikácia Orchidea pre **Windows 10/11 64-bit** (prvý krok), potom Android TV a Android 8+: **server médií S3**
//! a **živá TV (IPTV)** v jednej aplikácii, **ľavé menu ako na TV**. Toto je časť nezávislá od systému okien –
//! hostiteľ (Windows: `orchidea-windows`) dodá okno, trezor tajomstiev a priečinok nastavení.
//!
//! ```text
//! hostiteľ (okno) ──Vstup──▶ Aplikacia ──Uloha──▶ Pracovnik (vlákna S3, IPTV) ──▶ lyra-s3 · lyra-iptv · siet
//!      ▲                         │  ▲                         │
//!      └──── Platno (obraz) ◀────┘  └───────── Vysledok ◀─────┘
//! ```
//!
//! - [`aplikacia`] – model celej aplikácie: časti menu, zameranie, kreslenie, nastavenia,
//! - [`obrazovky`] – časti ľavého menu ([`Cast`]), Domov aplikácie, informačný panel, nastavenia aplikácie,
//! - [`s3`] – server médií: adresa, párovanie kódom, knižnica (obrazovky z `orchidea_tv::s3`),
//! - [`iptv`] – zdroj IPTV (predvolene Xtream Codes) – obrazovka z `orchidea_tv::iptv`,
//! - [`praca`] – úlohy pre pracovné vlákna (sieť), [`ulozisko`] – súbory a trezor (tokeny, heslá),
//! - [`plocha`] – mierka okna, [`prehravanie`] – rozhranie prehrávania (kostra), [`samotest`] – samotest v CI.
//!
//! Zásady ako LÝRA: vlastný kód, žiadne cudzie knižnice; adresa servera, mená, heslá ani tokeny nikdy do záznamu
//! (`Debug` ich nevypíše) a na disk len cez trezor; chladne – nič nebeží naprázdno.
#![forbid(unsafe_code)]

pub mod aplikacia;
pub mod iptv;
pub mod nastavenia;
pub mod obrazovky;
pub mod plocha;
pub mod praca;
pub mod prehravanie;
pub mod s3;
pub mod samotest;
pub mod texty;
pub mod ulozisko;

pub use aplikacia::{Aplikacia, MysOkna, Vstup};
pub use obrazovky::Cast;
pub use praca::{Pracovnik, Uloha, Vykonavac, Vysledok};
pub use ulozisko::{BezTrezora, Tajomstva, Trezor, Ulozisko, UloziskoPamate, UloziskoPriecinka};

// na skúšky a hostiteľa – kláves a plátno sú z obrazovky TV a písma
pub use orchidea_pismo::Platno;
pub use orchidea_tv::udalosti::Kluc;
