//! **ORCHIDEA – sťahovač IPTV pre Windows** (H468): konzolová aplikácia, z ktorej neskôr vyrastie aplikácia
//! ORCHIDEA pre Windows (Kinovňa a IPTV). Jadro sťahovania (plán, vykonávač, prebalenie MPEG-TS → MKV) je
//! v `lyra-stiahnutie`, rozbor odpovedí Xtream v `lyra-iptv`, HTTP a TLS v `orchidea-siet`.
//!
//! Moduly:
//! - [`ucet`] – prihlasovacie údaje Xtream: vo Windows zašifrované cez DPAPI (len pre tohto používateľa),
//!   na Linuxe (vývoj, skúšky) len z premenných prostredia – nikdy súbor s heslom,
//! - [`siet`] – sieť nad `orchidea-siet`: prenos pre klienta IPTV aj sieť sťahovania (HTTP aj HTTPS, časové
//!   limity; každá požiadavka je jedno spojenie, ktoré sa po odpovedi zavrie),
//! - [`katalog`] – rozhranie Xtream (kategórie, filmy, seriály, stanice s archívom, podrobnosti, program EPG)
//!   s vyrovnávacou pamäťou na disku ([`pamat`]) – obnova najviac raz za 12 h alebo na príkaz,
//! - [`rozhranie`] – konzolové rozhranie v slovenčine (čísla a Enter) ako čistá logika nad [`rozhranie::Konzola`],
//! - [`rozpracovane`] – prerušené sťahovania (bez adries a hesiel) na pokračovanie,
//! - [`nastavenia`], [`dennik`] (len štruktúra riadkov `STIAHNUTIE …`), [`system`] (Windows: konzola bez ozveny,
//!   Ctrl+C, miestny čas; cesty k priečinkom).
//!
//! **Pravidlá účtu:** jedno spojenie naraz – žiadne súbežné požiadavky (všetko beží v jednom vlákne a telo
//! odpovede sa zavrie pred ďalšou požiadavkou). Adresy s heslom sú len `TajnaAdresa` a nikdy nejdú do výpisu,
//! denníka ani chyby.

pub mod cas;
pub mod dennik;
pub mod katalog;
pub mod nastavenia;
pub mod pamat;
pub mod rozhranie;
pub mod rozpracovane;
pub mod siet;
pub mod system;
pub mod ucet;

pub use katalog::{Katalog, StavUctu};
pub use rozhranie::{Aplikacia, Konzola, Vykonavac};
pub use ucet::Ucet;
