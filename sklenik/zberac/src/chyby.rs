//! **H306 – súhrn chýb a anomálií krabičiek** (vlastník 17. 12.: pred nasadením Hýfy vidieť na jednom mieste, čo sa
//! kde pokazilo). Zberač, ktorý krabičkám odpovedá (server, bez servera PC), zbiera riadky hlásení krabičiek podľa
//! druhu ([`druh`]) a krabičky, ktoré dlho mlčia, kým ostatné sú v sieti:
//!
//! ```text
//! MERANIA\
//!   CHYBY_DENNIK_2026-12-18.txt   ← každý zaradený riadok (čas · krabička · druh=… · text) – len pribúda
//!   CHYBY_SUHRN_2026-12-18.txt    ← po krabičkách a druhoch – zapíše sa raz po polnoci, nikdy sa neprepíše
//! ```
//!
//! Druhy: `panika_vlakna` (H302), `zamok_otraveny` (H302), `s3_nedostupne` (Hýfa/robot), `hyfa_anomalia`,
//! `hyfa_pad`, `siet_poistka` (H303), `nudza_tepla`, `pad_domova` (H302 „Domov skončil n=…“), `mlci` (krabička sa
//! neozvala 30 min, kým iné áno – A3), `start_bez_ohlasenia` (A3b). **Nič sa nemaže ani neprepisuje.**

use crate::sklad::Cas;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

const DENNIK: &str = "CHYBY_DENNIK_";
const SUHRN: &str = "CHYBY_SUHRN_";

/// Druh chyby z riadku hlásenia krabičky (`None` = nie je to chyba ani anomália).
pub fn druh(text: &str) -> Option<&'static str> {
    let t = text;
    if t.contains("PANIKA_VLAKNA") {
        Some("panika_vlakna")
    } else if t.contains("ZAMOK_OTRAVENY") {
        Some("zamok_otraveny")
    } else if (t.starts_with("HYFA ") || t.starts_with("ROBOT ")) && t.contains(" s3_nedostupne ") {
        Some("s3_nedostupne")
    } else if (t.starts_with("HYFA ") || t.starts_with("ROBOT ")) && t.contains(" anomalia ") {
        Some("hyfa_anomalia")
    } else if t.starts_with("HYFA stav_hyfy udalost=pad")
        || t.starts_with("HYFA stav_hyfy udalost=nespustila_sa")
    {
        Some("hyfa_pad")
    } else if t.starts_with("SIET_POISTKA") {
        Some("siet_poistka")
    } else if t.contains("dovod=nudza") || t.contains("prerusene_nudza") || t.contains("nudza=ano") {
        Some("nudza_tepla")
    } else if t.contains("Domov skončil n=") {
        Some("pad_domova")
    } else {
        None
    }
}

fn den(c: Cas) -> String {
    format!("{:04}-{:02}-{:02}", c.0, c.1, c.2)
}

fn zapis_riadok(koren: &Path, c: Cas, kto: &str, druh: &str, text: &str) -> io::Result<()> {
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(koren.join(format!("{DENNIK}{}.txt", den(c))))?;
    let text: String = text.chars().filter(|z| !z.is_control()).take(300).collect();
    f.write_all(format!("{:02}:{:02}:{:02}  {kto}: druh={druh} {text}\r\n", c.3, c.4, c.5).as_bytes())
}

/// Riadok hlásenia krabičky – zaradený sa zapíše do denníka chýb dňa.
pub fn zapis(koren: &Path, c: Cas, kto: &str, text: &str) -> io::Result<()> {
    match druh(text) {
        Some(d) => zapis_riadok(koren, c, kto, d, text),
        None => Ok(()),
    }
}

/// Krabička mlčí (A3 – text „… neozvala sa N min …“) alebo sa spustila bez ohlásenia (A3b); `ostatne_v_sieti` =
/// aspoň jedna iná krabička sa ozvala (inak je to výpadok siete alebo zberača, nie krabičky – nezapisuje sa).
pub fn spojenie(koren: &Path, c: Cas, text: &str, ostatne_v_sieti: bool) -> io::Result<()> {
    let Some((kto, zvysok)) = text.split_once(": ") else { return Ok(()) };
    let d = if zvysok.starts_with("neozvala sa ") {
        if !ostatne_v_sieti {
            return Ok(());
        }
        "mlci"
    } else if zvysok.starts_with("spustila sa bez ohláseného reštartu") {
        "start_bez_ohlasenia"
    } else {
        return Ok(());
    };
    zapis_riadok(koren, c, kto, d, zvysok)
}

/// Súhrn denníka dňa: krabička → druh → počet.
pub fn suhrn(dennik: &str) -> BTreeMap<String, BTreeMap<String, u32>> {
    let mut m: BTreeMap<String, BTreeMap<String, u32>> = BTreeMap::new();
    for r in dennik.lines() {
        let Some(t) = r.get(8..).map(str::trim_start) else { continue };
        let Some(i) = t.find(": druh=") else { continue };
        let d = t[i + 7..].split_whitespace().next().unwrap_or("?");
        *m.entry(t[..i].to_string()).or_default().entry(d.to_string()).or_default() += 1;
    }
    m
}

pub fn text_suhrnu(den: &str, m: &BTreeMap<String, BTreeMap<String, u32>>) -> String {
    let mut t = format!("CHYBY – denný súhrn {den} (H306, chyby a anomálie krabičiek)\r\n");
    if m.is_empty() {
        t += "\r\nžiadne\r\n";
    }
    for (kto, d) in m {
        let spolu: u32 = d.values().sum();
        let rozpis = d.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", ");
        t += &format!("\r\n{kto}\r\n  spolu: {spolu} ({rozpis})\r\n");
        t += &format!(
            "  CHYBY_SUHRN den={den} {}\r\n",
            d.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ")
        );
    }
    t
}

/// Súhrny dní pred dneškom (`dnes` = RRRR-MM-DD), ktoré ešte nie sú (`create_new`). Vráti zapísané dni.
pub fn dokonci_suhrny(koren: &Path, dnes: &str) -> Vec<String> {
    let mut hotove = Vec::new();
    for e in fs::read_dir(koren).into_iter().flatten().flatten() {
        let meno = e.file_name().to_string_lossy().to_string();
        let Some(den) = meno.strip_prefix(DENNIK).and_then(|z| z.strip_suffix(".txt")) else { continue };
        if den.len() != 10 || den >= dnes {
            continue;
        }
        let ciel = koren.join(format!("{SUHRN}{den}.txt"));
        if ciel.exists() {
            continue;
        }
        let Ok(b) = fs::read(e.path()) else { continue };
        let t = text_suhrnu(den, &suhrn(&String::from_utf8_lossy(&b)));
        if let Ok(mut f) = fs::OpenOptions::new().write(true).create_new(true).open(&ciel)
            && f.write_all(t.as_bytes()).is_ok()
        {
            hotove.push(den.to_string());
        }
    }
    hotove.sort();
    hotove
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn druhy_dennik_a_suhrn_sa_neprepise() {
        let k = std::env::temp_dir().join(format!("orchidea-chyby-{}", std::process::id()));
        let _ = fs::remove_dir_all(&k);
        fs::create_dir_all(&k).unwrap();
        let c = (2026, 12, 17, 10, 0, 0);
        let x = "02 X96 Max Plus (02-00-00-00-00-02)";
        for r in [
            "[1:02:05] PANIKA_VLAKNA n=2 vlákno=strazca-siete miesto=a.rs:9 (H302)",
            "ZAMOK_OTRAVENY miesto=sklenik/klic/src/zber.rs:172 – obnovený (H302)",
            "HYFA s3_nedostupne od=12:00 do=12:20 pokusov=3",
            "HYFA anomalia nezaradene co=x udaje=y",
            "HYFA stav_hyfy udalost=pad signal=11 bezala_min=42",
            "SIET_POISTKA prijem_mbs=93.0 linka_mbs=100",
            "HYFA ustupil dovod=nudza",
            "TV (A8): Domov skončil n=1 v_okne=1 pauza_s=2 – znova po pauze (H302)",
            "FILM_SIET_TEPLO cas_s=60 priem_mbs=9.0",
            "HYFA stav_hyfy udalost=start pid=1",
        ] {
            zapis(&k, c, x, r).unwrap();
        }
        spojenie(&k, c, "06 RPi 5: neozvala sa 31 min (naposledy 2026-12-17 09:29) – … (A3)", true).unwrap();
        spojenie(&k, c, "05 RPi 400: neozvala sa 31 min (naposledy …)", false).unwrap();
        spojenie(&k, c, "03 RPi 3: spustila sa bez ohláseného reštartu, predošlá správa pred 5 min", true)
            .unwrap();
        let d = fs::read_to_string(k.join("CHYBY_DENNIK_2026-12-17.txt")).unwrap();
        assert_eq!(d.lines().count(), 10, "{d}");
        assert_eq!(dokonci_suhrny(&k, "2026-12-18"), vec!["2026-12-17".to_string()]);
        let s = fs::read_to_string(k.join("CHYBY_SUHRN_2026-12-17.txt")).unwrap();
        assert!(s.contains(&format!("{x}\r\n  spolu: 8 (")), "{s}");
        assert!(s.contains("CHYBY_SUHRN den=2026-12-17 hyfa_anomalia=1 hyfa_pad=1 nudza_tepla=1 pad_domova=1 panika_vlakna=1 s3_nedostupne=1 siet_poistka=1 zamok_otraveny=1"), "{s}");
        assert!(s.contains("06 RPi 5\r\n  spolu: 1 (mlci 1)"), "{s}");
        assert!(!s.contains("05 RPi 400"), "výpadok všetkých nie je chyba krabičky");
        assert!(s.contains("03 RPi 3\r\n  spolu: 1 (start_bez_ohlasenia 1)"), "{s}");
        zapis(&k, c, x, "PANIKA_VLAKNA n=3").unwrap();
        assert!(dokonci_suhrny(&k, "2026-12-18").is_empty());
        assert_eq!(fs::read_to_string(k.join("CHYBY_SUHRN_2026-12-17.txt")).unwrap(), s);
        let _ = fs::remove_dir_all(&k);
    }
}
