//! **Manifest doplnku** (`manifest.json`) – rozbor, kontrola a pravidlá výberu podľa popisu protokolu
//! (`docs/api/responses/manifest.md`, `docs/api/README.md` – „Filtering“).
//!
//! Povinné je len to, bez čoho sa doplnok nedá použiť: `id`, `name`, `version` a aspoň jeden zdroj
//! (`resources`). Čo popis označuje za povinné, ale klient sa bez toho zaobíde (`description`, `types`,
//! `catalogs`), sa prijme s upozornením ([`Upozornenie`]). Neznáme polia sa ignorujú.
//!
//! **Zdroje** majú krátky zápis (`"stream"` – platia `types` a `idPrefixes` manifestu) alebo dlhý
//! (`{ "name": "stream", "types": […], "idPrefixes": […] }` – platia jeho typy; bez `idPrefixes` všetky
//! identifikátory, predpony manifestu sa nepoužijú). Katalógy sa vyberajú podľa zoznamu `catalogs`
//! a ich doplnkových parametrov (`extra`), predpony identifikátorov sa na ne nevzťahujú.

use orchidea_media::json::Json;

use crate::chyba::Chyba;
use crate::pomocky::{
    cislo, logicka, objekt, pole_textov, rozober_json, text, texty, texty_ak_su, volitelny_text,
};

/// Parameter katalógu: hľadanie (`search`).
pub const HLADANIE: &str = "search";
/// Parameter katalógu: stránkovanie – počet preskočených položiek (`skip`).
pub const PRESKOC: &str = "skip";
/// Parameter katalógu: žáner (`genre`).
pub const ZANER: &str = "genre";
/// Parameter katalógu: deň programu TV v UTC (`date`, `RRRR-MM-DD`).
pub const DATUM: &str = "date";

/// Zdroj doplnku, na ktorý sa LÝRA pýta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhZdroja {
    /// katalóg (`catalog`) – zoznam náhľadov, hľadanie
    Katalog,
    /// podrobnosti položky (`meta`) – aj diely seriálu
    Meta,
    /// prúdy (`stream`)
    Prudy,
    /// titulky (`subtitles`)
    Titulky,
}

impl DruhZdroja {
    /// Meno zdroja v manifeste a v ceste požiadavky.
    pub fn meno(self) -> &'static str {
        match self {
            DruhZdroja::Katalog => "catalog",
            DruhZdroja::Meta => "meta",
            DruhZdroja::Prudy => "stream",
            DruhZdroja::Titulky => "subtitles",
        }
    }
}

/// Zdroj v manifeste (`resources`). Neznáme mená (`addon_catalog`, `player`, `library` …) sa zachovajú, LÝRA
/// sa na ne nepýta – udalosti `player` a `library` by doplnku posielali, čo človek pozerá.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zdroj {
    pub meno: String,
    /// typy pri dlhom zápise; `None` = platia typy manifestu
    pub typy: Option<Vec<String>>,
    /// predpony identifikátorov pri dlhom zápise; `None` = všetky identifikátory
    pub predpony: Option<Vec<String>>,
    /// dlhý zápis (objekt) – predpony manifestu sa nepoužijú
    pub dlhy: bool,
}

/// Doplnkový parameter katalógu (`extra`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extra {
    pub meno: String,
    /// `isRequired` – katalóg sa bez neho nedá vyžiadať
    pub povinny: bool,
    /// `options` – dovolené hodnoty (žánre; pri `skip` kroky stránkovania)
    pub moznosti: Vec<String>,
    /// `optionsLimit` – najviac hodnôt naraz (predvolene 1)
    pub najviac_hodnot: u32,
}

impl Extra {
    fn nove(meno: String, povinny: bool) -> Extra {
        Extra { meno, povinny, moznosti: Vec::new(), najviac_hodnot: 1 }
    }
}

/// Katalóg doplnku (`catalogs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefiniciaKatalogu {
    pub typ: String,
    pub id: String,
    /// meno pre človeka (`name`; ak chýba, identifikátor)
    pub nazov: String,
    pub extra: Vec<Extra>,
}

impl DefiniciaKatalogu {
    /// Doplnkový parameter s menom `meno`.
    pub fn extra(&self, meno: &str) -> Option<&Extra> {
        self.extra.iter().find(|e| e.meno == meno)
    }

    /// Katalóg na prehľad (domov, objavovanie) – nemá povinný parameter.
    pub fn na_prehlad(&self) -> bool {
        !self.extra.iter().any(|e| e.povinny)
    }

    /// Katalóg sa dá prehľadávať (`search`) bez iného povinného parametra.
    pub fn na_hladanie(&self) -> bool {
        self.extra(HLADANIE).is_some() && !self.extra.iter().any(|e| e.povinny && e.meno != HLADANIE)
    }

    /// Katalóg je stránkovaný (`skip`).
    pub fn strankovany(&self) -> bool {
        self.extra(PRESKOC).is_some()
    }

    /// Žánre na výber (`genre` s `options`).
    pub fn zanre(&self) -> &[String] {
        self.extra(ZANER).map(|e| e.moznosti.as_slice()).unwrap_or(&[])
    }
}

/// Nápovedy manifestu (`behaviorHints`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NapovedyManifestu {
    /// `adult` – obsah pre dospelých
    pub dospely: bool,
    /// `p2p` – doplnok ponúka obsah P2P (BitTorrent); LÝRA ho neprehrá
    pub p2p: bool,
    /// `configurable` – doplnok má stránku nastavení
    pub nastavitelny: bool,
    /// `configurationRequired` – bez nastavení nefunguje
    pub vyzaduje_nastavenie: bool,
    /// `epgProvider` – programový sprievodca TV
    pub sprievodca: bool,
}

/// Odchýlka manifestu od popisu protokolu, ktorú klient prijal (do záznamu len počet).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Upozornenie {
    /// chýba `description`
    BezPopisu,
    /// chýbajú `types`
    BezTypov,
    /// `version` nie je sémantická verzia (`1.2.3`)
    VerziaNieJeSemver,
    /// zdroj bez mena alebo iného tvaru sa vynechal
    VynechanyZdroj,
    /// katalóg bez `type` alebo `id`, alebo druhý s tým istým typom a identifikátorom, sa vynechal
    VynechanyKatalog,
    /// parameter katalógu bez mena sa vynechal
    VynechanyParameter,
    /// zdroj `catalog` je, ale zoznam `catalogs` je prázdny
    KatalogBezKatalogov,
}

/// Manifest doplnku.
///
/// `Debug` neukáže `id` ani meno – doplnok s nastaveniami v adrese ich môže z nastavení skladať (príklad popisu
/// protokolu: `name: 'addon for ' + parameter`); meno patrí na obrazovku, nie do záznamu.
#[derive(Clone, PartialEq, Eq)]
pub struct Manifest {
    pub id: String,
    pub verzia: String,
    pub nazov: String,
    pub popis: String,
    pub zdroje: Vec<Zdroj>,
    pub typy: Vec<String>,
    pub katalogy: Vec<DefiniciaKatalogu>,
    /// `idPrefixes`; `None` = všetky identifikátory
    pub predpony: Option<Vec<String>>,
    pub logo: Option<String>,
    pub pozadie: Option<String>,
    pub napovedy: NapovedyManifestu,
    pub upozornenia: Vec<Upozornenie>,
}

impl std::fmt::Debug for Manifest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let zdroje: Vec<&str> = self.zdroje.iter().map(|z| z.meno.as_str()).collect();
        write!(
            f,
            "Manifest(zdroje {zdroje:?}, typy {:?}, katalógy {}, upozornenia {})",
            self.typy,
            self.katalogy.len(),
            self.upozornenia.len()
        )
    }
}

/// Sémantická verzia `HLAVNÁ.VEDĽAJŠIA.OPRAVA` s voliteľným `-predbežná` a `+zostavenie` (semver.org 2.0.0).
fn je_semver(t: &str) -> bool {
    let (t, zostavenie) = match t.split_once('+') {
        Some((a, b)) => (a, Some(b)),
        None => (t, None),
    };
    let (jadro, predbezna) = match t.split_once('-') {
        Some((a, b)) => (a, Some(b)),
        None => (t, None),
    };
    let cislo =
        |c: &str| !c.is_empty() && c.bytes().all(|b| b.is_ascii_digit()) && (c == "0" || !c.starts_with('0'));
    let identifikatory = |c: &str| {
        c.split('.').all(|i| !i.is_empty() && i.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
    };
    let casti: Vec<&str> = jadro.split('.').collect();
    casti.len() == 3
        && casti.iter().all(|c| cislo(c))
        && predbezna.is_none_or(identifikatory)
        && zostavenie.is_none_or(identifikatory)
}

fn rozober_zdroj(j: &Json) -> Option<Zdroj> {
    match j {
        Json::Text(_) => Some(Zdroj { meno: j.neprazdny_text()?, typy: None, predpony: None, dlhy: false }),
        Json::Objekt(_) => {
            let meno = text(j, "name")?;
            // dlhý zápis má `types`; príklad v popise protokolu má aj jednotné `type`
            let typy = texty_ak_su(j, "types").or_else(|| text(j, "type").map(|t| vec![t]));
            Some(Zdroj { meno, typy, predpony: texty_ak_su(j, "idPrefixes"), dlhy: true })
        }
        _ => None,
    }
}

fn rozober_extra(k: &Json, upozornenia: &mut Vec<Upozornenie>) -> Vec<Extra> {
    let mut extra: Vec<Extra> = Vec::new();
    let mut pridaj = |e: Extra| {
        if !extra.iter().any(|x| x.meno == e.meno) {
            extra.push(e);
        }
    };
    match k.kluc("extra") {
        Some(Json::Pole(p)) => {
            for e in p {
                match e {
                    Json::Text(_) => match e.neprazdny_text() {
                        Some(m) => pridaj(Extra::nove(m, false)),
                        None => upozornenia.push(Upozornenie::VynechanyParameter),
                    },
                    Json::Objekt(_) => match text(e, "name") {
                        Some(meno) => pridaj(Extra {
                            meno,
                            povinny: logicka(e, "isRequired"),
                            moznosti: texty(e, "options"),
                            najviac_hodnot: cislo(e, "optionsLimit").unwrap_or(1).max(1),
                        }),
                        None => upozornenia.push(Upozornenie::VynechanyParameter),
                    },
                    _ => upozornenia.push(Upozornenie::VynechanyParameter),
                }
            }
        }
        _ => {
            // starý („krátky“) zápis: `extraSupported` a `extraRequired` – polia mien
            let povinne = texty(k, "extraRequired");
            for m in texty(k, "extraSupported") {
                let p = povinne.contains(&m);
                pridaj(Extra::nove(m, p));
            }
            for m in povinne {
                pridaj(Extra::nove(m, true));
            }
        }
    }
    extra
}

impl Manifest {
    /// Rozoberie a skontroluje manifest z tela odpovede.
    pub fn z_bajtov(telo: &[u8]) -> Result<Manifest, Chyba> {
        Manifest::z_json(&rozober_json(telo)?)
    }

    /// Rozoberie a skontroluje manifest z JSON.
    pub fn z_json(j: &Json) -> Result<Manifest, Chyba> {
        if !matches!(j, Json::Objekt(_)) {
            return Err(Chyba::Manifest("manifest nie je objekt JSON"));
        }
        let mut upozornenia = Vec::new();
        let id = text(j, "id").ok_or(Chyba::Manifest("chýba id"))?;
        let nazov = text(j, "name").ok_or(Chyba::Manifest("chýba meno (name)"))?;
        let verzia = text(j, "version").ok_or(Chyba::Manifest("chýba verzia (version)"))?;
        if !je_semver(&verzia) {
            upozornenia.push(Upozornenie::VerziaNieJeSemver);
        }
        let popis = text(j, "description").unwrap_or_else(|| {
            upozornenia.push(Upozornenie::BezPopisu);
            String::new()
        });
        let zdroje: Vec<Zdroj> = match j.kluc("resources") {
            Some(Json::Pole(p)) => p
                .iter()
                .filter_map(|z| {
                    let r = rozober_zdroj(z);
                    if r.is_none() {
                        upozornenia.push(Upozornenie::VynechanyZdroj);
                    }
                    r
                })
                .collect(),
            _ => Vec::new(),
        };
        if zdroje.is_empty() {
            return Err(Chyba::Manifest("žiadny zdroj (resources)"));
        }
        let typy = texty(j, "types");
        if typy.is_empty() {
            upozornenia.push(Upozornenie::BezTypov);
        }
        let mut katalogy: Vec<DefiniciaKatalogu> = Vec::new();
        if let Some(Json::Pole(p)) = j.kluc("catalogs") {
            for k in p {
                let (Some(typ), Some(kid)) = (text(k, "type"), text(k, "id")) else {
                    upozornenia.push(Upozornenie::VynechanyKatalog);
                    continue;
                };
                if katalogy.iter().any(|x| x.typ == typ && x.id == kid) {
                    upozornenia.push(Upozornenie::VynechanyKatalog);
                    continue;
                }
                let extra = rozober_extra(k, &mut upozornenia);
                katalogy.push(DefiniciaKatalogu {
                    nazov: text(k, "name").unwrap_or_else(|| kid.clone()),
                    typ,
                    id: kid,
                    extra,
                });
            }
        }
        if katalogy.is_empty() && zdroje.iter().any(|z| z.meno == DruhZdroja::Katalog.meno()) {
            upozornenia.push(Upozornenie::KatalogBezKatalogov);
        }
        let n = j.kluc("behaviorHints").cloned().unwrap_or(Json::Null);
        Ok(Manifest {
            id,
            verzia,
            nazov,
            popis,
            zdroje,
            typy,
            katalogy,
            predpony: texty_ak_su(j, "idPrefixes"),
            logo: text(j, "logo"),
            pozadie: text(j, "background"),
            napovedy: NapovedyManifestu {
                dospely: logicka(&n, "adult"),
                p2p: logicka(&n, "p2p"),
                nastavitelny: logicka(&n, "configurable"),
                vyzaduje_nastavenie: logicka(&n, "configurationRequired"),
                sprievodca: logicka(&n, "epgProvider"),
            },
            upozornenia,
        })
    }

    /// Manifest v tvare protokolu (na uloženie zbierky) – len polia, ktoré klient pozná; [`Manifest::z_json`]
    /// z neho zloží ten istý manifest.
    pub fn json(&self) -> Json {
        let zdroje = self
            .zdroje
            .iter()
            .map(|z| {
                if z.dlhy {
                    objekt(vec![
                        ("name", Some(Json::Text(z.meno.clone()))),
                        ("types", z.typy.as_deref().map(pole_textov)),
                        ("idPrefixes", z.predpony.as_deref().map(pole_textov)),
                    ])
                } else {
                    Json::Text(z.meno.clone())
                }
            })
            .collect();
        let katalogy = self
            .katalogy
            .iter()
            .map(|k| {
                let extra = k
                    .extra
                    .iter()
                    .map(|e| {
                        objekt(vec![
                            ("name", Some(Json::Text(e.meno.clone()))),
                            ("isRequired", Some(Json::Bool(e.povinny))),
                            ("options", (!e.moznosti.is_empty()).then(|| pole_textov(&e.moznosti))),
                            ("optionsLimit", Some(Json::from(e.najviac_hodnot))),
                        ])
                    })
                    .collect();
                objekt(vec![
                    ("type", Some(Json::Text(k.typ.clone()))),
                    ("id", Some(Json::Text(k.id.clone()))),
                    ("name", Some(Json::Text(k.nazov.clone()))),
                    ("extra", Some(Json::Pole(extra))),
                ])
            })
            .collect();
        let n = &self.napovedy;
        objekt(vec![
            ("id", Some(Json::Text(self.id.clone()))),
            ("version", Some(Json::Text(self.verzia.clone()))),
            ("name", Some(Json::Text(self.nazov.clone()))),
            ("description", (!self.popis.is_empty()).then(|| Json::Text(self.popis.clone()))),
            ("resources", Some(Json::Pole(zdroje))),
            ("types", Some(pole_textov(&self.typy))),
            ("catalogs", Some(Json::Pole(katalogy))),
            ("idPrefixes", self.predpony.as_deref().map(pole_textov)),
            ("logo", volitelny_text(&self.logo)),
            ("background", volitelny_text(&self.pozadie)),
            (
                "behaviorHints",
                Some(objekt(vec![
                    ("adult", Some(Json::Bool(n.dospely))),
                    ("p2p", Some(Json::Bool(n.p2p))),
                    ("configurable", Some(Json::Bool(n.nastavitelny))),
                    ("configurationRequired", Some(Json::Bool(n.vyzaduje_nastavenie))),
                    ("epgProvider", Some(Json::Bool(n.sprievodca))),
                ])),
            ),
        ])
    }

    /// Doplnok má zdroj `druh` (v ľubovoľnom zápise).
    pub fn ma_zdroj(&self, druh: DruhZdroja) -> bool {
        self.zdroje.iter().any(|z| z.meno == druh.meno())
    }

    /// Opýtať sa doplnku na `druh` (podrobnosti, prúdy, titulky) pre položku typu `typ` s identifikátorom `id`?
    /// Pravidlá popisu protokolu („Filtering“): doplnok má zdroj; typ je v typoch zdroja (dlhý zápis) alebo
    /// manifestu (krátky zápis); identifikátor začína niektorou predponou – dlhý zápis bez `idPrefixes` = všetky
    /// identifikátory, krátky zápis berie predpony manifestu. Prázdny zoznam predpôn = bez obmedzenia **\[H\]**.
    /// Katalógy sa takto nevyberajú – pozri [`DefiniciaKatalogu`].
    pub fn podporuje(&self, druh: DruhZdroja, typ: &str, id: &str) -> bool {
        self.zdroje.iter().filter(|z| z.meno == druh.meno()).any(|z| {
            // dlhý zápis bez `types` – popis to nepredpokladá; berú sa typy manifestu [H]
            let typy = z.typy.as_deref().unwrap_or(&self.typy);
            let predpony = if z.dlhy { z.predpony.as_deref() } else { self.predpony.as_deref() };
            typy.iter().any(|t| t == typ)
                && predpony.is_none_or(|p| p.is_empty() || p.iter().any(|x| id.starts_with(x.as_str())))
        })
    }

    /// Katalóg s typom a identifikátorom.
    pub fn katalog(&self, typ: &str, id: &str) -> Option<&DefiniciaKatalogu> {
        self.katalogy.iter().find(|k| k.typ == typ && k.id == id)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn m(t: &str) -> Result<Manifest, Chyba> {
        Manifest::z_bajtov(t.as_bytes())
    }

    /// Príklad z popisu protokolu (`docs/protocol.md`, „Minimal example“) – krátky aj dlhý zápis zdroja.
    const PRIKLAD: &str = r#"{
        "id": "org.doplnok.priklad", "version": "1.0.0", "name": "Príklad", "description": "skúška",
        "types": [ "movie" ],
        "catalogs": [ { "type": "movie", "id": "vyber" } ],
        "resources": [ "catalog", { "name": "stream", "types": [ "movie" ], "idPrefixes": [ "tt" ] } ]
    }"#;

    #[test]
    fn kratky_a_dlhy_zapis_zdrojov() {
        let m = m(PRIKLAD).unwrap();
        assert_eq!(m.zdroje.len(), 2);
        assert_eq!(m.zdroje[0], Zdroj { meno: "catalog".into(), typy: None, predpony: None, dlhy: false });
        assert_eq!(m.zdroje[1].typy.as_deref(), Some(&["movie".to_string()][..]));
        assert!(m.upozornenia.is_empty(), "{:?}", m.upozornenia);
        assert!(m.podporuje(DruhZdroja::Prudy, "movie", "tt1254207"));
        assert!(!m.podporuje(DruhZdroja::Prudy, "movie", "kitsu:1"));
        assert!(!m.podporuje(DruhZdroja::Prudy, "series", "tt1"));
        assert!(!m.podporuje(DruhZdroja::Meta, "movie", "tt1"));
        assert_eq!(m.katalog("movie", "vyber").unwrap().nazov, "vyber");
    }

    #[test]
    fn predpony_manifestu_len_pre_kratky_zapis() {
        let m = m(r#"{"id":"a","version":"0.0.1","name":"A","description":"d",
            "resources":["meta",{"name":"stream","types":["series"]},{"name":"subtitles","type":"movie","idPrefixes":["tt"]}],
            "types":["movie","series"],"catalogs":[],"idPrefixes":["kitsu:"]}"#)
        .unwrap();
        // krátky zápis: typy aj predpony manifestu
        assert!(m.podporuje(DruhZdroja::Meta, "series", "kitsu:12"));
        assert!(!m.podporuje(DruhZdroja::Meta, "series", "tt12"));
        // dlhý zápis bez idPrefixes: všetky identifikátory, len jeho typy
        assert!(m.podporuje(DruhZdroja::Prudy, "series", "tt12"));
        assert!(!m.podporuje(DruhZdroja::Prudy, "movie", "kitsu:1"));
        // jednotné `type` z príkladu popisu
        assert!(m.podporuje(DruhZdroja::Titulky, "movie", "tt9"));
        assert!(!m.podporuje(DruhZdroja::Titulky, "series", "tt9"));
    }

    #[test]
    fn katalogy_s_parametrami_novy_aj_stary_zapis() {
        let m = m(r#"{"id":"a","version":"1.2.3-beta.1+z5","name":"A","description":"d","resources":["catalog"],
            "types":["movie","series"],"catalogs":[
              {"type":"movie","id":"top","name":"Najlepšie","extra":[{"name":"genre","options":["Dráma","Akcia"]},{"name":"skip"}]},
              {"type":"movie","id":"hladaj","name":"Hľadanie","extra":[{"name":"search","isRequired":true}]},
              {"type":"series","id":"stare","name":"Staré","extraSupported":["search","genre"],"extraRequired":["genre"]},
              {"type":"series","id":"bez_mena"},
              {"type":"movie","id":"top","name":"druhý raz"},
              {"id":"bez_typu"}
            ]}"#)
        .unwrap();
        assert_eq!(m.katalogy.len(), 4);
        let top = m.katalog("movie", "top").unwrap();
        assert!(top.na_prehlad() && !top.na_hladanie() && top.strankovany());
        assert_eq!(top.zanre(), ["Dráma", "Akcia"]);
        assert_eq!(top.extra("genre").unwrap().najviac_hodnot, 1);
        let h = m.katalog("movie", "hladaj").unwrap();
        assert!(!h.na_prehlad() && h.na_hladanie());
        let s = m.katalog("series", "stare").unwrap();
        assert!(s.extra("genre").unwrap().povinny && !s.extra("search").unwrap().povinny);
        assert!(!s.na_prehlad() && !s.na_hladanie());
        assert_eq!(m.katalog("series", "bez_mena").unwrap().nazov, "bez_mena");
        assert_eq!(
            m.upozornenia.iter().filter(|u| **u == Upozornenie::VynechanyKatalog).count(),
            2,
            "{:?}",
            m.upozornenia
        );
        assert!(!m.upozornenia.contains(&Upozornenie::VerziaNieJeSemver));
    }

    #[test]
    fn povinne_polia_a_upozornenia() {
        assert!(matches!(m("[]"), Err(Chyba::Manifest(_))));
        assert!(matches!(
            m(r#"{"name":"A","version":"1.0.0","resources":["stream"]}"#),
            Err(Chyba::Manifest(_))
        ));
        assert!(matches!(
            m(r#"{"id":"a","version":"1.0.0","resources":["stream"]}"#),
            Err(Chyba::Manifest(_))
        ));
        assert!(matches!(m(r#"{"id":"a","name":"A","resources":["stream"]}"#), Err(Chyba::Manifest(_))));
        assert!(matches!(m(r#"{"id":"a","name":"A","version":"1.0.0"}"#), Err(Chyba::Manifest(_))));
        assert!(matches!(
            m(r#"{"id":"a","name":"A","version":"1.0.0","resources":[1,{"types":["movie"]}]}"#),
            Err(Chyba::Manifest(_))
        ));
        assert!(matches!(m("{"), Err(Chyba::Odpoved(_))));
        let m = m(r#"{"id":"a","name":"A","version":"01.0","resources":["catalog",7],"x":{"y":1}}"#).unwrap();
        for u in [
            Upozornenie::BezPopisu,
            Upozornenie::BezTypov,
            Upozornenie::VerziaNieJeSemver,
            Upozornenie::VynechanyZdroj,
            Upozornenie::KatalogBezKatalogov,
        ] {
            assert!(m.upozornenia.contains(&u), "{u:?} {:?}", m.upozornenia);
        }
    }

    #[test]
    fn semanticka_verzia() {
        for v in ["0.0.1", "1.2.3", "10.20.30", "1.0.0-alpha.1", "1.0.0+20130313144700", "1.0.0-rc-1+b.2"] {
            assert!(je_semver(v), "{v}");
        }
        for v in ["1", "1.0", "01.0.0", "1.0.0-", "1.0.0+", "1.0.0-a..b", "a.b.c", "1.0.0.0", ""] {
            assert!(!je_semver(v), "{v}");
        }
    }

    #[test]
    fn napovedy_a_ulozenie_tam_a_spat() {
        let p = m(r#"{"id":"org.x","name":"X","version":"2.0.0","description":"d","logo":"https://doplnok.example/l.png",
            "resources":["catalog","meta",{"name":"stream","types":["movie"],"idPrefixes":["tt"]},{"name":"subtitles"}],
            "types":["movie","series","tv"],"idPrefixes":["tt","kitsu:"],
            "catalogs":[{"type":"tv","id":"kanaly","name":"Kanály","extra":[{"name":"skip"},{"name":"date"},
              {"name":"genre","options":["Správy","Šport"],"optionsLimit":2,"isRequired":false}]}],
            "behaviorHints":{"adult":false,"p2p":true,"configurable":true,"configurationRequired":"true","epgProvider":true},
            "config":[{"key":"token","type":"password"}],"contactEmail":"x@doplnok.example"}"#)
        .unwrap();
        assert!(
            p.napovedy.p2p
                && p.napovedy.nastavitelny
                && p.napovedy.vyzaduje_nastavenie
                && p.napovedy.sprievodca
        );
        assert!(!p.napovedy.dospely);
        assert_eq!(p.katalogy[0].extra(ZANER).unwrap().najviac_hodnot, 2);
        let z = Manifest::z_json(&p.json()).unwrap();
        assert_eq!(z, p);
        let t = p.json().zapis();
        assert!(!t.contains("contactEmail") && !t.contains("password"), "{t}");
    }

    #[test]
    fn debug_bez_mena_a_id() {
        let p = m(
            r#"{"id":"org.tajny-token","name":"doplnok pre tajny-token","version":"1.0.0","description":"d",
            "resources":["stream"],"types":["movie"]}"#,
        )
        .unwrap();
        let d = format!("{p:?}");
        assert!(!d.contains("tajny"), "{d}");
        assert!(d.contains("stream"), "{d}");
    }
}
