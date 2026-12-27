//! Počasie zo služby Open-Meteo (údaje CC BY 4.0) – spoločná časť **bez siete** pre server zberača (R276) aj
//! domovskú obrazovku TV (A14, 4. 12. 2026): adresa otázky, rozbor odpovede do neutrálnych údajov a časy otázok.
//! Spojenie (HTTPS), ukladanie a zobrazenie rieši každý program sám.
//!
//! **Súkromie:** von ide len otázka so súradnicami zaokrúhlenými na 0,1° (~10 km) – [`zaokruhli`], [`adresa`].
//!
//! Tvar odpovede podľa dokumentácie služby (`/v1/forecast`): objekt `current` (`temperature_2m`,
//! `relative_humidity_2m`, `weather_code`, `wind_speed_10m`), objekt `daily` so stĺpcami rovnakej dĺžky (`time`,
//! `weather_code`, `temperature_2m_max`, `temperature_2m_min`, `precipitation_sum`, `sunrise`, `sunset`; časy
//! v pásme z otázky) a pri chybe `{"error": true, "reason": "…"}`. Rozbor JSON (RFC 8259) je vlastný a malý – len
//! to, čo treba; hĺbka vnorenia je obmedzená (ochrana zásobníka).
//!
//! **H238 (vlastník 12. 12. 11:14 – bohatšie počasie na Domove z tej istej jedinej otázky):** `current` aj
//! s `apparent_temperature` (pocitová) a `precipitation` (zrážky teraz), `hourly` (`temperature_2m`,
//! `weather_code` – najbližšie hodiny) a 8 dní (`forecast_days=8` – dnes + 7, **H383** Počasie 3/5/7 dní). **H383:**
//! `current` aj s `is_day` (ikona dňa či noci). Stále jedna otázka v tých istých
//! časoch [`CASY`]; odpoveď ~10 kB.
//!
//! Časy otázok [`CASY`] (vlastník 30. 11. 2026 10:52 „netreba toľkokrát“): ráno, naobed, poobede, večer, v noci;
//! po chybe ďalší pokus najskôr o [`PO_CHYBE_S`]. Miestny čas SEČ/SELČ – [`crate::cas`].

/// Zdroj údajov – uvádza sa pri zobrazení (licencia CC BY 4.0).
pub const ZDROJ: &str = "Open-Meteo.com (CC BY 4.0)";
/// Kedy sa pýtať (miestny čas): ráno, naobed, poobede, večer, v noci (vlastník 30. 11. 2026 10:52).
pub const CASY: [(u32, u32); 5] = [(6, 0), (12, 0), (15, 0), (18, 0), (22, 0)];
/// Po chybe ďalší pokus najskôr o 30 min (kým nepríde ďalší čas z [`CASY`]) – chladný systém.
pub const PO_CHYBE_S: i64 = 30 * 60;

/// Posledný čas z [`CASY`], ktorý už nastal (`dni` od 1970, index); pred 6:00 posledný čas včerajška.
pub fn posledny_cas(dni: i64, h: u32, mi: u32) -> (i64, usize) {
    match CASY.iter().rposition(|&c| c <= (h, mi)) {
        Some(i) => (dni, i),
        None => (dni - 1, CASY.len() - 1),
    }
}

/// Čas z [`CASY`], ktorý platí v okamihu `unix_s` (s od 1970, UTC) – deň a index ako [`posledny_cas`].
pub fn cas_otazky(unix_s: i64) -> (i64, usize) {
    let (r, m, d, h, mi) = crate::cas::miestny(unix_s);
    posledny_cas(crate::cas::dni_z_datumu(r, m, d), h, mi)
}

/// Začiatok najbližšieho času z [`CASY`] po okamihu `unix_s` (s od 1970, UTC). Presne aj cez prechod SEČ/SELČ:
/// odhad podľa miestnych minút sa raz opraví o rozdiel, ktorý ukážu miestne hodiny v odhadnutom okamihu.
pub fn dalsi_cas_otazky(unix_s: i64) -> i64 {
    let (_, _, _, h, mi) = crate::cas::miestny(unix_s);
    let teraz_min = (h * 60 + mi) as i64;
    let ciel_min = CASY
        .iter()
        .map(|&(ch, cm)| (ch * 60 + cm) as i64)
        .find(|&c| c > teraz_min)
        .unwrap_or((CASY[0].0 * 60 + CASY[0].1) as i64 + 24 * 60);
    let mut t = unix_s - unix_s.rem_euclid(60) + (ciel_min - teraz_min) * 60;
    // prechod SEČ/SELČ medzi teraz a cieľom posunie miestne hodiny o hodinu – oprava o skutočný rozdiel
    let (_, _, _, h2, m2) = crate::cas::miestny(t);
    let rozdiel =
        (ciel_min.rem_euclid(24 * 60) - (h2 * 60 + m2) as i64 + 36 * 60).rem_euclid(24 * 60) - 12 * 60;
    t += rozdiel * 60;
    if t <= unix_s { t + 3600 } else { t }
}

/// Kedy sa najbližšie opýtať (s od 1970): hneď, keď platný čas z [`CASY`] ešte nemá údaje (`hotovy` – čas
/// posledných úspešne stiahnutých údajov podľa [`cas_otazky`]); po chybe (`chyba_s` – čas posledného neúspešného
/// pokusu) najskôr o [`PO_CHYBE_S`]; inak na začiatku ďalšieho času z [`CASY`].
pub fn kedy_sa_pytat(unix_s: i64, hotovy: Option<(i64, usize)>, chyba_s: Option<i64>) -> i64 {
    if hotovy == Some(cas_otazky(unix_s)) {
        return dalsi_cas_otazky(unix_s);
    }
    chyba_s.map_or(unix_s, |c| (c + PO_CHYBE_S).max(unix_s))
}

/// Súradnica zaokrúhlená na 0,1° (~10 km) – presnejšia poloha nikdy neodíde.
pub fn zaokruhli(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// Adresa otázky na Open-Meteo: teraz, hodiny a 7 dní (dnes + 6 – H238; do H238 4), časové pásmo Bratislavy;
/// súradnice sa zaokrúhlia na 0,1°.
pub fn adresa(sirka: f64, dlzka: f64) -> String {
    format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.1}&longitude={:.1}\
         &current=temperature_2m,relative_humidity_2m,apparent_temperature,precipitation,weather_code,\
         wind_speed_10m,is_day\
         &hourly=temperature_2m,weather_code\
         &daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_sum,sunrise,sunset\
         &timezone=Europe%2FBratislava&forecast_days=8",
        zaokruhli(sirka),
        zaokruhli(dlzka)
    )
}

// ---------------------------------------------------------------- neutrálne údaje

/// Počasie teraz.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Teraz {
    pub teplota: Option<f64>,
    pub vlhkost: Option<f64>,
    /// kód počasia WMO (tabuľka 4677)
    pub kod: Option<u8>,
    pub vietor_kmh: Option<f64>,
    /// **H238:** pocitová teplota (`apparent_temperature`)
    pub pocitova: Option<f64>,
    /// **H238:** zrážky teraz (mm, `precipitation`)
    pub zrazky_mm: Option<f64>,
    /// **H383:** deň (`is_day` = 1) alebo noc – ikona slnka či mesiaca
    pub je_den: Option<bool>,
}

/// **H238:** jedna hodina predpovede (`hourly`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Hodina {
    /// „2026-11-30T15:00“ (miestny čas)
    pub cas: String,
    pub teplota: Option<f64>,
    pub kod: Option<u8>,
}

/// Jeden deň predpovede.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Den {
    /// „2026-11-30“ (miestny deň)
    pub datum: String,
    pub kod: Option<u8>,
    pub max: Option<f64>,
    pub min: Option<f64>,
    pub zrazky_mm: Option<f64>,
    /// „07:21“ (prázdne, ak služba neposlala)
    pub vychod: String,
    pub zapad: String,
}

/// Rozobraná odpoveď služby: teraz a dni v poradí služby (prvý = dnes).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Odpoved {
    pub teraz: Teraz,
    pub dni: Vec<Den>,
    /// **H238:** hodiny predpovede v poradí služby (prázdne, ak `hourly` chýba)
    pub hodiny: Vec<Hodina>,
}

/// Odpoveď Open-Meteo → neutrálne údaje. Chyba je text pre človeka (môže obsahovať text služby – programy, ktorých
/// výstup ide do záznamu, ho nevypisujú: služba v ňom môže zopakovať súradnice).
pub fn rozober_odpoved(text: &str) -> Result<Odpoved, String> {
    // H452: značka poradia bajtov (BOM) na začiatku nevadí (RFC 8259 8.1 ju dovoľuje ignorovať)
    let j = json(text.trim_start_matches('\u{feff}')).ok_or("odpoveď nie je platný JSON")?;
    if let Some(Json::Bool(true)) = j.kluc("error") {
        return Err(format!("Open-Meteo: {}", j.kluc("reason").and_then(Json::text).unwrap_or("chyba")));
    }
    let c = j.kluc("current").ok_or("v odpovedi chýba „current“")?;
    let n = |o: &Json, k: &str| o.kluc(k).and_then(Json::cislo);
    let kod = |x: f64| (0.0..=255.0).contains(&x).then_some(x as u8);
    let teraz = Teraz {
        teplota: n(c, "temperature_2m"),
        vlhkost: n(c, "relative_humidity_2m"),
        kod: n(c, "weather_code").and_then(kod),
        vietor_kmh: n(c, "wind_speed_10m"),
        pocitova: n(c, "apparent_temperature"),
        zrazky_mm: n(c, "precipitation"),
        je_den: n(c, "is_day").map(|x| x >= 0.5),
    };
    // H238: hodiny – nepovinné (starší tvar otázky ich nemá)
    let po_hodinach = j.kluc("hourly").map_or_else(Vec::new, |h| {
        let stlpec = |k: &str, i: usize| h.kluc(k).and_then(|p| p.pole().get(i));
        h.kluc("time")
            .map(Json::pole)
            .unwrap_or(&[])
            .iter()
            .enumerate()
            .filter_map(|(i, t)| {
                Some(Hodina {
                    cas: t.text()?.to_string(),
                    teplota: stlpec("temperature_2m", i).and_then(Json::cislo),
                    kod: stlpec("weather_code", i).and_then(Json::cislo).and_then(kod),
                })
            })
            .collect()
    });
    let d = j.kluc("daily").ok_or("v odpovedi chýba „daily“")?;
    let stlpec = |k: &str, i: usize| d.kluc(k).and_then(|p| p.pole().get(i));
    let cislo = |k: &str, i: usize| stlpec(k, i).and_then(Json::cislo);
    // „2026-11-30T07:21“ → „07:21“
    let hodiny = |k: &str, i: usize| {
        stlpec(k, i)
            .and_then(Json::text)
            .and_then(|t| t.split_once('T'))
            .map_or(String::new(), |x| x.1.into())
    };
    let dni = d
        .kluc("time")
        .map(Json::pole)
        .unwrap_or(&[])
        .iter()
        .enumerate()
        .filter_map(|(i, den)| {
            Some(Den {
                datum: den.text()?.to_string(),
                kod: cislo("weather_code", i).and_then(kod),
                max: cislo("temperature_2m_max", i),
                min: cislo("temperature_2m_min", i),
                zrazky_mm: cislo("precipitation_sum", i),
                vychod: hodiny("sunrise", i),
                zapad: hodiny("sunset", i),
            })
        })
        .collect();
    Ok(Odpoved { teraz, dni, hodiny: po_hodinach })
}

// ---------------------------------------------------------------- rozbor JSON (RFC 8259) – len pre odpoveď

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Json {
    Nic,
    Bool(bool),
    Cislo(f64),
    Text(String),
    Pole(Vec<Json>),
    Objekt(Vec<(String, Json)>),
}

impl Json {
    pub(crate) fn kluc(&self, k: &str) -> Option<&Json> {
        match self {
            Json::Objekt(v) => v.iter().find(|(m, _)| m == k).map(|(_, h)| h),
            _ => None,
        }
    }
    pub(crate) fn cislo(&self) -> Option<f64> {
        if let Json::Cislo(x) = self { Some(*x) } else { None }
    }
    pub(crate) fn text(&self) -> Option<&str> {
        if let Json::Text(t) = self { Some(t) } else { None }
    }
    pub(crate) fn pole(&self) -> &[Json] {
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

pub(crate) fn json(text: &str) -> Option<Json> {
    let mut r = Rozbor { b: text.as_bytes(), i: 0, hlbka: 0 };
    let v = r.hodnota()?;
    r.medzery();
    (r.i == r.b.len()).then_some(v)
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::cas::{dni_z_datumu, miestny};

    /// Odpoveď v tvare Open-Meteo (vlastná vzorka – tvar podľa dokumentácie služby, hodnoty vymyslené).
    const ODPOVED: &str = r#"{"latitude":12.3,"longitude":45.7,"generationtime_ms":0.05,"utc_offset_seconds":3600,
        "timezone":"Europe/Bratislava","timezone_abbreviation":"GMT+1","elevation":100.0,
        "current_units":{"time":"iso8601","interval":"seconds","temperature_2m":"°C"},
        "current":{"time":"2026-11-30T10:45","interval":900,"temperature_2m":1.2,"relative_humidity_2m":85,
        "weather_code":3,"wind_speed_10m":8.1,"apparent_temperature":-2.4,"precipitation":0.3},
        "hourly":{"time":["2026-11-30T10:00","2026-11-30T11:00"],"temperature_2m":[1.0,1.6],"weather_code":[3,61]},
        "daily":{"time":["2026-11-30","2026-12-01"],"weather_code":[3,71],"temperature_2m_max":[3.1,0.0],
        "temperature_2m_min":[-2.0,-4.6],"precipitation_sum":[0.4,2.0],
        "sunrise":["2026-11-30T07:00","2026-12-01T07:01"],"sunset":["2026-11-30T16:00","2026-12-01T15:59"]}}"#;

    /// **H452:** BOM na začiatku odpovede nevadí; iný text pred JSON áno.
    #[test]
    fn h452_odpoved_s_bom() {
        let s_bom = format!("\u{feff}{ODPOVED}");
        assert_eq!(rozober_odpoved(&s_bom).unwrap(), rozober_odpoved(ODPOVED).unwrap());
        assert!(rozober_odpoved(&format!("x{ODPOVED}")).is_err());
    }

    #[test]
    fn odpoved_na_neutralne_udaje() {
        let o = rozober_odpoved(ODPOVED).unwrap();
        assert_eq!(
            o.teraz,
            Teraz {
                teplota: Some(1.2),
                vlhkost: Some(85.0),
                kod: Some(3),
                vietor_kmh: Some(8.1),
                pocitova: Some(-2.4),
                zrazky_mm: Some(0.3),
                je_den: None
            }
        );
        assert_eq!(o.dni.len(), 2);
        // H238: hodiny predpovede
        assert_eq!(o.hodiny[1], Hodina { cas: "2026-11-30T11:00".into(), teplota: Some(1.6), kod: Some(61) });
        assert_eq!(
            o.dni[1],
            Den {
                datum: "2026-12-01".into(),
                kod: Some(71),
                max: Some(0.0),
                min: Some(-4.6),
                zrazky_mm: Some(2.0),
                vychod: "07:01".into(),
                zapad: "15:59".into(),
            }
        );
        // chýbajúce stĺpce dňa ostanú prázdne, deň bez dátumu sa vynechá
        let o = rozober_odpoved(r#"{"current":{},"daily":{"time":["2026-12-04",7],"weather_code":[2]}}"#)
            .unwrap();
        assert_eq!(o.teraz, Teraz::default());
        assert!(o.hodiny.is_empty(), "bez „hourly“ prázdne");
        assert_eq!(o.dni.len(), 1);
        assert_eq!((o.dni[0].kod, o.dni[0].max, o.dni[0].vychod.as_str()), (Some(2), None, ""));
    }

    #[test]
    fn chyba_sluzby_a_zly_json() {
        assert_eq!(
            rozober_odpoved(r#"{"error":true,"reason":"Latitude must be in range"}"#).unwrap_err(),
            "Open-Meteo: Latitude must be in range"
        );
        assert!(rozober_odpoved("{\"current\":").is_err());
        assert!(rozober_odpoved(r#"{"current":{}}"#).is_err(), "bez „daily“");
        assert!(json("[1,2,]").is_none());
        assert_eq!(json(r#""Čierny 😀""#), Some(Json::Text("Čierny 😀".into())));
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
    fn adresa_len_so_zaokruhlenymi_suradnicami() {
        assert_eq!(zaokruhli(12.34), 12.3);
        assert_eq!(zaokruhli(45.67), 45.7);
        assert_eq!(zaokruhli(-0.04), 0.0);
        let a = adresa(12.3456, -45.6789);
        assert!(a.starts_with("https://api.open-meteo.com/v1/forecast?"));
        assert!(a.contains("latitude=12.3&longitude=-45.7&"), "{a}");
        assert!(!a.contains("12.34") && !a.contains("45.67"));
        // H238: 7 dní, hodiny, pocitová a zrážky – stále jedna otázka
        assert!(
            a.contains("forecast_days=8")
                && a.contains(",is_day&")
                && a.contains("&hourly=temperature_2m,weather_code&"),
            "{a}"
        );
        assert!(a.contains("apparent_temperature,precipitation,"), "{a}");
        assert!(!a.contains(' '), "{a}");
    }

    #[test]
    fn casy_dna() {
        assert_eq!(posledny_cas(100, 5, 59), (99, 4), "pred 6:00 platí včerajšia noc");
        assert_eq!(posledny_cas(100, 6, 0), (100, 0));
        assert_eq!(posledny_cas(100, 14, 59), (100, 1));
        assert_eq!(posledny_cas(100, 23, 30), (100, 4));
    }

    /// Miestny čas → s od 1970 (v zime SEČ = UTC + 1 h).
    fn zima(r: i32, m: u32, d: u32, h: i64, mi: i64) -> i64 {
        dni_z_datumu(r, m, d) * 86_400 + (h - 1) * 3600 + mi * 60
    }

    #[test]
    fn dalsi_cas_otazky_aj_cez_zmenu_casu() {
        // 4. 12. 2026 10:30:15 SEČ → 12:00 v ten istý deň
        let t = zima(2026, 12, 4, 10, 30) + 15;
        assert_eq!(dalsi_cas_otazky(t), zima(2026, 12, 4, 12, 0));
        // presne o 12:00 → 15:00 (12:00 už platí)
        assert_eq!(dalsi_cas_otazky(zima(2026, 12, 4, 12, 0)), zima(2026, 12, 4, 15, 0));
        // 22:30 → 6:00 na druhý deň, aj cez koniec roka
        assert_eq!(dalsi_cas_otazky(zima(2026, 12, 31, 22, 30)), zima(2027, 1, 1, 6, 0));
        // jar 2027: 28. 3. o 2:00 SEČ sa hodiny posunú na 3:00 SELČ – 6:00 SELČ je o hodinu skôr v UTC
        let pred = zima(2027, 3, 27, 22, 30);
        let t = dalsi_cas_otazky(pred);
        assert_eq!(miestny(t), (2027, 3, 28, 6, 0));
        assert_eq!(t - pred, 6 * 3600 + 30 * 60);
        // jeseň 2026: 25. 10. o 3:00 SELČ späť na 2:00 SEČ – 6:00 SEČ je o hodinu neskôr
        let pred = dni_z_datumu(2026, 10, 24) * 86_400 + (22 - 2) * 3600 + 30 * 60; // 22:30 SELČ
        let t = dalsi_cas_otazky(pred);
        assert_eq!(miestny(t), (2026, 10, 25, 6, 0));
        assert_eq!(t - pred, 8 * 3600 + 30 * 60);
    }

    #[test]
    fn kedy_sa_pytat_hned_po_chybe_a_podla_casov() {
        let t = zima(2026, 12, 4, 10, 30);
        // bez údajov hneď
        assert_eq!(kedy_sa_pytat(t, None, None), t);
        // údaje z rannej otázky (6:00) platia do 12:00
        assert_eq!(
            kedy_sa_pytat(t, Some(cas_otazky(zima(2026, 12, 4, 6, 5))), None),
            zima(2026, 12, 4, 12, 0)
        );
        // údaje zo včerajška → hneď; po chybe pred 10 min až o 20 min
        let vcera = Some(cas_otazky(zima(2026, 12, 3, 18, 0)));
        assert_eq!(kedy_sa_pytat(t, vcera, None), t);
        assert_eq!(kedy_sa_pytat(t, vcera, Some(t - 600)), t + 1200);
        // chyba pred hodinou → hneď (najviac raz za 30 min)
        assert_eq!(kedy_sa_pytat(t, vcera, Some(t - 3600)), t);
        // v noci o 2:00 platí ešte 22:00 včerajška
        assert_eq!(cas_otazky(zima(2026, 12, 5, 2, 0)), cas_otazky(zima(2026, 12, 4, 22, 0)));
    }
}
