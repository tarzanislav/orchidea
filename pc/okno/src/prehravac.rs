// SPDX-License-Identifier: Apache-2.0
//! **Prehrávač v programe:** príkazy a stav pre stránku podľa `pc/prehravanie/ROZHRANIE.md`, zdroje od motora
//! (`orchidea_stahovac::prehravanie`), obraz a zvuk z `pc/prehravanie`.

#[cfg(windows)]
mod obraz;
mod prikazy;
mod riadic;
mod stav;

#[cfg(windows)]
pub use obraz::Obraz;
pub use riadic::Riadic;
#[cfg(not(windows))]
use riadic::System;
pub use stav::obj;

/// Mimo Windows sa program len prekladá a skúša; prehrávať nevie.
#[cfg(not(windows))]
pub struct Obraz;

#[cfg(not(windows))]
impl Obraz {
    pub fn novy(_: &tauri::WebviewWindow, _: &std::path::Path) -> Self {
        Self
    }

    pub fn zistovac(&self) -> crate::kontrola::Zisti {
        Box::new(|_| orchidea_prehravanie::kontrola::Zistene { vystup_zvuku: true, ..Default::default() })
    }
}

#[cfg(not(windows))]
impl System for Obraz {
    fn pusti(&self, _: riadic::Zadanie, _: riadic::Hlas) -> Result<Box<dyn riadic::Hra>, String> {
        Err("Prehrávanie je zatiaľ len vo Windows.".into())
    }
    fn zhasni(&self) {}
    fn umiestni(&self, _: prikazy::Kde, _: u32) {}
    fn tvar(&self, _: orchidea_prehravanie::umiestnenie::Tvar) {}
    fn cela_obrazovka(&self, _: bool) -> bool {
        false
    }
    fn vystupy_zvuku(&self) -> Result<Vec<riadic::Vystup>, String> {
        Ok(Vec::new())
    }
}
