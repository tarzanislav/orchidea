//! Počasie pre okno zberača (R276) – čítanie riadkov `_pocasie/RRRR-MM-DD.txt`, ktoré pripisuje server zberača
//! (`sklenik/zberac/src/pocasie.rs`).

use std::path::{Path, PathBuf};

/// Miesto pre počasie (v koreni MERANIA, synchronizuje sa).
pub const POLOHA: &str = sklenik_korene::poloha::SUBOR;
/// Priečinok s riadkami počasia (deň = súbor).
pub const PRIECINOK: &str = "_pocasie";
pub use sklenik_korene::pocasie::{Den, Teraz, ZDROJ, posledny_cas};
/// Obec a súradnice zaokrúhlené na 0,1° – **H337:** typ a rozbor sú v KORENIACH ([`sklenik_korene::poloha`]),
/// jedno pravidlo so zberačom aj s krabičkou (počasie Domova); `Debug` obsah skryje.
pub use sklenik_korene::poloha::Poloha;

/// Posledný úplný riadok `obec=… sirka=… dlzka=…` (meno obce môže mať medzery – končí pred ` sirka=`) –
/// [`sklenik_korene::poloha::z_textu`].
pub fn poloha(text: &str) -> Option<Poloha> {
    sklenik_korene::poloha::z_textu(text)
}

/// Posledné počasie: čas stiahnutia („10:45“), teraz a dni.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Predpoved {
    pub cas: String,
    pub teraz: Teraz,
    pub dni: Vec<Den>,
}

/// Riadok `_pocasie` → predpoveď (chybný riadok `None`).
pub fn rozober_riadok(r: &str) -> Option<Predpoved> {
    let (cas, zvysok) = r.trim().split_once(' ')?;
    (cas.len() == 5 && cas.as_bytes()[2] == b':').then_some(())?;
    let mut casti = zvysok.split(" | ");
    let teraz = casti.next()?.strip_prefix("teraz")?;
    let hodnoty = |t: &str| -> Vec<(String, String)> {
        t.split_whitespace().filter_map(|p| p.split_once('=')).map(|(k, v)| (k.into(), v.into())).collect()
    };
    let n =
        |v: &[(String, String)], k: &str| v.iter().find(|x| x.0 == k).and_then(|x| x.1.parse::<f64>().ok());
    let t = hodnoty(teraz);
    let mut p = Predpoved {
        cas: cas.into(),
        teraz: Teraz {
            teplota: n(&t, "teplota"),
            vlhkost: n(&t, "vlhkost"),
            kod: n(&t, "kod").map(|x| x as u8),
            vietor_kmh: n(&t, "vietor_kmh"),
            ..Default::default()
        },
        dni: Vec::new(),
    };
    for c in casti {
        let v = hodnoty(c);
        let s = |k: &str| v.iter().find(|x| x.0 == k).map(|x| x.1.clone()).unwrap_or_default();
        let datum = s("den");
        if datum.is_empty() {
            continue;
        }
        p.dni.push(Den {
            datum,
            kod: n(&v, "kod").map(|x| x as u8),
            max: n(&v, "max"),
            min: n(&v, "min"),
            zrazky_mm: n(&v, "zrazky_mm"),
            vychod: s("vychod"),
            zapad: s("zapad"),
        });
    }
    Some(p)
}

/// Najnovšie počasie z priečinka `_pocasie` (posledný platný riadok najnovšieho dňa) a deň súboru.
pub fn najnovsie(koren: &Path) -> Option<(String, Predpoved)> {
    let mut subory: Vec<PathBuf> = std::fs::read_dir(koren.join(PRIECINOK))
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .collect();
    subory.sort();
    for s in subory.iter().rev() {
        let text = std::fs::read_to_string(s).unwrap_or_default();
        if let Some(p) = text.lines().rev().find_map(rozober_riadok) {
            let den = s.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            return Some((den, p));
        }
    }
    None
}

/// Stav počasia podľa kódu WMO (tabuľka 4677, podmnožina, ktorú používa Open-Meteo) – po slovensky.
pub fn popis_kodu(kod: u8) -> &'static str {
    match kod {
        0 => "jasno",
        1 => "prevažne jasno",
        2 => "polojasno",
        3 => "zamračené",
        45 => "hmla",
        48 => "hmla s námrazou",
        51 => "slabé mrholenie",
        53 => "mrholenie",
        55 => "silné mrholenie",
        56 | 57 => "mrznúce mrholenie",
        61 => "slabý dážď",
        63 => "dážď",
        65 => "silný dážď",
        66 | 67 => "mrznúci dážď",
        71 => "slabé sneženie",
        73 => "sneženie",
        75 => "silné sneženie",
        77 => "snehové zrná",
        80 => "slabé prehánky",
        81 => "prehánky",
        82 => "prudké prehánky",
        85 => "snehové prehánky",
        86 => "silné snehové prehánky",
        95 => "búrka",
        96 | 99 => "búrka s krupobitím",
        _ => "?",
    }
}
