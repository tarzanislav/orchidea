//! Nastavenie zberača (`%APPDATA%\ORCHIDEA\zberac.txt`): kde je priečinok meraní, vzhľad okna a značky „teraz ju
//! nepoužívam“. Zberač svoje riadky mení po jednom a ostatné necháva, okno robí to isté.

use crate::slova::{Miestny, na_cas, z_casu};
use sklenik_merania::prehlad::{cas_z_textu, hodnota_nastavenia, s_nastavenim};
use sklenik_merania::subory::cas_text;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

const SUBOR: &str = "zberac.txt";
const NEPOUZIVANE: &str = "nepouzivane";

/// Priečinok nastavenia, keď je zberač na tomto počítači nastavený. Bez neho sa okno zberača nikde neponúka.
pub fn nastaveny() -> Option<PathBuf> {
    sklenik_korene::zber::priecinok_nastavenia().filter(|p| priecinok(&citaj(p)).is_some())
}

pub fn citaj(nastavenia: &Path) -> String {
    std::fs::read_to_string(nastavenia.join(SUBOR)).unwrap_or_default()
}

/// Priečinok meraní.
pub fn priecinok(text: &str) -> Option<PathBuf> {
    hodnota_nastavenia(text, "priecinok").filter(|p| !p.is_empty()).map(PathBuf::from)
}

/// Vzhľad starého okna – prvé otvorenie nového sa ním riadi.
pub fn svetla(text: &str) -> bool {
    hodnota_nastavenia(text, "tema") == Some("svetla")
}

/// Značky „teraz ju nepoužívam“: krabička a kedy ju vlastník označil (`nepouzivane=3@2026-12-30 14:32,4@…`).
pub fn nepouzivane(text: &str) -> BTreeMap<u32, Miestny> {
    hodnota_nastavenia(text, NEPOUZIVANE)
        .unwrap_or("")
        .split(',')
        .filter_map(|x| {
            let (c, kedy) = x.trim().split_once('@')?;
            Some((c.parse().ok()?, z_casu(cas_z_textu(kedy)?)))
        })
        .collect()
}

pub fn uloz_nepouzivane(nastavenia: &Path, m: &BTreeMap<u32, Miestny>) -> io::Result<()> {
    let h: Vec<String> = m.iter().map(|(c, k)| format!("{c}@{}", cas_text(na_cas(*k)))).collect();
    zmen(nastavenia, NEPOUZIVANE, &h.join(","))
}

/// Zmení jeden riadok; nový súbor vznikne vedľa a pôvodný sa nahradí naraz, aby výpadok nenechal prázdny.
fn zmen(nastavenia: &Path, kluc: &str, hodnota: &str) -> io::Result<()> {
    let (p, novy) = (nastavenia.join(SUBOR), nastavenia.join("zberac.txt.novy"));
    let text = std::fs::read_to_string(&p)?;
    std::fs::write(&novy, s_nastavenim(&text, kluc, hodnota))?;
    std::fs::rename(&novy, &p)
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn znacky_a_ostatne_riadky() {
        let d = std::env::temp_dir().join(format!("orchidea-zberac-nast-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(citaj(&d), "");
        assert!(uloz_nepouzivane(&d, &BTreeMap::new()).is_err(), "bez zberača sa súbor nevytvorí");
        std::fs::write(d.join(SUBOR), "# ORCHIDEA – zberač\npriecinok=D:\\Merania\ntema=svetla\n").unwrap();
        let k = z_casu((2026, 12, 30, 14, 32, 0));
        uloz_nepouzivane(&d, &BTreeMap::from([(3, k), (4, k + 60)])).unwrap();
        let t = citaj(&d);
        assert!(t.contains("nepouzivane=3@2026-12-30 14:32,4@2026-12-30 14:33"), "{t}");
        assert_eq!(nepouzivane(&t), BTreeMap::from([(3, k), (4, k + 60)]));
        assert_eq!(priecinok(&t), Some(PathBuf::from("D:\\Merania")));
        assert!(svetla(&t));
        uloz_nepouzivane(&d, &BTreeMap::new()).unwrap();
        assert!(nepouzivane(&citaj(&d)).is_empty());
        assert_eq!(priecinok(&citaj(&d)), Some(PathBuf::from("D:\\Merania")), "priečinok ostal");
        assert_eq!(nepouzivane("nepouzivane=zle,5@kedysi"), BTreeMap::new());
        let _ = std::fs::remove_dir_all(&d);
    }
}
