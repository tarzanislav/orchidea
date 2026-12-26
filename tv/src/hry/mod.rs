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
//! - [`kviz`] – kvízové kolo A–D pre všetky kvízové hry, [`obsah`] – sady otázok zo súboru, [`kviz_sady`] – kvíz zo sady;
//! - [`mapa`] – Kde leží obec? (mapa SK a CZ s krajmi odvodenými z bodov obcí);
//! - [`robot`] – Robot na mriežke (program z príkazov, opakovanie, hľadanie chyby);
//! - [`katalog`] – kategórie a hry záložky Hry v LÝRE a jedna obrazovka hry pre hostiteľa.
//!
//! Hry: **Klaviatúra** (H435, hudobný stroj `lyra-klaviatura`), **Rýchlopočty**, **Kde leží obec?**, **Robot na mriežke**,
//! **Kyberbezpečnosť – Odhaľ podvod** (aj tímový režim bez telefónov – [`kviz::Kviz::timovy`]).

pub mod casovac;
pub mod katalog;
pub mod klaviatura;
pub mod kviz;
pub mod kviz_sady;
pub mod mapa;
pub mod obsah;
pub mod profil;
pub mod ramec;
pub mod robot;
pub mod rychlopocty;
pub mod skore;
pub(crate) mod texty;
