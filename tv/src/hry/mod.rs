//! **Hry v LÝRE – spoločný herný rámec** (H436, návrh `docs/hry-edukacne-navrh.md`, kap. 4 a 5; vlákno D).
//! Nová hra = dátový súbor + pár desiatok riadkov, nie nová obrazovka. Modely sú čisté ako ostatné obrazovky TV:
//! kláves alebo tik dnu, „čo prekresliť“ a príkaz pre hostiteľa von; nič nečítajú zo súborov, nemajú vlákna ani
//! časovač (tik posiela hostiteľ len vtedy, keď beží čas kola alebo animácia).
//!
//! - [`profil`] – profily obťažnosti s neutrálnymi menami (Pokojné tempo · Základ · Pokročilé · Expert), bez
//!   nápisu „špeciálna škola“ na obrazovke;
//! - [`casovac`] – čas kola vypnutý / normálny / ×2 / ×3 (WCAG 2.2.1), pruh času najviac 2× za sekundu;
//! - [`skore`] – body, séria, hviezdičky, osobný rekord a miestny rebríček (súbor na karte, nikdy na internet);
//! - [`ramec`] – fázy hry Úvod → Kolo → Vyhodnotenie → Výsledok, pauza tlačidlom Späť s otázkou „Naozaj skončiť?“.
//!
//! Prvá hra na rámci je **Klaviatúra** (H435, hudobný stroj `lyra-klaviatura`).

pub mod casovac;
pub mod klaviatura;
pub mod kviz;
pub mod kviz_sady;
pub mod obsah;
pub mod profil;
pub mod ramec;
pub mod rychlopocty;
pub mod skore;
pub(crate) mod texty;
