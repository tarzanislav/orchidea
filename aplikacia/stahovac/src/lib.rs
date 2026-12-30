//! **ORCHIDEA pre Windows** (H468, H469): aplikácia s oknom, v ktorom bežia **tie isté obrazovky IPTV ako na
//! krabičke ORCHIDEA** (balík `orchidea-tv`: Živá TV, filmy a seriály, detail, pridanie zdroja) a navyše **Stiahnuť**
//! a obrazovka **Sťahovanie**. Z nej neskôr vyrastie plná aplikácia ORCHIDEA pre Windows (Kinovňa a IPTV
//! s prehrávaním). Jadro sťahovania (plán, vykonávač, prebalenie MPEG-TS → MKV) je v `lyra-stiahnutie`, rozbor
//! odpovedí Xtream v `lyra-iptv`, HTTP a TLS v `orchidea-siet`.
//!
//! **H486:** okno vo Windows je **klasická aplikácia ovládaná myšou** – vrstva [`riadenie::pc`] (panel sekcií,
//! lišta s poľom Hľadať, mriežka plagátov, tabuľky, formuláre, ciele myši, rolovanie, polia na písanie) nad tým
//! istým riadením; obrazovky TV (`orchidea-tv`) ostávajú pre krabičku a pre skúšky riadenia klávesmi.
//!
//! Moduly okna (H469):
//! - [`riadenie`] – prenosná logika okna (obrazovky, klávesy, údaje, kreslenie) – skúšky bez okna na Linuxe,
//! - [`pracovnik`] – katalóg na pozadí (okno nečaká na sieť), [`rad`] – rad sťahovaní po jednom,
//! - [`klavesy`] – klávesnica PC → tlačidlá ovládača, `okno_win` – okno Windows (user32, gdi32, shell32),
//! - [`tajne`] – tokeny nastavení zašifrované cez DPAPI.
//! - H473: [`sonda`] – sonda stôp pre výber v Návrhu k stiahnutiu, [`katalog_stanic`] – katalóg trvalých
//!   označení staníc Večernice (pamäť 7 dní); TV program je v [`riadenie`] (obrazovky v `orchidea-tv`).
//! - H476: [`ucty_stahovania`] – zoznam účtov len na sťahovanie (každý zašifrovaný cez DPAPI), [`prevod`] – položka
//!   z účtu na pozeranie na účet na sťahovanie (rovnaký server – čísla priamo, iný – podľa názvu, roka, stanice).
//! - H476b: [`na_stiahnutie`] – výbery relácií z Večernice v priečinku `Videá\ORCHIDEA\Na stiahnutie` (len čítanie);
//!   [`stav_relacii`] – čo sa s nimi stalo, späť pre Večernicu (`stav-relacii.json` v tom istom priečinku);
//!   [`moje_stanice`] – spoločný zoznam mojich TV staníc, [`tituly`] – stiahnuté, pozreté a „chcem vidieť“,
//!   [`odporucane`] – odporúčania z Večernice; [`vymena`] – synchronizácia s inými počítačmi cez web (vypnutá,
//!   kým ju človek nezapne).
//! - H492: [`hudba`] – knižnica hudby v počítači (karta LÝRA), rad skladieb a zoznamy.
//!
//! Moduly sťahovača (H468):
//! - [`ucet`] – prihlasovacie údaje Xtream: vo Windows zašifrované cez DPAPI (len pre tohto používateľa),
//!   na Linuxe (vývoj, skúšky) len z premenných prostredia – nikdy súbor s heslom,
//! - [`siet`] – sieť nad `orchidea-siet`: prenos pre klienta IPTV aj sieť sťahovania (HTTP aj HTTPS, časové
//!   limity; každá požiadavka je jedno spojenie, ktoré sa po odpovedi zavrie),
//! - [`katalog`] – rozhranie Xtream (kategórie, filmy, seriály, stanice s archívom, podrobnosti, program EPG)
//!   s vyrovnávacou pamäťou na disku ([`pamat`]) – obnova najviac raz za 12 h alebo na príkaz,
//! - [`rozhranie`] – konzolové rozhranie (skrytá voľba `--konzola` pre skúšky; vlastník používa okno),
//! - [`rozpracovane`] – prerušené sťahovania (bez adries a hesiel) na pokračovanie,
//! - [`nastavenia`], [`dennik`] (len štruktúra riadkov `STIAHNUTIE …`), [`system`] (Windows: konzola bez ozveny,
//!   Ctrl+C, miestny čas; cesty k priečinkom).
//!
//! **Pravidlá účtu:** každý účet jedno spojenie naraz – žiadne súbežné požiadavky (všetko beží v jednom vlákne a telo
//! odpovede sa zavrie pred ďalšou požiadavkou). Adresy s heslom sú len `TajnaAdresa` a nikdy nejdú do výpisu,
//! denníka ani chyby.

pub mod cas;
pub mod cas_servera;
pub mod dennik;
pub mod historia_programu;
pub mod hostitel;
pub mod hudba;
#[cfg(windows)]
pub mod jediny_win;
pub mod karty;
pub mod katalog;
pub mod katalog_stanic;
pub mod kinovna;
pub mod klavesy;
pub mod miesta;
pub mod moje_stanice;
pub mod na_stiahnutie;
pub mod nastavenia;
pub mod odporucane;
#[cfg(windows)]
pub mod okno_win;
pub mod pamat;
pub mod poverenie;
pub mod pracovnik;
pub mod prehravanie;
pub mod prevod;
pub mod program_vecernice;
pub mod rad;
pub mod riadenie;
pub mod rozhranie;
pub mod rozpracovane;
pub mod siet;
pub mod sledovac;
pub mod sonda;
pub mod stav_relacii;
pub mod stiahnute;
pub mod system;
pub mod tajne;
pub mod testovaci;
pub mod tituly;
pub mod tmdb;
pub mod ucet;
pub mod ucty_stahovania;
pub mod verejny_program;
pub mod vymena;
pub mod vynechane;

pub use katalog::{Katalog, StavUctu};
pub use rozhranie::{Aplikacia, Konzola, Vykonavac};
pub use ucet::Ucet;
