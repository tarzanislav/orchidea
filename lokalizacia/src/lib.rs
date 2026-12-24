//! # orchidea-lokalizacia – lokalizácia ORCHIDEA OS (vrstva 2, úloha A16, rozhranie R9)
//!
//! Rozhodnutia vlastníka z 28. 11. 2026 (záväzné), balík od 4. 12. 2026:
//!
//! - **jazyk prostredia** ([`Jazyk`]): čeština (predvolená po prvom štarte), slovenčina, angličtina – kódy ISO 639-1;
//! - **dátum, čas a čísla** ([`datum`], [`cislo`]): čas vždy 24-hodinový, týždeň od pondelka; v češtine
//!   a slovenčine desatinná čiarka a medzera medzi tisícami, v angličtine desatinná bodka (britské poradie dátumu
//!   „Saturday 28 November 2026“); v češtine a slovenčine mesiac v druhom páde („sobota 28. listopadu 2026“,
//!   „sobota 28. novembra 2026“);
//! - **kalendár ročných období a sviatkov** ([`kalendar`], H201): zima, jar, leto, jeseň podľa rovnodenností
//!   a slnovratov, Vianoce, Valentín, MDŽ, Veľká noc – pre vzhľad prostredia, tematické zoznamy a šetrič;
//! - **krajiny** ([`krajiny`], H207): kódy ISO 3166-1 a mená v troch jazykoch (filter Krajina pôvodu);
//! - **rozloženie fyzickej klávesnice** ([`klavesnica`], H414): slovenské a české QWERTZ, anglické US QWERTY;
//!   Shift, Caps Lock, AltGr, mŕtve klávesy (ˇ ´ ¨ ^ …), prepnutie ľavý Alt + ľavý Shift;
//! - **kalendár mien** ([`meniny`]): voľba nezávislá od jazyka – [`KalendarMien`] (české prednostne, slovenské
//!   prednostne, žiadny); predvolený podľa jazyka, zmenu používateľa zmena jazyka neprepíše. Mená sa neprekladajú
//!   – aj v angličtine sú v pôvodnom tvare kalendára (vlastník 5. 12. 2026). Mená ostávajú v krabičke – nič sa
//!   neposiela von.
//!
//! Údaje kalendárov sú v `data/` (`meniny-cz.tsv`, `meniny-sk.tsv` – Wikipédia, CC BY-SA 4.0, stiahne ich
//! `nastroje/meniny.py` v CI). Žiadne cudzie knižnice.
//!
//! Katalóg textov (kľúč → text v každom jazyku) je zatiaľ v balíku `tv` (`tv/src/texty.rs`, vlákno C) – presun
//! sem urobí vlákno C; tento balík dáva [`Jazyk`] a formáty, na ktoré sa katalóg prepojí.

#![forbid(unsafe_code)]

pub mod cislo;
pub mod datum;
pub mod jazyk;
/// H201: kalendár ročných období a sviatkov (rovnodennosti, Veľká noc, advent, miestny čas SEČ/SELČ).
pub mod kalendar;
pub mod klavesnica;
/// H207: krajiny podľa ISO 3166-1 – kód a meno v češtine, slovenčine a angličtine (filter Krajina pôvodu).
pub mod krajiny;
pub mod meniny;

pub use cislo::{cele_cislo, cislo};
pub use datum::{PRVY_DEN_TYZDNA, cas, datum_bez_roka, datum_cislami, datum_dlhy, den_v_tyzdni};
pub use jazyk::Jazyk;
pub use meniny::{KalendarMien, Krajina, TabulkyMien, meniny, sviatky};
