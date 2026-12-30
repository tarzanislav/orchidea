//! A272: obrazy kariet v priečinku `OBRAZY` vedľa priečinka meraní – čítanie popisu uloženého obrazu. Sťahuje ich
//! zberač na PC (`sklenik/zberac/src/obrazy.rs`).

use std::fs;
use std::path::{Path, PathBuf};

/// Priečinok obrazov druhu A (oficiálny, S3 bez S2).
pub const DRUH_A: &str = "A-OFICIALNY-S3";

pub fn je_stabilny(p: &PopisObrazu) -> bool {
    p.kanal == "stabilny"
}

/// `popis-obrazu.txt` z vydania (riadky `kľúč=hodnota`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PopisObrazu {
    pub druh: String,
    pub kanal: String,
    pub verzia: String,
    /// čas commitu (sekundy od 1970, UTC)
    pub cas_s: u64,
    pub subor: String,
    pub velkost: u64,
    /// SHA-256 súboru (malé hex)
    pub sha256: String,
    pub overene: Option<String>,
}

/// ISO 8601 `RRRR-MM-DDTHH:MM:SSZ` (aj s `+00:00`) → sekundy od 1970.
pub fn iso_na_s(t: &str) -> Option<u64> {
    let b = t.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || !matches!(b[10], b'T' | b' ') {
        return None;
    }
    let c = |a: usize, z: usize| t.get(a..z)?.parse::<u32>().ok();
    let (r, m, d, h, mi, s) = (c(0, 4)?, c(5, 7)?, c(8, 10)?, c(11, 13)?, c(14, 16)?, c(17, 19)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    let dni = crate::cas::dni_od_1970(r as i32, m, d);
    u64::try_from(dni * 86_400 + i64::from(h * 3600 + mi * 60 + s)).ok()
}

/// Rozbor `popis-obrazu.txt`; `None`, keď chýba verzia, čas alebo riadok `subor=`.
pub fn rozober_popis(t: &str) -> Option<PopisObrazu> {
    let pole = |k: &str| {
        t.lines()
            .find_map(|r| r.trim_end_matches('\r').strip_prefix(k)?.strip_prefix('=').map(str::to_string))
    };
    let verzia = pole("verzia").filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_hexdigit()))?;
    let cas_s = iso_na_s(&pole("cas_commitu")?)?;
    let subor = pole("subor")?;
    let mut casti = subor.split_whitespace();
    let (meno, velkost, sha) =
        (casti.next()?, casti.next()?.parse().ok()?, casti.next()?.strip_prefix("sha256:")?);
    if meno.contains(['/', '\\']) || sha.len() != 64 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some(PopisObrazu {
        druh: pole("druh").unwrap_or_default(),
        kanal: pole("kanal").unwrap_or_default(),
        verzia,
        cas_s,
        subor: meno.to_string(),
        velkost,
        sha256: sha.to_ascii_lowercase(),
        overene: pole("overene"),
    })
}

/// Meno priečinka obrazu: `RRRR-MM-DD HH-MM verzia` (miestny čas commitu).
pub fn meno_priecinka(p: &PopisObrazu) -> String {
    let c = crate::prehlad::miestny(p.cas_s);
    format!("{:04}-{:02}-{:02} {:02}-{:02} {}", c.0, c.1, c.2, c.3, c.4, p.verzia)
}

/// Priečinok obrazov vedľa priečinka meraní (`…\RPI\ZBER_MERANI` → `…\RPI\OBRAZY`).
pub fn priecinok_obrazov(merania: &Path) -> PathBuf {
    merania.parent().unwrap_or(merania).join("OBRAZY")
}

/// Najnovší obraz v priečinku kanála (skúšobný priamo, stabilný podľa mena podpriečinka – dátum na začiatku).
pub fn najnovsi(obrazy: &Path, stabilny: bool) -> Option<(PathBuf, PopisObrazu)> {
    let a = obrazy.join(DRUH_A);
    let kandidati: Vec<PathBuf> = if stabilny {
        let mut v: Vec<PathBuf> = fs::read_dir(a.join("STABILNY"))
            .ok()?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        v.sort();
        v.reverse();
        v
    } else {
        vec![a.join("SKUSOBNY")]
    };
    kandidati.into_iter().find_map(|d| {
        let p = rozober_popis(&fs::read_to_string(d.join("popis.txt")).ok()?)?;
        d.join(&p.subor).is_file().then_some((d, p))
    })
}
