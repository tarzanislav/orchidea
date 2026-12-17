//! **H301 – robot používateľ:** riadky `ROBOT …` krabičiek (KLÍČ `sklenik/klic/src/robot.rs`) a ich denný súhrn
//! v priečinku MERANIA (ZBER_MERANI):
//!
//! ```text
//! MERANIA\
//!   ROBOT_DENNIK_2026-12-17.txt   ← každý riadok ROBOT toho dňa (čas · krabička: riadok) – len pribúda
//!   ROBOT_SUHRN_2026-12-17.txt    ← krátky súhrn dňa po krabičkách – zapíše sa raz, po polnoci, nikdy sa neprepíše
//! ```
//!
//! Súhrn: počet filmov, minúty, teploty počas filmov (najnižšia, priemer vážený minútami, najvyššia), chyby, výpadky
//! servera S3 a ustúpenia (človek, núdza tepla). **Nič sa nemaže ani neprepisuje** – súhrn vznikne len vtedy, keď
//! ešte nie je (`create_new`). Súhrn píše zberač, ktorý krabičkám práve odpovedá (server, bez servera PC); na druhý
//! sa dostane synchronizáciou ako každý iný súbor.

use crate::sklad::Cas;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

/// Predpona riadku robota v hlásení krabičky.
pub const PREDPONA: &str = "ROBOT ";
const DENNIK: &str = "ROBOT_DENNIK_";
const SUHRN: &str = "ROBOT_SUHRN_";

fn datum(c: Cas) -> String {
    format!("{:04}-{:02}-{:02}", c.0, c.1, c.2)
}

/// Riadok robota z hlásenia krabičky `kto` (čas zberača `c`) do denníka dňa.
pub fn zapis(koren: &Path, c: Cas, kto: &str, text: &str) -> io::Result<()> {
    if !text.starts_with(PREDPONA) {
        return Ok(());
    }
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(koren.join(format!("{DENNIK}{}.txt", datum(c))))?;
    let text: String = text.chars().filter(|z| !z.is_control()).take(400).collect();
    f.write_all(format!("{:02}:{:02}:{:02}  {kto}: {text}\r\n", c.3, c.4, c.5).as_bytes())
}

fn pole<'a>(t: &'a str, kluc: &str) -> Option<&'a str> {
    t.split_whitespace().find_map(|p| p.strip_prefix(kluc).and_then(|z| z.strip_prefix('=')))
}

fn cislo(t: &str, kluc: &str) -> Option<f64> {
    pole(t, kluc).and_then(|v| v.parse().ok())
}

fn minuta(hhmm: &str) -> Option<u32> {
    let (h, m) = hhmm.split_once(':')?;
    Some(h.parse::<u32>().ok()? * 60 + m.parse::<u32>().ok()?)
}

/// Súhrn jednej krabičky za deň.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SuhrnKrabicky {
    pub filmov: u32,
    pub vysledky: BTreeMap<String, u32>,
    pub minut: f64,
    pub t_min: Option<f64>,
    /// súčet (priemer × minúty) a minúty s teplotou – priemer vážený dĺžkou filmu
    t_vazene: f64,
    t_minut: f64,
    pub t_max: Option<f64>,
    pub chyby: BTreeMap<String, u32>,
    /// výpadky S3 (od, do – `None` = do konca dňa nevieme)
    pub vypadky: Vec<(String, Option<String>)>,
    pub ustupil: BTreeMap<String, u32>,
}

impl SuhrnKrabicky {
    pub fn t_avg(&self) -> Option<f64> {
        (self.t_minut > 0.0).then(|| self.t_vazene / self.t_minut)
    }

    /// Minúty výpadkov S3 (uzavretých).
    pub fn vypadky_min(&self) -> u32 {
        self.vypadky
            .iter()
            .filter_map(|(od, d)| Some((minuta(od)?, minuta(d.as_deref()?)?)))
            .map(|(a, b)| (b + 1440 - a) % 1440)
            .sum()
    }

    fn riadok(&mut self, t: &str) {
        if t.starts_with("ROBOT film vysledok=") {
            let v = pole(t, "vysledok").unwrap_or("?").to_string();
            self.filmov += 1;
            *self.vysledky.entry(v).or_default() += 1;
            let min = cislo(t, "min").unwrap_or(0.0).max(0.0);
            self.minut += min;
            if let Some(x) = cislo(t, "t_min") {
                self.t_min = Some(self.t_min.map_or(x, |a| a.min(x)));
            }
            if let Some(x) = cislo(t, "t_max") {
                self.t_max = Some(self.t_max.map_or(x, |a| a.max(x)));
            }
            if let Some(x) = cislo(t, "t_avg") {
                let w = min.max(0.1);
                self.t_vazene += x * w;
                self.t_minut += w;
            }
        } else if t.starts_with("ROBOT chyba ") {
            let d = pole(t, "dovod").unwrap_or("?").to_string();
            *self.chyby.entry(d).or_default() += 1;
        } else if t.starts_with("ROBOT scenar=")
            // `prepnute` a `jedna_stopa` (film má len jeden zvuk) nie sú chyby
            && let Some(v) = pole(t, "vysledok").filter(|v| !["ok", "prepnute", "jedna_stopa"].contains(v))
        {
            let k = format!("{}:{v}", pole(t, "krok").unwrap_or("?"));
            *self.chyby.entry(k).or_default() += 1;
        } else if t.starts_with("ROBOT s3_nedostupne ") {
            let od = pole(t, "od").unwrap_or("-").to_string();
            let d = pole(t, "do").filter(|d| *d != "-").map(str::to_string);
            // otvorený výpadok sa uzavrie riadkom s tým istým „od“
            match self.vypadky.iter_mut().find(|(o, x)| *o == od && x.is_none()) {
                Some(v) => v.1 = d,
                None => self.vypadky.push((od, d)),
            }
        } else if t.starts_with("ROBOT ustupil ") {
            *self.ustupil.entry(pole(t, "dovod").unwrap_or("?").to_string()).or_default() += 1;
        }
    }
}

/// Súhrn denníka dňa po krabičkách (riadok denníka: `HH:MM:SS  kto: ROBOT …`).
pub fn suhrn(dennik: &str) -> BTreeMap<String, SuhrnKrabicky> {
    let mut m: BTreeMap<String, SuhrnKrabicky> = BTreeMap::new();
    for r in dennik.lines() {
        let Some(t) = r.get(8..).map(str::trim_start) else { continue };
        let Some(i) = t.find(": ROBOT ") else { continue };
        m.entry(t[..i].to_string()).or_default().riadok(&t[i + 2..]);
    }
    m
}

fn c1(x: Option<f64>) -> String {
    x.map_or("-".into(), |x| format!("{x:.1}"))
}

fn rozpis(m: &BTreeMap<String, u32>) -> String {
    m.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", ")
}

/// Text súhrnu dňa `den` (RRRR-MM-DD).
pub fn text_suhrnu(den: &str, m: &BTreeMap<String, SuhrnKrabicky>) -> String {
    let mut t = format!("ROBOT – denný súhrn {den} (H301, robot používateľ)\r\n");
    for (kto, s) in m {
        let vyp = s
            .vypadky
            .iter()
            .map(|(od, d)| format!("{od}–{}", d.as_deref().unwrap_or("?")))
            .collect::<Vec<_>>()
            .join(", ");
        t += &format!("\r\n{kto}\r\n");
        t += &format!("  filmov: {} ({})\r\n", s.filmov, rozpis(&s.vysledky));
        t += &format!("  minút filmov: {:.0}\r\n", s.minut);
        t += &format!(
            "  teplota počas filmov: najnižšia {} °C · priemer {} °C · najvyššia {} °C\r\n",
            c1(s.t_min),
            c1(s.t_avg()),
            c1(s.t_max)
        );
        t += &format!("  chyby: {} ({})\r\n", s.chyby.values().sum::<u32>(), rozpis(&s.chyby));
        t += &format!(
            "  výpadky S3: {} (spolu {} min{}{vyp})\r\n",
            s.vypadky.len(),
            s.vypadky_min(),
            if vyp.is_empty() { "" } else { "; " }
        );
        t += &format!(
            "  ustúpil: {}\r\n",
            if s.ustupil.is_empty() { "nie".into() } else { rozpis(&s.ustupil) }
        );
        // jeden strojový riadok pre ďalšie spracovanie (modely AI)
        t += &format!(
            "  SUHRN den={den} filmov={} minut={:.0} t_min={} t_avg={} t_max={} chyb={} vypadkov={} vypadky_min={}\r\n",
            s.filmov,
            s.minut,
            c1(s.t_min),
            c1(s.t_avg()),
            c1(s.t_max),
            s.chyby.values().sum::<u32>(),
            s.vypadky.len(),
            s.vypadky_min()
        );
    }
    t
}

/// Súhrny dní pred dneškom (`dnes` = RRRR-MM-DD), ktoré ešte nie sú. Vráti dni, ktorých súhrn sa zapísal.
pub fn dokonci_suhrny(koren: &Path, dnes: &str) -> Vec<String> {
    let mut hotove = Vec::new();
    let Ok(d) = fs::read_dir(koren) else { return hotove };
    for e in d.flatten() {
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
        let text = text_suhrnu(den, &suhrn(&String::from_utf8_lossy(&b)));
        // create_new – existujúci súhrn (aj zo synchronizácie) sa nikdy neprepíše
        if let Ok(mut f) = fs::OpenOptions::new().write(true).create_new(true).open(&ciel)
            && f.write_all(text.as_bytes()).is_ok()
        {
            hotove.push(den.to_string());
        }
    }
    hotove.sort();
    hotove
}

/// Dnešný deň (RRRR-MM-DD) z času zberača.
pub fn den(c: Cas) -> String {
    datum(c)
}

#[cfg(test)]
mod skusky {
    use super::*;

    const X96: &str = "02 X96 Max Plus (02-00-00-00-00-02)";

    fn docasny(meno: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("orchidea-zberac-robot-{meno}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn suhrn_dna() {
        let d = [
            "10:00:00  X: ROBOT start (H301)",
            "10:05:00  X: ROBOT film vysledok=ok volba=r1s2 plan_min=30 min=30.0 t_min=48.0 t_avg=52.0 t_max=55.0",
            "11:00:00  X: ROBOT film vysledok=koniec_sam volba=r2s1 plan_min=40 min=10.0 t_min=47.5 t_avg=50.0 t_max=53.0",
            "11:30:00  X: ROBOT chyba krok=otvor_s3 dovod=bez_odozvy za_sebou=1",
            "11:31:00  X: ROBOT scenar=s3_film krok=zvuk vysledok=bez_odozvy t=50.0",
            "11:32:00  X: ROBOT scenar=s3_film krok=zvuk vysledok=jedna_stopa t=50.0",
            "12:00:00  X: ROBOT s3_nedostupne od=12:00 do=- – čakám v Domove",
            "12:20:00  X: ROBOT s3_nedostupne od=12:00 do=12:20 pokusov=3",
            "13:00:00  X: ROBOT ustupil dovod=clovek",
            "13:00:00  Y: ROBOT film vysledok=prerusene_nudza volba=r1s1 plan_min=20 min=5.0 t_min=60.0 t_avg=61.0 t_max=62.0",
            "13:00:00  X: niečo iné",
        ]
        .join("\r\n");
        let m = suhrn(&d);
        let x = &m["X"];
        assert_eq!(x.filmov, 2);
        assert!((x.minut - 40.0).abs() < 1e-9);
        assert_eq!((x.t_min, x.t_max), (Some(47.5), Some(55.0)));
        assert!((x.t_avg().unwrap() - 51.5).abs() < 1e-9, "vážený minútami");
        assert_eq!(x.chyby.values().sum::<u32>(), 2);
        assert_eq!(x.vypadky, vec![("12:00".to_string(), Some("12:20".to_string()))]);
        assert_eq!(x.vypadky_min(), 20);
        assert_eq!(x.ustupil.get("clovek"), Some(&1));
        assert_eq!(m["Y"].filmov, 1);
        let t = text_suhrnu("2026-12-17", &m);
        assert!(t.contains("SUHRN den=2026-12-17 filmov=2 minut=40 t_min=47.5 t_avg=51.5 t_max=55.0 chyb=2 vypadkov=1 vypadky_min=20"), "{t}");
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn dennik_a_suhrn_sa_nikdy_neprepisu() {
        let k = docasny("suhrn");
        let vcera = (2026, 12, 16, 21, 5, 0);
        zapis(
            &k,
            vcera,
            X96,
            "ROBOT film vysledok=ok volba=r1s1 plan_min=30 min=30.0 t_min=48.0 t_avg=50.0 t_max=52.0",
        )
        .unwrap();
        zapis(&k, vcera, X96, "iný riadok").unwrap();
        let dennik = fs::read_to_string(k.join("ROBOT_DENNIK_2026-12-16.txt")).unwrap();
        assert_eq!(dennik.lines().count(), 1, "len riadky ROBOT");
        assert!(dennik.starts_with(&format!("21:05:00  {X96}: ROBOT film")));
        zapis(&k, (2026, 12, 17, 9, 0, 0), X96, "ROBOT ustupil dovod=clovek").unwrap();
        assert_eq!(dokonci_suhrny(&k, "2026-12-17"), vec!["2026-12-16".to_string()], "dnešok ešte nie");
        let s = fs::read_to_string(k.join("ROBOT_SUHRN_2026-12-16.txt")).unwrap();
        assert!(s.contains("filmov: 1") && s.contains(X96));
        // ďalší riadok včerajška (oneskorený) súhrn neprepíše; denník len pribúda
        zapis(&k, vcera, X96, "ROBOT chyba krok=stop dovod=bez_odozvy").unwrap();
        assert!(dokonci_suhrny(&k, "2026-12-17").is_empty());
        assert_eq!(fs::read_to_string(k.join("ROBOT_SUHRN_2026-12-16.txt")).unwrap(), s);
        assert_eq!(fs::read_to_string(k.join("ROBOT_DENNIK_2026-12-16.txt")).unwrap().lines().count(), 2);
        let _ = fs::remove_dir_all(&k);
    }
}
