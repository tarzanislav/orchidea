//! **H499 – kľúče krabičiek na počítači vlastníka**: `<nad priečinkom meraní>/KLUCE/krabicky/<pseudonym>.kluc`.
//!
//! Priečinok je **mimo** `ZBER_MERANI` (ten sa synchronizuje so serverom) – kľúče nikdy neopustia počítač. Vo Windows
//! je obsah chránený DPAPI: otvorí ho len ten istý používateľ na tom istom počítači. Mimo Windows je to
//! obyčajný súbor s právami 0600, **len pre skúšky**. Uložený kľúč sa nikdy neprepíše iným.

use super::kluc::{KlucKrabicky, vymaz_text};
use super::{PRIECINOK_KLUCOV, je_pseudonym};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Priečinok kľúčov krabičiek v [`PRIECINOK_KLUCOV`].
pub const PRIECINOK_KRABICIEK: &str = "krabicky";
/// Prípona súboru kľúča.
const PRIPONA: &str = "kluc";
/// Hlavička súboru chráneného DPAPI.
const HLAVICKA_DPAPI: &[u8] = b"ORCHIDEA kluc krabicky 1 DPAPI\n";
/// Hlavička nechráneného súboru (len skúšky mimo Windows).
const HLAVICKA_SKUSKY: &[u8] = b"ORCHIDEA kluc krabicky 1 BEZ OCHRANY - LEN SKUSKY\n";
/// Účel bloku DPAPI.
#[cfg(windows)]
const UCEL: &[u8] = b"ORCHIDEA H499 kluc krabicky";

/// Ako dopadlo uloženie kľúča.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ulozenie {
    /// kľúč na počítači ešte nebol
    Novy,
    /// ten istý kľúč tam už bol – nič sa nezmenilo
    UzBol,
}

/// Priečinok kľúčov krabičiek k priečinku meraní `koren` (`…/ZBER_MERANI` → `…/KLUCE/krabicky`).
pub fn priecinok(koren: &Path) -> Option<PathBuf> {
    let nad = koren.parent().filter(|p| !p.as_os_str().is_empty())?;
    Some(nad.join(PRIECINOK_KLUCOV).join(PRIECINOK_KRABICIEK))
}

/// Súbor kľúča krabičky.
pub fn cesta(priecinok: &Path, pseudonym: &str) -> PathBuf {
    priecinok.join(format!("{pseudonym}.{PRIPONA}"))
}

/// Obsah súboru z textu kľúča.
fn zabal(text: &[u8]) -> io::Result<Vec<u8>> {
    #[cfg(windows)]
    {
        Ok([HLAVICKA_DPAPI, &super::dpapi::chran(text, UCEL)?].concat())
    }
    #[cfg(not(windows))]
    {
        Ok([HLAVICKA_SKUSKY, text].concat())
    }
}

/// Text kľúča z obsahu súboru.
fn rozbal(obsah: &[u8]) -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    {
        if obsah.starts_with(HLAVICKA_SKUSKY) {
            return Err("súbor nie je chránený Windows".into());
        }
        let blok = obsah.strip_prefix(HLAVICKA_DPAPI).ok_or("súbor má neznámy tvar")?;
        super::dpapi::otvor(blok, UCEL)
            .map_err(|e| format!("Windows ho neotvoril – uložil ho iný používateľ alebo iný počítač ({e})"))
    }
    #[cfg(not(windows))]
    {
        if obsah.starts_with(HLAVICKA_DPAPI) {
            return Err("súbor sa dá otvoriť len vo Windows".into());
        }
        Ok(obsah.strip_prefix(HLAVICKA_SKUSKY).ok_or("súbor má neznámy tvar")?.to_vec())
    }
}

/// Kľúč krabičky `pseudonym`; `Ok(None)` = na počítači nie je. Chyba je bez obsahu kľúča.
pub fn nacitaj(priecinok: &Path, pseudonym: &str) -> Result<Option<KlucKrabicky>, String> {
    if !je_pseudonym(pseudonym) {
        return Ok(None);
    }
    let c = cesta(priecinok, pseudonym);
    let obsah = match fs::read(&c) {
        Ok(o) => o,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("kľúč krabičky {pseudonym}: {e}")),
    };
    let chyba = |e: String| format!("kľúč krabičky {pseudonym}: {e}");
    let mut text = rozbal(&obsah).map_err(chyba)?;
    let k = KlucKrabicky::z_textu(&text);
    vymaz_text(&mut text);
    let k = k.map_err(|e| chyba(e.to_string()))?;
    if k.pseudonym() != pseudonym {
        return Err(chyba("v súbore je kľúč inej krabičky".into()));
    }
    Ok(Some(k))
}

fn zapis_novy(cesta: &Path, obsah: &[u8]) -> io::Result<()> {
    let docasny = cesta.with_extension(format!("{PRIPONA}.tmp"));
    let mut o = fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut f = o.open(&docasny)?;
    f.write_all(obsah)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&docasny, cesta)
}

/// Uloží kľúč krabičky (chránene) a prečíta ho späť. Iný kľúč pod tým istým pseudonymom sa **neprepíše** – chyba.
pub fn uloz(priecinok: &Path, k: &KlucKrabicky) -> Result<Ulozenie, String> {
    let p = k.pseudonym();
    if let Some(ulozeny) = nacitaj(priecinok, p)? {
        return if ulozeny.rovnaky(k) {
            Ok(Ulozenie::UzBol)
        } else {
            Err(format!("na počítači je pre krabičku {p} uložený iný kľúč – neprepisujem ho"))
        };
    }
    let chyba = |e: io::Error| format!("kľúč krabičky {p} sa neuložil: {e}");
    fs::create_dir_all(priecinok).map_err(chyba)?;
    let mut text = k.do_textu();
    let obsah = zabal(&text);
    vymaz_text(&mut text);
    zapis_novy(&cesta(priecinok, p), &obsah.map_err(chyba)?).map_err(chyba)?;
    match nacitaj(priecinok, p)? {
        Some(u) if u.rovnaky(k) => Ok(Ulozenie::Novy),
        _ => Err(format!("kľúč krabičky {p} sa po uložení neprečítal rovnako")),
    }
}

#[cfg(test)]
mod skusky {
    use super::super::kluc::NAHODA_B;
    use super::*;

    fn kluc(i: u8) -> KlucKrabicky {
        let n: [u8; NAHODA_B] = std::array::from_fn(|j| (j as u8).wrapping_mul(37).wrapping_add(i) ^ 0xa5);
        KlucKrabicky::novy(&n).unwrap()
    }

    /// **H499:** kľúč krabičky na počítači (vo Windows cez DPAPI) – uloženie, čítanie, ten istý druhý raz nič
    /// nezmení, iný pod tým istým pseudonymom sa neprepíše; poškodený súbor je chyba, chýbajúci nie.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h499_kluce_na_pocitaci() {
        let d = std::env::temp_dir().join(format!("orchidea-h499-kluce-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let p = priecinok(&d.join("ZBER_MERANI")).unwrap();
        assert!(p.ends_with(Path::new("KLUCE").join("krabicky")) && !p.starts_with(d.join("ZBER_MERANI")));
        let (a, b) = (kluc(1), kluc(2));
        assert!(nacitaj(&p, a.pseudonym()).unwrap().is_none());
        assert_eq!(uloz(&p, &a), Ok(Ulozenie::Novy));
        assert_eq!(uloz(&p, &a), Ok(Ulozenie::UzBol));
        assert_eq!(uloz(&p, &b), Ok(Ulozenie::Novy));
        assert!(nacitaj(&p, a.pseudonym()).unwrap().unwrap().rovnaky(&a));
        let ca = cesta(&p, a.pseudonym());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&ca).unwrap().permissions().mode() & 0o777, 0o600);
        }
        #[cfg(windows)]
        {
            let mut text = a.do_textu();
            let surovy = fs::read(&ca).unwrap();
            let k = text.windows(5).position(|w| w == b"kluc=").unwrap() + 5;
            assert!(!surovy.windows(16).any(|w| w == &text[k..k + 16]), "obsah je chránený");
            vymaz_text(&mut text);
        }
        // súbor inej krabičky pod týmto menom – chyba, nič sa neprepíše
        fs::copy(cesta(&p, b.pseudonym()), &ca).unwrap();
        assert!(nacitaj(&p, a.pseudonym()).is_err() && uloz(&p, &a).is_err());
        // poškodený súbor – chyba, nie tichý nový
        let mut o = fs::read(&ca).unwrap();
        let n = o.len();
        o[n - 20] ^= 1;
        fs::write(&ca, &o).unwrap();
        let e = uloz(&p, &a).unwrap_err();
        assert!(e.contains(a.pseudonym()), "{e}");
        assert_eq!(fs::read(&ca).unwrap(), o);
        assert!(nacitaj(&p, "../../x").unwrap().is_none(), "nie pseudonym – nič");
        let _ = fs::remove_dir_all(&d);
    }
}
