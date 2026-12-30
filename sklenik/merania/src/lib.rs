//! **Čítanie priečinka meraní ORCHIDEA OS** – jedno pre zberač meraní (`sklenik/zberac`, tichý program pri hodinách so
//! starým oknom) aj pre okno zberača v programe ORCHIDEA pre Windows (`aplikacia/zberac-okno`). Čo zberač do priečinka
//! zapisuje, má tu svoj rozbor; nič sa tu nemaže ani neprepisuje.
//!
//! - [`prehlad`] – riadky denníkov, udalosti aktualizácií, merania a ich hodnotenie, zapísané karty, verzie,
//! - [`beh`] – ako krabička naozaj beží (posledné prehrávanie, rýchlosť, meranie), [`grafy`] – údaje grafov,
//! - [`namaha`] – dohľad servera zberača, [`pocasie`], [`spojenia`], [`chyby`], [`karta`], [`obrazy`],
//! - [`zoznam`] – zariadenia (HERBÁR), [`sledovanie`] – nastavenie služby sledovania pozretého,
//! - [`cas`], [`subory`], [`farby`] – spoločné časy, mená súborov a pásma teploty,
//! - [`okno_zberaca`] – bežiaci zberač vo Windows a povely, ktorým rozumie.

pub mod beh;
pub mod cas;
pub mod chyby;
pub mod farby;
pub mod grafy;
pub mod karta;
pub mod namaha;
pub mod obrazy;
pub mod okno_zberaca;
pub mod pocasie;
pub mod prehlad;
pub mod sledovanie;
pub mod spojenia;
pub mod subory;
pub mod zoznam;
