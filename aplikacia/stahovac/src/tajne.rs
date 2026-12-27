//! **Tajné údaje nastavení** (H469) – osobné tokeny (služba sledovania pozretého, TMDB) zašifrované cez Windows
//! DPAPI rovnako ako účet ([`crate::ucet`]): súbor `<meno>.bin` v priečinku aplikácie, rozšifrovať ho vie len ten istý
//! používateľ na tom istom počítači. Mimo Windows sa nič neukladá (vývoj, skúšky – riadenie dostane vlastné
//! úložisko). Token sa nikdy neukazuje ani nepíše do denníka – na obrazovke len „uložený“.

use std::io;
use std::path::{Path, PathBuf};

/// Meno tajného údaja (meno súboru bez prípony).
pub const TOKEN_SLUZBY: &str = "token-sluzby";
pub const TOKEN_TMDB: &str = "token-tmdb";

/// Úložisko tajných údajov (Windows: DPAPI; skúšky: v pamäti).
#[derive(Clone, Copy)]
pub struct UloziskoTajnych {
    pub uloz: fn(&Path, &str, &str) -> io::Result<()>,
    pub nacitaj: fn(&Path, &str) -> Option<String>,
    pub zmaz: fn(&Path, &str) -> io::Result<()>,
}

impl std::fmt::Debug for UloziskoTajnych {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "UloziskoTajnych")
    }
}

fn subor(priecinok: &Path, meno: &str) -> PathBuf {
    priecinok.join(format!("{meno}.bin"))
}

/// Uloží zašifrovaný údaj (Windows DPAPI).
pub fn uloz_dpapi(priecinok: &Path, meno: &str, hodnota: &str) -> io::Result<()> {
    let sifra = crate::ucet::sifruj(hodnota.as_bytes())?;
    std::fs::create_dir_all(priecinok)?;
    let c = subor(priecinok, meno);
    let d = c.with_extension("bin.novy");
    std::fs::write(&d, sifra)?;
    std::fs::rename(&d, &c)
}

/// Načíta a rozšifruje údaj; chýba alebo sa nedá rozšifrovať → `None`.
pub fn nacitaj_dpapi(priecinok: &Path, meno: &str) -> Option<String> {
    let b = std::fs::read(subor(priecinok, meno)).ok()?;
    let t = crate::ucet::rozsifruj(&b).ok()?;
    String::from_utf8(t).ok().filter(|t| !t.is_empty())
}

/// Zmaže údaj (chýbajúci nie je chyba).
pub fn zmaz_subor(priecinok: &Path, meno: &str) -> io::Result<()> {
    match std::fs::remove_file(subor(priecinok, meno)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Úložisko Windows (DPAPI).
pub const DPAPI: UloziskoTajnych =
    UloziskoTajnych { uloz: uloz_dpapi, nacitaj: nacitaj_dpapi, zmaz: zmaz_subor };

/// Skryté zobrazenie tokenu na obrazovke.
pub fn skryte(t: Option<&str>) -> String {
    match t {
        Some(_) => "uložený (zašifrovaný)".to_string(),
        None => "nezadaný".to_string(),
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn mimo_windows_sa_neuklada() {
        let d = std::env::temp_dir().join(format!("orchidea-tajne-{}", std::process::id()));
        if !cfg!(windows) {
            assert!(uloz_dpapi(&d, TOKEN_TMDB, "x").is_err());
            assert_eq!(nacitaj_dpapi(&d, TOKEN_TMDB), None);
        }
        assert!(zmaz_subor(&d, TOKEN_TMDB).is_ok());
        assert_eq!(skryte(Some("tajne")), "uložený (zašifrovaný)");
        let _ = std::fs::remove_dir_all(&d);
    }
}
