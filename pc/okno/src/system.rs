// SPDX-License-Identifier: Apache-2.0
//! To, čo okno potrebuje od systému. Vo Windows vlastné volania z motora, inde len toľko, aby sa dal program
//! preložiť a vyskúšať.

use orchidea_prehravanie::kontrola::Kam;
use std::path::{Path, PathBuf};
use tauri::WebviewWindow;

#[cfg(windows)]
mod vyber {
    use super::*;
    use orchidea_stahovac::{jediny_win, okno_win};

    fn hwnd(okno: Option<&WebviewWindow>) -> isize {
        okno.and_then(|o| o.hwnd().ok()).map_or(0, |h| h.0 as isize)
    }

    pub const VOLNE_MIESTO: Option<fn(&Path) -> Option<u64>> = Some(okno_win::volne_miesto);

    pub fn smie_bezat(nazov: &str) -> bool {
        jediny_win::smie_bezat(nazov)
    }

    pub fn sprava(text: &str) {
        jediny_win::sprava(text);
    }

    pub fn ukaz_subor(okno: Option<&WebviewWindow>, subor: &Path) {
        okno_win::ukaz_subor(hwnd(okno), subor);
    }

    pub fn vyber_priecinok(okno: Option<&WebviewWindow>, zaciatok: &Path) -> Option<PathBuf> {
        okno_win::vyber_priecinok(hwnd(okno), zaciatok)
    }

    /// Nastavenia Windows alebo stránka výrobcu karty.
    pub fn otvor(kam: Kam) {
        if !orchidea_prehravanie::windows::kontrola::otvor(kam) {
            sprava("Nastavenia Windows sa nepodarilo otvoriť. Otvor ich cez ponuku Štart.");
        }
    }
}

#[cfg(not(windows))]
mod vyber {
    use super::*;

    pub const VOLNE_MIESTO: Option<fn(&Path) -> Option<u64>> = None;

    pub fn smie_bezat(_nazov: &str) -> bool {
        true
    }

    pub fn sprava(text: &str) {
        eprintln!("{text}");
    }

    pub fn ukaz_subor(_okno: Option<&WebviewWindow>, subor: &Path) {
        let ciel = if subor.is_dir() { subor } else { subor.parent().unwrap_or(subor) };
        let _ = std::process::Command::new("xdg-open").arg(ciel).spawn();
    }

    pub fn vyber_priecinok(_okno: Option<&WebviewWindow>, _zaciatok: &Path) -> Option<PathBuf> {
        None
    }

    pub fn otvor(_: Kam) {}
}

pub use vyber::*;
