//! **Značky titulu** (H479) – vlastné značky Matroska `Tags` (RFC 9559 §5.1.8 a zoznam značiek Matroska
//! „Matroska Media Container Tag Specifications“), ktoré pomôžu serveru médií a prehrávaču spoznať titul.
//!
//! Zo zdroja sa **nepreberá nič** (zapisovač píše súbor nanovo – cudzie `Tags`, štatistiky nástrojov `BPS`,
//! `DURATION`, `NUMBER_OF_FRAMES`, `_STATISTICS_*`, `ENCODER` ani prílohy sa do výstupu nedostanú); zapíšu sa len
//! tieto značky, ak sú známe:
//! - úroveň 50 (`TargetTypeValue` 50 – film alebo diel): `TITLE`, `DATE_RELEASED` (rok), `TMDB` (`movie/603`,
//!   `tv/1399`), `IMDB` (`tt…`), pri dieli `PART_NUMBER` (číslo dielu), pri archíve TV `DATE_RECORDED` (začiatok
//!   relácie v UTC), `CONTENT_TYPE` „TV“ a `DISTRIBUTED_BY` (stanica – súkromný súbor vlastníka; meno
//!   poskytovateľa nikdy),
//! - seriál: úroveň 70 (`COLLECTION`) `TITLE` = názov seriálu, úroveň 60 (`SEASON`) `PART_NUMBER` = číslo série,
//! - H480: pôvodný názov ako vnorená značka `ORIGINAL` → `TITLE` (zoznam značiek Matroska: `ORIGINAL` nesie
//!   vnorené značky o pôvodnom diele), keď sa líši od `TITLE` – pri seriáli na úrovni 70, inak na úrovni 50.
//!
//! Žiadne štatistiky (`BPS`, `DURATION`, `NUMBER_OF_*`) ani `ENCODER` – stačí `WritingApp` v `Info`.

use crate::ebml;
use orchidea_pomocky::datum::datum_z_dni;

// ID prvkov Tags (RFC 9559 §5.1.8)
pub const TAG: u32 = 0x7373;
pub const TARGETS: u32 = 0x63C0;
pub const TARGET_TYPE_VALUE: u32 = 0x68CA;
pub const TARGET_TYPE: u32 = 0x63CA;
pub const SIMPLE_TAG: u32 = 0x67C8;
pub const TAG_NAME: u32 = 0x45A3;
pub const TAG_LANGUAGE: u32 = 0x447A;
pub const TAG_DEFAULT: u32 = 0x4484;
pub const TAG_STRING: u32 = 0x4487;

/// Jedna úroveň značiek: (`TargetTypeValue`, `TargetType`, [(meno, hodnota)]).
pub type UrovenZnaciek = (u64, &'static str, Vec<(&'static str, String)>);

/// Značky titulu, ktoré zapíšeme sami.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ZnackyTitulu {
    /// názov filmu, dielu alebo relácie
    pub nazov: Option<String>,
    /// rok vydania (`DATE_RELEASED`)
    pub rok: Option<u32>,
    /// TMDB v tvare `movie/603` alebo `tv/1399` (holé číslo pri filme = `movie/…`)
    pub tmdb: Option<String>,
    /// IMDB `tt0133093`
    pub imdb: Option<String>,
    /// názov seriálu (úroveň 70)
    pub serial: Option<String>,
    /// číslo série (úroveň 60) a dielu (úroveň 50)
    pub seria: Option<u32>,
    pub diel: Option<u32>,
    /// archív TV: začiatok relácie (sekundy od 1970, UTC) – `DATE_RECORDED`, `CONTENT_TYPE` „TV“
    pub nahrate_unix_s: Option<i64>,
    /// archív TV: meno stanice (`DISTRIBUTED_BY`)
    pub stanica: Option<String>,
    /// H480: pôvodný názov filmu alebo seriálu (`ORIGINAL/TITLE`, len keď sa líši od `TITLE`)
    pub povodny_nazov: Option<String>,
}

/// Meno vnorenej značky pôvodného názvu (`ORIGINAL` s vnorenou `TITLE`).
pub const POVODNY_NAZOV: &str = "ORIGINAL/TITLE";

impl ZnackyTitulu {
    /// Nič na zápis.
    pub fn prazdne(&self) -> bool {
        self.vsetky().is_empty()
    }

    /// Dvojice (úroveň, [(meno, hodnota)]) v poradí 70, 60, 50.
    pub fn vsetky(&self) -> Vec<UrovenZnaciek> {
        let ciste =
            |s: &Option<String>| s.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
        let mut v = Vec::new();
        let povodny = ciste(&self.povodny_nazov);
        let iny =
            |nazov: &Option<String>| povodny.clone().filter(|p| ciste(nazov).as_deref() != Some(p.as_str()));
        if let Some(s) = ciste(&self.serial) {
            let mut z = vec![("TITLE", s)];
            if let Some(p) = iny(&self.serial) {
                z.push((POVODNY_NAZOV, p));
            }
            v.push((70, "COLLECTION", z));
        }
        if self.serial.is_some()
            && let Some(n) = self.seria
        {
            v.push((60, "SEASON", vec![("PART_NUMBER", n.to_string())]));
        }
        let mut p: Vec<(&'static str, String)> = Vec::new();
        if let Some(n) = ciste(&self.nazov) {
            p.push(("TITLE", n));
        }
        if self.serial.is_none()
            && let Some(o) = iny(&self.nazov)
        {
            p.push((POVODNY_NAZOV, o));
        }
        if let Some(n) = self.diel {
            p.push(("PART_NUMBER", n.to_string()));
        }
        if let Some(r) = self.rok.filter(|r| (1870..=2200).contains(r)) {
            p.push(("DATE_RELEASED", r.to_string()));
        }
        if let Some(t) = self.nahrate_unix_s {
            p.push(("DATE_RECORDED", datum_utc(t)));
            p.push(("CONTENT_TYPE", "TV".into()));
        }
        if let Some(s) = ciste(&self.stanica) {
            p.push(("DISTRIBUTED_BY", s));
        }
        if let Some(t) = ciste(&self.tmdb) {
            let t = if t.bytes().all(|b| b.is_ascii_digit()) {
                let druh = if self.serial.is_some() { "tv" } else { "movie" };
                format!("{druh}/{t}")
            } else {
                t
            };
            p.push(("TMDB", t));
        }
        if let Some(i) = ciste(&self.imdb).filter(|i| i.starts_with("tt")) {
            p.push(("IMDB", i));
        }
        if !p.is_empty() {
            let druh = if self.serial.is_some() { "EPISODE" } else { "MOVIE" };
            v.push((50, druh, p));
        }
        v
    }

    /// Prvok `Tags` (celý, s hlavičkou); prázdne značky = prázdny vektor.
    pub fn ebml(&self) -> Vec<u8> {
        let vsetky = self.vsetky();
        if vsetky.is_empty() {
            return Vec::new();
        }
        let mut obsah = Vec::new();
        for (uroven, druh, polozky) in vsetky {
            ebml::hlavny(&mut obsah, TAG, |t| {
                ebml::hlavny(t, TARGETS, |c| {
                    ebml::uint(c, TARGET_TYPE_VALUE, uroven);
                    ebml::retazec(c, TARGET_TYPE, druh);
                });
                for (meno, hodnota) in polozky {
                    ebml::hlavny(t, SIMPLE_TAG, |s| match meno.split_once('/') {
                        // vnorená značka (RFC 9559 §5.1.8.1.2.1: SimpleTag môže obsahovať SimpleTag)
                        Some((vonkajsia, vnutorna)) => {
                            ebml::utf8(s, TAG_NAME, vonkajsia);
                            ebml::retazec(s, TAG_LANGUAGE, "und");
                            ebml::uint(s, TAG_DEFAULT, 1);
                            ebml::hlavny(s, SIMPLE_TAG, |x| jednoducha(x, vnutorna, &hodnota));
                        }
                        None => jednoducha(s, meno, &hodnota),
                    });
                }
            });
        }
        let mut b = Vec::new();
        ebml::prvok(&mut b, crate::id::TAGS, &obsah);
        b
    }
}

/// Obsah jednej `SimpleTag`: meno, jazyk `und`, predvolená, hodnota.
fn jednoducha(s: &mut Vec<u8>, meno: &str, hodnota: &str) {
    ebml::utf8(s, TAG_NAME, meno);
    ebml::retazec(s, TAG_LANGUAGE, "und");
    ebml::uint(s, TAG_DEFAULT, 1);
    ebml::utf8(s, TAG_STRING, hodnota);
}

/// Dátum a čas UTC v tvare značiek Matroska `YYYY-MM-DD hh:mm:ss`.
pub fn datum_utc(t: i64) -> String {
    let (r, m, d) = datum_z_dni(t.div_euclid(86_400));
    let s = t.rem_euclid(86_400);
    format!("{r:04}-{m:02}-{d:02} {:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn film_serial_archiv() {
        let f = ZnackyTitulu {
            nazov: Some("Film".into()),
            rok: Some(1999),
            tmdb: Some("603".into()),
            ..Default::default()
        };
        let v = f.vsetky();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].0, 50);
        assert!(v[0].2.contains(&("TMDB", "movie/603".into())));
        let s = ZnackyTitulu {
            nazov: Some("Diel".into()),
            serial: Some("Seriál".into()),
            seria: Some(2),
            diel: Some(5),
            ..Default::default()
        };
        let v = s.vsetky();
        assert_eq!(v.iter().map(|x| x.0).collect::<Vec<_>>(), [70, 60, 50]);
        assert!(v[2].2.contains(&("PART_NUMBER", "5".into())));
        let a = ZnackyTitulu { nahrate_unix_s: Some(86_400 + 3661), ..Default::default() };
        assert!(a.vsetky()[0].2.contains(&("DATE_RECORDED", "1970-01-02 01:01:01".into())));
        assert!(ZnackyTitulu::default().prazdne());
        // H480: pôvodný názov len keď sa líši od TITLE, vnorený pod ORIGINAL
        let o = ZnackyTitulu {
            nazov: Some("Vymyslený film".into()),
            povodny_nazov: Some("Invented Film".into()),
            ..Default::default()
        };
        assert!(o.vsetky()[0].2.contains(&(POVODNY_NAZOV, "Invented Film".into())));
        let b = o.ebml();
        assert!(b.windows(8).any(|w| w == b"ORIGINAL") && b.windows(13).any(|w| w == b"Invented Film"));
        let rovnaky = ZnackyTitulu { povodny_nazov: Some("Vymyslený film".into()), ..o };
        assert!(!rovnaky.vsetky()[0].2.iter().any(|x| x.0 == POVODNY_NAZOV));
        assert!(ZnackyTitulu::default().ebml().is_empty());
    }
}
