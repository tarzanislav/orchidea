// SPDX-License-Identifier: Apache-2.0
//! **Vydania na GitHube**: len požiadavky GET, bez prihlásenia a bez údajov o počítači či používateľovi. Spojenie je
//! šifrované, ale dôvera na ňom nestojí – o tom, čo sa smie použiť, rozhodujú podpisy.

use orchidea_siet::http::{self, Url};
use orchidea_siet::x509::Overenie;
use sklenik_korene::kanal;
use std::io::Read;
use std::time::Duration;

/// Telo súboru od bajtu `od`.
pub struct Cast {
    pub od: u64,
    pub telo: Box<dyn Read>,
}

impl std::fmt::Debug for Cast {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Cast(od {})", self.od)
    }
}

/// Odkiaľ sa berú vydania (skúšky majú vlastné).
pub trait Zdroj: Send + Sync {
    /// Malý súbor vydania celý, najviac `najviac` bajtov; `None` = také vydanie nie je.
    fn maly(&self, znacka: &str, subor: &str, najviac: usize) -> Result<Option<Vec<u8>>, String>;
    /// Veľký súbor od bajtu `od`; server smie začať aj od nuly.
    fn velky(&self, znacka: &str, subor: &str, od: u64) -> Result<Cast, String>;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Github;

#[cfg(not(feature = "skusobne"))]
fn zaklad() -> String {
    kanal::VYDANIA.into()
}

/// Skúšobná zostava číta vydania len z tohto počítača. Text v mene premennej zároveň označuje program, ktorý sa nesmie
/// vydať.
#[cfg(feature = "skusobne")]
fn zaklad() -> String {
    let p = std::env::var(sklenik_korene::vydanie_windows::ZNAK_SKUSOBNEJ_ZOSTAVY).unwrap_or_default();
    if p.starts_with("http://127.0.0.1:") { p } else { format!("{}/skusobna-zostava", kanal::VYDANIA) }
}

fn ziskaj(adresa: &str, od: u64) -> Result<http::Odpoved<std::io::BufReader<http::Prud>>, String> {
    let overenie = Overenie::mozilla(crate::teraz() as i64).0;
    let n = http::Nastavenie {
        cakanie: Duration::from_secs(15),
        necinnost: Duration::from_secs(30),
        overenie: Some(&overenie),
        ..http::Nastavenie::default()
    };
    let rozsah = format!("bytes={od}-");
    let polia = [("Range", rozsah.as_str())];
    let mut preloz = |m: &str| http::preloz_systemom(m).map_err(http::Chyba::Spojenie);
    let mut url = Url::rozober(adresa).map_err(|_| "neplatná adresa")?;
    for _ in 0..=http::NAJVIAC_PRESMEROVANI {
        if !url.zabezpecene && !cfg!(feature = "skusobne") {
            return Err("nezabezpečené spojenie".into());
        }
        let o = http::ziadaj_raz(&url, if od > 0 { &polia } else { &[] }, &mut preloz, &n)
            .map_err(|_| "server vydaní neodpovedá")?;
        match (o.hlavicka.stav, o.hlavicka.pole("location")) {
            (301 | 302 | 303 | 307 | 308, Some(kam)) => {
                url = url.spoj(kam).map_err(|_| "neplatné presmerovanie")?;
            }
            _ => return Ok(o),
        }
    }
    Err("priveľa presmerovaní".into())
}

/// Začiatok rozsahu z `Content-Range: bytes 100-199/200`.
fn zaciatok(pole: Option<&str>) -> Option<u64> {
    pole?.trim().strip_prefix("bytes ")?.split_once('-')?.0.parse().ok()
}

impl Zdroj for Github {
    fn maly(&self, znacka: &str, subor: &str, najviac: usize) -> Result<Option<Vec<u8>>, String> {
        let mut o = ziskaj(&format!("{}/{znacka}/{subor}", zaklad()), 0)?;
        match o.hlavicka.stav {
            200 => o.telo.cele(najviac).map(Some).map_err(|_| "spojenie prerušené".into()),
            404 => Ok(None),
            s => Err(format!("server vydaní odpovedal {s}")),
        }
    }

    fn velky(&self, znacka: &str, subor: &str, od: u64) -> Result<Cast, String> {
        let o = ziskaj(&format!("{}/{znacka}/{subor}", zaklad()), od)?;
        let od = match o.hlavicka.stav {
            200 => 0,
            206 if zaciatok(o.hlavicka.pole("content-range")) == Some(od) => od,
            s => return Err(format!("server vydaní odpovedal {s}")),
        };
        Ok(Cast { od, telo: Box::new(o.telo) })
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn rozsah() {
        assert_eq!(zaciatok(Some("bytes 100-199/200")), Some(100));
        for zle in [None, Some("bytes */200"), Some("100-199/200"), Some("")] {
            assert_eq!(zaciatok(zle), None);
        }
    }
}
