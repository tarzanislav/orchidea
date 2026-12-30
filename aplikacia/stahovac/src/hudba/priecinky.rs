//! **Prehľadanie priečinka:** mená, veľkosti a časy súborov s hudbou a obrázkov obalov. Obsah súborov sa nečíta,
//! preto je to rýchle aj pri tisíckach skladieb.

use super::citanie::je_hudba;
use super::index::ObrazokPriecinka;
use std::collections::HashMap;
use std::fs::Metadata;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const NAJVIAC_SUBOROV: usize = 200_000;
const NAJVIAC_HLBKA: usize = 24;

/// Súbor s hudbou, ako ho ukazuje priečinok.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Najdeny {
    /// od koreňa, časti oddelené `/`
    pub cesta: String,
    pub velkost: u64,
    /// čas zmeny v ms
    pub cas: i64,
    /// kedy sa v priečinku objavil (UTC s), ak to disk vie
    pub vznikol: Option<i64>,
    /// súbor je len v cloude; prečítanie by ho začalo sťahovať
    pub v_cloude: bool,
}

#[derive(Debug, Default)]
pub struct Obsah {
    pub hudba: Vec<Najdeny>,
    /// podľa priečinka
    pub obrazky: HashMap<String, ObrazokPriecinka>,
}

fn ms(t: SystemTime) -> i64 {
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_millis()).unwrap_or(i64::MAX),
        Err(e) => -i64::try_from(e.duration().as_millis()).unwrap_or(0),
    }
}

#[cfg(windows)]
fn v_cloude(m: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    // FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_OPEN a FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS (winnt.h)
    m.file_attributes() & (0x1000 | 0x4_0000 | 0x40_0000) != 0
}

#[cfg(not(windows))]
fn v_cloude(_: &Metadata) -> bool {
    false
}

/// Ktorý obrázok priečinka je obal; nižšie číslo má prednosť.
fn poradie_obalu(meno: &str) -> Option<usize> {
    let m = meno.to_lowercase();
    let (zaklad, pripona) = m.rsplit_once('.')?;
    if !["jpg", "jpeg", "png", "webp"].contains(&pripona) {
        return None;
    }
    const MENA: [&str; 7] = ["cover", "folder", "front", "obal", "albumart", "album", "predna"];
    // Windows si do priečinka ukladá aj zmenšeniny „AlbumArt_{…}_Small.jpg“
    if zaklad.ends_with("small") {
        return None;
    }
    MENA.iter()
        .position(|x| zaklad == *x)
        .or_else(|| MENA.iter().position(|x| zaklad.starts_with(x)).map(|i| i + 10))
}

/// Prejde priečinok aj s vnorenými; `None` = priečinok teraz nie je. `dalej` vráti `false`, keď sa má skončiť.
/// Odkazy na iné priečinky sa nesledujú, skryté a systémové sa vynechajú.
pub fn prejdi(koren: &Path, dalej: &dyn Fn() -> bool) -> Option<Obsah> {
    let mut o = Obsah::default();
    let mut caka = vec![(String::new(), 0)];
    while let Some((priecinok, hlbka)) = caka.pop() {
        let citanie = match std::fs::read_dir(koren.join(&priecinok)) {
            Ok(c) => c,
            // vnorený priečinok bez práv sa preskočí, bez koreňa nie je čo čítať
            Err(_) if !priecinok.is_empty() => continue,
            Err(_) => return None,
        };
        let mut obal = usize::MAX;
        for e in citanie.flatten() {
            if !dalej() {
                return None;
            }
            // meno, ktoré nie je platný text, by sa nedalo zapamätať
            let Ok(meno) = e.file_name().into_string() else { continue };
            if meno.starts_with(['.', '$']) || meno == "System Volume Information" {
                continue;
            }
            let Ok(druh) = e.file_type() else { continue };
            let cesta = if priecinok.is_empty() { meno.clone() } else { format!("{priecinok}/{meno}") };
            if druh.is_dir() {
                if hlbka < NAJVIAC_HLBKA {
                    caka.push((cesta, hlbka + 1));
                }
                continue;
            }
            let hudba = je_hudba(&meno);
            let poradie = poradie_obalu(&meno).filter(|p| *p < obal);
            if !druh.is_file() || !hudba && poradie.is_none() {
                continue;
            }
            let Ok(m) = e.metadata() else { continue };
            let cas = m.modified().map(ms).unwrap_or(0);
            if let Some(p) = poradie.filter(|_| m.len() > 0) {
                obal = p;
                o.obrazky.insert(priecinok.clone(), ObrazokPriecinka { cesta, velkost: m.len(), cas });
            } else if hudba && o.hudba.len() < NAJVIAC_SUBOROV {
                let vznikol = m.created().ok().map(|t| ms(t) / 1000);
                o.hudba.push(Najdeny { cesta, velkost: m.len(), cas, vznikol, v_cloude: v_cloude(&m) });
            }
        }
    }
    // rovnaké poradie pri každom prechode; albumy sa pri prvom čítaní ukazujú celé, nie rozhádzané
    o.hudba.sort_by(|a, b| a.cesta.cmp(&b.cesta));
    Some(o)
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn hudba_a_obaly_v_priecinkoch() {
        let d = std::env::temp_dir().join(format!("orchidea-hudba-priecinky-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for p in ["Kapela/Album/CD1", "Kapela/.skryte", "$RECYCLE.BIN"] {
            std::fs::create_dir_all(d.join(p)).unwrap();
        }
        for (c, t) in [
            ("uvod.mp3", "1"),
            ("Kapela/Album/CD1/02.FLAC", "22"),
            ("Kapela/Album/CD1/01.flac", "1"),
            ("Kapela/Album/CD1/text.txt", "1"),
            ("Kapela/Album/front.png", "abc"),
            ("Kapela/Album/Cover.JPG", "ab"),
            ("Kapela/Album/AlbumArtSmall.jpg", "abcd"),
            ("Kapela/.skryte/x.mp3", "1"),
            ("$RECYCLE.BIN/x.mp3", "1"),
        ] {
            std::fs::write(d.join(c), t).unwrap();
        }
        let o = prejdi(&d, &|| true).unwrap();
        let mena: Vec<(&str, u64)> = o.hudba.iter().map(|n| (n.cesta.as_str(), n.velkost)).collect();
        assert_eq!(mena, [("Kapela/Album/CD1/01.flac", 1), ("Kapela/Album/CD1/02.FLAC", 2), ("uvod.mp3", 1)]);
        assert!(o.hudba.iter().all(|n| n.cas > 1_600_000_000_000 && !n.v_cloude));
        assert_eq!(o.obrazky.len(), 1);
        assert_eq!(o.obrazky["Kapela/Album"].cesta, "Kapela/Album/Cover.JPG", "cover má prednosť pred front");
        assert!(prejdi(&d, &|| false).is_none(), "prerušené");
        assert!(prejdi(&d.join("nie je"), &|| true).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }
}
