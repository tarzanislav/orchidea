//! **H503 – skripty vlastníka v priečinku `KLUCE`:** `KLUCE-VYTVORIT.bat`, `KLUCE-ZALOHA.bat`, `KLUCE-OBNOVA.bat`
//! `PODPISAT-DOMACE.bat` (H505) a `PODPISAT-WINDOWS.bat` (H507) sú zabudované v programe (z `nastroje/windows/`). Zberač na PC ich pri štarte – teda aj
//! po každej aktualizácii – uloží do `KLUCE` vedľa priečinka meraní s koncami riadkov CRLF, bez ktorých sa v `cmd.exe`
//! môžu pokaziť skoky na návestia. Vlastník tak nič nesťahuje a skripty patria k tomu istému programu.
//!
//! Zapisuje sa **len keď priečinok už je**, len tieto mená a len keď sa obsah líši. Iných súborov sa nedotkne.

use std::fs;
use std::io;
use std::path::Path;

/// Meno a obsah (konce riadkov podľa toho, ako si ich vzal git).
const SKRIPTY: [(&str, &str); 5] = [
    ("KLUCE-VYTVORIT.bat", include_str!("../../../nastroje/windows/KLUCE-VYTVORIT.bat")),
    ("KLUCE-ZALOHA.bat", include_str!("../../../nastroje/windows/KLUCE-ZALOHA.bat")),
    ("KLUCE-OBNOVA.bat", include_str!("../../../nastroje/windows/KLUCE-OBNOVA.bat")),
    ("PODPISAT-DOMACE.bat", include_str!("../../../nastroje/windows/PODPISAT-DOMACE.bat")),
    ("PODPISAT-WINDOWS.bat", include_str!("../../../nastroje/windows/PODPISAT-WINDOWS.bat")),
];

/// Obsah s CRLF.
fn crlf(t: &str) -> String {
    t.replace("\r\n", "\n").replace('\n', "\r\n")
}

/// Uloží do priečinka `kluce` skripty, ktoré tam nie sú alebo sú iné. Vráti ich mená; bez priečinka nič.
fn dopln(kluce: &Path) -> io::Result<Vec<&'static str>> {
    let mut ulozene = Vec::new();
    if !kluce.is_dir() {
        return Ok(ulozene);
    }
    for (meno, text) in SKRIPTY {
        let (cesta, text) = (kluce.join(meno), crlf(text));
        if fs::read(&cesta).is_ok_and(|b| b == text.as_bytes()) {
            continue;
        }
        // premenovanie: výpadok nechá starý skript celý
        let docasny = kluce.join(format!("{meno}.tmp"));
        fs::write(&docasny, text)?;
        fs::rename(&docasny, &cesta)?;
        ulozene.push(meno);
    }
    Ok(ulozene)
}

/// Zberač na PC pri štarte: skripty do `KLUCE` vedľa priečinka meraní `koren`. Vráti riadok do denníka, keď je čo povedať.
pub fn po_starte(koren: &Path) -> Option<String> {
    match dopln(&koren.parent()?.join(sklenik_korene::hlasenia::PRIECINOK_KLUCOV)) {
        Ok(v) if v.is_empty() => None,
        Ok(v) => Some(format!("do priečinka KLUCE som uložil: {} (H503)", v.join(", "))),
        Err(e) => Some(format!("skripty do priečinka KLUCE sa neuložili: {e} (H503)")),
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Skripty: CRLF na každom riadku, bez BOM, volajú príkazy, ktoré program má.
    #[test]
    fn h503_obsah_skriptov() {
        for (meno, text) in SKRIPTY {
            let t = crlf(text);
            assert!(t.starts_with("@echo off\r\n") && t.ends_with("\r\n"), "{meno}");
            assert_eq!(t.matches('\n').count(), t.matches("\r\n").count(), "{meno}");
            assert!(!t.contains("\r\r"), "{meno}");
            assert_eq!(crlf(&t), t, "{meno}");
            let prikaz = match meno {
                "KLUCE-VYTVORIT.bat" => "--kanal-kluce",
                "KLUCE-ZALOHA.bat" => "--kluce-zaloha",
                "PODPISAT-DOMACE.bat" => "--domace-podpis",
                "PODPISAT-WINDOWS.bat" => "--windows-vydanie",
                _ => "--kluce-obnova",
            };
            assert!(t.contains(&format!("\"%ZBERAC%\" {prikaz} ")), "{meno}");
        }
    }

    /// Bez priečinka nič nevznikne; chýbajúce a staršie sa doplnia, druhý raz nič; iné súbory ostanú.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h503_skripty_do_kluce() {
        let d = std::env::temp_dir().join(format!("orchidea-h503-skripty-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let (koren, kluce) = (d.join("ZBER_MERANI"), d.join("KLUCE"));
        fs::create_dir_all(&koren).unwrap();
        assert!(po_starte(&koren).is_none() && !kluce.exists());
        fs::create_dir_all(&kluce).unwrap();
        fs::write(kluce.join("KLUCE-ZALOHA.bat"), "@echo off\n").unwrap();
        fs::write(kluce.join("rele.txt"), "x").unwrap();
        let t = po_starte(&koren).unwrap();
        assert!(SKRIPTY.iter().all(|(m, _)| t.contains(m)), "{t}");
        for (m, text) in SKRIPTY {
            assert_eq!(fs::read_to_string(kluce.join(m)).unwrap(), crlf(text));
        }
        assert!(po_starte(&koren).is_none(), "druhý raz nič");
        assert_eq!(fs::read_to_string(kluce.join("rele.txt")).unwrap(), "x");
        assert_eq!(fs::read_dir(&kluce).unwrap().count(), SKRIPTY.len() + 1);
        let _ = fs::remove_dir_all(&d);
    }
}
