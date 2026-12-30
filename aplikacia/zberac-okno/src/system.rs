//! Čo motor potrebuje od systému a od bežiaceho zberača. V okne programu to vybaví Windows ([`Zberac`] cez okno
//! zberača), na skúšanie stránky stačí náhrada bez okien.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Dialógy a Prieskumník – dodá ich okno programu.
pub trait System: Send {
    /// Otvorí priečinok alebo ukáže súbor v Prieskumníkovi.
    fn ukaz(&self, co: &Path);
    /// Otvorí textový súbor v Poznámkovom bloku.
    fn poznamky(&self, subor: &Path);
    /// „Uložiť ako“ s navrhnutým menom; `druh` je popis súboru, `pripona` bez bodky.
    fn uloz_ako(&self, meno: &str, druh: &str, pripona: &str) -> Option<PathBuf>;
    fn vyber_priecinok(&self, zaciatok: &Path) -> Option<PathBuf>;
    fn volne_miesto(&self, kde: &Path) -> Option<u64>;
    fn zberac(&self) -> Box<dyn Zberac>;
}

/// Bežiaci zberač na tomto počítači.
pub trait Zberac {
    fn bezi(&self) -> bool;
    /// Rozumie povelom z tohto okna (starší zberač nie)?
    fn rozumie(&self) -> bool;
    fn nainstaluj(&self) -> bool;
    /// Požiada o ukončenie; opýta sa sám.
    fn ukonci(&self) -> bool;
    /// Ukončí hneď a počká na koniec.
    fn ukonci_hned(&self) -> bool;
    /// Cesta programu.
    fn program(&self) -> Option<PathBuf>;
}

/// Zberač, ktorý nebeží (mimo Windows ho niet).
#[derive(Debug, Clone, Copy)]
pub struct Ziadny;

impl Zberac for Ziadny {
    fn bezi(&self) -> bool {
        false
    }
    fn rozumie(&self) -> bool {
        false
    }
    fn nainstaluj(&self) -> bool {
        false
    }
    fn ukonci(&self) -> bool {
        false
    }
    fn ukonci_hned(&self) -> bool {
        false
    }
    fn program(&self) -> Option<PathBuf> {
        None
    }
}

/// Program zberača z príkazu v priečinku Po spustení (`start "…" "<cesta>" --skryte`).
pub fn program_z_prikazu(text: &str) -> Option<PathBuf> {
    let r = text.lines().find(|r| r.trim_start().starts_with("start "))?;
    r.split('"').nth(3).filter(|c| c.to_lowercase().ends_with(".exe")).map(PathBuf::from)
}

fn prikaz_po_spusteni() -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var_os("APPDATA")?)
        .join("Microsoft/Windows/Start Menu/Programs/Startup/ORCHIDEA zberac.cmd");
    program_z_prikazu(&std::fs::read_to_string(p).ok()?).filter(|p| p.is_file())
}

/// Program zberača: bežiaci, inak ten, ktorý sa spúšťa po prihlásení.
pub fn program(z: &dyn Zberac) -> Option<PathBuf> {
    z.program().or_else(prikaz_po_spusteni)
}

/// Spustí zberač; `priecinok` = nový priečinok meraní.
pub fn spusti(program: &Path, priecinok: Option<&Path>) -> Result<(), String> {
    let mut c = Command::new(program);
    if let Some(p) = priecinok {
        c.arg("--priecinok").arg(p);
    }
    c.spawn().map(drop).map_err(|e| format!("Zberač sa nepodarilo spustiť ({}).", e.kind()))
}

/// Zostava meraní do súboru – vie ju samotný program zberača (`--export`).
pub fn export(program: &Path, format: &str, ciel: &Path, merania: &Path) -> Result<(), String> {
    let v = Command::new(program)
        .args(["--export", format])
        .arg(ciel)
        .arg("--priecinok")
        .arg(merania)
        .output()
        .map_err(|e| format!("Zberač sa nepodarilo spustiť ({}).", e.kind()))?;
    if v.status.success() && ciel.is_file() {
        return Ok(());
    }
    Err("Súbor sa nepodarilo uložiť. Skús iné miesto, napríklad Dokumenty.".into())
}

/// Okno bežiaceho zberača vo Windows.
#[cfg(windows)]
#[derive(Debug, Default)]
pub struct ZberacWindows(Option<sklenik_merania::okno_zberaca::OknoZberaca>);

#[cfg(windows)]
impl ZberacWindows {
    pub fn najdi() -> ZberacWindows {
        ZberacWindows(sklenik_merania::okno_zberaca::OknoZberaca::najdi())
    }
}

#[cfg(windows)]
impl Zberac for ZberacWindows {
    fn bezi(&self) -> bool {
        self.0.is_some()
    }

    fn rozumie(&self) -> bool {
        self.0.is_some_and(|z| z.povely() >= sklenik_merania::okno_zberaca::POVELY)
    }

    fn nainstaluj(&self) -> bool {
        self.0.is_some_and(|z| z.nainstaluj())
    }

    fn ukonci(&self) -> bool {
        self.0.is_some_and(|z| z.povel(sklenik_merania::okno_zberaca::POVEL_UKONCIT))
    }

    fn ukonci_hned(&self) -> bool {
        self.0.is_some_and(|z| z.ukonci_a_pockaj(15_000))
    }

    fn program(&self) -> Option<PathBuf> {
        self.0.and_then(|z| z.program())
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn cesta_z_prikazu_po_spusteni() {
        let t = "@echo off\r\nstart \"ORCHIDEA zberac\" \"D:\\Programy\\orchidea-zberac.exe\" --skryte\r\n";
        assert_eq!(program_z_prikazu(t), Some(PathBuf::from("D:\\Programy\\orchidea-zberac.exe")));
        assert_eq!(program_z_prikazu("@echo off\r\nstart \"x\" \"C:\\iny.cmd\"\r\n"), None);
        assert_eq!(program_z_prikazu(""), None);
    }
}
