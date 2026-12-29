// SPDX-License-Identifier: Apache-2.0
//! **Skúška „video pod rozhraním“** – samostatný malý program. Pod priehľadnou stránkou beží pohyblivý vzor kreslený
//! grafickou kartou; program sám zmeria, či je obraz plynulý, a výsledok zapíše do súboru vedľa seba.
//!
//! Nič neposiela, nič nesťahuje, obrazovku nečíta a nastavenia počítača nemení.

#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(not(feature = "oko"), deny(unsafe_code))]

// mimo Windows sa používa len v skúškach
#[cfg_attr(not(windows), allow(dead_code))]
mod vysledok;

#[cfg(windows)]
mod okno;
#[cfg(all(windows, feature = "oko"))]
mod oko;
#[cfg(windows)]
mod priebeh;
#[cfg(windows)]
mod ticho;

#[cfg(windows)]
fn main() {
    okno::spusti();
}

#[cfg(not(windows))]
fn main() {
    println!("Skúška obrazu je len pre Windows.");
}
