//! # Sledovacia libmpv (E1, úloha F8)
//!
//! Knižnica so soname `libmpv.so.2`, ktorú vrstva hybridu (R426, `prehravac=sledovanie`) dá aplikácii namiesto
//! libmpv Debianu. Každé volanie odovzdá **skutočnej libmpv Debianu** (otvorenej plnou cestou) a do súkromného
//! záznamu na krabičke zapíše **len mená**: funkcie, vlastnosti, voľby, príkazy (prvé slovo), udalosti, formáty,
//! kódy chýb, kľúče vybraných uzlov, číslo vlákna a najdlhšie trvanie volania. Hodnoty nikdy (adresy médií,
//! heslá, texty záznamov mpv). Účel: zmerať, čo aplikácia naozaj volá, ako podklad pre `lyra-mpv`.
//!
//! Premenné prostredia: `LYRA_SLEDOVANIE_KNIZNICA` (plná cesta ku skutočnej libmpv), `LYRA_SLEDOVANIE_ZAZNAM`
//! (súbor záznamu, predvolene `/tmp/lyra-sledovanie.txt`).

#![deny(unsafe_code)]

// zavádzač knižníc (dlopen) – len systémy Unix; WebAssembly a iné ho nemajú (skúšky celého priestoru tam bežia)
#[cfg(all(unix, not(target_family = "wasm")))]
pub mod abi;
pub mod zaznam;
