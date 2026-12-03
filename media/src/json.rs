//! **JSON** podľa **RFC 8259** – čítanie (odpovede služieb Xtream v D5, servera S3) a zápis ([`Json::zapis`] –
//! telá požiadaviek klienta S3). Gramatika §2–§7 presne: čísla bez úvodných núl, reťazce so všetkými únikmi
//! vrátane dvojíc náhradných znakov UTF-16 (§7), biele znaky len medzera, tabulátor, LF a CR. Obmedzenia podľa
//! §9 (veľkosť, hĺbka, počet hodnôt); BOM sa ignoruje (§8.1). Číslo sa uchová ako text – presne aj mimo rozsahu
//! f64 (§6); prevod volí volajúci.

use orchidea_jadro::{Chyba, Vysledok};

/// Najväčší text (zoznam 100 tisíc staníc má ≈ 30 MB).
pub const NAJVIAC_BAJTOV: usize = 48 << 20;
/// Najväčšia hĺbka vnorenia.
pub const NAJVACSIA_HLBKA: usize = 64;
/// Najviac hodnôt v celom texte (pamäť: ≈ 50 B na hodnotu).
pub const NAJVIAC_HODNOT: usize = 4_000_000;

/// Hodnota JSON.
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    /// Číslo v pôvodnom zápise (platné podľa §6).
    Cislo(String),
    Text(String),
    Pole(Vec<Json>),
    /// Objekt v poradí členov; rovnaké meno viackrát (§4 – „SHOULD be unique“) – platí posledné ([`Json::kluc`]).
    Objekt(Vec<(String, Json)>),
}

impl Json {
    /// Člen objektu (pri rovnakom mene viackrát posledný).
    pub fn kluc(&self, k: &str) -> Option<&Json> {
        match self {
            Json::Objekt(o) => o.iter().rev().find(|(m, _)| m == k).map(|(_, v)| v),
            _ => None,
        }
    }

    /// Prvky poľa; objekt sa berie ako pole svojich hodnôt (niektoré služby tak vracajú zoznamy); inak prázdne.
    pub fn prvky(&self) -> Vec<&Json> {
        match self {
            Json::Pole(p) => p.iter().collect(),
            Json::Objekt(o) => o.iter().map(|(_, v)| v).collect(),
            _ => Vec::new(),
        }
    }

    /// Text – z reťazca, čísla alebo logickej hodnoty (služby píšu čísla raz ako číslo, raz ako text).
    pub fn text(&self) -> Option<String> {
        match self {
            Json::Text(t) => Some(t.clone()),
            Json::Cislo(c) => Some(c.clone()),
            Json::Bool(b) => Some(b.to_string()),
            _ => None,
        }
    }

    /// Neprázdny text bez bielych znakov na okrajoch.
    pub fn neprazdny_text(&self) -> Option<String> {
        self.text().map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
    }

    /// Celé nezáporné číslo – z čísla alebo textu s číslicami.
    pub fn cele(&self) -> Option<u64> {
        let t = match self {
            Json::Cislo(c) => c.as_str(),
            Json::Text(t) => t.trim(),
            _ => return None,
        };
        (!t.is_empty() && t.len() <= 20 && t.bytes().all(|b| b.is_ascii_digit()))
            .then(|| t.parse().ok())
            .flatten()
    }

    /// Celé číslo so znamienkom (napr. čas v sekundách od 1970).
    pub fn cele_so_znamienkom(&self) -> Option<i64> {
        let t = match self {
            Json::Cislo(c) => c.as_str(),
            Json::Text(t) => t.trim(),
            _ => return None,
        };
        let cisla = t.strip_prefix('-').unwrap_or(t);
        (!cisla.is_empty() && cisla.len() <= 19 && cisla.bytes().all(|b| b.is_ascii_digit()))
            .then(|| t.parse().ok())
            .flatten()
    }

    /// Logická hodnota – `true`/`false`, číslo alebo text `1`/`0`, `true`/`false`.
    pub fn logicka(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            Json::Cislo(c) | Json::Text(c) => match c.trim() {
                "1" | "true" => Some(true),
                "0" | "false" | "" => Some(false),
                _ => None,
            },
            _ => None,
        }
    }

    /// Desatinné číslo (hodnotenie, podiel 0–1) – z čísla alebo textu s číslom podľa §6.
    pub fn desatinne(&self) -> Option<f64> {
        let t = match self {
            Json::Cislo(c) => c.as_str(),
            Json::Text(t) => t.trim(),
            _ => return None,
        };
        je_cislo(t).then(|| t.parse::<f64>().ok()).flatten().filter(|v| v.is_finite())
    }

    /// Kompaktný zápis JSON (RFC 8259, bez medzier) – vždy platný text: číslo, ktoré nie je podľa §6, sa zapíše
    /// ako `null`; v reťazci sa unikajú `"`, `\` a riadiace znaky (§7).
    pub fn zapis(&self) -> String {
        let mut s = String::new();
        self.zapis_do(&mut s);
        s
    }

    /// Ako [`Json::zapis`], pripojí na koniec `s`.
    pub fn zapis_do(&self, s: &mut String) {
        match self {
            Json::Null => s.push_str("null"),
            Json::Bool(b) => s.push_str(if *b { "true" } else { "false" }),
            Json::Cislo(c) => s.push_str(if je_cislo(c) { c } else { "null" }),
            Json::Text(t) => zapis_retazec(t, s),
            Json::Pole(p) => {
                s.push('[');
                for (i, v) in p.iter().enumerate() {
                    if i > 0 {
                        s.push(',');
                    }
                    v.zapis_do(s);
                }
                s.push(']');
            }
            Json::Objekt(o) => {
                s.push('{');
                for (i, (k, v)) in o.iter().enumerate() {
                    if i > 0 {
                        s.push(',');
                    }
                    zapis_retazec(k, s);
                    s.push(':');
                    v.zapis_do(s);
                }
                s.push('}');
            }
        }
    }
}

impl From<&str> for Json {
    fn from(t: &str) -> Json {
        Json::Text(t.to_string())
    }
}

impl From<String> for Json {
    fn from(t: String) -> Json {
        Json::Text(t)
    }
}

impl From<bool> for Json {
    fn from(b: bool) -> Json {
        Json::Bool(b)
    }
}

impl From<i64> for Json {
    fn from(v: i64) -> Json {
        Json::Cislo(v.to_string())
    }
}

impl From<u64> for Json {
    fn from(v: u64) -> Json {
        Json::Cislo(v.to_string())
    }
}

impl From<u32> for Json {
    fn from(v: u32) -> Json {
        Json::Cislo(v.to_string())
    }
}

/// Text je číslo podľa gramatiky §6 (bez bielych znakov).
fn je_cislo(t: &str) -> bool {
    let mut c = Citac { b: t.as_bytes(), p: 0, hodnot: 0 };
    !t.is_empty() && c.cislo().is_ok() && c.p == t.len()
}

/// Reťazec JSON (§7): úvodzovky, únik `"` a `\`, riadiace znaky U+0000–U+001F krátko (`\n` …) alebo `\u00XX`.
fn zapis_retazec(t: &str, s: &mut String) {
    s.push('"');
    for z in t.chars() {
        match z {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"),
            '\t' => s.push_str("\\t"),
            '\u{8}' => s.push_str("\\b"),
            '\u{c}' => s.push_str("\\f"),
            z if (z as u32) < 0x20 => s.push_str(&format!("\\u{:04x}", z as u32)),
            z => s.push(z),
        }
    }
    s.push('"');
}

struct Citac<'a> {
    b: &'a [u8],
    p: usize,
    hodnot: usize,
}

fn chyba(p: usize, co: &str) -> Chyba {
    Chyba::PoskodeneData(format!("JSON: {co} (bajt {p})"))
}

impl Citac<'_> {
    fn medzery(&mut self) {
        while let Some(&c) = self.b.get(self.p) {
            if matches!(c, b' ' | b'\t' | b'\n' | b'\r') {
                self.p += 1;
            } else {
                break;
            }
        }
    }

    fn slovo(&mut self, s: &[u8], v: Json) -> Vysledok<Json> {
        if self.b[self.p..].starts_with(s) {
            self.p += s.len();
            Ok(v)
        } else {
            Err(chyba(self.p, "neplatná hodnota"))
        }
    }

    fn hodnota(&mut self, hlbka: usize) -> Vysledok<Json> {
        if hlbka > NAJVACSIA_HLBKA {
            return Err(Chyba::Limit(format!("JSON: hĺbka vnorenia nad {NAJVACSIA_HLBKA}")));
        }
        self.hodnot += 1;
        if self.hodnot > NAJVIAC_HODNOT {
            return Err(Chyba::Limit(format!("JSON: viac ako {NAJVIAC_HODNOT} hodnôt")));
        }
        self.medzery();
        let Some(&c) = self.b.get(self.p) else {
            return Err(chyba(self.p, "chýba hodnota"));
        };
        match c {
            b'{' => {
                self.p += 1;
                let mut o = Vec::new();
                self.medzery();
                if self.b.get(self.p) == Some(&b'}') {
                    self.p += 1;
                    return Ok(Json::Objekt(o));
                }
                loop {
                    self.medzery();
                    if self.b.get(self.p) != Some(&b'"') {
                        return Err(chyba(self.p, "meno člena musí byť reťazec"));
                    }
                    let meno = self.retazec()?;
                    self.medzery();
                    if self.b.get(self.p) != Some(&b':') {
                        return Err(chyba(self.p, "za menom člena chýba „:“"));
                    }
                    self.p += 1;
                    let v = self.hodnota(hlbka + 1)?;
                    o.push((meno, v));
                    self.medzery();
                    match self.b.get(self.p) {
                        Some(b',') => self.p += 1,
                        Some(b'}') => {
                            self.p += 1;
                            return Ok(Json::Objekt(o));
                        }
                        _ => return Err(chyba(self.p, "v objekte chýba „,“ alebo „}“")),
                    }
                }
            }
            b'[' => {
                self.p += 1;
                let mut a = Vec::new();
                self.medzery();
                if self.b.get(self.p) == Some(&b']') {
                    self.p += 1;
                    return Ok(Json::Pole(a));
                }
                loop {
                    a.push(self.hodnota(hlbka + 1)?);
                    self.medzery();
                    match self.b.get(self.p) {
                        Some(b',') => self.p += 1,
                        Some(b']') => {
                            self.p += 1;
                            return Ok(Json::Pole(a));
                        }
                        _ => return Err(chyba(self.p, "v poli chýba „,“ alebo „]“")),
                    }
                }
            }
            b'"' => Ok(Json::Text(self.retazec()?)),
            b't' => self.slovo(b"true", Json::Bool(true)),
            b'f' => self.slovo(b"false", Json::Bool(false)),
            b'n' => self.slovo(b"null", Json::Null),
            b'-' | b'0'..=b'9' => self.cislo(),
            _ => Err(chyba(self.p, "neočakávaný znak")),
        }
    }

    /// number = [ minus ] int [ frac ] [ exp ] (§6).
    fn cislo(&mut self) -> Vysledok<Json> {
        let od = self.p;
        let cislice = |s: &mut Self| {
            let z = s.p;
            while s.b.get(s.p).is_some_and(u8::is_ascii_digit) {
                s.p += 1;
            }
            s.p - z
        };
        if self.b.get(self.p) == Some(&b'-') {
            self.p += 1;
        }
        match self.b.get(self.p) {
            Some(b'0') => self.p += 1,
            Some(b'1'..=b'9') => {
                cislice(self);
            }
            _ => return Err(chyba(self.p, "číslo bez číslic")),
        }
        if self.b.get(self.p) == Some(&b'.') {
            self.p += 1;
            if cislice(self) == 0 {
                return Err(chyba(self.p, "za desatinnou bodkou chýba číslica"));
            }
        }
        if matches!(self.b.get(self.p), Some(b'e' | b'E')) {
            self.p += 1;
            if matches!(self.b.get(self.p), Some(b'+' | b'-')) {
                self.p += 1;
            }
            if cislice(self) == 0 {
                return Err(chyba(self.p, "exponent bez číslic"));
            }
        }
        // čísla sú len ASCII
        Ok(Json::Cislo(String::from_utf8_lossy(&self.b[od..self.p]).into_owned()))
    }

    fn hex4(&mut self) -> Vysledok<u32> {
        let h = self.b.get(self.p..self.p + 4).ok_or_else(|| chyba(self.p, "neúplné \\u"))?;
        let mut v = 0u32;
        for &c in h {
            let d = (c as char).to_digit(16).ok_or_else(|| chyba(self.p, "neplatné \\u"))?;
            v = v * 16 + d;
        }
        self.p += 4;
        Ok(v)
    }

    /// string (§7); text je platné UTF-8 (vstup sa overí pred rozborom).
    fn retazec(&mut self) -> Vysledok<String> {
        self.p += 1; // úvodzovka
        let mut v: Vec<u8> = Vec::new();
        loop {
            let Some(&c) = self.b.get(self.p) else {
                return Err(chyba(self.p, "neukončený reťazec"));
            };
            match c {
                b'"' => {
                    self.p += 1;
                    // vstup je platné UTF-8 a úniky pridávajú len celé znaky
                    return Ok(String::from_utf8(v)
                        .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()));
                }
                b'\\' => {
                    self.p += 1;
                    let e = *self.b.get(self.p).ok_or_else(|| chyba(self.p, "neúplný únik"))?;
                    self.p += 1;
                    let znak = match e {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let a = self.hex4()?;
                            let mut kod = a;
                            // dvojica náhradných znakov UTF-16 (§7); osamotený náhradný znak (§8.2) → U+FFFD
                            if (0xD800..0xDC00).contains(&a) && self.b.get(self.p..self.p + 2) == Some(b"\\u")
                            {
                                let ulozene = self.p;
                                self.p += 2;
                                let b = self.hex4()?;
                                if (0xDC00..0xE000).contains(&b) {
                                    kod = 0x10000 + ((a - 0xD800) << 10) + (b - 0xDC00);
                                } else {
                                    self.p = ulozene;
                                }
                            }
                            char::from_u32(kod).unwrap_or('\u{FFFD}')
                        }
                        _ => return Err(chyba(self.p - 1, "neplatný únik")),
                    };
                    v.extend_from_slice(znak.encode_utf8(&mut [0; 4]).as_bytes());
                }
                0x00..=0x1F => return Err(chyba(self.p, "riadiaci znak v reťazci (§7)")),
                _ => {
                    v.push(c);
                    self.p += 1;
                }
            }
        }
    }
}

/// Rozloží text JSON (§2: JSON-text = ws value ws).
pub fn rozober(bajty: &[u8]) -> Vysledok<Json> {
    if bajty.len() > NAJVIAC_BAJTOV {
        return Err(Chyba::Limit(format!("JSON má {} B, najviac {NAJVIAC_BAJTOV} B", bajty.len())));
    }
    let b = bajty.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bajty);
    if std::str::from_utf8(b).is_err() {
        return Err(Chyba::PoskodeneData("JSON nie je platné UTF-8 (RFC 8259 §8.1)".into()));
    }
    let mut c = Citac { b, p: 0, hodnot: 0 };
    let v = c.hodnota(0)?;
    c.medzery();
    if c.p != b.len() {
        return Err(chyba(c.p, "za hodnotou sú ďalšie znaky"));
    }
    Ok(v)
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// RFC 8259 §13 – príklady normy.
    #[test]
    fn priklady_rfc8259() {
        let v = rozober(
            br#"{
        "Image": {
            "Width":  800,
            "Height": 600,
            "Title":  "View from 15th Floor",
            "Thumbnail": {
                "Url":    "http://www.example.com/image/481989943",
                "Height": 125,
                "Width":  100
            },
            "Animated" : false,
            "IDs": [116, 943, 234, 38793]
          }
      }"#,
        )
        .unwrap();
        let i = v.kluc("Image").unwrap();
        assert_eq!(i.kluc("Width").and_then(Json::cele), Some(800));
        assert_eq!(i.kluc("Title").and_then(Json::text).as_deref(), Some("View from 15th Floor"));
        assert_eq!(
            i.kluc("Thumbnail").and_then(|t| t.kluc("Url")).and_then(Json::text).as_deref(),
            Some("http://www.example.com/image/481989943")
        );
        assert_eq!(i.kluc("Animated"), Some(&Json::Bool(false)));
        assert_eq!(i.kluc("IDs").map(|a| a.prvky().len()), Some(4));
        let a =
            rozober(br#"[{"precision": "zip", "Latitude": 37.7668, "Longitude": -122.3959, "Address": ""}]"#)
                .unwrap();
        assert_eq!(a.prvky()[0].kluc("Longitude"), Some(&Json::Cislo("-122.3959".into())));
        assert_eq!(rozober(b"\"Hello world!\"").unwrap(), Json::Text("Hello world!".into()));
        assert_eq!(rozober(b"42").unwrap(), Json::Cislo("42".into()));
        assert_eq!(rozober(b" true ").unwrap(), Json::Bool(true));
    }

    #[test]
    fn retazce_a_uniky() {
        // §7: „\u005C“, dvojica náhradných znakov pre U+1D11E, všetky dvojznakové úniky
        assert_eq!(rozober(br#""\u005C""#).unwrap(), Json::Text("\\".into()));
        assert_eq!(rozober(br#""\uD834\uDD1E""#).unwrap(), Json::Text("\u{1D11E}".into()));
        assert_eq!(rozober(br#""\"\\\/\b\f\n\r\t""#).unwrap(), Json::Text("\"\\/\u{8}\u{c}\n\r\t".into()));
        assert_eq!(rozober("\"Košice ľ\"".as_bytes()).unwrap(), Json::Text("Košice ľ".into()));
        assert_eq!(rozober(br#""\uD834x""#).unwrap(), Json::Text("\u{FFFD}x".into()));
        assert_eq!(rozober(br#""\uDD1E\uD834""#).unwrap(), Json::Text("\u{FFFD}\u{FFFD}".into()));
    }

    #[test]
    fn neplatne_texty() {
        for t in [
            &b""[..],
            b"01",
            b"1.",
            b"-",
            b".5",
            b"1e",
            b"+1",
            b"[1,]",
            b"{\"a\":1,}",
            b"{a:1}",
            b"\"a",
            b"\"\x01\"",
            b"tru",
            b"[1 2]",
            b"1 2",
            b"\"\\x\"",
            b"\"\\u12\"",
            b"NaN",
            b"{\"a\" 1}",
            b"\xff",
        ] {
            assert!(rozober(t).is_err(), "{:?}", String::from_utf8_lossy(t));
        }
        let hlboke = "[".repeat(NAJVACSIA_HLBKA + 2) + &"]".repeat(NAJVACSIA_HLBKA + 2);
        assert!(matches!(rozober(hlboke.as_bytes()), Err(Chyba::Limit(_))));
        assert!(rozober(b"\xEF\xBB\xBF{}").is_ok(), "BOM sa ignoruje (§8.1)");
    }

    #[test]
    fn prevody_pre_sluzby() {
        let v = rozober(br#"{"a":"12","b":12,"c":"1","d":0,"e":true,"f":"-5","g":"x","a":"13"}"#).unwrap();
        assert_eq!(v.kluc("a").and_then(Json::cele), Some(13), "posledný člen s rovnakým menom");
        assert_eq!(v.kluc("b").and_then(Json::cele), Some(12));
        assert_eq!(v.kluc("c").and_then(Json::logicka), Some(true));
        assert_eq!(v.kluc("d").and_then(Json::logicka), Some(false));
        assert_eq!(v.kluc("e").and_then(Json::logicka), Some(true));
        assert_eq!(v.kluc("f").and_then(Json::cele_so_znamienkom), Some(-5));
        assert_eq!(v.kluc("g").and_then(Json::cele), None);
        assert_eq!(rozober(br#"{"1":{"x":1},"2":{"x":2}}"#).unwrap().prvky().len(), 2);
        let v = rozober(br#"{"a":7.5,"b":"0.25","c":-1e2,"d":"x","e":true}"#).unwrap();
        assert_eq!(v.kluc("a").and_then(Json::desatinne), Some(7.5));
        assert_eq!(v.kluc("b").and_then(Json::desatinne), Some(0.25));
        assert_eq!(v.kluc("c").and_then(Json::desatinne), Some(-100.0));
        assert_eq!(v.kluc("d").and_then(Json::desatinne), None);
        assert_eq!(v.kluc("e").and_then(Json::desatinne), None);
    }

    #[test]
    fn zapis() {
        let v = Json::Objekt(vec![
            ("meno".into(), "Košice \"ľ\"\\\n\t\u{1}\u{1D11E}".into()),
            ("cislo".into(), Json::from(-5i64)),
            ("velke".into(), Json::from(u64::MAX)),
            ("zle".into(), Json::Cislo("01".into())),
            (
                "pole".into(),
                Json::Pole(vec![Json::Null, true.into(), Json::Cislo("1.5e-3".into()), 7u32.into()]),
            ),
            ("prazdne".into(), Json::Objekt(vec![])),
        ]);
        let t = v.zapis();
        assert_eq!(
            t,
            "{\"meno\":\"Košice \\\"ľ\\\"\\\\\\n\\t\\u0001\u{1D11E}\",\"cislo\":-5,\"velke\":18446744073709551615,\
             \"zle\":null,\"pole\":[null,true,1.5e-3,7],\"prazdne\":{}}"
        );
        // zápis a čítanie sú navzájom inverzné (okrem neplatného čísla → null)
        let spat = rozober(t.as_bytes()).unwrap();
        assert_eq!(spat.kluc("meno"), v.kluc("meno"));
        assert_eq!(spat.kluc("pole"), v.kluc("pole"));
        assert_eq!(spat.kluc("zle"), Some(&Json::Null));
        for z in 0u32..0x20 {
            let t = Json::Text(char::from_u32(z).unwrap().to_string()).zapis();
            assert_eq!(
                rozober(t.as_bytes()).unwrap(),
                Json::Text(char::from_u32(z).unwrap().to_string()),
                "{t}"
            );
        }
        assert_eq!(Json::Cislo(String::new()).zapis(), "null");
        assert_eq!(Json::Cislo("1 ".into()).zapis(), "null");
    }
}
