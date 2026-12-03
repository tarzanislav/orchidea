//! Uloženie tokenov zariadenia – **atomicky**, lebo obnovovací token sa mení pri každom použití a opätovné
//! použitie starého odhlási celé zariadenie. Klient preto novú dvojicu najprv uloží a až potom ju použije;
//! uloženie musí po návrate prežiť aj výpadok napájania (krabička sa vypína vytiahnutím zo zásuvky).
//!
//! Tokeny patria **len do dátového oddielu krabičky** (súbor s právami 0600) – nikdy do zberača meraní ani do
//! záznamov. Tokeny smie mať v rukách len jeden program naraz (jeden [`crate::Klient`]).

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::typy::{Tokeny, rozober_json, tokeny_json, tokeny_z_json};

/// Kam sa ukladajú tokeny.
pub trait UlozenieTokenov {
    /// Uložené tokeny; `None` = zariadenie ešte nie je spárované.
    fn nacitaj(&mut self) -> io::Result<Option<Tokeny>>;
    /// Uloží tokeny **atomicky a trvalo**: po návrate `Ok` prežijú pád programu aj výpadok napájania a nikdy
    /// neostane polovica zápisu (buď stará, alebo nová dvojica). Chyba = klient nové tokeny nepoužije.
    fn uloz(&mut self, t: &Tokeny) -> io::Result<()>;
    /// Zabudne tokeny (odhlásenie, odmietnutý obnovovací token); neexistujúce nie je chyba.
    fn zmaz(&mut self) -> io::Result<()>;
}

/// Tokeny v súbore: zápis do nového súboru vedľa (práva 0600), `fsync`, premenovanie na pôvodné meno
/// (atomická výmena v tom istom priečinku – POSIX `rename`) a `fsync` priečinka, aby zmena mena prežila výpadok.
#[derive(Debug, Clone)]
pub struct SuborTokenov {
    cesta: PathBuf,
}

impl SuborTokenov {
    pub fn novy(cesta: impl Into<PathBuf>) -> SuborTokenov {
        SuborTokenov { cesta: cesta.into() }
    }

    pub fn cesta(&self) -> &Path {
        &self.cesta
    }

    fn docasny(&self) -> PathBuf {
        let mut meno = self.cesta.file_name().map(|m| m.to_os_string()).unwrap_or_default();
        meno.push(".novy");
        self.cesta.with_file_name(meno)
    }
}

/// `fsync` priečinka po premenovaní (POSIX); inde to systém nepotrebuje alebo nevie – vynechá sa.
fn zapis_priecinok(p: Option<&Path>) {
    #[cfg(unix)]
    if let Some(p) = p.filter(|p| !p.as_os_str().is_empty())
        && let Ok(d) = std::fs::File::open(p)
    {
        let _ = d.sync_all();
    }
    #[cfg(not(unix))]
    let _ = p;
}

impl UlozenieTokenov for SuborTokenov {
    fn nacitaj(&mut self) -> io::Result<Option<Tokeny>> {
        let b = match std::fs::read(&self.cesta) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let j = rozober_json(&b).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
        tokeny_z_json(&j)
            .map(Some)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "súbor tokenov bez tokenov"))
    }

    fn uloz(&mut self, t: &Tokeny) -> io::Result<()> {
        if let Some(p) = self.cesta.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(p)?;
        }
        let docasny = self.docasny();
        // zvyšok po páde – nový súbor musí vzniknúť s právami 0600, nie zdediť staré
        let _ = std::fs::remove_file(&docasny);
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
        let mut f = o.open(&docasny)?;
        let mut text = tokeny_json(t).zapis();
        text.push('\n');
        let zapis = f.write_all(text.as_bytes()).and_then(|_| f.sync_all());
        drop(f);
        if let Err(e) = zapis.and_then(|_| std::fs::rename(&docasny, &self.cesta)) {
            let _ = std::fs::remove_file(&docasny);
            return Err(e);
        }
        zapis_priecinok(self.cesta.parent());
        Ok(())
    }

    fn zmaz(&mut self) -> io::Result<()> {
        match std::fs::remove_file(&self.cesta) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => {
                zapis_priecinok(self.cesta.parent());
                Ok(())
            }
        }
    }
}

/// Tokeny len v pamäti (skúšky, počítač bez trvalého úložiska). Kópie zdieľajú ten istý obsah – skúška si
/// nechá kópiu a vidí, čo klient uložil; `zapisov` počíta uloženia.
#[derive(Debug, Clone, Default)]
pub struct PametTokenov {
    obsah: Arc<Mutex<(Option<Tokeny>, usize)>>,
}

impl PametTokenov {
    /// Pamäť s tokenmi (napr. zariadenie už spárované).
    pub fn s_tokenmi(t: Tokeny) -> PametTokenov {
        PametTokenov { obsah: Arc::new(Mutex::new((Some(t), 0))) }
    }

    /// Aktuálne uložené tokeny.
    pub fn tokeny(&self) -> Option<Tokeny> {
        self.obsah.lock().map(|o| o.0.clone()).unwrap_or(None)
    }

    /// Počet uložení od vzniku.
    pub fn zapisov(&self) -> usize {
        self.obsah.lock().map(|o| o.1).unwrap_or(0)
    }
}

impl UlozenieTokenov for PametTokenov {
    fn nacitaj(&mut self) -> io::Result<Option<Tokeny>> {
        Ok(self.tokeny())
    }

    fn uloz(&mut self, t: &Tokeny) -> io::Result<()> {
        let mut o = self.obsah.lock().map_err(|_| io::Error::other("pamäť tokenov je otrávená"))?;
        o.0 = Some(t.clone());
        o.1 += 1;
        Ok(())
    }

    fn zmaz(&mut self) -> io::Result<()> {
        let mut o = self.obsah.lock().map_err(|_| io::Error::other("pamäť tokenov je otrávená"))?;
        o.0 = None;
        Ok(())
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn t(n: u32) -> Tokeny {
        Tokeny {
            pristupovy: format!("A{n}"),
            obnovovaci: format!("R{n}"),
            plati_s: Some(900),
            zariadenie: Some("17".into()),
            druh: Some("Bearer".into()),
            obnova_odoslana: false,
        }
    }

    #[test]
    fn pamat() {
        let p = PametTokenov::default();
        let mut u: Box<dyn UlozenieTokenov> = Box::new(p.clone());
        assert_eq!(u.nacitaj().unwrap(), None);
        u.uloz(&t(1)).unwrap();
        u.uloz(&t(2)).unwrap();
        assert_eq!((p.tokeny(), p.zapisov()), (Some(t(2)), 2));
        u.zmaz().unwrap();
        assert_eq!(p.tokeny(), None);
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WebAssembly – bez dočasného priečinka")]
    fn subor_atomicky_a_sukromny() {
        let dir = std::env::temp_dir().join(format!("lyra-s3-tokeny-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = SuborTokenov::novy(dir.join("s3").join("tokeny.json"));
        assert_eq!(s.nacitaj().unwrap(), None, "nespárované");
        s.uloz(&t(1)).unwrap();
        // zvyšok po páde uprostred zápisu nesmie prekážať ani sa načítať
        std::fs::write(s.docasny(), b"{polovica").unwrap();
        let mut d = t(2);
        d.obnova_odoslana = true;
        s.uloz(&d).unwrap();
        assert_eq!(s.nacitaj().unwrap(), Some(d));
        assert!(!s.docasny().exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = std::fs::metadata(s.cesta()).unwrap().permissions().mode() & 0o777;
            assert_eq!(m, 0o600, "tokeny číta len vlastník");
        }
        std::fs::write(s.cesta(), b"{}").unwrap();
        assert_eq!(s.nacitaj().unwrap_err().kind(), io::ErrorKind::InvalidData);
        s.zmaz().unwrap();
        s.zmaz().unwrap();
        assert_eq!(s.nacitaj().unwrap(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
