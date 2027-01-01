// SPDX-License-Identifier: Apache-2.0
//! To, čo okno potrebuje od systému. Vo Windows vlastné volania z motora, inde len toľko, aby sa dal program
//! preložiť a vyskúšať.

use orchidea_prehravanie::kontrola::Kam;
use orchidea_zberac_okno::system::Zberac;
use std::path::{Path, PathBuf};
use tauri::WebviewWindow;

/// Čo bráni spusteniu druhého programu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zamok {
    Nas,
    Okno,
    /// program beží bez okna: práve sa spúšťa alebo zatvára
    BezOkna,
}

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

    /// Ďalší pokus, keď [`smie_bezat`] povedalo nie.
    pub fn skus_znova(nazov: &str) -> Zamok {
        match jediny_win::skus_znova(nazov) {
            jediny_win::Zamok::Nas => Zamok::Nas,
            jediny_win::Zamok::Okno => Zamok::Okno,
            jediny_win::Zamok::BezOkna => Zamok::BezOkna,
        }
    }

    /// Okno zberača má vlastný zámok, smie byť otvorené popri programe.
    pub fn smie_bezat_zberac(nazov: &str) -> bool {
        jediny_win::jedine_okno("Local\\ORCHIDEA-zberac-okno", nazov)
    }

    pub fn sprava(text: &str) {
        jediny_win::sprava(text);
    }

    pub fn ukaz_subor(okno: Option<&WebviewWindow>, subor: &Path) {
        okno_win::ukaz_subor(hwnd(okno), subor);
    }

    pub fn vyber_priecinok(okno: Option<&WebviewWindow>, zaciatok: &Path) -> Option<PathBuf> {
        okno_win::vyber_priecinok(hwnd(okno), zaciatok, okno_win::KAM_STAHOVAT)
    }

    pub fn vyber_hudbu(okno: Option<&WebviewWindow>, zaciatok: &Path) -> Option<PathBuf> {
        okno_win::vyber_priecinok(hwnd(okno), zaciatok, okno_win::KDE_JE_HUDBA)
    }

    pub fn vyber_merania(okno: Option<&WebviewWindow>, zaciatok: &Path) -> Option<PathBuf> {
        okno_win::vyber_priecinok(hwnd(okno), zaciatok, "Vyber priečinok, kam má zberač ukladať merania")
    }

    pub fn uloz_ako(okno: Option<&WebviewWindow>, meno: &str, druh: (&str, &str)) -> Option<PathBuf> {
        sklenik_merania::okno_zberaca::uloz_ako(hwnd(okno), "Kam uložiť export meraní", meno, &[druh])
            .map(|v| v.0)
    }

    pub fn poznamky(subor: &Path) {
        if std::process::Command::new("notepad.exe").arg(subor).spawn().is_err() {
            sprava("Poznámkový blok sa nepodarilo otvoriť.");
        }
    }

    pub fn zberac() -> Box<dyn Zberac> {
        Box::new(orchidea_zberac_okno::system::ZberacWindows::najdi())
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

    pub fn skus_znova(_nazov: &str) -> Zamok {
        Zamok::Nas
    }

    pub fn smie_bezat_zberac(_nazov: &str) -> bool {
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

    pub fn vyber_hudbu(_okno: Option<&WebviewWindow>, _zaciatok: &Path) -> Option<PathBuf> {
        None
    }

    pub fn vyber_merania(_okno: Option<&WebviewWindow>, _zaciatok: &Path) -> Option<PathBuf> {
        None
    }

    pub fn uloz_ako(_okno: Option<&WebviewWindow>, _meno: &str, _druh: (&str, &str)) -> Option<PathBuf> {
        None
    }

    pub fn poznamky(subor: &Path) {
        ukaz_subor(None, subor);
    }

    /// Zberač je program pre Windows, inde nebeží.
    pub fn zberac() -> Box<dyn Zberac> {
        Box::new(orchidea_zberac_okno::system::Ziadny)
    }

    pub fn otvor(_: Kam) {}
}

pub use vyber::*;
