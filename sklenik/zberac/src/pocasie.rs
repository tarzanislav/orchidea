//! Počasie pre Prehľad okna zberača (R276; vlastník 29. 11. 2026 17:29 „áno“, obec 30. 11. 10:38).
//!
//! **Server zberača je jediný bod do internetu:** 5× denne (ráno, naobed, poobede, večer, v noci – vlastník 30. 11.
//! 2026 10:52 „netreba toľkokrát“) sa opýta služby Open-Meteo (údaje CC BY 4.0) na
//! počasie pre obec z `_poloha.txt` – súradnice zaokrúhlené na 0,1° (~10 km) sú jediné údaje, ktoré odídu von. Výsledok
//! pripíše ako jeden riadok do `_pocasie/RRRR-MM-DD.txt` v priečinku meraní – súbor len rastie, preto sa bez
//! konfliktov synchronizuje na PC (A11, „nič sa nemaže“). Okno zberača ukáže posledný riadok.
//!
//! Formát riadka (všetky čísla s bodkou):
//! ```text
//! 10:45 teraz teplota=1.2 vlhkost=85 kod=3 vietor_kmh=8.1 | den=2026-11-30 kod=3 max=3.1 min=-2.0 zrazky_mm=0.4 vychod=07:21 zapad=15:52 | den=…
//! ```
//! `_poloha.txt` (zapisuje vlastník alebo okno; platí posledný úplný riadok):
//! ```text
//! obec=Trnava sirka=48.4 dlzka=17.6
//! ```
//! Odpoveď služby (JSON, RFC 8259) rozoberá vlastný malý rozbor nižšie – len to, čo treba.
#![cfg_attr(not(test), allow(dead_code))]

use std::path::{Path, PathBuf};
use std::time::Duration;

/// Miesto pre počasie (v koreni MERANIA, synchronizuje sa).
pub const POLOHA: &str = "_poloha.txt";
/// Priečinok s riadkami počasia (deň = súbor).
pub const PRIECINOK: &str = "_pocasie";
/// Kedy sa server pýta (miestny čas): ráno, naobed, poobede, večer, v noci (vlastník 30. 11. 2026 10:52).
pub const CASY: [(u32, u32); 5] = [(6, 0), (12, 0), (15, 0), (18, 0), (22, 0)];
/// Po chybe ďalší pokus o 30 min (kým nepríde ďalší čas z [`CASY`]).
const PO_CHYBE: Duration = Duration::from_secs(30 * 60);

/// Posledný čas z [`CASY`], ktorý už nastal (`dni` od 1970, index); pred 6:00 posledný čas včerajška.
pub fn posledny_cas(dni: i64, h: u32, mi: u32) -> (i64, usize) {
    match CASY.iter().rposition(|&c| c <= (h, mi)) {
        Some(i) => (dni, i),
        None => (dni - 1, CASY.len() - 1),
    }
}
/// Zdroj údajov – uvádza sa pri zobrazení (licencia CC BY 4.0).
pub const ZDROJ: &str = "Open-Meteo.com (CC BY 4.0)";

/// Obec a súradnice zaokrúhlené na 0,1°.
#[derive(Debug, Clone, PartialEq)]
pub struct Poloha {
    pub obec: String,
    pub sirka: f64,
    pub dlzka: f64,
}

/// Posledný úplný riadok `obec=… sirka=… dlzka=…` (meno obce môže mať medzery – končí pred ` sirka=`).
pub fn poloha(text: &str) -> Option<Poloha> {
    text.lines().rev().filter(|r| !r.trim_start().starts_with('#')).find_map(|r| {
        let r = r.trim();
        let obec = r.strip_prefix("obec=")?;
        let (obec, zvysok) = obec.split_once(" sirka=")?;
        let (sirka, dlzka) = zvysok.split_once(" dlzka=")?;
        let zaokruhli = |x: f64| (x * 10.0).round() / 10.0;
        let (sirka, dlzka) = (sirka.trim().parse::<f64>().ok()?, dlzka.trim().parse::<f64>().ok()?);
        ((-90.0..=90.0).contains(&sirka) && (-180.0..=180.0).contains(&dlzka) && !obec.trim().is_empty())
            .then(|| Poloha {
                obec: obec.trim().to_string(),
                sirka: zaokruhli(sirka),
                dlzka: zaokruhli(dlzka),
            })
    })
}

/// Adresa otázky na Open-Meteo: teraz a 4 dni (dnes + 3), časové pásmo Bratislavy.
pub fn adresa(p: &Poloha) -> String {
    format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.1}&longitude={:.1}\
         &current=temperature_2m,relative_humidity_2m,weather_code,wind_speed_10m\
         &daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_sum,sunrise,sunset\
         &timezone=Europe%2FBratislava&forecast_days=4",
        p.sirka, p.dlzka
    )
}

// ---------------------------------------------------------------- rozbor JSON (RFC 8259) – len pre odpoveď

#[derive(Debug, Clone, PartialEq)]
enum Json {
    Nic,
    Bool(bool),
    Cislo(f64),
    Text(String),
    Pole(Vec<Json>),
    Objekt(Vec<(String, Json)>),
}

impl Json {
    fn kluc(&self, k: &str) -> Option<&Json> {
        match self {
            Json::Objekt(v) => v.iter().find(|(m, _)| m == k).map(|(_, h)| h),
            _ => None,
        }
    }
    fn cislo(&self) -> Option<f64> {
        if let Json::Cislo(x) = self { Some(*x) } else { None }
    }
    fn text(&self) -> Option<&str> {
        if let Json::Text(t) = self { Some(t) } else { None }
    }
    fn pole(&self) -> &[Json] {
        if let Json::Pole(v) = self { v } else { &[] }
    }
}

struct Rozbor<'a> {
    b: &'a [u8],
    i: usize,
    hlbka: usize,
}

impl Rozbor<'_> {
    fn medzery(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }
    fn hodnota(&mut self) -> Option<Json> {
        self.medzery();
        self.hlbka += 1;
        if self.hlbka > 20 {
            return None;
        }
        let v = match *self.b.get(self.i)? {
            b'{' => {
                self.i += 1;
                let mut v = Vec::new();
                self.medzery();
                if self.b.get(self.i) == Some(&b'}') {
                    self.i += 1;
                } else {
                    loop {
                        self.medzery();
                        let Json::Text(k) = self.hodnota()? else { return None };
                        self.medzery();
                        (self.b.get(self.i) == Some(&b':')).then_some(())?;
                        self.i += 1;
                        v.push((k, self.hodnota()?));
                        self.medzery();
                        match self.b.get(self.i)? {
                            b',' => self.i += 1,
                            b'}' => {
                                self.i += 1;
                                break;
                            }
                            _ => return None,
                        }
                    }
                }
                Json::Objekt(v)
            }
            b'[' => {
                self.i += 1;
                let mut v = Vec::new();
                self.medzery();
                if self.b.get(self.i) == Some(&b']') {
                    self.i += 1;
                } else {
                    loop {
                        v.push(self.hodnota()?);
                        self.medzery();
                        match self.b.get(self.i)? {
                            b',' => self.i += 1,
                            b']' => {
                                self.i += 1;
                                break;
                            }
                            _ => return None,
                        }
                    }
                }
                Json::Pole(v)
            }
            b'"' => Json::Text(self.retazec()?),
            b't' if self.b[self.i..].starts_with(b"true") => {
                self.i += 4;
                Json::Bool(true)
            }
            b'f' if self.b[self.i..].starts_with(b"false") => {
                self.i += 5;
                Json::Bool(false)
            }
            b'n' if self.b[self.i..].starts_with(b"null") => {
                self.i += 4;
                Json::Nic
            }
            _ => {
                let od = self.i;
                while self.i < self.b.len()
                    && matches!(self.b[self.i], b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')
                {
                    self.i += 1;
                }
                Json::Cislo(std::str::from_utf8(&self.b[od..self.i]).ok()?.parse().ok()?)
            }
        };
        self.hlbka -= 1;
        Some(v)
    }
    fn retazec(&mut self) -> Option<String> {
        self.i += 1;
        let mut t: Vec<u16> = Vec::new();
        let mut s = String::new();
        loop {
            let c = *self.b.get(self.i)?;
            self.i += 1;
            match c {
                b'"' => break,
                b'\\' => {
                    let e = *self.b.get(self.i)?;
                    self.i += 1;
                    match e {
                        b'"' | b'\\' | b'/' => s.push(e as char),
                        b'b' => s.push('\u{8}'),
                        b'f' => s.push('\u{c}'),
                        b'n' => s.push('\n'),
                        b'r' => s.push('\r'),
                        b't' => s.push('\t'),
                        b'u' => {
                            let h = std::str::from_utf8(self.b.get(self.i..self.i + 4)?).ok()?;
                            self.i += 4;
                            t.push(u16::from_str_radix(h, 16).ok()?);
                            // náhradné dvojice UTF-16 (RFC 8259, 7): horná polovica čaká na dolnú
                            if !(0xD800..0xDC00).contains(&t[t.len() - 1]) || t.len() == 2 {
                                s.push_str(&String::from_utf16_lossy(&t));
                                t.clear();
                            }
                            continue;
                        }
                        _ => return None,
                    }
                }
                _ => {
                    // bajty UTF-8 sa skladajú späť nižšie (vstup je platné UTF-8)
                    let od = self.i - 1;
                    let mut do_ = self.i;
                    while do_ < self.b.len() && self.b[do_] & 0xC0 == 0x80 {
                        do_ += 1;
                    }
                    s.push_str(std::str::from_utf8(&self.b[od..do_]).ok()?);
                    self.i = do_;
                }
            }
        }
        Some(s)
    }
}

fn json(text: &str) -> Option<Json> {
    let mut r = Rozbor { b: text.as_bytes(), i: 0, hlbka: 0 };
    let v = r.hodnota()?;
    r.medzery();
    (r.i == r.b.len()).then_some(v)
}

// ---------------------------------------------------------------- riadok počasia

/// Odpoveď Open-Meteo → riadok `_pocasie` (bez času na začiatku).
pub fn riadok_z_odpovede(text: &str) -> Result<String, String> {
    let j = json(text).ok_or("odpoveď nie je platný JSON")?;
    if let Some(Json::Bool(true)) = j.kluc("error") {
        return Err(format!("Open-Meteo: {}", j.kluc("reason").and_then(Json::text).unwrap_or("chyba")));
    }
    let c = j.kluc("current").ok_or("v odpovedi chýba „current“")?;
    let n = |o: &Json, k: &str| o.kluc(k).and_then(Json::cislo);
    let mut r = String::from("teraz");
    for (k, meno) in [
        ("temperature_2m", "teplota"),
        ("relative_humidity_2m", "vlhkost"),
        ("weather_code", "kod"),
        ("wind_speed_10m", "vietor_kmh"),
    ] {
        if let Some(x) = n(c, k) {
            r += &format!(" {meno}={}", cislo(x));
        }
    }
    let d = j.kluc("daily").ok_or("v odpovedi chýba „daily“")?;
    let dni = d.kluc("time").map(Json::pole).unwrap_or(&[]);
    let stlpec = |k: &str, i: usize| d.kluc(k).and_then(|p| p.pole().get(i));
    for (i, den) in dni.iter().enumerate().take(7) {
        let Some(den) = den.text() else { continue };
        r += &format!(" | den={den}");
        for (k, meno) in [
            ("weather_code", "kod"),
            ("temperature_2m_max", "max"),
            ("temperature_2m_min", "min"),
            ("precipitation_sum", "zrazky_mm"),
        ] {
            if let Some(x) = stlpec(k, i).and_then(Json::cislo) {
                r += &format!(" {meno}={}", cislo(x));
            }
        }
        for (k, meno) in [("sunrise", "vychod"), ("sunset", "zapad")] {
            // „2026-11-30T07:21“ → „07:21“
            if let Some(t) = stlpec(k, i).and_then(Json::text).and_then(|t| t.split_once('T')).map(|x| x.1) {
                r += &format!(" {meno}={t}");
            }
        }
    }
    Ok(r)
}

fn cislo(x: f64) -> String {
    let t = format!("{x:.1}");
    t.strip_suffix(".0").map_or(t.clone(), str::to_string)
}

/// Počasie teraz.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Teraz {
    pub teplota: Option<f64>,
    pub vlhkost: Option<f64>,
    pub kod: Option<u8>,
    pub vietor_kmh: Option<f64>,
}

/// Jeden deň predpovede.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Den {
    /// „2026-11-30“
    pub datum: String,
    pub kod: Option<u8>,
    pub max: Option<f64>,
    pub min: Option<f64>,
    pub zrazky_mm: Option<f64>,
    pub vychod: String,
    pub zapad: String,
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

// ---------------------------------------------------------------- server zberača

fn stiahni(p: &Poloha) -> Result<String, String> {
    let o = crate::stahovanie::overenie();
    let mut odp = orchidea_siet::http::stiahni_s(&adresa(p), &[], &mut crate::stahovanie::preloz, {
        crate::stahovanie::nastavenie(&o, 2)
    })
    .map_err(|e| e.to_string())?;
    if odp.hlavicka.stav != 200 {
        return Err(format!("Open-Meteo odpovedal {}", odp.hlavicka.stav));
    }
    let b = odp.telo.cele(1 << 20).map_err(|e| e.to_string())?;
    riadok_z_odpovede(&String::from_utf8_lossy(&b))
}

/// Server zberača: počasie pre `_poloha.txt` → `_pocasie/RRRR-MM-DD.txt` v časoch [`CASY`] (a hneď po štarte, ak
/// posledný čas ešte nemá údaje). Bez polohy nič neposiela. Chyba sa zapíše do denníka len pri zmene.
pub fn spusti(koren: PathBuf, hlas: std::sync::Arc<dyn Fn(&str) + Send + Sync>) {
    let _ = std::thread::Builder::new().name("pocasie".into()).spawn(move || {
        let mut posledna_chyba = String::new();
        // po reštarte servera (aktualizácie) sa znova nepýta, ak posledný čas už má údaje v súbore
        let mut hotovy: Option<(i64, usize)> = najnovsie(&koren).and_then(|(den, p)| {
            let mut d = den.split('-').filter_map(|x| x.parse::<u32>().ok());
            let (r, m, dd) = (d.next()?, d.next()?, d.next()?);
            let (h, mi) = p.cas.split_once(':')?;
            Some(posledny_cas(crate::dni_od_1970(r as i32, m, dd), h.parse().ok()?, mi.parse().ok()?))
        });
        let mut pokus: Option<std::time::Instant> = None;
        std::thread::sleep(Duration::from_secs(20));
        loop {
            let c = crate::cas();
            let teraz = posledny_cas(crate::dni_od_1970(c.0, c.1, c.2), c.3, c.4);
            let na_rade = hotovy != Some(teraz) && pokus.is_none_or(|t| t.elapsed() >= PO_CHYBE);
            let text = std::fs::read_to_string(koren.join(POLOHA)).unwrap_or_default();
            if let (true, Some(p)) = (na_rade, poloha(&text)) {
                pokus = Some(std::time::Instant::now());
                match stiahni(&p) {
                    Ok(r) => {
                        let d = koren.join(PRIECINOK);
                        let _ = std::fs::create_dir_all(&d);
                        let subor = d.join(format!("{:04}-{:02}-{:02}.txt", c.0, c.1, c.2));
                        let novy = !subor.exists();
                        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&subor) {
                            use std::io::Write as _;
                            if novy {
                                let _ = writeln!(
                                    f,
                                    "# ORCHIDEA – počasie (R276) pre obec {} (~10 km), zdroj {ZDROJ}; riadok 5× denne",
                                    p.obec
                                );
                            }
                            let _ = writeln!(f, "{:02}:{:02} {r}", c.3, c.4);
                        }
                        hotovy = Some(teraz);
                        pokus = None;
                        if !posledna_chyba.is_empty() {
                            hlas(&format!("počasie: znova funguje ({})", p.obec));
                            posledna_chyba.clear();
                        }
                    }
                    Err(e) => {
                        if e != posledna_chyba {
                            hlas(&format!("počasie: {e} (ďalší pokus o 30 min)"));
                            posledna_chyba = e;
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(60));
        }
    });
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Odpoveď v tvare Open-Meteo (vlastná vzorka – tvar podľa dokumentácie služby, hodnoty vymyslené).
    const ODPOVED: &str = r#"{"latitude":48.4,"longitude":17.6,"generationtime_ms":0.05,"utc_offset_seconds":3600,
        "timezone":"Europe/Bratislava","timezone_abbreviation":"GMT+1","elevation":146.0,
        "current_units":{"time":"iso8601","interval":"seconds","temperature_2m":"°C"},
        "current":{"time":"2026-11-30T10:45","interval":900,"temperature_2m":1.2,"relative_humidity_2m":85,
        "weather_code":3,"wind_speed_10m":8.1},
        "daily":{"time":["2026-11-30","2026-12-01"],"weather_code":[3,71],"temperature_2m_max":[3.1,0.0],
        "temperature_2m_min":[-2.0,-4.6],"precipitation_sum":[0.4,2.0],
        "sunrise":["2026-11-30T07:21","2026-12-01T07:22"],"sunset":["2026-11-30T15:52","2026-12-01T15:51"]}}"#;

    #[test]
    fn odpoved_na_riadok_a_spat() {
        let r = riadok_z_odpovede(ODPOVED).unwrap();
        assert_eq!(
            r,
            "teraz teplota=1.2 vlhkost=85 kod=3 vietor_kmh=8.1 | den=2026-11-30 kod=3 max=3.1 min=-2 zrazky_mm=0.4 \
             vychod=07:21 zapad=15:52 | den=2026-12-01 kod=71 max=0 min=-4.6 zrazky_mm=2 vychod=07:22 zapad=15:51"
        );
        let p = rozober_riadok(&format!("10:45 {r}")).unwrap();
        assert_eq!(p.cas, "10:45");
        assert_eq!(p.teraz.teplota, Some(1.2));
        assert_eq!(p.teraz.kod, Some(3));
        assert_eq!(p.dni.len(), 2);
        assert_eq!((p.dni[1].kod, p.dni[1].min, p.dni[1].zapad.as_str()), (Some(71), Some(-4.6), "15:51"));
        assert_eq!(popis_kodu(71), "slabé sneženie");
    }

    #[test]
    fn chyba_sluzby_a_zly_json() {
        assert_eq!(
            riadok_z_odpovede(r#"{"error":true,"reason":"Latitude must be in range"}"#).unwrap_err(),
            "Open-Meteo: Latitude must be in range"
        );
        assert!(riadok_z_odpovede("{\"current\":").is_err());
        assert!(json("[1,2,]").is_none());
        assert_eq!(json(r#""Čierny 😀""#), Some(Json::Text("Čierny 😀".into())));
        assert_eq!(json(r#"{"a":[true,false,null,-1.5e2]}"#).unwrap().kluc("a").unwrap().pole().len(), 4);
        // hlboké vnorenie sa odmietne (ochrana zásobníka); WebAssembly v CI má malý zásobník a ladiaci preklad
        // veľké rámce – tam sa skúša len plytšie (CI 46400453564)
        let vnorene = |n: usize| format!("{}{}", "[".repeat(n), "]".repeat(n));
        assert!(json(&vnorene(8)).is_some());
        if !cfg!(target_family = "wasm") {
            assert!(json(&vnorene(25)).is_none());
            assert!(json(&"[".repeat(100)).is_none());
        }
    }

    #[test]
    fn casy_dna() {
        assert_eq!(posledny_cas(100, 5, 59), (99, 4), "pred 6:00 platí včerajšia noc");
        assert_eq!(posledny_cas(100, 6, 0), (100, 0));
        assert_eq!(posledny_cas(100, 14, 59), (100, 1));
        assert_eq!(posledny_cas(100, 23, 30), (100, 4));
    }

    #[test]
    fn poloha_posledny_riadok() {
        let t = "# miesto\nobec=Iná sirka=48.1 dlzka=17.1\nobec=Nové Mesto nad Váhom sirka=48.76 dlzka=17.83\nzlé\n";
        let p = poloha(t).unwrap();
        assert_eq!((p.obec.as_str(), p.sirka, p.dlzka), ("Nové Mesto nad Váhom", 48.8, 17.8));
        assert!(poloha("obec= sirka=1 dlzka=2").is_none());
        assert!(poloha("obec=X sirka=91 dlzka=2").is_none());
        assert!(adresa(&p).contains("latitude=48.8&longitude=17.8"));
    }

    #[test]
    fn najnovsie_z_priecinka() {
        // WebAssembly (skúšky v CI) nemá dočasný priečinok systému – priečinok skúšky v aktuálnom
        let zaklad = if cfg!(target_family = "wasm") { PathBuf::from(".") } else { std::env::temp_dir() };
        let d = zaklad.join(format!("orchidea-pocasie-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join(PRIECINOK)).unwrap();
        std::fs::write(d.join(PRIECINOK).join("2026-11-29.txt"), "# h\n23:45 teraz teplota=-1\n").unwrap();
        std::fs::write(d.join(PRIECINOK).join("2026-11-30.txt"), "# h\n00:15 teraz teplota=-2\nrozbité\n")
            .unwrap();
        let (den, p) = najnovsie(&d).unwrap();
        assert_eq!((den.as_str(), p.cas.as_str(), p.teraz.teplota), ("2026-11-30", "00:15", Some(-2.0)));
        let _ = std::fs::remove_dir_all(&d);
    }
}
