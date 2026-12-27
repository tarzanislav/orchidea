//! Detail titulu doplnku s výberom série a dielu (`claude/lyra-doplnky.md`, časť 4 – C; žiadosť A 7454126555):
//! názov, údaje (roky · dĺžka · žánre · hodnotenie – texty od doplnku), popis, réžia, obsadenie a plagát. Film má
//! tlačidlo **Prehrať** (→ zoznam prúdov titulu), seriál **série ako záložky** a **zoznam dielov** (OK na diele →
//! prúdy dielu). Diely bez čísla série sú na konci v záložke „Špeciály“, a keď nemá sériu žiadny, v záložke
//! „Diely“.
//!
//! Kreslí a ovláda sa ako detail IPTV (`tv::iptv::DetailVod`) – rovnaký vzhľad a skúšky; tu sú len údaje v tvare
//! podrobností doplnku (Meta), bez prepočtu u hostiteľa. Adresu ani identifikátor doplnku obrazovka nedostane –
//! diel je len jeho id (podľa neho hostiteľ pýta prúdy). Texty od doplnku sú bez riadiacich znakov.

use super::prudy::ocisti;
use crate::iptv::detail::Udaj;
use crate::iptv::{DetailVod, DielVod, PrikazDetailuVod, UdajeDetailuVod, UdalostDetailuVod, ZonaDetailuVod};
use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::s3::Plagat;
use crate::udalosti::Kluc;
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::StupnicaTv;

/// Diel (z `lyra_doplnky::Video`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DielDoplnku {
    /// identifikátor dielu – podľa neho hostiteľ pýta prúdy
    pub id: String,
    /// `season`
    pub seria: Option<u32>,
    /// `episode`
    pub epizoda: Option<u32>,
    /// `title`
    pub nazov: String,
}

/// Údaje detailu (z `lyra_doplnky::Meta` – bez adries plagátu a pozadia).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UdajeDetailuDoplnku {
    pub nazov: String,
    /// `releaseInfo` (napr. „2008–2013“)
    pub roky: Option<String>,
    /// `runtime` – text od doplnku (napr. „120 min“)
    pub dlzka: Option<String>,
    pub zanre: Vec<String>,
    /// `imdbRating` – číslo 0–10 sa napíše „7,8/10“ podľa jazyka, iný text tak, ako je
    pub hodnotenie: Option<String>,
    pub popis: Option<String>,
    pub reziseri: Vec<String>,
    pub obsadenie: Vec<String>,
    /// doplnok má plagát (obrazovka si ho vypýta raz – `potrebny_plagat`)
    pub plagat: bool,
    /// diely; prázdne = film (aj titul s predvoleným videom – prúdy žiada hostiteľ podľa neho)
    pub diely: Vec<DielDoplnku>,
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostDetailuDoplnku {
    Kluc(Kluc),
    Plagat(Plagat),
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrikazDetailuDoplnku {
    /// zoznam prúdov titulu (film)
    Prudy,
    /// zoznam prúdov dielu (id dielu)
    PrudyDielu(String),
    Zavriet,
}

/// Odozva obrazovky.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OdozvaDetailuDoplnku {
    pub prikaz: Option<PrikazDetailuDoplnku>,
    pub prekresli: Option<Obdlznik>,
}

/// Hodnotenie od doplnku: číslo 0–10 (aj s desatinnou čiarkou), inak `None`.
fn cislo_hodnotenia(t: &str) -> Option<f32> {
    let h: f32 = t.trim().replace(',', ".").parse().ok()?;
    (h > 0.0 && h <= 10.0).then_some(h)
}

/// Detail titulu doplnku.
#[derive(Debug, Clone)]
pub struct DetailDoplnku {
    d: DetailVod,
}

impl DetailDoplnku {
    /// H62: verzia obrazu (detail doplnku kreslí detail VOD – jeho verzia).
    pub fn verzia_obrazu(&self) -> u64 {
        self.d.verzia_obrazu()
    }

    /// Nový detail; seriál je zameraný na prvom diele prvej série, film na tlačidle Prehrať.
    pub fn novy(st: StupnicaTv, u: UdajeDetailuDoplnku) -> DetailDoplnku {
        let zoznam = |v: &[String]| {
            let v: Vec<String> = v.iter().map(|x| ocisti(x)).filter(|x| !x.is_empty()).collect();
            (!v.is_empty()).then(|| v.join(", "))
        };
        let text = |t: &Option<String>| t.as_deref().map(ocisti).filter(|t| !t.is_empty());
        // série vzostupne, diely bez série (0) na konci; diely v sérii podľa čísla, bez čísla na konci
        let mut serie: Vec<u32> = u.diely.iter().filter_map(|d| d.seria).collect();
        serie.sort_unstable();
        serie.dedup();
        let bez_serie = u.diely.iter().any(|d| d.seria.is_none());
        let bez_serii = bez_serie && serie.is_empty();
        if bez_serie {
            serie.push(0);
        }
        let mut diely: Vec<&DielDoplnku> = u.diely.iter().collect();
        diely.sort_by_key(|d| (d.seria.map_or(u32::MAX, |s| s), d.epizoda.map_or(u32::MAX, |e| e)));
        let diely = diely
            .into_iter()
            .map(|d| DielVod {
                id: d.id.clone(),
                sezona: d.seria.unwrap_or(0),
                cislo: d.epizoda,
                meno: ocisti(&d.nazov),
                trvanie_min: None,
            })
            .collect();
        let mut udaje = Vec::new();
        udaje.extend(text(&u.roky).map(Udaj::Text));
        udaje.extend(text(&u.dlzka).map(Udaj::Text));
        udaje.extend(zoznam(&u.zanre).map(Udaj::Text));
        if let Some(h) = text(&u.hodnotenie) {
            udaje.push(match cislo_hodnotenia(&h) {
                Some(c) => Udaj::Hodnotenie(c),
                None => Udaj::Text(h),
            });
        }
        let vod = UdajeDetailuVod {
            nazov: ocisti(&u.nazov),
            popis: text(&u.popis),
            reziser: zoznam(&u.reziseri),
            herci: zoznam(&u.obsadenie),
            plagat: u.plagat,
            sezony: serie,
            diely,
            ..Default::default()
        };
        DetailDoplnku { d: DetailVod::novy(st, vod).pre_doplnok(udaje, bez_serii) }
    }

    pub fn stupnica(&self) -> &StupnicaTv {
        self.d.stupnica()
    }

    pub fn je_serial(&self) -> bool {
        self.d.je_serial()
    }

    /// Zameraná časť, séria (0 = bez série) a diel (id).
    pub fn zameranie(&self) -> (ZonaDetailuVod, Option<u32>, Option<&str>) {
        self.d.zameranie()
    }

    /// Plagát treba (raz).
    pub fn potrebny_plagat(&mut self) -> bool {
        self.d.potrebny_plagat()
    }

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostDetailuDoplnku) -> OdozvaDetailuDoplnku {
        let u = match u {
            UdalostDetailuDoplnku::Kluc(k) => UdalostDetailuVod::Kluc(k),
            UdalostDetailuDoplnku::Plagat(p) => UdalostDetailuVod::Plagat(p),
        };
        let o = self.d.udalost(u);
        OdozvaDetailuDoplnku {
            prikaz: o.prikaz.and_then(|p| match p {
                PrikazDetailuVod::Prehraj => Some(PrikazDetailuDoplnku::Prudy),
                PrikazDetailuVod::PrehrajDiel(id) => Some(PrikazDetailuDoplnku::PrudyDielu(id)),
                PrikazDetailuVod::Zavriet => Some(PrikazDetailuDoplnku::Zavriet),
                // H202: detail doplnku obľúbené IPTV nevedie (`nastav_oblubeny` sa nevolá)
                // H441: pamäť polohy je len IPTV – detail doplnku stav pozerania nedostane
                PrikazDetailuVod::Oblubeny(_)
                | PrikazDetailuVod::Pokracuj(_)
                | PrikazDetailuVod::Stiahni(_)
                | PrikazDetailuVod::StiahniSeriu(_) => None,
            }),
            prekresli: o.prekresli,
        }
    }

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        self.d.kresli(v, mierka)
    }
}
