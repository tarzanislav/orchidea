// SPDX-License-Identifier: Apache-2.0
//! **Kópia nastavení** spred novej verzie. Kopíruje sa celý priečinok nastavení okrem toho, čo si program stiahne znova
//! (obrázky, stránky, zoznamy služieb). Pri samočinnom návrate sa vráti; čo zapísala nová verzia, ostane odložené vedľa.

use crate::sklad::{premenuj, zapis};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Podpriečinky, ktoré sú len pamäť stiahnutého.
pub const VYNECHAT: [&str; 3] = ["pamat/obrazky", "pamat/stranky", "pamat/ucty"];

fn prejdi(z: &Path, rel: &Path, subory: &mut Vec<PathBuf>) -> io::Result<()> {
    for p in fs::read_dir(z.join(rel))? {
        let p = p?;
        let (rel, druh) = (rel.join(p.file_name()), p.file_type()?);
        // odkazy sa nenasledujú
        if druh.is_dir() {
            if !VYNECHAT.iter().any(|v| Path::new(v) == rel) {
                prejdi(z, &rel, subory)?;
            }
        } else if druh.is_file() {
            subory.push(rel);
        }
    }
    Ok(())
}

/// Urobí z `kam` kópiu priečinka `z`. Kým nie je celá, ostáva predošlá. Chýbajúci priečinok = prázdna kópia.
pub fn odloz(z: &Path, kam: &Path) -> io::Result<()> {
    let nova = kam.with_extension("nova");
    if nova.exists() {
        fs::remove_dir_all(&nova)?;
    }
    fs::create_dir_all(&nova)?;
    let mut subory = Vec::new();
    if z.is_dir() {
        prejdi(z, Path::new(""), &mut subory)?;
    }
    for s in &subory {
        let ciel = nova.join(s);
        if let Some(d) = ciel.parent() {
            fs::create_dir_all(d)?;
        }
        fs::copy(z.join(s), &ciel)?;
    }
    if kam.exists() {
        fs::remove_dir_all(kam)?;
    }
    premenuj(&nova, kam)
}

/// Vráti súbory z kópie `z` do priečinka `kam`; súbory, ktoré v kópii nie sú, nechá. Prvá chyba nezastaví ostatné.
pub fn vrat(z: &Path, kam: &Path) -> io::Result<()> {
    let mut subory = Vec::new();
    prejdi(z, Path::new(""), &mut subory)?;
    let mut chyba = Ok(());
    for s in &subory {
        let ciel = kam.join(s);
        let v = fs::read(z.join(s)).and_then(|b| {
            if fs::read(&ciel).is_ok_and(|t| t == b) {
                return Ok(());
            }
            ciel.parent().map_or(Ok(()), fs::create_dir_all)?;
            zapis(&ciel, &b)
        });
        chyba = chyba.and(v);
    }
    chyba
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::sklad::skusky::Docasny;

    #[test]
    fn tam_a_spat() {
        let d = Docasny::novy();
        let (n, k) = (d.0.join("STAHOVAC"), d.0.join("kopia"));
        odloz(&n, &k).unwrap();
        assert_eq!(fs::read_dir(&k).unwrap().count(), 0, "nový používateľ ešte nič nemá");
        for (s, t) in [("nastavenia.txt", "a=1"), ("pamat/moje.json", "m"), ("pamat/obrazky/1.jpg", "o")] {
            fs::create_dir_all(n.join(s).parent().unwrap()).unwrap();
            fs::write(n.join(s), t).unwrap();
        }
        odloz(&n, &k).unwrap();
        assert!(k.join("pamat/moje.json").exists() && !k.join("pamat/obrazky").exists());
        // nová verzia jedno prepísala, druhé zmazala, tretie pridala
        fs::write(n.join("nastavenia.txt"), "nove").unwrap();
        fs::remove_file(n.join("pamat/moje.json")).unwrap();
        fs::write(n.join("nove.txt"), "x").unwrap();
        vrat(&k, &n).unwrap();
        assert_eq!(fs::read_to_string(n.join("nastavenia.txt")).unwrap(), "a=1");
        assert_eq!(fs::read_to_string(n.join("pamat/moje.json")).unwrap(), "m");
        assert!(n.join("nove.txt").exists() && n.join("pamat/obrazky/1.jpg").exists());
        assert!(vrat(&d.0.join("nie je"), &n).is_err());
    }
}
