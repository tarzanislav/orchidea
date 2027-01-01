// SPDX-License-Identifier: Apache-2.0
//! **ORCHIDEA pre Windows sa aktualizuje sama** (H507). Celý postup a dôvody: `docs/windows-aktualizacie.md`.
//!
//! - [`motor`] – v bežiacom programe: raz denne pozrie vydanie (len GET), overí oba podpisy a vek, šetrne stiahne
//!   inštalátor a povie stránke, čo je nové;
//! - [`strazca`] – kópia bežiacej verzie pod menom [`KOPIA`]: počká na koniec programu, všetko overí znova, spustí
//!   inštalátor, vyskúša novú verziu a keď nenabehne, vráti seba;
//! - [`sklad`] – súbory v priečinku používateľa, zámok proti výmene súboru, overenie;
//! - [`zaznam`] – čo si počítač pamätá: vypínač, najvyšší prijatý čas, zlyhané verzie, rozrobený krok;
//! - [`zaloha`] – kópia nastavení spred novej verzie;
//! - [`siet`] – vydania na GitHube.
//!
//! Podpis je povinný od prvej chvíle. Nič z toho nepotrebuje práva správcu, príkazový riadok ani skripty.

pub mod motor;
pub mod siet;
pub mod sklad;
pub mod strazca;
pub mod zaloha;
pub mod zaznam;

#[cfg(windows)]
mod win;

use orchidea_kryptografia::dvojpodpis::{self, VerejneKluce};
use std::path::{Path, PathBuf};

pub use motor::{Motor, Nastavenie};
pub use strazca::Ako;

/// Program v priečinku inštalácie.
pub const PROGRAM: &str = "ORCHIDEA.exe";
/// Kópia bežiacej verzie vedľa programu: dokončí aktualizáciu a zároveň je predošlou verziou na návrat. Iné meno má
/// preto, že tichý inštalátor bežiaci program rovnakého mena zatvára.
pub const KOPIA: &str = "ORCHIDEA-aktualizacia.exe";
/// Podľa neho sa pozná nainštalovaný program; rozbalený zo ZIP sa sám neprepisuje.
pub const ODINSTALATOR: &str = "uninstall.exe";
/// Priečinok aktualizácií v `%LOCALAPPDATA%`.
pub const PRIECINOK: &str = "ORCHIDEA-aktualizacia";
/// Prvý parameter programu pre všetko, čo patrí aktualizácii.
pub const PARAMETER: &str = "--aktualizacia";
/// Druhý parameter: okno, ktoré otvoril strážca.
pub const OKNO: &str = "okno";
/// Druhý parameter: skúška novej verzie bez okna.
pub const SKUSKA: &str = "skuska";

/// Verejné kľúče, ktorými sa vydania overujú.
#[cfg(not(feature = "skusobne"))]
pub const KLUCE: &VerejneKluce<'static> = sklenik_korene::kanal::VEREJNY_KLUC;
#[cfg(feature = "skusobne")]
pub const KLUCE: &VerejneKluce<'static> = &dvojpodpis::SKUSOBNE_KLUCE;

#[cfg(not(feature = "skusobne"))]
const _: () = assert!(!dvojpodpis::su_skusobne(KLUCE), "verejný skúšobný kľúč nesmie byť v ostrom programe");
#[cfg(feature = "skusobne")]
const _: () = assert!(dvojpodpis::su_skusobne(KLUCE), "skúšobná zostava nesmie mať ostré kľúče");

/// Táto verzia programu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Verzia {
    /// čas zostavenia, sekundy od 1970; 0 = vývojové zostavenie, to sa neaktualizuje
    pub cas: u64,
    /// začiatok odtlačku commitu
    pub commit: &'static str,
}

/// Priečinok aktualizácií. Skúšobná zostava si ho smie dať inam.
pub fn priecinok() -> Option<PathBuf> {
    #[cfg(feature = "skusobne")]
    if let Some(p) = std::env::var_os("ORCHIDEA_SKUSKA_PRIECINOK") {
        return Some(p.into());
    }
    let zaklad = if cfg!(windows) {
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
    } else {
        PathBuf::from(std::env::var_os("HOME")?).join(".local").join("share")
    };
    Some(zaklad.join(PRIECINOK))
}

/// Je to program z inštalátora?
pub fn nainstalovany(exe: &Path) -> bool {
    exe.file_name().is_some_and(|m| m.eq_ignore_ascii_case(PROGRAM))
        && exe.parent().is_some_and(|d| d.join(ODINSTALATOR).is_file())
}

/// Sekundy od 1970.
pub(crate) fn teraz() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Skúšobná zostava: má sa verzia s týmto časom tváriť, že nenabehla? V ostrom programe vždy nie.
pub fn ma_zlyhat(cas: u64) -> bool {
    cfg!(feature = "skusobne")
        && std::env::var("ORCHIDEA_SKUSKA_NENABEHNI").is_ok_and(|t| t == cas.to_string())
}
