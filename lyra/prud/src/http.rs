//! **Otvárač požiadaviek HTTP** pre [`crate::rozsah::ZdrojRozsahu`]: vlastné HTTP/1.1 a pri `https://` TLS 1.3 s
//! overením servera (`orchidea-siet`). Každá požiadavka je jedno spojenie (súvislé čítanie ho drží celé – nová
//! požiadavka len pri skoku), presmerovania 301, 302, 303, 307 a 308 sa nasledujú (najviac 5).
//!
//! Adresa (pri S3 podpísaná, s menom servera) sa nikde nevypíše – `Debug` ukazuje len, či je spojenie
//! zabezpečené.

use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use orchidea_jadro::{Chyba, Vysledok};
use orchidea_siet::http::{self, Url};
use orchidea_siet::tls::Overovac;

use crate::rozsah::{OdpovedRozsahu, Otvarac, rozober_rozsah};

/// Preklad mena servera na adresy (systém alebo vlastné DNS správcu systému).
pub type Prekladac = Box<dyn FnMut(&str) -> Result<Vec<IpAddr>, http::Chyba> + Send>;

/// Najviac nasledovaných presmerovaní.
const NAJVIAC_PRESMEROVANI: usize = 5;

/// Požiadavky `GET` s poľom `Range` na jednu adresu.
pub struct OtvaracHttp {
    url: Url,
    hlavicky: Vec<(String, String)>,
    /// najdlhšie čakanie na spojenie (TCP, výmena TLS)
    pub cakanie: Duration,
    /// najdlhšia nečinnosť pri čítaní (žiadny bajt)
    pub necinnost: Duration,
    overenie: Option<Arc<dyn Overovac + Send + Sync>>,
    preloz: Mutex<Prekladac>,
}

impl std::fmt::Debug for OtvaracHttp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "OtvaracHttp({}, {} polí, spojenie {:?}, nečinnosť {:?})",
            if self.url.zabezpecene { "https" } else { "http" },
            self.hlavicky.len(),
            self.cakanie,
            self.necinnost
        )
    }
}

/// Chyba siete bez adresy a mena servera (podpísaná adresa S3 nesmie do záznamov ani do zberača).
fn chyba_siete(e: http::Chyba) -> Chyba {
    let t = match e {
        http::Chyba::ZlaAdresa(_) => "neplatná adresa".to_string(),
        http::Chyba::Zabezpecene(_) => "zabezpečené spojenie (HTTPS) sa nesmie znížiť ani obísť".to_string(),
        http::Chyba::Preklad(_) => "preklad mena servera zlyhal".to_string(),
        http::Chyba::Tls(orchidea_siet::tls::Chyba::Overenie(_)) => {
            "server sa neoveril (certifikát)".to_string()
        }
        e => e.to_string(),
    };
    Chyba::VstupVystup(format!("sieť: {t}"))
}

impl OtvaracHttp {
    /// `overenie` – overenie servera pre `https://` (`orchidea_siet::x509::Overenie::mozilla` s časom zo siete
    /// alebo vlastná autorita domácej siete); `None` = len `http://` (`https://` skončí chybou, nikdy sa nepošle
    /// bez overenia).
    pub fn novy(adresa: &str, overenie: Option<Arc<dyn Overovac + Send + Sync>>) -> Vysledok<OtvaracHttp> {
        let url = Url::rozober(adresa.trim()).map_err(chyba_siete)?;
        Ok(OtvaracHttp {
            url,
            hlavicky: Vec::new(),
            cakanie: Duration::from_secs(10),
            necinnost: Duration::from_secs(20),
            overenie,
            preloz: Mutex::new(Box::new(|m: &str| http::preloz_systemom(m).map_err(http::Chyba::Spojenie))),
        })
    }

    /// Ďalšie polia hlavičky (napr. `User-Agent`, voľby prehrávača `http-header-fields`).
    pub fn s_hlavickami(mut self, hlavicky: Vec<(String, String)>) -> OtvaracHttp {
        self.hlavicky = hlavicky;
        self
    }

    /// Iný prekladač mien.
    pub fn s_prekladom(self, preloz: Prekladac) -> OtvaracHttp {
        OtvaracHttp { preloz: Mutex::new(preloz), ..self }
    }
}

/// Silná značka verzie z poľa `ETag` (slabú `W/"…"` nemožno použiť v `If-Range`, RFC 9110 §13.1.5).
fn silna_znacka(h: &http::Hlavicka) -> Option<String> {
    let z = h.pole("etag")?.trim();
    (z.starts_with('"') && z.len() >= 2 && z.ends_with('"')).then(|| z.to_string())
}

impl Otvarac for OtvaracHttp {
    fn otvor(&self, od: u64, znacka: Option<&str>) -> Vysledok<OdpovedRozsahu> {
        let rozsah = format!("bytes={od}-");
        let mut polia: Vec<(&str, &str)> =
            self.hlavicky.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        polia.push(("Range", &rozsah));
        if let Some(z) = znacka {
            polia.push(("If-Range", z));
        }
        let n = http::Nastavenie {
            cakanie: self.cakanie,
            necinnost: self.necinnost,
            presmerovani: 0,
            overenie: self.overenie.as_deref().map(|o| o as &dyn Overovac),
        };
        let mut url = self.url.clone();
        for _ in 0..=NAJVIAC_PRESMEROVANI {
            let spojenie = {
                let mut p = self.preloz.lock().unwrap_or_else(|e| e.into_inner());
                http::otvor(&url, &mut **p, &n).map_err(chyba_siete)?
            };
            let o = http::ziadaj(spojenie, &url, &polia).map_err(chyba_siete)?;
            let h = &o.hlavicka;
            if matches!(h.stav, 301 | 302 | 303 | 307 | 308)
                && let Some(kam) = h.pole("location")
            {
                url = url.spoj(kam).map_err(chyba_siete)?;
                continue;
            }
            return Ok(OdpovedRozsahu {
                stav: h.stav,
                rozsah: h.pole("content-range").and_then(rozober_rozsah),
                dlzka_tela: h.pole("content-length").and_then(|d| d.trim().parse().ok()),
                znacka: silna_znacka(h),
                telo: Box::new(o.telo),
            });
        }
        Err(Chyba::VstupVystup("sieť: príliš veľa presmerovaní".into()))
    }
}
