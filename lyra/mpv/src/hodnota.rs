//! **Hodnoty vlastností a uzly** – bezpečná strana typu `mpv_node`: formáty (`mpv_format`), kódy chýb
//! (`mpv_error`), prevody medzi formátmi podľa pravidiel klientskeho rozhrania (client.h: INT64 → DOUBLE áno,
//! DOUBLE → INT64 nie; reťazec z čísla, príznaku aj uzla) a zápis uzla ako JSON (reťazec vlastnosti typu uzol).

use std::ffi::CStr;
use std::fmt::Write as _;

/// Hodnota vlastnosti, voľby, argumentu alebo výsledku príkazu (obsah `mpv_node`).
#[derive(Debug, Clone, PartialEq)]
pub enum Hodnota {
    /// Bez hodnoty (`MPV_FORMAT_NONE`) – vlastnosť je, ale teraz nie je dostupná.
    Nic,
    Text(String),
    Priznak(bool),
    Cislo(i64),
    Desatinne(f64),
    Pole(Vec<Hodnota>),
    /// Mapa s kľúčmi v poradí vloženia (ako `MPV_FORMAT_NODE_MAP`).
    Mapa(Vec<(String, Hodnota)>),
    Bajty(Vec<u8>),
}

/// Formát údajov (`mpv_format`, client.h) – čísla sú súčasť rozhrania.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    Nic = 0,
    Text = 1,
    OsdText = 2,
    Priznak = 3,
    Cislo = 4,
    Desatinne = 5,
    Uzol = 6,
    PoleUzlov = 7,
    MapaUzlov = 8,
    Bajty = 9,
}

impl Format {
    pub fn z_cisla(c: i32) -> Option<Format> {
        Some(match c {
            0 => Format::Nic,
            1 => Format::Text,
            2 => Format::OsdText,
            3 => Format::Priznak,
            4 => Format::Cislo,
            5 => Format::Desatinne,
            6 => Format::Uzol,
            7 => Format::PoleUzlov,
            8 => Format::MapaUzlov,
            9 => Format::Bajty,
            _ => return None,
        })
    }
}

/// Kódy chýb (`mpv_error`, client.h) – čísla sú súčasť rozhrania.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Chyba {
    FrontaPlna = -1,
    Pamat = -2,
    Neinicializovane = -3,
    ZlyParameter = -4,
    VolbaNenajdena = -5,
    FormatVolby = -6,
    ChybaVolby = -7,
    VlastnostNenajdena = -8,
    FormatVlastnosti = -9,
    VlastnostNedostupna = -10,
    ChybaVlastnosti = -11,
    Prikaz = -12,
    NacitanieZlyhalo = -13,
    VystupZvuku = -14,
    VystupObrazu = -15,
    NieJeCoPrehrat = -16,
    NeznamyFormat = -17,
    Nepodporovane = -18,
    Neimplementovane = -19,
    Vseobecna = -20,
}

impl Chyba {
    pub fn kod(self) -> i32 {
        self as i32
    }
}

/// Text chyby pre `mpv_error_string` – vždy statický reťazec ukončený nulou, aj pre neznámy kód (media_kit ho
/// číta bez kontroly, inventár §7 bod 15).
pub fn popis_chyby(kod: i32) -> &'static CStr {
    match kod {
        0.. => c"bez chyby",
        -1 => c"front udalostí je plný",
        -2 => c"nedostatok pamäte",
        -3 => c"jadro nie je inicializované",
        -4 => c"neplatný parameter",
        -5 => c"voľba sa nenašla",
        -6 => c"nepodporovaný formát voľby",
        -7 => c"chyba pri nastavení voľby",
        -8 => c"vlastnosť sa nenašla",
        -9 => c"nepodporovaný formát vlastnosti",
        -10 => c"vlastnosť nie je dostupná",
        -11 => c"chyba pri prístupe k vlastnosti",
        -12 => c"chyba príkazu",
        -13 => c"načítanie zlyhalo",
        -14 => c"zvukový výstup sa nedal otvoriť",
        -15 => c"obrazový výstup sa nedal otvoriť",
        -16 => c"nebolo čo prehrať (zvuk ani obraz)",
        -17 => c"neznámy formát súboru",
        -18 => c"nepodporované",
        -19 => c"nie je implementované v LÝRE",
        -20 => c"všeobecná chyba",
        _ => c"neznáma chyba",
    }
}

/// Typ vlastnosti – podľa neho sa prevádza zapisovaná hodnota (STRING „yes“ do príznaku, „1.5“ do čísla …).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typ {
    Priznak,
    Cislo,
    Desatinne,
    Text,
    /// Ľubovoľný uzol (pole, mapa …).
    Uzol,
    /// Jedna z volieb (text).
    Volba(&'static [&'static str]),
    /// Jedna z volieb alebo celé číslo (vid, aid, sid, loop-file) – ukladá sa ako text.
    VolbaAleboCislo(&'static [&'static str]),
    /// Desatinné číslo alebo jedna z volieb („none“ pri start/end) – ukladá sa ako text.
    CasAleboVolba(&'static [&'static str]),
}

fn priznak_z_textu(t: &str) -> Option<bool> {
    match t.trim() {
        "yes" | "true" | "1" | "on" => Some(true),
        "no" | "false" | "0" | "off" => Some(false),
        _ => None,
    }
}

/// Desatinné číslo z textu (vždy s bodkou – nezávisle od jazyka systému, LC_NUMERIC, inventár §6).
pub fn cislo_z_textu(t: &str) -> Option<f64> {
    let t = t.trim();
    let x: f64 = t.parse().ok()?;
    x.is_finite().then_some(x)
}

impl Hodnota {
    /// Pomôcka na mapy: `Hodnota::mapa([("w", Hodnota::Cislo(1))])`.
    pub fn mapa<const N: usize>(polozky: [(&str, Hodnota); N]) -> Hodnota {
        Hodnota::Mapa(polozky.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }

    pub fn text(t: impl Into<String>) -> Hodnota {
        Hodnota::Text(t.into())
    }

    /// Položka mapy podľa kľúča.
    pub fn kluc(&self, k: &str) -> Option<&Hodnota> {
        match self {
            Hodnota::Mapa(m) => m.iter().find(|(x, _)| x == k).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn ako_text(&self) -> Option<&str> {
        match self {
            Hodnota::Text(t) => Some(t),
            _ => None,
        }
    }

    pub fn ako_priznak(&self) -> Option<bool> {
        match self {
            Hodnota::Priznak(b) => Some(*b),
            Hodnota::Text(t) => priznak_z_textu(t),
            _ => None,
        }
    }

    pub fn ako_desatinne(&self) -> Option<f64> {
        match self {
            Hodnota::Desatinne(x) => Some(*x),
            Hodnota::Cislo(n) => Some(*n as f64),
            Hodnota::Text(t) => cislo_z_textu(t),
            _ => None,
        }
    }

    pub fn ako_cislo(&self) -> Option<i64> {
        match self {
            Hodnota::Cislo(n) => Some(*n),
            Hodnota::Text(t) => t.trim().parse().ok(),
            Hodnota::Desatinne(x) if x.fract() == 0.0 && x.abs() < 9.0e15 => Some(*x as i64),
            _ => None,
        }
    }

    /// Reťazec vlastnosti ako v mpv (`mpv_get_property_string`): príznak „yes“/„no“, desatinné so 6 miestami,
    /// uzol ako JSON. `None` = bez hodnoty.
    pub fn na_text(&self) -> Option<String> {
        Some(match self {
            Hodnota::Nic => return None,
            Hodnota::Text(t) => t.clone(),
            Hodnota::Priznak(b) => if *b { "yes" } else { "no" }.to_string(),
            Hodnota::Cislo(n) => n.to_string(),
            Hodnota::Desatinne(x) => format!("{x:.6}"),
            Hodnota::Pole(_) | Hodnota::Mapa(_) | Hodnota::Bajty(_) => self.json(),
        })
    }

    /// Text na zobrazenie (OSD): časy ako „01:23:45“, percentá celým číslom, inak ako [`Hodnota::na_text`].
    pub fn na_osd(&self, meno: &str) -> Option<String> {
        let casove = matches!(
            meno,
            "time-pos" | "duration" | "time-remaining" | "playtime-remaining" | "demuxer-cache-time"
        );
        match self {
            Hodnota::Desatinne(x) if casove => {
                let s = x.max(0.0).round() as i64;
                Some(format!("{:02}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60))
            }
            Hodnota::Desatinne(x) if meno == "percent-pos" => Some(format!("{}", x.round() as i64)),
            _ => self.na_text(),
        }
    }

    /// Prevod pre čítanie v žiadanom formáte (client.h: INT64 sa dá čítať ako DOUBLE, opačne nie; reťazec z
    /// čohokoľvek; uzol je pôvodná hodnota). Výsledok má presne variant formátu.
    pub fn do_formatu(&self, f: Format) -> Result<Hodnota, Chyba> {
        if *self == Hodnota::Nic && f != Format::Nic {
            return Err(Chyba::VlastnostNedostupna);
        }
        match f {
            Format::Nic => Ok(Hodnota::Nic),
            Format::Text => Ok(Hodnota::Text(self.na_text().unwrap_or_default())),
            Format::OsdText => Ok(Hodnota::Text(self.na_text().unwrap_or_default())),
            Format::Priznak => match self {
                Hodnota::Priznak(b) => Ok(Hodnota::Priznak(*b)),
                _ => Err(Chyba::FormatVlastnosti),
            },
            Format::Cislo => match self {
                Hodnota::Cislo(n) => Ok(Hodnota::Cislo(*n)),
                _ => Err(Chyba::FormatVlastnosti),
            },
            Format::Desatinne => match self {
                Hodnota::Desatinne(x) => Ok(Hodnota::Desatinne(*x)),
                Hodnota::Cislo(n) => Ok(Hodnota::Desatinne(*n as f64)),
                _ => Err(Chyba::FormatVlastnosti),
            },
            Format::Uzol => Ok(self.clone()),
            Format::PoleUzlov | Format::MapaUzlov | Format::Bajty => Err(Chyba::FormatVlastnosti),
        }
    }

    /// Zapisovaná hodnota podľa typu vlastnosti; chyba = zlý formát alebo hodnota mimo volieb.
    pub fn podla_typu(self, typ: Typ) -> Result<Hodnota, Chyba> {
        let zly = Chyba::FormatVlastnosti;
        match typ {
            Typ::Uzol => Ok(self),
            Typ::Text => match self {
                Hodnota::Text(_) => Ok(self),
                Hodnota::Nic => Ok(Hodnota::Text(String::new())),
                ine => ine.na_text().map(Hodnota::Text).ok_or(zly),
            },
            Typ::Priznak => match self {
                Hodnota::Priznak(_) => Ok(self),
                Hodnota::Text(t) => priznak_z_textu(&t).map(Hodnota::Priznak).ok_or(Chyba::ChybaVlastnosti),
                Hodnota::Cislo(0) => Ok(Hodnota::Priznak(false)),
                Hodnota::Cislo(1) => Ok(Hodnota::Priznak(true)),
                _ => Err(zly),
            },
            Typ::Cislo => match &self {
                Hodnota::Priznak(_)
                | Hodnota::Pole(_)
                | Hodnota::Mapa(_)
                | Hodnota::Bajty(_)
                | Hodnota::Nic => Err(zly),
                _ => self.ako_cislo().map(Hodnota::Cislo).ok_or(Chyba::ChybaVlastnosti),
            },
            Typ::Desatinne => match &self {
                Hodnota::Priznak(_)
                | Hodnota::Pole(_)
                | Hodnota::Mapa(_)
                | Hodnota::Bajty(_)
                | Hodnota::Nic => Err(zly),
                _ => self.ako_desatinne().map(Hodnota::Desatinne).ok_or(Chyba::ChybaVlastnosti),
            },
            Typ::Volba(volby) => {
                let t = match self {
                    Hodnota::Text(t) => t,
                    Hodnota::Priznak(b) => if b { "yes" } else { "no" }.to_string(),
                    _ => return Err(zly),
                };
                let t = t.trim().to_string();
                if volby.contains(&t.as_str()) { Ok(Hodnota::Text(t)) } else { Err(Chyba::ChybaVlastnosti) }
            }
            Typ::VolbaAleboCislo(volby) => {
                let t = match self {
                    Hodnota::Text(t) => t.trim().to_string(),
                    Hodnota::Cislo(n) => n.to_string(),
                    Hodnota::Priznak(true) => volby.first().copied().unwrap_or("yes").to_string(),
                    Hodnota::Priznak(false) => "no".to_string(),
                    _ => return Err(zly),
                };
                if volby.contains(&t.as_str()) || t.parse::<i64>().is_ok() {
                    Ok(Hodnota::Text(t))
                } else {
                    Err(Chyba::ChybaVlastnosti)
                }
            }
            Typ::CasAleboVolba(volby) => {
                let t = match self {
                    Hodnota::Text(t) => t.trim().to_string(),
                    Hodnota::Cislo(n) => n.to_string(),
                    Hodnota::Desatinne(x) => format!("{x}"),
                    _ => return Err(zly),
                };
                // čas aj v tvare „+10“, „-5“, „25%“ (mpv: start/end); stačí, že sa dá prečítať
                let cas = t.strip_suffix('%').unwrap_or(&t);
                if volby.contains(&t.as_str()) || cislo_z_textu(cas).is_some() || cas_z_textu(cas).is_some() {
                    Ok(Hodnota::Text(t))
                } else {
                    Err(Chyba::ChybaVlastnosti)
                }
            }
        }
    }

    /// JSON (RFC 8259) – reťazec vlastnosti typu uzol, ako mpv (`track-list` cez `mpv_get_property_string`).
    pub fn json(&self) -> String {
        let mut s = String::new();
        self.json_do(&mut s);
        s
    }

    fn json_do(&self, s: &mut String) {
        match self {
            Hodnota::Nic => s.push_str("null"),
            Hodnota::Priznak(b) => s.push_str(if *b { "true" } else { "false" }),
            Hodnota::Cislo(n) => {
                let _ = write!(s, "{n}");
            }
            Hodnota::Desatinne(x) => {
                if x.is_finite() {
                    let _ = write!(s, "{x:.6}");
                } else {
                    s.push_str("null");
                }
            }
            Hodnota::Text(t) => json_text(t, s),
            Hodnota::Bajty(b) => {
                // bajty nemajú JSON – dĺžka ako číslo (mpv ich v reťazci nezobrazuje)
                let _ = write!(s, "{}", b.len());
            }
            Hodnota::Pole(p) => {
                s.push('[');
                for (i, v) in p.iter().enumerate() {
                    if i > 0 {
                        s.push(',');
                    }
                    v.json_do(s);
                }
                s.push(']');
            }
            Hodnota::Mapa(m) => {
                s.push('{');
                for (i, (k, v)) in m.iter().enumerate() {
                    if i > 0 {
                        s.push(',');
                    }
                    json_text(k, s);
                    s.push(':');
                    v.json_do(s);
                }
                s.push('}');
            }
        }
    }
}

fn json_text(t: &str, s: &mut String) {
    s.push('"');
    for z in t.chars() {
        match z {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"),
            '\t' => s.push_str("\\t"),
            z if (z as u32) < 0x20 => {
                let _ = write!(s, "\\u{:04x}", z as u32);
            }
            z => s.push(z),
        }
    }
    s.push('"');
}

/// Čas v tvare „hh:mm:ss.sss“, „mm:ss“ alebo sekundy – sekundy (mpv: argument `seek`, voľby start/end).
pub fn cas_z_textu(t: &str) -> Option<f64> {
    let t = t.trim();
    let (znamienko, t) = match t.strip_prefix('-') {
        Some(z) => (-1.0, z),
        None => (1.0, t.strip_prefix('+').unwrap_or(t)),
    };
    let mut s = 0.0;
    let casti: Vec<&str> = t.split(':').collect();
    if casti.is_empty() || casti.len() > 3 {
        return None;
    }
    for (i, c) in casti.iter().enumerate() {
        let x = cislo_z_textu(c)?;
        if x < 0.0 || (i + 1 < casti.len() && x.fract() != 0.0) {
            return None;
        }
        s = s * 60.0 + x;
    }
    Some(znamienko * s)
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn prevody_formatov_ako_client_h() {
        assert_eq!(Hodnota::Cislo(3).do_formatu(Format::Desatinne), Ok(Hodnota::Desatinne(3.0)));
        assert_eq!(Hodnota::Desatinne(3.0).do_formatu(Format::Cislo), Err(Chyba::FormatVlastnosti));
        assert_eq!(Hodnota::Priznak(true).do_formatu(Format::Text), Ok(Hodnota::text("yes")));
        assert_eq!(Hodnota::Desatinne(1.5).do_formatu(Format::Text), Ok(Hodnota::text("1.500000")));
        assert_eq!(Hodnota::Nic.do_formatu(Format::Desatinne), Err(Chyba::VlastnostNedostupna));
        assert_eq!(Hodnota::Nic.do_formatu(Format::Nic), Ok(Hodnota::Nic));
        let m = Hodnota::mapa([("w", Hodnota::Cislo(2)), ("t", Hodnota::text("a\"b"))]);
        assert_eq!(m.do_formatu(Format::Text), Ok(Hodnota::text(r#"{"w":2,"t":"a\"b"}"#)));
        assert_eq!(Hodnota::Desatinne(83.4).na_osd("time-pos").as_deref(), Some("00:01:23"));
    }

    #[test]
    fn zapis_podla_typu() {
        assert_eq!(Hodnota::text("yes").podla_typu(Typ::Priznak), Ok(Hodnota::Priznak(true)));
        assert_eq!(Hodnota::text("ano").podla_typu(Typ::Priznak), Err(Chyba::ChybaVlastnosti));
        assert_eq!(Hodnota::text("0.25").podla_typu(Typ::Desatinne), Ok(Hodnota::Desatinne(0.25)));
        assert_eq!(Hodnota::Cislo(7).podla_typu(Typ::Desatinne), Ok(Hodnota::Desatinne(7.0)));
        assert_eq!(Hodnota::text("33554432").podla_typu(Typ::Cislo), Ok(Hodnota::Cislo(33_554_432)));
        let vid = Typ::VolbaAleboCislo(&["auto", "no"]);
        assert_eq!(Hodnota::text("2").podla_typu(vid), Ok(Hodnota::text("2")));
        assert_eq!(Hodnota::Cislo(1).podla_typu(vid), Ok(Hodnota::text("1")));
        assert_eq!(Hodnota::text("x").podla_typu(vid), Err(Chyba::ChybaVlastnosti));
        let start = Typ::CasAleboVolba(&["none"]);
        assert_eq!(Hodnota::text("12.500").podla_typu(start), Ok(Hodnota::text("12.500")));
        assert_eq!(Hodnota::text("none").podla_typu(start), Ok(Hodnota::text("none")));
        assert!(Hodnota::text("zle").podla_typu(start).is_err());
    }

    #[test]
    fn casy_a_chyby() {
        assert_eq!(cas_z_textu("1:02:03.5"), Some(3723.5));
        assert_eq!(cas_z_textu("-10"), Some(-10.0));
        assert_eq!(cas_z_textu("0.0000"), Some(0.0));
        assert_eq!(cas_z_textu("1:x"), None);
        assert_eq!(popis_chyby(-8).to_str().unwrap(), "vlastnosť sa nenašla");
        assert_eq!(popis_chyby(-999).to_str().unwrap(), "neznáma chyba");
        assert_eq!(popis_chyby(5).to_str().unwrap(), "bez chyby");
        assert_eq!(Format::z_cisla(6), Some(Format::Uzol));
        assert_eq!(Format::z_cisla(10), None);
    }
}
