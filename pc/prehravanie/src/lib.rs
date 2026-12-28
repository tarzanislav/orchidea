// SPDX-License-Identifier: Apache-2.0
//! **Prehrávanie programu ORCHIDEA vo Windows** – obraz a zvuk, ktoré bežia pod rozhraním.
//!
//! Rozhranie (stránka vo WebView2) je priehľadné a obraz pod ním kreslí motor cez Direct3D 11. Stránka o obraze nič
//! nevie: pošle príkaz (prehrať, posun, hlasitosť) a dostane stav.
//!
//! * [`meranie`], [`umiestnenie`] a [`rozlozenie`] sú čisté výpočty bez systému; skúšajú sa všade.
//! * `windows` sú volania systému (len vo Windows): grafická karta, plocha obrazu, premietanie snímok,
//!   zvuk, záťaž.

pub mod meranie;
pub mod rozlozenie;
pub mod umiestnenie;

#[cfg(windows)]
#[allow(unsafe_code)]
pub mod windows;
