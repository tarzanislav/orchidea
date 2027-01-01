//! **H484 – zdroje pozadí šetriča Filmy (strana zberača): rozhranie [`ZdrojPozadi`], strážca tempa [`Strazca`]
//! a zdroj TMDB** ([`Tmdb`]). Vlastník 27. 12. 2026: „nech je program šetrný k TMDB, nech nás nebloknú“; „treba to
//! prepojiť, aby sa nevyťažovalo iba jedno, najmenej Kinovňa“.
//!
//! - **Každý zdroj má vlastné limity** – meno, denný strop titulov, tempo požiadaviek, ústup – a povie, či titul
//!   vie (podľa TMDB/IMDb id alebo hľadaním). Zberač ([`crate::pozadia_tmdb`]) pre každý titul vyberie zdroj, ktorý
//!   ho vie, nie je v ústupe a má **dnes najviac voľného limitu**; dnešné počty na zdroj sú v `POKUSY.TXT`.
//! - **Dnes zapojený len TMDB.** Miesto pre ďalšie (bez kódu): fanart.tv (osobný kľúč vlastníka, podľa TMDB id),
//!   služba sledovania pozretého (Histra) – až po posudku Fable o licenciách a limitoch. **Kinovňa (server S3) na
//!   serveri zberača nikdy** – len krabička ako nočná záloha (H483, najviac 20 denne).
//! - **Strážca TMDB** ([`Strazca`], [`Limity::TMDB`]): 1 požiadavka (API aj obrázok) najviac za 4 s, jedno spojenie
//!   (jedno vlákno), najviac 800 titulov denne; 429 → `Retry-After`, bez neho 15 min; 3× 429 za hodinu → pauza 6 h;
//!   401 → stop, kým sa kľúč nezmení; 5xx a chyba siete → ústup 5 min, dvojnásobne až 1 h. Do denníka len počty
//!   a kódy odpovedí ([`Strazca::kody`]).
//! - **Kľúč TMDB** ([`KlucTmdb`]): token na čítanie (v4) ide v poli `Authorization: Bearer`, kľúč API v3 v parametri
//!   `api_key` **len** v adrese API TMDB (obrázky bez kľúča). Nikdy do denníka, chyby ani súboru; `Debug` bez neho.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use orchidea_media::json::Json;
use sklenik_korene::krajiny::Druh;
use sklenik_korene::pozadia_tmdb as kp;
use sklenik_korene::sledovanie::Tajne;

pub use crate::krajiny::OdpovedSiete;

/// API TMDB v3 a obrázky TMDB – **jediné adresy**, na ktoré zdroj TMDB smie ísť ([`je_adresa_tmdb`]).
pub const API_TMDB: &str = "https://api.themoviedb.org/3/";
pub const OBRAZKY_TMDB: &str = "https://image.tmdb.org/t/p/";
/// Najväčšia odpoveď API.
const NAJVIAC_API: usize = 2 << 20;
/// Pozadie: najmenšia šírka a najväčšia šírka originálu (inak `w1280` – 4K JPEG krabička X96 nedekóduje).
pub const NAJMENSIA_SIRKA: u64 = 1280;
pub const NAJVIAC_SIRKA_ORIGINALU: u64 = 1920;

/// Adresa patrí TMDB (API alebo obrázky).
pub fn je_adresa_tmdb(a: &str) -> bool {
    a.starts_with(API_TMDB) || a.starts_with(OBRAZKY_TMDB)
}

/// Sieť zdrojov: GET s poliami a stropom tela; chyba = pevný text bez adresy a polí.
pub trait SietPozadi {
    fn ziadaj(
        &mut self,
        adresa: &str,
        polia: &[(&str, &str)],
        najviac: usize,
    ) -> Result<OdpovedSiete, String>;
}

/// Vlastné HTTPS zberača (`orchidea_siet`, overenie autorít Mozilla – ako krajiny), jedno spojenie naraz.
#[derive(Default)]
pub struct Https(Option<orchidea_siet::x509::Overenie>);

impl SietPozadi for Https {
    fn ziadaj(
        &mut self,
        adresa: &str,
        polia: &[(&str, &str)],
        najviac: usize,
    ) -> Result<OdpovedSiete, String> {
        use orchidea_siet::http::Chyba;
        let o = self.0.get_or_insert_with(crate::stahovanie::overenie);
        let mut odp = orchidea_siet::http::stiahni_s(
            adresa,
            polia,
            &mut crate::stahovanie::preloz,
            crate::stahovanie::nastavenie(o, 2),
        )
        .map_err(|e| match e {
            Chyba::Tls(_) | Chyba::Zabezpecene(_) => "šifrované spojenie (TLS) zlyhalo".to_string(),
            Chyba::Preklad(_) => "preklad mena servera zlyhal".to_string(),
            Chyba::Spojenie(e) => format!("spojenie ({:?})", e.kind()),
            _ => "odpoveď HTTP sa nedá prečítať".to_string(),
        })?;
        let stav = odp.hlavicka.stav;
        let retry_after = odp.hlavicka.pole("retry-after").map(str::to_string);
        let telo = if stav == 200 {
            odp.telo.cele(najviac).map_err(|e| format!("telo odpovede ({:?})", e.kind()))?
        } else {
            Vec::new()
        };
        Ok(OdpovedSiete { stav, retry_after, telo })
    }
}

// ------------------------------------------------------------------------------------------------ strážca

/// Limity jedného zdroja.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limity {
    /// najmenší odstup dvoch požiadaviek (API aj obrázok)
    pub tempo: Duration,
    /// najviac titulov za deň
    pub titulov_za_den: u32,
    /// 429 bez `Retry-After`
    pub po_429: Duration,
    /// toľko odpovedí 429 za hodinu → dlhá pauza
    pub odstupov_za_hodinu: usize,
    pub dlha_pauza: Duration,
    /// 5xx a chyba siete: prvý a najdlhší ústup
    pub prvy_ustup: Duration,
    pub najdlhsi_ustup: Duration,
    /// najdlhšie čakanie podľa `Retry-After`
    pub najdlhsie_retry_after: Duration,
}

impl Limity {
    /// **TMDB (vlastník: „nech nás nebloknú“).**
    pub const TMDB: Limity = Limity {
        tempo: Duration::from_secs(4),
        titulov_za_den: 800,
        po_429: Duration::from_secs(15 * 60),
        odstupov_za_hodinu: 3,
        dlha_pauza: Duration::from_secs(6 * 3600),
        prvy_ustup: Duration::from_secs(5 * 60),
        najdlhsi_ustup: Duration::from_secs(3600),
        najdlhsie_retry_after: Duration::from_secs(6 * 3600),
    };
}

/// Čo strážca dovolí.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Smie {
    Ano,
    /// tempo alebo ústup – znova o toľko
    Cakaj(Duration),
    /// kľúč odmietnutý (401) – nič, kým sa kľúč nezmení
    KlucOdmietnuty,
}

/// **Strážca jedného zdroja:** tempo, ústupy, odmietnutý kľúč a počty kódov odpovedí (do denníka len čísla).
#[derive(Debug)]
pub struct Strazca {
    pub limity: Limity,
    posledna: Option<Instant>,
    odklad_do: Option<Instant>,
    ustup: Duration,
    odstupy: Vec<Instant>,
    /// odtlačok kľúča, ktorý zdroj odmietol (401)
    odmietnuty: Option<u64>,
    /// kódy odpovedí od posledného riadku denníka (kód → počet; 0 = chyba siete)
    kody: BTreeMap<u16, u32>,
}

impl Strazca {
    pub fn novy(limity: Limity) -> Strazca {
        Strazca {
            limity,
            posledna: None,
            odklad_do: None,
            ustup: Duration::ZERO,
            odstupy: Vec::new(),
            odmietnuty: None,
            kody: BTreeMap::new(),
        }
    }

    /// Smie teraz ísť požiadavka (s kľúčom odtlačku `kluc`)?
    pub fn smie(&self, teraz: Instant, kluc: u64) -> Smie {
        if self.odmietnuty == Some(kluc) {
            return Smie::KlucOdmietnuty;
        }
        let mut az = self.odklad_do;
        if let Some(p) = self.posledna {
            az = az.max(Some(p + self.limity.tempo));
        }
        match az {
            Some(t) if t > teraz => Smie::Cakaj(t - teraz),
            _ => Smie::Ano,
        }
    }

    /// V ústupe (nie len tempo) – zdroj sa pre výber titulu nepočíta.
    pub fn v_ustupe(&self, teraz: Instant, kluc: u64) -> bool {
        self.odmietnuty == Some(kluc) || self.odklad_do.is_some_and(|t| t > teraz)
    }

    /// Požiadavka práve odišla.
    pub fn odoslane(&mut self, teraz: Instant) {
        self.posledna = Some(teraz);
    }

    /// Výsledok požiadavky: kód odpovede (`None` = chyba siete), `Retry-After`, odtlačok kľúča.
    pub fn odpoved(&mut self, teraz: Instant, stav: Option<u16>, retry_after: Option<&str>, kluc: u64) {
        *self.kody.entry(stav.unwrap_or(0)).or_insert(0) += 1;
        let l = self.limity;
        match stav {
            Some(429) => {
                self.odstupy.retain(|t| teraz.saturating_duration_since(*t) < Duration::from_secs(3600));
                self.odstupy.push(teraz);
                let po = retry_after
                    .and_then(|t| t.trim().parse::<u64>().ok())
                    .map_or(l.po_429, Duration::from_secs)
                    .min(l.najdlhsie_retry_after);
                let po = if self.odstupy.len() >= l.odstupov_za_hodinu { po.max(l.dlha_pauza) } else { po };
                self.odklad_do = Some(teraz + po);
            }
            Some(401) => self.odmietnuty = Some(kluc),
            None | Some(500..=599) => {
                self.ustup =
                    if self.ustup.is_zero() { l.prvy_ustup } else { (self.ustup * 2).min(l.najdlhsi_ustup) };
                self.odklad_do = Some(teraz + self.ustup);
            }
            Some(_) => self.ustup = Duration::ZERO,
        }
    }

    /// Kódy odpovedí od posledného volania (`200×12 404×1 429×0`…; 0 = chyba siete) – a vynuluje ich.
    pub fn kody(&mut self) -> String {
        let t = self.kody.iter().map(|(k, n)| format!("{k}×{n}")).collect::<Vec<_>>().join(" ");
        self.kody.clear();
        t
    }
}

// ------------------------------------------------------------------------------------------------ rozhranie

/// Titul katalógu (z uloženej knižnice S3 a označení). `Debug` bez názvov a id.
#[derive(Clone, PartialEq, Eq)]
pub struct Titul {
    /// osolený kľúč knižnice S3 (meno súboru v `_kniznica-s3`)
    pub kniznica: String,
    pub id_s3: String,
    pub druh: Druh,
    pub nazov: String,
    pub povodny: Option<String>,
    pub rok: Option<u32>,
    pub tmdb: Option<u64>,
    pub imdb: Option<String>,
    /// poradie v knižnici (0 = naposledy pridaný)
    pub poradie: usize,
}

impl std::fmt::Debug for Titul {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Titul({}, rok {:?}, tmdb {})", self.druh.text(), self.rok, self.tmdb.is_some())
    }
}

/// Výsledok zdroja pre jeden titul.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Vysledok {
    /// pozadia (TMDB id, cesta TMDB a bajty JPEG)
    Obrazky { tmdb: u64, obrazky: Vec<(String, Vec<u8>)> },
    /// hľadanie nenašlo titul (zapamätá sa – znova najskôr o 30 dní)
    Nenaslo,
    /// titul je, ale bez vhodného pozadia bez textu
    BezPozadia { tmdb: u64 },
    /// strážca zastavil (tempo, ústup, 401) alebo chyba siete – titul sa nezapamätá, skúsi sa po ústupe; `tmdb` =
    /// číslo z hľadania, ak už je (ďalší pokus nehľadá znova)
    Prerusene { tmdb: Option<u64> },
}

/// Ako zdroj volá sieť: cez strážcu (tempo, ústup) – vráti odpoveď, alebo `None` = strážca nedovolil / chyba siete.
pub type Poziadaj<'a> = dyn FnMut(&str, &[(&str, &str)], usize) -> Option<OdpovedSiete> + 'a;

/// **Zdroj pozadí** – vlastné meno, limity a postup pre jeden titul.
pub trait ZdrojPozadi {
    /// meno do `POKUSY.TXT` a denníka (`tmdb`, neskôr `fanart` …)
    fn meno(&self) -> &'static str;
    fn limity(&self) -> Limity;
    /// vie zdroj titul? (napr. fanart.tv len s TMDB id; TMDB aj hľadaním podľa názvu a roka)
    fn vie(&self, t: &Titul) -> bool;
    /// odtlačok kľúča (len „ten istý kľúč“ – odmietnutý kľúč 401); bez kľúča `None` = zdroj sa nepoužije
    fn kluc(&self) -> Option<u64>;
    /// pozadia titulu: najviac `kolko` (cez `poziadaj` – každá požiadavka ide cez strážcu); `tmdb` = známe číslo
    fn ziskaj(&mut self, t: &Titul, tmdb: Option<u64>, kolko: usize, poziadaj: &mut Poziadaj<'_>)
    -> Vysledok;
}

// ------------------------------------------------------------------------------------------------ TMDB

/// Kľúč TMDB zberača. `Debug` bez obsahu.
#[derive(Clone, PartialEq, Eq)]
pub enum KlucTmdb {
    /// token na čítanie (v4) – pole `Authorization: Bearer`
    Token(Tajne),
    /// kľúč API v3 (32 šestnástkových znakov) – parameter `api_key` len v adrese API
    V3(Tajne),
}

impl std::fmt::Debug for KlucTmdb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", if matches!(self, KlucTmdb::Token(_)) { "KlucTmdb(token)" } else { "KlucTmdb(v3)" })
    }
}

impl KlucTmdb {
    /// Z textu okna alebo nastavenia (zlý tvar → `None`).
    pub fn z_textu(t: &str) -> Option<KlucTmdb> {
        let t = t.trim();
        let k = sklenik_korene::sledovanie::over_kluc_tmdb(t).ok()?;
        Some(if sklenik_korene::sledovanie::je_token_tmdb(t) { KlucTmdb::Token(k) } else { KlucTmdb::V3(k) })
    }

    fn text(&self) -> &str {
        match self {
            KlucTmdb::Token(t) | KlucTmdb::V3(t) => t.odhal(),
        }
    }

    /// Odtlačok (FNV-1a) – len porovnanie, nikdy do záznamu.
    pub fn odtlacok(&self) -> u64 {
        self.text()
            .bytes()
            .fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
    }
}

/// Adresa hľadania (`/search/movie|tv`, názov a rok) – bez kľúča.
pub fn adresa_hladania(t: &Titul, nazov: &str) -> String {
    let (druh, rok) = match t.druh {
        Druh::Film => ("movie", "primary_release_year"),
        Druh::Serial => ("tv", "first_air_date_year"),
    };
    let mut a =
        format!("{API_TMDB}search/{druh}?query={}&include_adult=false", crate::krajiny::do_adresy(nazov));
    if let Some(r) = t.rok {
        a += &format!("&{rok}={r}");
    }
    a
}

/// Adresa obrázkov titulu – len pozadia bez textu (`include_image_language=null`).
pub fn adresa_obrazkov(druh: Druh, tmdb: u64) -> String {
    let d = if druh == Druh::Serial { "tv" } else { "movie" };
    format!("{API_TMDB}{d}/{tmdb}/images?include_image_language=null")
}

fn bez_diakritiky_male(t: &str) -> String {
    t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Výsledok hľadania: prvý s rovnakým názvom (bez veľkosti písmen a znakov) a rokom, inak prvý s rokom, inak nič.
pub fn vysledok_hladania(j: &Json, t: &Titul) -> Option<u64> {
    let mena: Vec<String> = [Some(t.nazov.as_str()), t.povodny.as_deref()]
        .into_iter()
        .flatten()
        .map(bez_diakritiky_male)
        .collect();
    let mut s_rokom = None;
    for r in j.kluc("results").map(Json::prvky).unwrap_or_default().into_iter().take(10) {
        let Some(id) = r.kluc("id").and_then(Json::cele).filter(|&i| i > 0) else { continue };
        let datum =
            ["release_date", "first_air_date"].iter().find_map(|k| r.kluc(k).and_then(Json::neprazdny_text));
        let rok_sedi = match (t.rok, datum.and_then(|d| d.get(..4)?.parse::<u32>().ok())) {
            (Some(a), Some(b)) => a.abs_diff(b) <= 1,
            (None, _) => true,
            (Some(_), None) => false,
        };
        let meno_sedi = ["title", "name", "original_title", "original_name"]
            .iter()
            .filter_map(|k| r.kluc(k).and_then(Json::neprazdny_text))
            .any(|n| mena.contains(&bez_diakritiky_male(&n)));
        if rok_sedi && meno_sedi {
            return Some(id);
        }
        if rok_sedi && s_rokom.is_none() {
            s_rokom = Some(id);
        }
    }
    s_rokom
}

/// Pozadie zo zoznamu API.
#[derive(Debug, Clone, PartialEq)]
pub struct PozadieApi {
    pub cesta: String,
    pub sirka: u64,
    pub vyska: u64,
    pub hodnotenie: f64,
    pub hlasov: u64,
}

/// **Výber pozadí** bez textu (`iso_639_1` prázdne), pomer 16 : 9 (±2 %), šírka aspoň [`NAJMENSIA_SIRKA`];
/// podľa hodnotenia, hlasov a šírky – najviac `kolko`.
pub fn vyber_pozadia(j: &Json, kolko: usize) -> Vec<PozadieApi> {
    let mut v: Vec<PozadieApi> = j
        .kluc("backdrops")
        .map(Json::prvky)
        .unwrap_or_default()
        .into_iter()
        .filter(|b| b.kluc("iso_639_1").and_then(Json::neprazdny_text).is_none())
        .filter_map(|b| {
            Some(PozadieApi {
                cesta: b.kluc("file_path")?.text().filter(|c| kp::je_cesta_tmdb(c))?,
                sirka: b.kluc("width")?.cele()?,
                vyska: b.kluc("height")?.cele().filter(|&h| h > 0)?,
                hodnotenie: b.kluc("vote_average").and_then(Json::desatinne).unwrap_or(0.0),
                hlasov: b.kluc("vote_count").and_then(Json::cele).unwrap_or(0),
            })
        })
        .filter(|p| {
            p.sirka >= NAJMENSIA_SIRKA && (p.sirka as f64 / p.vyska as f64 - 16.0 / 9.0).abs() < 0.036
        })
        .collect();
    v.sort_by(|a, b| {
        b.hodnotenie.total_cmp(&a.hodnotenie).then(b.hlasov.cmp(&a.hlasov)).then(b.sirka.cmp(&a.sirka))
    });
    v.truncate(kolko);
    v
}

/// Adresa obrázka: `original` do šírky [`NAJVIAC_SIRKA_ORIGINALU`], inak `w1280` (bez kľúča).
pub fn adresa_obrazka(p: &PozadieApi) -> String {
    let velkost = if p.sirka <= NAJVIAC_SIRKA_ORIGINALU { "original" } else { "w1280" };
    format!("{OBRAZKY_TMDB}{velkost}{}", p.cesta)
}

/// **Zdroj TMDB** – kľúč vlastníka (nastavenie zberača alebo pole Kľúč TMDB v okne).
pub struct Tmdb {
    pub kluc: Option<KlucTmdb>,
    pub ua: String,
}

impl Tmdb {
    /// Jedna otázka na API (JSON; 404 = `Ok(None)`; iný stav či zastavenie = `Err(())`).
    pub fn api(&self, adresa: &str, poziadaj: &mut Poziadaj<'_>) -> Result<Option<Json>, ()> {
        let k = self.kluc.as_ref().ok_or(())?;
        let (adresa, auth) = match k {
            KlucTmdb::Token(t) => (adresa.to_string(), Some(format!("Bearer {}", t.odhal()))),
            KlucTmdb::V3(t) => (format!("{adresa}&api_key={}", t.odhal()), None),
        };
        let mut polia = vec![("User-Agent", self.ua.as_str()), ("Accept", "application/json")];
        if let Some(a) = auth.as_deref() {
            polia.push(("Authorization", a));
        }
        let o = poziadaj(&adresa, &polia, NAJVIAC_API).ok_or(())?;
        match o.stav {
            200 => orchidea_media::json::rozober(&o.telo).map(Some).map_err(|_| ()),
            404 => Ok(None),
            _ => Err(()),
        }
    }
}

impl ZdrojPozadi for Tmdb {
    fn meno(&self) -> &'static str {
        "tmdb"
    }
    fn limity(&self) -> Limity {
        Limity::TMDB
    }
    fn vie(&self, t: &Titul) -> bool {
        t.tmdb.is_some() || !t.nazov.trim().is_empty()
    }
    fn kluc(&self) -> Option<u64> {
        self.kluc.as_ref().map(KlucTmdb::odtlacok)
    }

    fn ziskaj(
        &mut self,
        t: &Titul,
        tmdb: Option<u64>,
        kolko: usize,
        poziadaj: &mut Poziadaj<'_>,
    ) -> Vysledok {
        let tmdb = match tmdb.or(t.tmdb) {
            Some(i) => i,
            None => {
                let mut najdene = None;
                // pôvodný názov len keď sa líši (najviac 2 hľadania)
                let mena: Vec<&str> =
                    [Some(t.nazov.as_str()), t.povodny.as_deref().filter(|p| *p != t.nazov)]
                        .into_iter()
                        .flatten()
                        .collect();
                for m in mena {
                    match self.api(&adresa_hladania(t, m), poziadaj) {
                        Ok(Some(j)) => {
                            najdene = vysledok_hladania(&j, t);
                            if najdene.is_some() {
                                break;
                            }
                        }
                        Ok(None) => {}
                        Err(()) => return Vysledok::Prerusene { tmdb: None },
                    }
                }
                match najdene {
                    Some(i) => i,
                    None => return Vysledok::Nenaslo,
                }
            }
        };
        let j = match self.api(&adresa_obrazkov(t.druh, tmdb), poziadaj) {
            Ok(Some(j)) => j,
            Ok(None) => return Vysledok::Nenaslo,
            Err(()) => return Vysledok::Prerusene { tmdb: Some(tmdb) },
        };
        let mut obrazky = Vec::new();
        for p in vyber_pozadia(&j, kolko) {
            // obrázky bez kľúča (CDN TMDB)
            let polia = [("User-Agent", self.ua.as_str())];
            match poziadaj(&adresa_obrazka(&p), &polia, kp::NAJVIAC_BAJTOV_OBRAZKA) {
                Some(o) if o.stav == 200 && o.telo.starts_with(&[0xFF, 0xD8, 0xFF]) => {
                    obrazky.push((p.cesta, o.telo))
                }
                Some(o) if o.stav == 200 || o.stav == 404 => {}
                _ if obrazky.is_empty() => return Vysledok::Prerusene { tmdb: Some(tmdb) },
                _ => break,
            }
        }
        if obrazky.is_empty() { Vysledok::BezPozadia { tmdb } } else { Vysledok::Obrazky { tmdb, obrazky } }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// **H484 – strážca TMDB:** tempo 4 s, 429 s `Retry-After` aj bez neho (15 min), 3× 429 za hodinu → 6 h, 401 →
    /// stop do zmeny kľúča, 5xx a chyba siete → 5 min, 10 min … najviac 1 h; kódy do denníka len ako čísla.
    #[test]
    fn h484_strazca_tempo_a_ustupy() {
        let t0 = Instant::now();
        let s = |sek: u64| t0 + Duration::from_secs(sek);
        let mut st = Strazca::novy(Limity::TMDB);
        assert_eq!(st.smie(t0, 1), Smie::Ano);
        st.odoslane(t0);
        st.odpoved(t0, Some(200), None, 1);
        assert_eq!(st.smie(s(1), 1), Smie::Cakaj(Duration::from_secs(3)), "1 požiadavka za 4 s");
        assert_eq!(st.smie(s(4), 1), Smie::Ano);
        // 429 s Retry-After 30 s
        st.odoslane(s(4));
        st.odpoved(s(4), Some(429), Some("30"), 1);
        assert_eq!(st.smie(s(10), 1), Smie::Cakaj(Duration::from_secs(24)));
        assert!(st.v_ustupe(s(10), 1));
        // 429 bez Retry-After → 15 min
        st.odpoved(s(40), Some(429), None, 1);
        assert_eq!(st.smie(s(40), 1), Smie::Cakaj(Duration::from_secs(900)));
        // tretie 429 v hodine → 6 h
        st.odpoved(s(1000), Some(429), Some("10"), 1);
        assert_eq!(st.smie(s(1000), 1), Smie::Cakaj(Duration::from_secs(6 * 3600)));
        // 429 po hodine sa počítajú znova od jedného
        let mut st = Strazca::novy(Limity::TMDB);
        st.odpoved(t0, Some(429), Some("1"), 1);
        st.odpoved(s(1800), Some(429), Some("1"), 1);
        st.odpoved(s(3700), Some(429), Some("1"), 1);
        assert_eq!(
            st.smie(s(3700), 1),
            Smie::Cakaj(Duration::from_secs(1)),
            "prvé 429 je staršie ako hodina"
        );
        // Retry-After najviac 6 h
        st.odpoved(s(9000), Some(429), Some("999999"), 1);
        assert_eq!(st.smie(s(9000), 1), Smie::Cakaj(Duration::from_secs(6 * 3600)));
        // 5xx a sieť: 5 min, 10 min, … 1 h; úspech ústup vynuluje
        let mut st = Strazca::novy(Limity::TMDB);
        let mut ustupy = Vec::new();
        for _ in 0..6 {
            st.odpoved(t0, Some(503), None, 1);
            let Smie::Cakaj(d) = st.smie(t0, 1) else { panic!() };
            ustupy.push(d.as_secs() / 60);
        }
        assert_eq!(ustupy, [5, 10, 20, 40, 60, 60]);
        st.odpoved(t0, None, None, 1);
        st.odpoved(t0, Some(200), None, 1);
        st.odpoved(t0, Some(500), None, 1);
        assert_eq!(st.smie(t0, 1), Smie::Cakaj(Duration::from_secs(300)));
        // 401 – stop pre tento kľúč, iný kľúč smie
        st.odpoved(t0, Some(401), None, 7);
        assert_eq!(st.smie(s(99_999), 7), Smie::KlucOdmietnuty);
        assert_eq!(st.smie(s(99_999), 8), Smie::Ano);
        assert_eq!(st.kody(), "0×1 200×1 401×1 500×1 503×6");
        assert_eq!(st.kody(), "", "po riadku od nuly");
    }

    fn titul(nazov: &str, rok: Option<u32>) -> Titul {
        Titul {
            kniznica: "0123456789abcdef".into(),
            id_s3: "t1".into(),
            druh: Druh::Film,
            nazov: nazov.into(),
            povodny: None,
            rok,
            tmdb: None,
            imdb: None,
            poradie: 0,
        }
    }

    #[test]
    fn h484_hladanie_a_vyber_pozadia() {
        let j = orchidea_media::json::rozober(
            r#"{"results":[{"id":5,"title":"Iny","release_date":"2019-01-01"},
                {"id":7,"title":"Vymyslený  Titul!","release_date":"2024-05-01"},
                {"id":9,"title":"Vymyslený titul","release_date":"1990-05-01"}]}"#
                .as_bytes(),
        )
        .unwrap();
        assert_eq!(vysledok_hladania(&j, &titul("Vymyslený titul", Some(2024))), Some(7), "meno a rok");
        assert_eq!(vysledok_hladania(&j, &titul("Nic", Some(2019))), Some(5), "len rok");
        assert_eq!(vysledok_hladania(&j, &titul("Nic", Some(1970))), None);
        assert_eq!(
            adresa_hladania(&titul("A b", Some(2024)), "A b"),
            format!("{API_TMDB}search/movie?query=A%20b&include_adult=false&primary_release_year=2024")
        );
        let j = orchidea_media::json::rozober(
            br#"{"backdrops":[
                {"file_path":"/text.jpg","width":1920,"height":1080,"vote_average":9.0,"iso_639_1":"en"},
                {"file_path":"/maly.jpg","width":1000,"height":562,"vote_average":8.0,"iso_639_1":null},
                {"file_path":"/stvorec.jpg","width":2000,"height":2000,"vote_average":8.0},
                {"file_path":"/dobry.jpg","width":1920,"height":1080,"vote_average":5.5,"vote_count":3},
                {"file_path":"/naj.jpg","width":3840,"height":2160,"vote_average":5.6,"vote_count":1,"iso_639_1":null},
                {"file_path":"/../zly.jpg","width":1920,"height":1080,"vote_average":9.9}]}"#,
        )
        .unwrap();
        let v = vyber_pozadia(&j, 2);
        assert_eq!(v.iter().map(|p| p.cesta.as_str()).collect::<Vec<_>>(), ["/naj.jpg", "/dobry.jpg"]);
        assert_eq!(adresa_obrazka(&v[0]), format!("{OBRAZKY_TMDB}w1280/naj.jpg"), "4K → w1280");
        assert_eq!(adresa_obrazka(&v[1]), format!("{OBRAZKY_TMDB}original/dobry.jpg"));
        assert!(je_adresa_tmdb(&adresa_obrazka(&v[0])) && !je_adresa_tmdb("https://kinovna.example/items"));
    }

    #[test]
    fn h484_kluc_bez_obsahu_v_debug() {
        let v3 = KlucTmdb::z_textu(" 0123456789abcdef0123456789abcdef ").unwrap();
        assert!(matches!(v3, KlucTmdb::V3(_)));
        assert!(!format!("{v3:?}").contains("0123"));
        let tok = format!("eyJhbGciOiJIUzI1NiJ9.{}.podpis_x", "e".repeat(80));
        assert!(matches!(KlucTmdb::z_textu(&tok), Some(KlucTmdb::Token(_))));
        assert!(KlucTmdb::z_textu("zly").is_none());
    }
}
