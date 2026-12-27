//! Obrazovka TV krabičky – **domovská obrazovka TV (Domov)** v usporiadaní mozaika dlaždíc (Mozaika, výber vlastníka
//! 28. 11. 2026) a **model ovládania diaľkovým ovládačom**.
//!
//! Rozhranie pre správcu systému (KLÍČ, úlohy A8 a A14): KLÍČ posiela [`Udalost`] – kláves ovládača ([`Kluc`],
//! z CEC alebo IR), údaje Domova ([`UdajeDomova`]: čas, dátum, meniny, počasie, pokračovanie, zdroje) – a dostane
//! [`Akcia`]: čo prekresliť a čo má systém urobiť (spustiť aplikáciu, pokračovať vo filme, vypnúť …). Obraz pre KMS
//! kreslí táto knižnica ([`kreslenie`], prvky z balíka `vzhlad`); KLÍČ ho len zobrazí. Texty v troch jazykoch
//! (čeština predvolená, slovenčina, angličtina) idú cez katalóg [`texty`].
//!
//! **Chladný systém:** obrazovka nemá vlastný časovač ani animáciu v nečinnosti – mení sa len po udalosti; akcia
//! hovorí, či a ktorú oblasť treba prekresliť (hodiny raz za minútu = len panel Dnes).
//!
//! Pohyb zamerania je **priestorový** ([`navigacia`]): šípka vyberie najbližší prvok v danom smere podľa polohy na
//! obrazovke – funguje pre každé rozloženie (aj pri väčšom písme), skúška overuje, že sa dá dostať ku každému prvku.

pub mod album;
pub mod api_tokeny;
pub mod casovac;
mod dlazdica;
pub mod domov;
pub mod doplnky;
/// H429: Poslať fotky z telefónu do Albumu (fotorámik) – kód QR a jednorazový kód v domácej sieti.
pub mod fotky_z_telefonu;
pub mod hry;
pub mod ikony_pocasia;
pub mod iptv;
pub mod klavesnica;
pub mod kreslenie;
pub mod lave_menu;
/// H424: LÝRA – Moje médiá (vlastné fotky, videá a hudba z USB, karty a krabičky).
pub mod lyra;
/// H477: obrazovka Nahlásiť problém (kategória, text ovládačom, klávesnicou alebo v mobile, fotka z mobilu).
pub mod nahlasit_problem;
pub mod napoveda;
pub mod nastavenia;
pub mod navigacia;
pub mod novinky;
/// H318: otázka s tlačidlami a pruhom priebehu (klon karty, potvrdenia KLÍČA na obrazovke).
pub mod otazka;
/// H242: krátky oznam s tlačidlom OK (dlaždica S2 bez aplikácie na karte).
pub mod oznam;
pub mod pisanie;
pub mod pocasie;
/// Fronta C bod 3: Pomocník na krabičke (skrátený návod pre domácnosť H415).
pub mod pomocnik;
pub mod predpoved;
/// Fronta C bod 8: program staníc na celý večer a pripomienka relácie.
pub mod program_vecer;
pub mod s3;
pub mod skladanie;
/// Fronta C bod 2: sprievodca prvým štartom (veľkosť písma, okraje TV, ovládač v skratke).
pub mod sprievodca;
/// H242: obrazovka Stav krabičky (štatistiky, graf teploty a vyťaženia).
pub mod stav_krabicky;
pub mod stlpec_kategorii;
pub mod texty;
/// H473: TV program podľa Večernice (obrazovky, výber stôp návrhu, nastavenia).
pub mod tvprogram;
pub mod udalosti;
/// H174: vianočné obdobie a pozdravy (od H201 súčasť vzhľadu podľa obdobia).
pub mod vianoce;
/// H201: automatický vzhľad podľa ročného obdobia a sviatku – voľba, výzdoba, téma.
pub mod vzhlad_obdobia;
pub mod zadanie;
pub mod zoznam;

pub use domov::{Domov, PrvokDomova};
pub use udalosti::{Akcia, Kluc, Mys, PocasieDomova, UdajeDomova, Udalost};
