//! **H483 – pozadia filmov a seriálov pre šetrič Filmy** (vlákno A, 27. 12. 2026; vlastník: šetrič Filmy na krabičke 02
//! ukazuje dookola menej ako 10 obrázkov – „máme toľko, že sa nemusí opakovať nič najbližších 100 rokov“).
//!
//! **Rozhodnutie vlastníka 27. 12. 17:50:** „krabička sama nesťahuje obrázky do šetričov, aby nebol príliš veľký nápor
//! na Kinovňu; ja pribalím všetko“. Zdroje v poradí ([`PORADIE_ZDROJOV`]):
//! 1. **pribalené** na kľúči (súkromný obraz) v [`PRIECINOK`] so zoznamom [`ZOZNAM`] (formát zberača H484);
//! 2. **zberač v domácej sieti** (H484) – ten istý priečinok a zoznam, alebo [`prijmi`];
//! 3. **vlastný zber z TMDB** ([`Zberac`]) – **len pri `setric_pozadia_sama=ano`** v SKLENIK.TXT (predvolené nie)
//!    a s kľúčom TMDB (ten istý ako plagáty H64 – [`crate::pozrete::kluc_tmdb`]).
//!
//! **Zo servera Kinovne pre šetrič nikdy nič** – ani zoznam titulov, ani obrázky (originály v pokoji H225 sú
//! vypnuté); obrázok v detaile pri prezeraní Kinovne ostáva ako doteraz.
//!
//! **Vlastný zber z TMDB (keď je zapnutý), jedno vlákno s nízkou prioritou:**
//! - zoznam titulov **bez siete** – uložená knižnica Kinovne (H460, vlákno S3 ju zverejní [`zverejni_katalog`]),
//!   kým nie je, domov a strany knižnice v pamäti procesu; sťahovač pustí len adresy TMDB ([`je_adresa_tmdb`]);
//! - TMDB id z katalógu (`Oznacenia::tmdb`); bez neho **jedno hľadanie** podľa názvu a roka, výsledok (aj „nenašlo
//!   sa“) na karte a znova najskôr o [`ZNOVA_PO_DNOCH`] dní;
//! - `GET /3/{movie|tv}/{id}/images?include_image_language=null` – **pozadia bez textu** ([`vyber_pozadia`]: 16 : 9,
//!   hodnotenie, hlasy, šírka); veľkosť [`adresa_obrazka`] (`original` do šírky 1920, inak `w1280`); **bez
//!   prekódovania**;
//! - **šetrne k TMDB** („nech nás nebloknú“): 1 titul (najviac 2 otázky API a 1 obrázok) najviac raz za
//!   [`KROK_KAZDYCH`], najviac [`NAJVIAC_ZA_DEN`] obrázkov za deň, ten istý titul znova najskôr o [`ZNOVA_PO_DNOCH`]
//!   dní; 429 → `Retry-After`, inak [`USTUP_429`], [`NAJVIAC_429`]× za hodinu → pauza [`PAUZA_PO_429`]; 401 → stop,
//!   kým nepríde iný kľúč; 5xx a sieť → 5 min → 1 h ([`Tempo`]); `User-Agent: ORCHIDEA/<verzia>`;
//! - len keď nič nehrá, po 2 min bez klávesu, pod stropom strážcu a mimo predchladenia ([`brana`]), aj počas
//!   šetriča a v pohotovosti;
//! - **úložisko** [`PRIECINOK`] na 2. oddiele karty: vlastné súbory najviac [`NAJVIAC_SUBOROV`] a [`NAJVIAC_BAJTOV`],
//!   vždy aspoň [`NECHAT_VOLNE`] voľného miesta; **podmienky TMDB (najviac 6 mesiacov):** vlastný obrázok starší ako
//!   [`OBNOVIT_PO_DNOCH`] dní sa zmaže, pribalený sa už neukáže; priebeh v [`SUBOR_STAVU`];
//! - poradie: najprv tituly bez pozadia, najnovšie pridané najprv (náhodne z prvých [`OKNO_VYBERU`]), potom druhé
//!   a tretie pozadie titulu ([`NAJVIAC_NA_TITUL`]); plné úložisko = nič nové.
//!
//! **Zdieľateľný tvar (s H484):** súbor `tmdb-<f|s>-<id TMDB>-<súbor TMDB>` ([`meno_suboru`], napr.
//! `tmdb-f-603-abc.jpg`), väzba na titul Kinovne (id položky S3) v [`ZOZNAM`] alebo [`SUBOR_STAVU`].
//!
//! **Vrecko šetriča** ([`Vrecko`]): všetky obrázky šetriča Filmy zamiešané, každý raz, až potom nové zamiešanie;
//! nové obrázky idú do nezobrazenej časti, poradie a ukazovateľ na karte ([`SUBOR_VRECKA`], [`SUBOR_UKAZOVATELA`]).
//!
//! **Súkromie:** do denníka a čiernej skrinky len čísla – riadok `SETRIC_POZADIA_TMDB` najviac raz za hodinu
//! ([`Statistika::riadok`]); nikdy názov titulu, id, adresa ani kľúč. Kľúč ide len v otázke na API TMDB.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use orchidea_media::json::Json;

use crate::plagaty::Stahovac;
use crate::setric_filmy::Priecinok;

/// Priečinok pozadí z TMDB na 2. oddiele karty.
pub const PRIECINOK: &str = "ORCHIDEA/PAMAT/POZADIA-TMDB";
/// Priebeh zberu (tituly, deň, počet dnes).
pub const SUBOR_STAVU: &str = "stav.txt";
/// Poradie vrecka šetriča.
pub const SUBOR_VRECKA: &str = "vrecko.txt";
/// Ukazovateľ vrecka (malý súbor – zapisuje sa častejšie ako celé poradie).
pub const SUBOR_UKAZOVATELA: &str = "vrecko-ukazovatel.txt";
/// Jeden titul najviac raz za toľko.
pub const KROK_KAZDYCH: Duration = Duration::from_secs(90);
/// Najviac obrázkov za deň.
pub const NAJVIAC_ZA_DEN: u32 = 100;
/// Najviac obrázkov na karte.
pub const NAJVIAC_SUBOROV: usize = 2000;
/// Najviac bajtov obrázkov na karte.
pub const NAJVIAC_BAJTOV: u64 = 1 << 30;
/// Voľné miesto, ktoré na oddiele vždy ostane.
pub const NECHAT_VOLNE: u64 = 2 << 30;
/// Najväčší obrázok, ktorý sa stiahne.
pub const NAJVIAC_BAJTOV_OBRAZKA: usize = 8 << 20;
/// Najväčšia odpoveď API.
const NAJVIAC_BAJTOV_API: usize = 2 << 20;
/// **Podmienky TMDB (údaje najviac 6 mesiacov):** obrázok starší ako toľko dní sa zmaže (titul príde znova na rad).
pub const OBNOVIT_PO_DNOCH: u32 = 120;
/// „Nenašlo sa“, „bez vhodného pozadia“ či zmazané pre miesto – znova najskôr o toľko dní.
pub const ZNOVA_PO_DNOCH: u32 = 30;
/// Najviac pozadí jedného titulu (druhé a tretie až po prvom všetkých titulov).
pub const NAJVIAC_NA_TITUL: usize = 3;
/// Prvý ústup po chybe siete či servera (5xx) a najdlhší.
pub const PRVY_USTUP: Duration = Duration::from_secs(5 * 60);
pub const NAJDLHSI_USTUP: Duration = Duration::from_secs(3600);
/// 429 bez `Retry-After` – ústup toľko.
pub const USTUP_429: Duration = Duration::from_secs(15 * 60);
/// Po toľkých 429 za [`OKNO_429`] pauza [`PAUZA_PO_429`] (nech nás TMDB nezablokuje).
pub const NAJVIAC_429: usize = 3;
pub const OKNO_429: Duration = Duration::from_secs(3600);
pub const PAUZA_PO_429: Duration = Duration::from_secs(6 * 3600);
/// `Retry-After` dlhší ako toto sa skráti (ochrana pred nezmyslom).
const NAJVIAC_RETRY_AFTER: Duration = Duration::from_secs(6 * 3600);
/// Najmenšia šírka pozadia (menšie by bolo na TV rozmazané).
pub const NAJMENSIA_SIRKA: u64 = 1280;
/// Pozadie do tejto šírky sa berie v pôvodnej veľkosti, širšie ako `w1280`.
pub const NAJVIAC_SIRKA_ORIGINALU: u64 = 1920;
/// Riadok čiernej skrinky najviac raz za toľko.
pub const RIADOK_KAZDYCH: Duration = Duration::from_secs(3600);
/// Ukazovateľ vrecka sa zapíše po toľkých obrázkoch (a na konci šetriča).
pub const UKAZOVATEL_PO: usize = 10;

const API: &str = "https://api.themoviedb.org/3/";
const OBRAZKY: &str = "https://image.tmdb.org/t/p/";
const ZNACKA_STAVU: &str = "pozadia-tmdb-1";
const ZNACKA_VRECKA: &str = "vrecko-1";

/// **Jediné povolené adresy zberača:** API a obrázkový server TMDB – Kinovňa (server S3) ani nič iné nikdy.
pub fn je_adresa_tmdb(a: &str) -> bool {
    a.starts_with(API) || a.starts_with(OBRAZKY)
}

// ---------------------------------------------------------------------------------------------------------------
// katalóg titulov (bez siete)
// ---------------------------------------------------------------------------------------------------------------

/// Film alebo seriál katalógu Kinovne. `Debug` bez názvu a id.
#[derive(Clone, PartialEq)]
pub struct Titul {
    /// id titulu Kinovne (OK na šetriči otvorí jeho detail – H466)
    pub id: String,
    pub serial: bool,
    pub nazov: String,
    pub povodny: Option<String>,
    pub rok: Option<u32>,
    pub tmdb: Option<u64>,
}

impl std::fmt::Debug for Titul {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Titul(seriál {}, rok {:?}, tmdb {})", self.serial, self.rok, self.tmdb.is_some())
    }
}

/// Id titulu do súboru priebehu: neprázdne, bez riadiacich znakov a tabulátora, najviac 128 bajtov.
fn platne_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && !id.chars().any(|c| c.is_control())
}

/// Titul zo súhrnu Kinovne – len film a seriál s názvom a platným id.
pub fn titul_zo_suhrnu(p: &lyra_s3::typy::SuhrnPolozky) -> Option<Titul> {
    use lyra_s3::typy::DruhPolozky;
    let serial = match p.druh {
        DruhPolozky::Film => false,
        DruhPolozky::Serial => true,
        _ => return None,
    };
    (platne_id(&p.id) && !p.nazov.trim().is_empty()).then(|| Titul {
        id: p.id.clone(),
        serial,
        nazov: p.nazov.clone(),
        povodny: p.povodny_nazov.clone().filter(|t| !t.trim().is_empty()),
        rok: p.rok,
        tmdb: p.oznacenia.tmdb.filter(|&i| i > 0),
    })
}

/// Tituly zo súhrnov, každé id raz.
pub fn tituly<'a>(p: impl IntoIterator<Item = &'a lyra_s3::typy::SuhrnPolozky>) -> Vec<Titul> {
    let mut videne = HashSet::new();
    p.into_iter().filter_map(titul_zo_suhrnu).filter(|t| videne.insert(t.id.clone())).collect()
}

/// Katalóg zverejnený vláknom S3 (verzia uloženej knižnice, tituly).
type Katalog = Mutex<Option<(u64, Arc<Vec<Titul>>)>>;
static KATALOG: Katalog = Mutex::new(None);

/// **Vlákno S3 (H460):** uložená knižnica titulov pre zberač a šetrič – len pri novej verzii (inak nič).
pub fn zverejni_katalog(verzia: u64, polozky: &[lyra_s3::typy::SuhrnPolozky]) {
    let mut k = KATALOG.lock().unwrap_or_else(|e| e.into_inner());
    if k.as_ref().is_some_and(|(v, _)| *v == verzia) {
        return;
    }
    *k = Some((verzia, Arc::new(tituly(polozky))));
}

/// Celý katalóg uloženej knižnice (prázdny, kým ho vlákno S3 nezverejnilo).
pub fn katalog_kniznice() -> Arc<Vec<Titul>> {
    KATALOG.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(_, t)| Arc::clone(t)).unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------------------------
// priebeh zberu (na karte)
// ---------------------------------------------------------------------------------------------------------------

/// Záznam titulu v priebehu.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ZaznamTitulu {
    pub serial: bool,
    /// TMDB id (z katalógu alebo z hľadania)
    pub tmdb: Option<u64>,
    /// deň (UNIX dni) posledného hľadania; 0 = nikdy
    pub hladane: u32,
    /// deň posledného spracovania (stiahnuté, bez vhodného pozadia, zmazané pre miesto) – titul znova najskôr
    /// o [`ZNOVA_PO_DNOCH`]; 0 = nikdy
    pub odlozene: u32,
    /// pozadia na karte: meno súboru ([`meno_suboru`]) a deň stiahnutia
    pub obrazky: Vec<(String, u32)>,
    /// TMDB titul nepozná alebo nemá vhodné pozadie (informácia pre zberač a vlastníka)
    pub bez_tmdb: bool,
}

/// Priebeh zberu – tituly, deň a počet obrázkov dnes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stav {
    pub tituly: HashMap<String, ZaznamTitulu>,
    pub den: u32,
    pub dnes: u32,
}

/// Cesta obrázka TMDB (`/abc123.jpg`): lomka, 1–64 znakov `A–Z a–z 0–9 _ -`, prípona `.jpg` (ako zberač H484).
pub fn je_cesta_tmdb(c: &str) -> bool {
    c.strip_prefix('/').and_then(|x| x.strip_suffix(".jpg")).is_some_and(|k| {
        (1..=64).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    })
}

/// **Meno súboru pozadia (zdieľateľné, rovnaké ako zberač H484):** `tmdb-<f|s>-<id TMDB>-<súbor TMDB>`
/// (`/abc.jpg` → `tmdb-f-603-abc.jpg`); ten istý obrázok má na každej krabičke aj v PC to isté meno.
pub fn meno_suboru(serial: bool, tmdb: u64, cesta: &str) -> Option<String> {
    (tmdb > 0 && je_cesta_tmdb(cesta))
        .then(|| format!("tmdb-{}-{tmdb}-{}", if serial { "s" } else { "f" }, &cesta[1..]))
}

/// Platné meno súboru pozadia (zo súboru priebehu, `ZOZNAM.TXT` či od zberača) – nikdy cesta mimo priečinka.
pub fn je_meno_pozadia(m: &str) -> bool {
    let Some(z) = m.strip_prefix("tmdb-") else { return false };
    let mut p = z.splitn(3, '-');
    matches!(p.next(), Some("f" | "s"))
        && p.next().is_some_and(|n| !n.is_empty() && n.len() <= 12 && n.bytes().all(|b| b.is_ascii_digit()))
        && p.next().is_some_and(|c| je_cesta_tmdb(&format!("/{c}")))
}

impl Stav {
    /// Text súboru priebehu: hlavička, potom riadok na titul (id, druh, tmdb, hľadané, odložené, obrázky).
    pub fn na_text(&self) -> String {
        let mut r = format!("{ZNACKA_STAVU}\tden={}\tdnes={}\n", self.den, self.dnes);
        let mut ids: Vec<&String> = self.tituly.keys().collect();
        ids.sort();
        for id in ids {
            let z = &self.tituly[id];
            let obr: Vec<String> = z.obrazky.iter().map(|(c, d)| format!("{c}:{d}")).collect();
            r += &format!(
                "{id}\t{}{}\t{}\t{}\t{}\t{}\n",
                if z.serial { "s" } else { "f" },
                if z.bez_tmdb { "b" } else { "" },
                z.tmdb.unwrap_or(0),
                z.hladane,
                z.odlozene,
                obr.join(",")
            );
        }
        r
    }

    /// Priebeh zo súboru (iná značka či poškodený riadok = vynechá sa; nič = prázdny priebeh).
    pub fn z_textu(t: &str) -> Stav {
        let mut s = Stav::default();
        let mut riadky = t.lines();
        let Some(h) = riadky.next().filter(|h| h.starts_with(ZNACKA_STAVU)) else { return s };
        let pole =
            |k: &str| h.split('\t').find_map(|x| x.strip_prefix(k)?.strip_prefix('=')?.parse::<u32>().ok());
        s.den = pole("den").unwrap_or(0);
        s.dnes = pole("dnes").unwrap_or(0);
        for r in riadky {
            let c: Vec<&str> = r.split('\t').collect();
            if c.len() != 6 || !platne_id(c[0]) {
                continue;
            }
            let (Ok(tmdb), Ok(hladane), Ok(odlozene)) = (c[2].parse::<u64>(), c[3].parse(), c[4].parse())
            else {
                continue;
            };
            let obrazky = c[5]
                .split(',')
                .filter_map(|x| {
                    let (meno, den) = x.rsplit_once(':')?;
                    je_meno_pozadia(meno).then(|| Some((meno.to_string(), den.parse().ok()?)))?
                })
                .collect();
            s.tituly.insert(
                c[0].to_string(),
                ZaznamTitulu {
                    serial: c[1].starts_with('s'),
                    tmdb: (tmdb > 0).then_some(tmdb),
                    hladane,
                    odlozene,
                    obrazky,
                    bez_tmdb: c[1].ends_with('b'),
                },
            );
        }
        s
    }

    /// Nový deň – počet dnes od nuly.
    pub fn den(&mut self, den: u32) {
        if self.den != den {
            self.den = den;
            self.dnes = 0;
        }
    }

    /// Obrázky na karte podľa priebehu (meno súboru → id titulu).
    pub fn obrazky(&self) -> HashMap<String, String> {
        let mut m = HashMap::new();
        for (id, z) in &self.tituly {
            for (s, _) in &z.obrazky {
                m.insert(s.clone(), id.clone());
            }
        }
        m
    }
}

/// Čo treba s titulom urobiť.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Akcia {
    /// TMDB id nie je – jedno hľadanie podľa názvu a roka
    Hladaj,
    /// obrázky titulu TMDB
    Obrazky(u64),
}

/// Výber z toľkých prvých titulov stupňa (katalóg – najnovšie pridané prvé).
pub const OKNO_VYBERU: usize = 20;

/// **Výber titulu:** najprv tituly bez pozadia z TMDB, potom druhé, tretie ([`NAJVIAC_NA_TITUL`]); v rámci
/// stupňa náhodne (`nahodne`) z prvých [`OKNO_VYBERU`] v poradí katalógu (najnovšie najprv). Vynechá tituly
/// spracované či neúspešne hľadané pred menej ako [`ZNOVA_PO_DNOCH`] dňami; `plne` (miesto alebo počet súborov) =
/// nič nové. `None` = nič na práci.
pub fn vyber_titul<'a>(
    katalog: &'a [Titul],
    stav: &Stav,
    den: u32,
    plne: bool,
    nahodne: u64,
) -> Option<(&'a Titul, Akcia)> {
    if plne {
        return None;
    }
    let nedavno = |d: u32| d > 0 && den < d.saturating_add(ZNOVA_PO_DNOCH);
    let mut najnizsi = usize::MAX;
    let mut kandidati: Vec<(usize, Akcia)> = Vec::new();
    for (i, t) in katalog.iter().enumerate() {
        let z = stav.tituly.get(&t.id);
        if z.is_some_and(|z| nedavno(z.odlozene)) {
            continue;
        }
        let tmdb = t.tmdb.or(z.and_then(|z| z.tmdb));
        let akcia = match tmdb {
            Some(id) => Akcia::Obrazky(id),
            None if z.is_some_and(|z| nedavno(z.hladane)) => continue,
            None => Akcia::Hladaj,
        };
        let stupen = z.map_or(0, |z| z.obrazky.len());
        if stupen >= NAJVIAC_NA_TITUL || stupen > najnizsi {
            continue;
        }
        if stupen < najnizsi {
            najnizsi = stupen;
            kandidati.clear();
        }
        if kandidati.len() < OKNO_VYBERU {
            kandidati.push((i, akcia));
        }
    }
    if kandidati.is_empty() {
        return None;
    }
    let (i, a) = kandidati[(nahodne % kandidati.len() as u64) as usize];
    Some((&katalog[i], a))
}

// ---------------------------------------------------------------------------------------------------------------
// API TMDB
// ---------------------------------------------------------------------------------------------------------------

/// Pozadie zo zoznamu API (`backdrops`).
#[derive(Debug, Clone, PartialEq)]
pub struct PozadieApi {
    /// cesta súboru (`/abc.jpg`)
    pub cesta: String,
    /// jazyk textu v obrázku (`None` = bez textu)
    pub jazyk: Option<String>,
    pub sirka: u64,
    pub vyska: u64,
    pub hodnotenie: f64,
    pub hlasov: u64,
}

impl PozadieApi {
    /// Pomer 16 : 9 (1,778) s toleranciou.
    fn pomer_16_9(&self) -> bool {
        self.vyska > 0 && (1.74..=1.82).contains(&(self.sirka as f64 / self.vyska as f64))
    }
}

/// Pozadia z odpovede `/images` (`backdrops`); cesta mimo tvaru TMDB sa vynechá.
pub fn pozadia_z_json(j: &Json) -> Vec<PozadieApi> {
    j.kluc("backdrops")
        .map(Json::prvky)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|p| {
            let cesta = p.kluc("file_path")?.neprazdny_text()?;
            crate::register_titulov::je_cesta_tmdb(&cesta).then(|| PozadieApi {
                cesta,
                jazyk: p.kluc("iso_639_1").and_then(Json::neprazdny_text).map(|j| j.to_ascii_lowercase()),
                sirka: p.kluc("width").and_then(Json::cele).unwrap_or(0),
                vyska: p.kluc("height").and_then(Json::cele).unwrap_or(0),
                hodnotenie: p.kluc("vote_average").and_then(Json::desatinne).unwrap_or(0.0),
                hlasov: p.kluc("vote_count").and_then(Json::cele).unwrap_or(0),
            })
        })
        .collect()
}

/// **Výber pozadia:** len **bez textu** (jazyk `null`), JPEG, aspoň [`NAJMENSIA_SIRKA`], ešte nestiahnuté (`uz` –
/// cesty TMDB); pomer 16 : 9 pred iným, potom vyššie hodnotenie, viac hlasov, väčšia šírka. `None` = žiadne vhodné.
pub fn vyber_pozadia<'a>(p: &'a [PozadieApi], uz: &[String]) -> Option<&'a PozadieApi> {
    let vhodne = |x: &&PozadieApi| {
        x.jazyk.is_none() && x.sirka >= NAJMENSIA_SIRKA && je_cesta_tmdb(&x.cesta) && !uz.contains(&x.cesta)
    };
    p.iter().filter(vhodne).max_by(|a, b| {
        a.pomer_16_9()
            .cmp(&b.pomer_16_9())
            .then(a.hodnotenie.total_cmp(&b.hodnotenie))
            .then(a.hlasov.cmp(&b.hlasov))
            .then(a.sirka.cmp(&b.sirka))
            .then(b.cesta.cmp(&a.cesta))
    })
}

/// Adresa obrázka: `original`, ak má šírku najviac [`NAJVIAC_SIRKA_ORIGINALU`], inak `w1280` (rovnováha kvality
/// a dekódovania na X96).
pub fn adresa_obrazka(p: &PozadieApi) -> String {
    let velkost = if p.sirka <= NAJVIAC_SIRKA_ORIGINALU { "original" } else { "w1280" };
    format!("{OBRAZKY}{velkost}{}", p.cesta)
}

/// Kódovanie parametra adresy (RFC 3986 – nevyhradené znaky ostanú, ostatné bajty UTF-8 ako `%XX`).
fn zakoduj(t: &str) -> String {
    let mut r = String::new();
    for b in t.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            r.push(b as char);
        } else {
            r += &format!("%{b:02X}");
        }
    }
    r
}

/// Adresa a pole `Authorization` otázky API (token v4 v poli, kľúč v3 v `api_key`). Nesú kľúč – nikdy do záznamu.
fn s_klucom(mut adresa: String, kluc: &str) -> (String, Option<String>) {
    if sklenik_korene::sledovanie::je_token_tmdb(kluc) {
        return (adresa, Some(format!("Bearer {kluc}")));
    }
    adresa += if adresa.contains('?') { "&api_key=" } else { "?api_key=" };
    adresa += kluc;
    (adresa, None)
}

/// Adresa hľadania titulu podľa názvu (pôvodný pred názvom servera) a roka.
pub fn adresa_hladania(t: &Titul) -> String {
    let nazov = t.povodny.as_deref().unwrap_or(&t.nazov);
    let (druh, rok) = if t.serial { ("tv", "first_air_date_year") } else { ("movie", "year") };
    let mut a = format!("{API}search/{druh}?query={}&include_adult=false", zakoduj(nazov.trim()));
    if let Some(r) = t.rok.filter(|r| (1870..=2200).contains(r)) {
        a += &format!("&{rok}={r}");
    }
    a
}

/// Adresa zoznamu obrázkov titulu – len pozadia bez textu.
pub fn adresa_obrazkov(serial: bool, tmdb: u64) -> String {
    format!("{API}{}/{tmdb}/images?include_image_language=null", if serial { "tv" } else { "movie" })
}

/// Výsledok hľadania: titul s rovnakým názvom (názov servera či pôvodný, bez diakritiky a veľkosti) medzi prvými
/// piatimi; bez zhody prvý výsledok len pri známom roku (rok hľadanie už zúžil). `None` = nenašlo sa.
pub fn vysledok_hladania(j: &Json, t: &Titul) -> Option<u64> {
    let vysledky = j.kluc("results").map(Json::prvky).unwrap_or_default();
    let hladane: Vec<String> = [Some(&t.nazov), t.povodny.as_ref()]
        .into_iter()
        .flatten()
        .map(|n| crate::s3::kluc_nazvu(n))
        .collect();
    let id = |p: &Json| p.kluc("id").and_then(Json::cele).filter(|&i| i > 0);
    let zhoda = vysledky.iter().take(5).find(|p| {
        ["title", "original_title", "name", "original_name"]
            .iter()
            .filter_map(|k| p.kluc(k).and_then(Json::neprazdny_text))
            .any(|n| hladane.contains(&crate::s3::kluc_nazvu(&n)))
    });
    match zhoda {
        Some(p) => id(p),
        None if t.rok.is_some() => vysledky.first().and_then(|p| id(p)),
        None => None,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// tempo
// ---------------------------------------------------------------------------------------------------------------

/// **Tempo zberu:** krok najviac raz za [`KROK_KAZDYCH`]; po chybe ústup (`Retry-After`, inak od [`PRVY_USTUP`]
/// dvojnásobne do [`NAJDLHSI_USTUP`]).
#[derive(Debug, Clone, Default)]
pub struct Tempo {
    posledny: Option<Instant>,
    ustup_do: Option<Instant>,
    ustup: Duration,
    /// časy posledných odpovedí 429
    odpovede_429: Vec<Instant>,
}

impl Tempo {
    /// Koľko ešte čakať pred ďalším krokom (`None` = smie teraz).
    pub fn cakat(&self, teraz: Instant) -> Option<Duration> {
        let a = self.posledny.map(|t| t + ZdrojPozadia::Tmdb.odstup());
        let hranica = match (a, self.ustup_do) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        }?;
        (teraz < hranica).then(|| hranica - teraz)
    }

    /// Začiatok kroku.
    pub fn krok(&mut self, teraz: Instant) {
        self.posledny = Some(teraz);
    }

    /// Chyba siete, karty alebo servera (5xx) – ústup 5 min → 1 h.
    pub fn chyba(&mut self, teraz: Instant, retry_after: Option<Duration>) -> Duration {
        self.ustup = if self.ustup.is_zero() { PRVY_USTUP } else { (self.ustup * 2).min(NAJDLHSI_USTUP) };
        let d = retry_after.map_or(self.ustup, |r| r.min(NAJVIAC_RETRY_AFTER).max(self.ustup));
        self.ustup_do = Some(teraz + d);
        d
    }

    /// **429 (priveľa požiadaviek):** `Retry-After`, inak [`USTUP_429`]; [`NAJVIAC_429`]× za [`OKNO_429`] → pauza
    /// [`PAUZA_PO_429`].
    pub fn odstup_429(&mut self, teraz: Instant, retry_after: Option<Duration>) -> Duration {
        self.odpovede_429.retain(|&t| teraz.saturating_duration_since(t) < OKNO_429);
        self.odpovede_429.push(teraz);
        let mut d = retry_after.map_or(USTUP_429, |r| r.min(NAJVIAC_RETRY_AFTER).max(KROK_KAZDYCH));
        if self.odpovede_429.len() >= NAJVIAC_429 {
            d = d.max(PAUZA_PO_429);
        }
        self.ustup_do = Some(self.ustup_do.map_or(teraz + d, |u| u.max(teraz + d)));
        self.ustup_do.map_or(d, |u| u - teraz)
    }

    /// Úspech – ústup od začiatku.
    pub fn uspech(&mut self) {
        self.ustup = Duration::ZERO;
        self.ustup_do = None;
    }
}

// ---------------------------------------------------------------------------------------------------------------
// krok zberu
// ---------------------------------------------------------------------------------------------------------------

/// Počty do čiernej skrinky (len čísla).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Statistika {
    pub stiahnute: u32,
    pub hladani: u32,
    pub nenaslo: u32,
    pub bez_pozadia: u32,
    pub chyby: u32,
    /// odpovede 429 (priveľa požiadaviek)
    pub odstupy: u32,
    pub zmazane: u32,
    /// pozadia od zberača ([`prijmi`])
    pub prijate: u32,
    pub na_karte: usize,
    pub bajtov: u64,
    pub dnes: u32,
}

impl Statistika {
    /// Riadok `SETRIC_POZADIA_TMDB` – len čísla (nikdy názov, id, adresa ani kľúč).
    pub fn riadok(&self) -> String {
        format!(
            "SETRIC_POZADIA_TMDB stiahnute={} na_karte={} mb={} chyby={} odstupy_429={} dnes={} hladani={} \
             nenaslo={} bez_pozadia={} zmazane={} prijate={}",
            self.stiahnute,
            self.na_karte,
            self.bajtov >> 20,
            self.chyby,
            self.odstupy,
            self.dnes,
            self.hladani,
            self.nenaslo,
            self.bez_pozadia,
            self.zmazane,
            self.prijate
        )
    }
}

/// Výsledok kroku.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PoKroku {
    /// ešte nie (tempo, ústup, denný strop) – znova o toľko
    Cakaj(Duration),
    /// nič na práci (všetko hotové alebo plné úložisko)
    NicNaPraci,
    /// krok urobený (aj neúspešný bez chyby siete – nenašlo sa, bez pozadia)
    Hotovo,
    /// kľúč odmietnutý (401) – nič, kým nepríde iný kľúč
    KlucOdmietnuty,
    /// chyba siete, karty alebo odstup – ústup
    Chyba(Duration),
}

/// Súbory `.jpg` priečinka (meno, veľkosť, čas zmeny).
fn obrazky_v(dir: &Path) -> Vec<(String, u64, std::time::SystemTime)> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            let meno = e.file_name().to_string_lossy().into_owned();
            (m.is_file() && meno.ends_with(".jpg"))
                .then(|| (meno, m.len(), m.modified().unwrap_or(std::time::UNIX_EPOCH)))
        })
        .collect()
}

/// Atomický zápis (dočasný súbor, premenovanie).
fn zapis_atomicky(dir: &Path, meno: &str, d: &[u8]) -> io::Result<()> {
    let docasny = dir.join(format!("{meno}.tmp"));
    let r = std::fs::write(&docasny, d).and_then(|_| std::fs::rename(&docasny, dir.join(meno)));
    if r.is_err() {
        let _ = std::fs::remove_file(&docasny);
    }
    r
}

/// Voľné miesto oddielu priečinka (v skúškach náhrada).
pub type VolneMiesto = Box<dyn FnMut(&Path) -> Option<u64> + Send>;

/// **Zberač pozadí** – priebeh, tempo a počty; [`Zberac::krok`] urobí najviac jeden titul.
pub struct Zberac {
    pub stav: Stav,
    pub tempo: Tempo,
    pub stat: Statistika,
    nacitany: bool,
    nahodne: u64,
    volne: VolneMiesto,
}

impl Zberac {
    pub fn novy(semienko: u64, volne: VolneMiesto) -> Zberac {
        Zberac {
            stav: Stav::default(),
            tempo: Tempo::default(),
            stat: Statistika::default(),
            nacitany: false,
            nahodne: semienko | 1,
            volne,
        }
    }

    /// xorshift64* (Marsaglia 2003; Vigna 2016).
    fn dalsie_nahodne(&mut self) -> u64 {
        let mut x = self.nahodne;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.nahodne = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// **Údržba úložiska** (bez siete, len vlastné súbory): priebeh z karty (raz), obrázky staršie ako
    /// [`OBNOVIT_PO_DNOCH`] preč, záznamy bez súboru preč, limity počtu, bajtov a voľného miesta (najstaršie preč –
    /// titul sa odloží o [`ZNOVA_PO_DNOCH`], nikdy sťahovanie dookola). Pribalené pozadia sa nikdy nemažú. Vráti, či
    /// je úložisko plné (nič nové).
    fn udrzba(&mut self, dir: &Path, den: u32) -> bool {
        if !self.nacitany {
            self.nacitany = true;
            if let Ok(t) = std::fs::read_to_string(dir.join(SUBOR_STAVU)) {
                self.stav = Stav::z_textu(&t);
            }
        }
        self.stav.den(den);
        let mut zmena = false;
        // 120 dní (podmienky TMDB) – záznam aj súbor preč, titul príde znova na rad
        for z in self.stav.tituly.values_mut() {
            z.obrazky.retain(|(c, d)| {
                let stary = den >= d.saturating_add(OBNOVIT_PO_DNOCH);
                if stary {
                    let _ = std::fs::remove_file(dir.join(c));
                    zmena = true;
                }
                !stary
            });
        }
        let mapa = self.stav.obrazky();
        // len vlastné súbory (priebeh zberu); pribalené a od zberača ([`ZOZNAM`]) sa nikdy nemažú ani nerátajú do
        // limitov počtu a bajtov – len do voľného miesta oddielu
        let mut subory: Vec<_> = obrazky_v(dir).into_iter().filter(|s| mapa.contains_key(&s.0)).collect();
        let na_karte: HashSet<&str> = subory.iter().map(|s| s.0.as_str()).collect();
        for z in self.stav.tituly.values_mut() {
            let pred = z.obrazky.len();
            z.obrazky.retain(|(c, _)| na_karte.contains(c.as_str()));
            zmena |= z.obrazky.len() != pred;
        }
        // limity: najstaršie (čas zmeny) preč, kým je počet, bajty aj voľné miesto v poriadku
        subory.sort_by_key(|s| s.2);
        let mut volne = (self.volne)(dir);
        let mut bajtov: u64 = subory.iter().map(|s| s.1).sum();
        let mut n = subory.len();
        let rezerva = NAJVIAC_BAJTOV_OBRAZKA as u64;
        for (m, len, _) in &subory {
            let malo_miesta = volne.is_some_and(|v| v < NECHAT_VOLNE + rezerva);
            if n <= NAJVIAC_SUBOROV && bajtov <= NAJVIAC_BAJTOV && !malo_miesta {
                break;
            }
            if std::fs::remove_file(dir.join(m)).is_ok() {
                n -= 1;
                bajtov = bajtov.saturating_sub(*len);
                volne = volne.map(|v| v + len);
                self.stat.zmazane += 1;
                if let Some(id) = mapa.get(m)
                    && let Some(z) = self.stav.tituly.get_mut(id)
                {
                    z.obrazky.retain(|(c, _)| c != m);
                    z.odlozene = den;
                }
                zmena = true;
            }
        }
        self.stat.na_karte = n;
        self.stat.bajtov = bajtov;
        self.stat.dnes = self.stav.dnes;
        if zmena {
            let _ = zapis_atomicky(dir, SUBOR_STAVU, self.stav.na_text().as_bytes());
        }
        n >= NAJVIAC_SUBOROV
            || bajtov + rezerva > NAJVIAC_BAJTOV
            || volne.is_none_or(|v| v < NECHAT_VOLNE + rezerva)
    }

    /// **Jeden krok zberu:** tempo a denný strop, údržba (karta), výber titulu, najviac 2 otázky API a 1 obrázok
    /// (bez karty), zápis obrázka a priebehu (karta). Karta sa počas siete nedrží.
    pub fn krok(
        &mut self,
        teraz: Instant,
        den: u32,
        katalog: &[Titul],
        kluc: &str,
        otvor: &mut dyn FnMut() -> Option<Box<dyn Priecinok>>,
        st: &mut dyn Stahovac,
    ) -> PoKroku {
        if let Some(d) = self.tempo.cakat(teraz) {
            return PoKroku::Cakaj(d);
        }
        let plne = {
            let Some(o) = otvor() else {
                self.stat.chyby += 1;
                return PoKroku::Chyba(self.tempo.chyba(teraz, None));
            };
            let plne = self.udrzba(o.cesta(), den);
            // H484: pozadia od zberača v domácej sieti (bez TMDB a bez denného stropu)
            self.prijmi_cakajuce(o.cesta(), den);
            plne
        };
        if ZdrojPozadia::Tmdb.denny_limit().is_some_and(|l| self.stav.dnes >= l) {
            return PoKroku::Cakaj(Duration::from_secs(3600));
        }
        let r = self.dalsie_nahodne();
        let Some((t, akcia)) = vyber_titul(katalog, &self.stav, den, plne, r) else {
            return PoKroku::NicNaPraci;
        };
        let t = t.clone();
        self.tempo.krok(teraz);
        let mut z = self.stav.tituly.get(&t.id).cloned().unwrap_or_default();
        z.serial = t.serial;
        let tmdb = match akcia {
            Akcia::Obrazky(id) => id,
            Akcia::Hladaj => {
                self.stat.hladani += 1;
                match api(st, &adresa_hladania(&t), kluc) {
                    Ok(Some(j)) => {
                        z.hladane = den;
                        z.tmdb = vysledok_hladania(&j, &t);
                        match z.tmdb {
                            Some(id) => id,
                            None => {
                                self.stat.nenaslo += 1;
                                z.bez_tmdb = true;
                                return self.uloz(otvor, &t.id, z, None, teraz);
                            }
                        }
                    }
                    Ok(None) => {
                        z.hladane = den;
                        z.bez_tmdb = true;
                        self.stat.nenaslo += 1;
                        return self.uloz(otvor, &t.id, z, None, teraz);
                    }
                    Err(e) => return self.chyba(e, teraz),
                }
            }
        };
        let pozadia = match api(st, &adresa_obrazkov(t.serial, tmdb), kluc) {
            Ok(Some(j)) => pozadia_z_json(&j),
            // TMDB titul nepozná – znova o 30 dní (aj nové hľadanie, ak id bolo z hľadania)
            Ok(None) => Vec::new(),
            Err(e) => return self.chyba(e, teraz),
        };
        let mena: HashSet<&str> = z.obrazky.iter().map(|(s, _)| s.as_str()).collect();
        let uz: Vec<String> = pozadia
            .iter()
            .filter(|p| meno_suboru(t.serial, tmdb, &p.cesta).is_some_and(|m| mena.contains(m.as_str())))
            .map(|p| p.cesta.clone())
            .collect();
        drop(mena);
        let Some(p) = vyber_pozadia(&pozadia, &uz).cloned() else {
            z.odlozene = den;
            z.bez_tmdb = true;
            self.stat.bez_pozadia += 1;
            return self.uloz(otvor, &t.id, z, None, teraz);
        };
        let adresa = adresa_obrazka(&p);
        let r = st.stiahni(&adresa, NAJVIAC_BAJTOV_OBRAZKA + 1, Some(je_adresa_tmdb));
        let c = st.casy();
        let d = match r {
            Ok(d) if c.stav == 0 || c.stav / 100 == 2 => d,
            // súbor na serveri TMDB už nie je – titul o 30 dní znova (iné pozadie)
            _ if c.stav == 404 => {
                z.odlozene = den;
                z.bez_tmdb = true;
                self.stat.bez_pozadia += 1;
                return self.uloz(otvor, &t.id, z, None, teraz);
            }
            _ => return self.chyba(ChybaSiete::from_stav(c.stav, c.opakovat_po), teraz),
        };
        // len JPEG do limitu, bez prekódovania; iné = bez vhodného pozadia
        let jpeg = d.len() <= NAJVIAC_BAJTOV_OBRAZKA
            && orchidea_formaty::rozpoznaj(&d) == Some(orchidea_formaty::Format::Jpeg);
        if !jpeg {
            z.odlozene = den;
            z.bez_tmdb = true;
            self.stat.bez_pozadia += 1;
            return self.uloz(otvor, &t.id, z, None, teraz);
        }
        let Some(meno) = meno_suboru(t.serial, tmdb, &p.cesta) else {
            z.odlozene = den;
            return self.uloz(otvor, &t.id, z, None, teraz);
        };
        z.obrazky.push((meno.clone(), den));
        z.odlozene = den;
        z.bez_tmdb = false;
        self.stav.dnes += 1;
        self.stat.stiahnute += 1;
        self.stat.dnes = self.stav.dnes;
        self.uloz(otvor, &t.id, z, Some((meno, d)), teraz)
    }

    /// **H484:** pozadia prijaté cez [`prijmi`] na kartu a do priebehu (najviac toľko, koľko dovolia limity).
    fn prijmi_cakajuce(&mut self, dir: &Path, den: u32) {
        let prijate = s_prijatymi(std::mem::take);
        let mut zmena = false;
        for p in prijate {
            if self.stat.na_karte >= NAJVIAC_SUBOROV
                || self.stat.bajtov + p.data.len() as u64 > NAJVIAC_BAJTOV
                || zapis_atomicky(dir, &p.meno, &p.data).is_err()
            {
                continue;
            }
            let z = self.stav.tituly.entry(p.id_s3.clone()).or_default();
            z.serial = p.serial;
            z.tmdb = Some(p.tmdb);
            z.odlozene = den;
            z.bez_tmdb = false;
            if !z.obrazky.iter().any(|(s, _)| *s == p.meno) {
                z.obrazky.push((p.meno, den));
                self.stat.na_karte += 1;
                self.stat.bajtov += p.data.len() as u64;
            }
            self.stat.prijate += 1;
            zmena = true;
        }
        if zmena {
            let _ = zapis_atomicky(dir, SUBOR_STAVU, self.stav.na_text().as_bytes());
        }
    }

    fn chyba(&mut self, e: ChybaSiete, teraz: Instant) -> PoKroku {
        match e {
            ChybaSiete::Odmietnuty => PoKroku::KlucOdmietnuty,
            ChybaSiete::Odstup(ra) => {
                self.stat.chyby += 1;
                self.stat.odstupy += 1;
                PoKroku::Chyba(self.tempo.odstup_429(teraz, ra))
            }
            ChybaSiete::Docasne(ra) => {
                self.stat.chyby += 1;
                PoKroku::Chyba(self.tempo.chyba(teraz, ra))
            }
        }
    }

    /// Zápis obrázka (ak je) a priebehu – karta len na čas zápisu.
    fn uloz(
        &mut self,
        otvor: &mut dyn FnMut() -> Option<Box<dyn Priecinok>>,
        id: &str,
        mut z: ZaznamTitulu,
        obrazok: Option<(String, Vec<u8>)>,
        teraz: Instant,
    ) -> PoKroku {
        let Some(o) = otvor() else {
            self.stat.chyby += 1;
            return PoKroku::Chyba(self.tempo.chyba(teraz, None));
        };
        if let Some((m, d)) = obrazok {
            if zapis_atomicky(o.cesta(), &m, &d).is_err() {
                z.obrazky.pop();
                self.stav.dnes = self.stav.dnes.saturating_sub(1);
                self.stat.stiahnute = self.stat.stiahnute.saturating_sub(1);
                self.stat.chyby += 1;
                self.stav.tituly.insert(id.to_string(), z);
                return PoKroku::Chyba(self.tempo.chyba(teraz, None));
            }
            self.stat.na_karte += 1;
            self.stat.bajtov += d.len() as u64;
        }
        self.stav.tituly.insert(id.to_string(), z);
        let _ = zapis_atomicky(o.cesta(), SUBOR_STAVU, self.stav.na_text().as_bytes());
        self.tempo.uspech();
        PoKroku::Hotovo
    }
}

/// **H484 – pozadie odinakiaľ** (zberač v domácej sieti stiahol z TMDB za krabičku): id položky Kinovne, druh, TMDB
/// id, meno súboru ([`meno_suboru`] – zdieľateľné) a bajty JPEG (bez prekódovania).
pub struct PrijatePozadie {
    pub id_s3: String,
    pub serial: bool,
    pub tmdb: u64,
    pub meno: String,
    pub data: Vec<u8>,
}

/// Čakajúce prijaté pozadia (najviac [`NAJVIAC_PRIJATYCH`]).
#[cfg(not(test))]
static PRIJATE: Mutex<Vec<PrijatePozadie>> = Mutex::new(Vec::new());
#[cfg(test)]
thread_local! {
    /// Každá skúška má svoju frontu – bežia naraz a brali by si pozadia navzájom.
    static PRIJATE: Mutex<Vec<PrijatePozadie>> = const { Mutex::new(Vec::new()) };
}

fn s_prijatymi<T>(f: impl FnOnce(&mut Vec<PrijatePozadie>) -> T) -> T {
    let sprav = |q: &Mutex<Vec<PrijatePozadie>>| f(&mut q.lock().unwrap_or_else(|e| e.into_inner()));
    #[cfg(not(test))]
    return sprav(&PRIJATE);
    #[cfg(test)]
    PRIJATE.with(sprav)
}

/// Najviac čakajúcich prijatých pozadí (RAM).
pub const NAJVIAC_PRIJATYCH: usize = 20;

/// **Rozhranie na uloženie pozadia (H484):** overí meno, id a JPEG a zaradí pozadie – vlákno zberača ho pri najbližšom
/// kroku zapíše do [`PRIECINOK`] a do [`SUBOR_STAVU`] (karta sa tak zapisuje len z jedného vlákna). `false` =
/// neplatné alebo plná fronta. Zberač musí bežať (kľúč TMDB – [`zapni`]).
#[cfg_attr(not(test), allow(dead_code))]
pub fn prijmi(p: PrijatePozadie) -> bool {
    let ok = platne_id(&p.id_s3)
        && p.tmdb > 0
        && je_meno_pozadia(&p.meno)
        && p.meno.starts_with(&format!("tmdb-{}-{}-", if p.serial { "s" } else { "f" }, p.tmdb))
        && p.data.len() <= NAJVIAC_BAJTOV_OBRAZKA
        && orchidea_formaty::rozpoznaj(&p.data) == Some(orchidea_formaty::Format::Jpeg);
    s_prijatymi(|q| {
        let miesto = ok && q.len() < NAJVIAC_PRIJATYCH;
        if miesto {
            q.push(p);
        }
        miesto
    })
}

/// Chyba otázky na TMDB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChybaSiete {
    /// kľúč odmietnutý (401)
    Odmietnuty,
    /// priveľa požiadaviek (429) s `Retry-After`
    Odstup(Option<Duration>),
    /// sieť, server (5xx – 503 s `Retry-After`)
    Docasne(Option<Duration>),
}

impl ChybaSiete {
    fn from_stav(stav: u16, opakovat_po: Option<Duration>) -> ChybaSiete {
        match stav {
            401 => ChybaSiete::Odmietnuty,
            429 => ChybaSiete::Odstup(opakovat_po),
            503 => ChybaSiete::Docasne(opakovat_po),
            _ => ChybaSiete::Docasne(None),
        }
    }
}

/// `User-Agent` otázok na API TMDB – ORCHIDEA s verziou (len bezpečné znaky).
fn user_agent() -> String {
    let v: String = crate::aktualizacia::verzia()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .take(40)
        .collect();
    format!("ORCHIDEA/{}", if v.is_empty() { "0" } else { &v })
}

/// Jedna otázka na API TMDB v tempe procesu (spoločné s plagátmi H64). `Ok(None)` = 404 (titul TMDB nepozná).
fn api(st: &mut dyn Stahovac, adresa: &str, kluc: &str) -> Result<Option<Json>, ChybaSiete> {
    use crate::tempo::{self, Sluzba};
    if !je_adresa_tmdb(adresa) {
        return Err(ChybaSiete::Docasne(None));
    }
    if !cfg!(test) && tempo::cakaj(Sluzba::ApiTmdb, Duration::from_secs(2)).is_err() {
        return Err(ChybaSiete::Docasne(None));
    }
    let (a, auth) = s_klucom(adresa.to_string(), kluc);
    let ua = user_agent();
    let mut polia: Vec<(&str, &str)> = vec![("User-Agent", ua.as_str())];
    polia.extend(auth.as_deref().map(|x| ("Authorization", x)));
    let r = st.ziadaj_api(&a, &polia, NAJVIAC_BAJTOV_API);
    let c = st.casy();
    match c.stav {
        200..=299 => {
            if !cfg!(test) {
                tempo::uspech(Sluzba::ApiTmdb);
            }
            let b = r.map_err(|_| ChybaSiete::Docasne(None))?;
            orchidea_media::json::rozober(&b).map(Some).map_err(|_| ChybaSiete::Docasne(None))
        }
        404 => Ok(None),
        429 | 503 => {
            if !cfg!(test) {
                tempo::odstup(Sluzba::ApiTmdb, c.opakovat_po);
            }
            Err(ChybaSiete::from_stav(c.stav, c.opakovat_po))
        }
        s => Err(ChybaSiete::from_stav(s, None)),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// zdroje pozadí – poradie
// ---------------------------------------------------------------------------------------------------------------

/// **Zdroje pozadí šetriča v poradí** (vlastník 27. 12.: „aby sa nevyťažovalo iba jedno, najmenej Kinovňa“; 17:50:
/// „krabička sama nesťahuje … ja pribalím všetko“): (1) **pribalené** na kľúči (súkromný obraz – [`ZOZNAM`] v
/// [`PRIECINOK`]), (2) **zberač** v domácej sieti (H484 – [`prijmi`] alebo ten istý priečinok a [`ZOZNAM`]), (3)
/// vlastný zber z **TMDB** len pri `setric_pozadia_sama=ano`. **Kinovňa (server S3) pre šetrič nikdy.** Ďalší zdroj
/// (napr. fanart.tv) = nový člen s vlastným [`ZdrojPozadia::denny_limit`] a [`ZdrojPozadia::odstup`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))] // pribalené a zberač zatiaľ bez vlastnej logiky (H484 ich zapojí)
pub enum ZdrojPozadia {
    Pribalene,
    Zberac,
    Tmdb,
}

/// Poradie zdrojov (prvý má prednosť).
#[cfg_attr(not(test), allow(dead_code))]
pub const PORADIE_ZDROJOV: [ZdrojPozadia; 3] =
    [ZdrojPozadia::Pribalene, ZdrojPozadia::Zberac, ZdrojPozadia::Tmdb];

impl ZdrojPozadia {
    /// Najviac nových obrázkov za deň (`None` = bez stropu – z karty a zo zberača v domácej sieti nič von).
    pub fn denny_limit(self) -> Option<u32> {
        match self {
            ZdrojPozadia::Pribalene | ZdrojPozadia::Zberac => None,
            ZdrojPozadia::Tmdb => Some(NAJVIAC_ZA_DEN),
        }
    }

    /// Najmenší odstup dvoch požiadaviek zdroja na sieť.
    pub fn odstup(self) -> Duration {
        match self {
            ZdrojPozadia::Pribalene | ZdrojPozadia::Zberac => Duration::ZERO,
            ZdrojPozadia::Tmdb => KROK_KAZDYCH,
        }
    }

    /// Smie zdroj podľa výslovnej voľby vlastníka niečo sťahovať sám? (`sama` = `setric_pozadia_sama=ano`)
    pub fn povoleny(self, sama: bool) -> bool {
        match self {
            ZdrojPozadia::Pribalene | ZdrojPozadia::Zberac => true,
            ZdrojPozadia::Tmdb => sama,
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// vlákno na krabičke
// ---------------------------------------------------------------------------------------------------------------

/// Deň (UNIX dni), keď hodiny majú čas zo siete (aj pre klienta zberača H485).
pub(crate) fn den_zo_siete() -> Option<u32> {
    crate::aktualizacia_pouzivatel::miestny_cas()?;
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    u32::try_from(s / 86_400).ok()
}

/// Odtlačok kľúča (FNV-1a) – len „ten istý kľúč“, nikdy do záznamu.
fn odtlacok(k: &str) -> u64 {
    k.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01B3))
}

/// **Brána pred krokom:** bez kľúča nič, odmietnutý kľúč (401 – ten istý odtlačok) nič, kým nepríde iný; keď niečo
/// hrá, je kláves menej ako 2 min, teplo nad stropom (`smie` = `false`) alebo správca drží prácu na pozadí
/// (predchladenie) – pauza. `Err(čakať)`.
pub fn brana(
    kluc: Option<&str>,
    odmietnuty: Option<u64>,
    smie: bool,
    predchladenie: bool,
) -> Result<(), Duration> {
    match kluc {
        None => Err(Duration::from_secs(600)),
        Some(k) if odmietnuty == Some(odtlacok(k)) => Err(Duration::from_secs(600)),
        Some(_) if !smie || predchladenie => Err(Duration::from_secs(180)),
        Some(_) => Ok(()),
    }
}

static SPUSTENY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// **Hostiteľ (Domov, raz za minútu, len pri `setric_pozadia_sama=ano`):** s kľúčom TMDB spustí zberač (raz za
/// proces; potom beží sám aj počas šetriča a v pohotovosti) a vráti `true`. Bez kľúča `false`.
/// `nahradny` – katalóg, kým vlákno S3 nezverejní uloženú knižnicu; `smie` – nič nehrá, pokoj, teplo pod stropom.
pub fn zapni(nahradny: fn() -> Vec<Titul>, smie: fn() -> bool) -> bool {
    if crate::pozrete::kluc_tmdb().is_none() {
        return false;
    }
    if !SPUSTENY.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let r = std::thread::Builder::new().name("pozadia-tmdb".into()).spawn(move || vlakno(nahradny, smie));
        if r.is_err() {
            SPUSTENY.store(false, std::sync::atomic::Ordering::SeqCst);
        }
    }
    true
}

fn vlakno(nahradny: fn() -> Vec<Titul>, smie: fn() -> bool) {
    let _ = crate::sys::nizka_priorita();
    let semienko = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0x5eed, |d| d.as_nanos() as u64)
        ^ u64::from(std::process::id()).rotate_left(32);
    let mut z = Zberac::novy(semienko, Box::new(|d| crate::sys::volne_bajty(&d.to_string_lossy()).ok()));
    let mut st = crate::plagaty::StahovacSiete::default();
    let mut odmietnuty: Option<u64> = None;
    let mut riadok_kedy: Option<Instant> = None;
    let mut posledna_stat: Option<Statistika> = None;
    let mut cakaj = Duration::from_secs(60);
    loop {
        std::thread::sleep(cakaj);
        cakaj = KROK_KAZDYCH;
        let teraz = Instant::now();
        if riadok_kedy.is_none_or(|t| teraz >= t + RIADOK_KAZDYCH) && posledna_stat.as_ref() != Some(&z.stat)
        {
            riadok_kedy = Some(teraz);
            posledna_stat = Some(z.stat.clone());
            println!("{}", z.stat.riadok());
        }
        let kluc = crate::pozrete::kluc_tmdb();
        if let Err(d) =
            brana(kluc.as_ref().map(|k| k.odhal()), odmietnuty, smie(), crate::predchladenie::drzi())
        {
            cakaj = d;
            continue;
        }
        let Some(kluc) = kluc else { continue };
        let Some(den) = den_zo_siete() else {
            cakaj = Duration::from_secs(300);
            continue;
        };
        let k = katalog_kniznice();
        let nahrada;
        let katalog: &[Titul] = if k.is_empty() {
            nahrada = nahradny();
            &nahrada
        } else {
            &k
        };
        if katalog.is_empty() {
            cakaj = Duration::from_secs(600);
            continue;
        }
        let Some(karta) = crate::pocasie_domova::karta() else {
            cakaj = Duration::from_secs(600);
            continue;
        };
        let mut otvor =
            || karta.0.otvor_na_datovom(PRIECINOK).ok().map(|o| Box::new(o) as Box<dyn Priecinok>);
        cakaj = match z.krok(teraz, den, katalog, kluc.odhal(), &mut otvor, &mut st) {
            PoKroku::Cakaj(d) => d.max(Duration::from_secs(1)),
            PoKroku::NicNaPraci => Duration::from_secs(3600),
            PoKroku::Hotovo => KROK_KAZDYCH,
            PoKroku::KlucOdmietnuty => {
                odmietnuty = Some(odtlacok(kluc.odhal()));
                println!("SETRIC_POZADIA_TMDB kluc=odmietnuty – zber stojí, kým nepríde iný kľúč");
                Duration::from_secs(600)
            }
            PoKroku::Chyba(d) => d,
        };
    }
}

// ---------------------------------------------------------------------------------------------------------------
// šetrič – pozadia z karty a vrecko
// ---------------------------------------------------------------------------------------------------------------

/// **Vrecko** – poradie obrázkov šetriča bez opakovania: zamiešané všetky, každý raz, až potom nové zamiešanie
/// (nezačne obrázkom, ktorý bol práve posledný). Nové obrázky idú na náhodné miesto do nezobrazenej časti,
/// zmiznuté sa vynechajú. Mená sú odtlačky (nikdy názov titulu).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Vrecko {
    pub poradie: Vec<String>,
    pub ukazovatel: usize,
    stav: u64,
}

impl Vrecko {
    pub fn nove(semienko: u64) -> Vrecko {
        Vrecko { poradie: Vec::new(), ukazovatel: 0, stav: semienko | 1 }
    }

    fn nahodne(&mut self) -> u64 {
        let mut x = self.stav;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.stav = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Zosúladí s menami šetriča; vráti, či sa poradie zmenilo.
    pub fn zosulad(&mut self, mena: &[String]) -> bool {
        let terajsie: HashSet<&str> = mena.iter().map(String::as_str).collect();
        let pred = self.poradie.len();
        let stary = self.ukazovatel.min(pred);
        let mut novy = stary;
        let mut i = 0;
        // zmiznuté preč; ukazovateľ sa posunie o zmiznuté pred ním (zobrazené ostanú zobrazené)
        self.poradie.retain(|m| {
            let ostava = terajsie.contains(m.as_str());
            if !ostava && i < stary {
                novy -= 1;
            }
            i += 1;
            ostava
        });
        self.ukazovatel = novy;
        let zmazane = pred != self.poradie.len();
        let v_poradi: HashSet<String> = self.poradie.iter().cloned().collect();
        let mut nove: Vec<&String> = mena.iter().filter(|m| !v_poradi.contains(*m)).collect();
        nove.sort();
        nove.dedup();
        for m in &nove {
            let zvysok = self.poradie.len() - self.ukazovatel;
            let pozicia = self.ukazovatel + (self.nahodne() % (zvysok as u64 + 1)) as usize;
            self.poradie.insert(pozicia, (*m).clone());
        }
        zmazane || !nove.is_empty()
    }

    /// Ďalší obrázok (nové zamiešanie po prejdení všetkých); `None` = prázdne.
    pub fn dalsie(&mut self) -> Option<String> {
        if self.poradie.is_empty() {
            return None;
        }
        if self.ukazovatel >= self.poradie.len() {
            let posledne = self.poradie.last().cloned();
            for i in (1..self.poradie.len()).rev() {
                let j = (self.nahodne() % (i as u64 + 1)) as usize;
                self.poradie.swap(i, j);
            }
            if self.poradie.len() > 1 && self.poradie.first() == posledne.as_ref() {
                let n = self.poradie.len();
                self.poradie.swap(0, n - 1);
            }
            self.ukazovatel = 0;
        }
        let m = self.poradie[self.ukazovatel].clone();
        self.ukazovatel += 1;
        Some(m)
    }

    /// Odtlačok poradia (ukazovateľ platí len k tomuto poradiu).
    pub fn odtlacok(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for m in &self.poradie {
            for b in m.bytes().chain(*b"\n") {
                h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        h
    }

    /// Text poradia (hlavička, mená).
    pub fn na_text(&self) -> String {
        let mut r = format!("{ZNACKA_VRECKA}\n");
        for m in &self.poradie {
            r += m;
            r.push('\n');
        }
        r
    }

    /// Text ukazovateľa (ukazovateľ a odtlačok poradia).
    pub fn ukazovatel_text(&self) -> String {
        format!("{}\t{:016x}\n", self.ukazovatel, self.odtlacok())
    }

    /// Vrecko z textu poradia a ukazovateľa (iný odtlačok = od začiatku poradia).
    pub fn z_textu(poradie: &str, ukazovatel: Option<&str>, semienko: u64) -> Vrecko {
        let mut v = Vrecko::nove(semienko);
        let mut r = poradie.lines();
        if r.next() != Some(ZNACKA_VRECKA) {
            return v;
        }
        v.poradie = r.filter(|m| !m.is_empty() && m.len() <= 200).map(String::from).collect();
        if let Some((u, o)) = ukazovatel.and_then(|u| u.trim().split_once('\t'))
            && u64::from_str_radix(o, 16).ok() == Some(v.odtlacok())
        {
            v.ukazovatel = u.parse::<usize>().unwrap_or(0).min(v.poradie.len());
        }
        v
    }
}

/// **Zoznam pribalených pozadí a pozadí od zberača** v [`PRIECINOK`] (formát zberača H484, CRLF aj LF, `#` =
/// poznámka): `súbor|druh|tmdb|id položky S3|rok|názov|pôvodný názov|dátum stiahnutia|…` – šetrič berie súbor, druh,
/// id položky (OK → detail), rok, názvy a dátum; ďalšie polia (SHA-256, cesta, bajty, knižnica) toleruje.
pub const ZOZNAM: &str = "ZOZNAM.TXT";

/// Pribalené pozadie: meno súboru, titul (id môže byť prázdne – OK potom detail neotvorí), deň stiahnutia z TMDB.
pub type Pribalene = (String, Titul, Option<u32>);

/// Deň (UNIX dni) z `RRRR-MM-DD` (občiansky kalendár – algoritmus „days from civil“, H. Hinnant).
pub fn den_z_datumu(t: &str) -> Option<u32> {
    let mut p = t.trim().split('-');
    let (y, m, d): (i64, i64, i64) =
        (p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?);
    if p.next().is_some() || !(1970..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    u32::try_from(era * 146_097 + doe - 719_468).ok()
}

/// Riadky [`ZOZNAM`] (neplatné sa vynechajú).
pub fn zoznam_pribalenych(text: &str) -> Vec<Pribalene> {
    text.lines()
        .map(|r| r.trim_end_matches('\r'))
        .filter(|r| !r.starts_with('#'))
        .filter_map(|r| {
            let p: Vec<&str> = r.split('|').collect();
            if p.len() < 8 || !je_meno_pozadia(p[0]) {
                return None;
            }
            let serial = match p[1] {
                "film" | "f" | "movie" => false,
                "serial" | "s" | "tv" | "series" => true,
                _ => return None,
            };
            let id = if platne_id(p[3]) && !p[3].contains(' ') { p[3].to_string() } else { String::new() };
            let nazov = if p[5].trim().is_empty() { p[6] } else { p[5] };
            let t = Titul {
                id,
                serial,
                nazov: nazov.trim().to_string(),
                povodny: Some(p[6].trim().to_string()).filter(|x| !x.is_empty()),
                rok: p[4].parse().ok(),
                tmdb: p[2].parse().ok().filter(|&n| n > 0),
            };
            Some((p[0].to_string(), t, den_z_datumu(p[7])))
        })
        .collect()
}

/// **Obrázky pre šetrič** (meno súboru, titul): pribalené a od zberača ([`ZOZNAM`]) a vlastný zber ([`Stav`]) –
/// len súbory, ktoré na karte sú, každý raz. Titul z katalógu Kinovne (názov podľa servera – H238), inak z riadku
/// zoznamu; vlastný zber len pre tituly katalógu. **Podmienky TMDB:** obrázok starší ako [`OBNOVIT_PO_DNOCH`] dní od
/// stiahnutia sa neukáže (`dnes` – deň zo siete; bez času sa vek neposudzuje).
pub fn obrazky_pre_setric(
    stav: &Stav,
    pribalene: &[Pribalene],
    katalog: &[Titul],
    na_karte: &HashSet<String>,
    dnes: Option<u32>,
) -> Vec<(String, Titul)> {
    let tituly: HashMap<&str, &Titul> = katalog.iter().map(|t| (t.id.as_str(), t)).collect();
    let mut videne = HashSet::new();
    let mut v: Vec<(String, Titul)> = Vec::new();
    for (m, t, den) in pribalene {
        let stary = dnes.zip(*den).is_some_and(|(d, s)| d >= s.saturating_add(OBNOVIT_PO_DNOCH));
        if stary || !na_karte.contains(m) || !videne.insert(m.clone()) {
            continue;
        }
        let t = tituly
            .get(t.id.as_str())
            .filter(|_| !t.id.is_empty())
            .map_or_else(|| t.clone(), |k| (*k).clone());
        v.push((m.clone(), t));
    }
    for (m, id) in stav.obrazky() {
        if na_karte.contains(&m)
            && let Some(t) = tituly.get(id.as_str())
            && videne.insert(m.clone())
        {
            v.push((m, (*t).clone()));
        }
    }
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

/// Bajty súboru priečinka podľa mena.
pub type CitajBajty = Box<dyn Fn(&str) -> Option<Vec<u8>> + Send>;
/// Text súboru priečinka podľa mena.
pub type CitajText = Box<dyn Fn(&str) -> Option<String> + Send>;
/// Zápis textu do súboru priečinka (meno, text).
pub type ZapisText = Box<dyn Fn(&str, &str) + Send>;

/// **Šetrič Filmy:** pozadia na karte (pribalené, od zberača, z TMDB) a uloženie vrecka – na krabičke 2. oddiel karty len na čas volania.
pub struct PozadiaPreSetric {
    /// obrázky (meno súboru, titul) – pribalené, od zberača, vlastný zber; katalóg a súbory na karte
    pub zoznam: Box<dyn Fn() -> Vec<(String, Titul)> + Send>,
    /// bajty obrázka
    pub citaj: CitajBajty,
    /// súbor priečinka (vrecko) – čítanie a zápis
    pub citaj_subor: CitajText,
    pub zapis_subor: ZapisText,
}

impl PozadiaPreSetric {
    /// Obyčajný priečinok (skúšky); `katalog` – tituly.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn v_priecinku(dir: PathBuf, katalog: Vec<Titul>) -> PozadiaPreSetric {
        let (d1, d2, d3, d4) = (dir.clone(), dir.clone(), dir.clone(), dir);
        PozadiaPreSetric {
            zoznam: Box::new(move || zoznam_v(&d1, &katalog, None)),
            citaj: Box::new(move |m| std::fs::read(d2.join(m)).ok().filter(|d| !d.is_empty())),
            citaj_subor: Box::new(move |m| std::fs::read_to_string(d3.join(m)).ok()),
            zapis_subor: Box::new(move |m, t| {
                let _ = std::fs::create_dir_all(&d4);
                let _ = zapis_atomicky(&d4, m, t.as_bytes());
            }),
        }
    }

    /// Krabička: čítanie len na čítanie, zápis vrecka na zápis; katalóg uloženej knižnice (inak `nahradny`).
    pub fn na_karte(nahradny: Box<dyn Fn() -> Vec<Titul> + Send>) -> PozadiaPreSetric {
        let otvor =
            || crate::pocasie_domova::karta().and_then(|k| k.0.otvor_na_datovom_citanie(PRIECINOK).ok());
        PozadiaPreSetric {
            zoznam: Box::new(move || {
                let k = katalog_kniznice();
                let katalog: Vec<Titul> = if k.is_empty() { nahradny() } else { k.as_ref().clone() };
                otvor().map(|o| zoznam_v(o.priecinok(), &katalog, den_zo_siete())).unwrap_or_default()
            }),
            citaj: Box::new(move |m| {
                otvor().and_then(|o| std::fs::read(o.priecinok().join(m)).ok()).filter(|d| !d.is_empty())
            }),
            citaj_subor: Box::new(move |m| {
                otvor().and_then(|o| std::fs::read_to_string(o.priecinok().join(m)).ok())
            }),
            zapis_subor: Box::new(|m, t| {
                if let Some(o) =
                    crate::pocasie_domova::karta().and_then(|k| k.0.otvor_na_datovom(PRIECINOK).ok())
                {
                    let _ = zapis_atomicky(o.priecinok(), m, t.as_bytes());
                }
            }),
        }
    }
}

/// Obrázky pre šetrič v priečinku – zoznam pribalených, priebeh vlastného zberu, súbory a katalóg.
fn zoznam_v(dir: &Path, katalog: &[Titul], dnes: Option<u32>) -> Vec<(String, Titul)> {
    let stav = std::fs::read_to_string(dir.join(SUBOR_STAVU)).map(|t| Stav::z_textu(&t)).unwrap_or_default();
    let pribalene =
        std::fs::read_to_string(dir.join(ZOZNAM)).map(|t| zoznam_pribalenych(&t)).unwrap_or_default();
    let na_karte: HashSet<String> = obrazky_v(dir).into_iter().filter(|s| s.1 > 0).map(|s| s.0).collect();
    obrazky_pre_setric(&stav, &pribalene, katalog, &na_karte, dnes)
}

#[cfg(test)]
#[path = "setric_pozadia_tmdb/skusky.rs"]
mod skusky;
