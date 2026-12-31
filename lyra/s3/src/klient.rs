//! Klient servera S3: odoslanie požiadaviek ([`crate::ziadosti`]), prístupový token, obnova tokenov,
//! párovanie a adresy podpísaných médií. Sieť je za rozhraním [`Prenos`] – na krabičke a počítači
//! [`PrenosSiete`] (vlastné HTTP/1.1 a TLS 1.3 z `orchidea-siet`), v skúškach čokoľvek iné.

use std::collections::VecDeque;
use std::io::{self, Read};
use std::net::IpAddr;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use orchidea_media::json::Json;
use orchidea_siet::http::{self, Hlavicka, Metoda, Url};
use orchidea_siet::tls::Overovac;

use crate::chyba::Chyba;
use crate::obrazky::{STANDARDNE_SIRKY, SirkyServera, povolene_sirky, sirka_na_skusku};
use crate::schopnosti::Schopnosti;
use crate::tokeny::UlozenieTokenov;
use crate::typy::{
    BlokRozlozenia, KodPrepojenia, OverenieSluzby, PrepojenieUctu, SkupinaSluzby, StavPrepojenia,
    rozober_kod_prepojenia, rozober_overenie_sluzby, rozober_prepojenie, rozober_sluzbu, rozober_sluzby,
};
use crate::typy::{
    DetailPolozky, Domov, NastavenieServera, Parovanie, Plan, Pouzivatel, Problem, StavParovania,
    StavServera, StranaPoloziek, SuhrnPolozky, Tokeny, UdajePouzivatela, rozober_detail, rozober_deti,
    rozober_domov, rozober_json, rozober_nastavenie_servera, rozober_parovanie, rozober_plan,
    rozober_pouzivatela, rozober_problem, rozober_retry_after, rozober_rozlozenie, rozober_stav_parovania,
    rozober_stranu, rozober_tokeny, rozober_udaje_po_priebehu,
};
use crate::typy::{TitulyZoznamu, ViditelnostZoznamu, ZanerKniznice, ZoznamServera};
use crate::udalosti::{CitacUdalosti, Udalost};
use crate::ziadosti::{self, FilterPoloziek, JSON, PlanZiadost, Priebeh, Ziadost};

/// Predpona ciest rozhrania.
pub const PREDPONA: &str = "/api/v1";
/// Platforma zariadenia pri párovaní – LÝRA sa hlási ako `linux`.
pub const PLATFORMA: &str = "linux";
/// Najväčšie telo odpovede JSON (domov a strana knižnice majú desiatky až stovky kB).
pub const NAJVIAC_BAJTOV_JSON: usize = 16 << 20;
/// Najväčšie čítané telo chybovej odpovede.
const NAJVIAC_BAJTOV_CHYBY: usize = 64 << 10;
/// Prvý odklad obnovy tokenov po odpovedi 429, 500, 502, 503 alebo 504 bez `Retry-After` (potom dvojnásobok).
const PRVY_ODKLAD: Duration = Duration::from_secs(5);
/// Najdlhší odklad obnovy bez `Retry-After`.
const NAJDLHSI_ODKLAD: Duration = Duration::from_secs(300);
/// Najdlhší odklad podľa `Retry-After` servera.
const NAJDLHSI_RETRY_AFTER: Duration = Duration::from_secs(3600);
/// **H93:** prístupový token sa obnoví vopred, keď do konca jeho platnosti ostáva menej ako toto (najviac však
/// štvrtina celej platnosti – krátko platný token sa neobnovuje pri každej požiadavke). **H117:** len keď celá
/// platnosť nie je známa – inak pri [`OBNOVA_PRI_PROMILE`] platnosti.
pub const REZERVA_OBNOVY: Duration = Duration::from_secs(60);
/// **H117:** prístupový token so známou celou platnosťou sa obnoví vopred, keď z nej uplynulo toľko promile (80 %:
/// token na 15 min 3 min pred koncom, nie až v poslednej minúte). Denník 02 X96 8. 12. 20:22: `token obnovený vopred
/// (platil ešte 0 s)` – pri rezerve 60 s (štvrtina pri krátkej platnosti) sa medzi požiadavkami ľahko premeškala.
pub const OBNOVA_PRI_PROMILE: u32 = 800;
/// H93: hodiny skoršie ako 1. 11. 2026 0:00 UTC nie sú nastavené (krabička bez času zo siete) – podľa nich sa
/// platnosť tokenu neposudzuje.
const NAJSKORSIE_HODINY_S: u64 = 1_793_491_200;

/// H93: hodiny pre platnosť tokenu (čas zo siete; `None` = čas ešte nie je známy).
pub type Hodiny = Box<dyn Fn() -> Option<SystemTime> + Send>;

/// **H93:** časy z prístupového tokenu JWT (RFC 7519 4.1.4 `exp`, 4.1.6 `iat` – s od 1. 1. 1970). Rozoberie sa len
/// telo tokenu (JWS compact, RFC 7515 7.1: `hlavička.telo.podpis`, base64url bez výplne – RFC 4648 5) **bez
/// overenia podpisu** – len na odhad, kedy token prestane platiť (o platnosti rozhoduje vždy server). Nepriehľadný
/// token (nie JWT) → `None`.
pub fn casy_jwt(token: &str) -> Option<(Option<u64>, Option<u64>)> {
    let j = telo_jwt(token)?;
    let cas = |k: &str| {
        let x = j.kluc(k)?;
        x.cele().or_else(|| x.desatinne().filter(|f| f.is_finite() && *f >= 0.0).map(|f| f as u64))
    };
    Some((cas("exp"), cas("iat")))
}

/// **H460:** odtlačok účtu z prístupového tokenu JWT – `sub` (používateľ) a `role` (čo smie vidieť), bez overenia
/// podpisu; kľúč pamäte knižnice titulov (krabičky toho istého účtu ju zdieľajú). Nič z tokenu sa nikam nepošle.
pub fn ucet_jwt(token: &str) -> Option<String> {
    let j = telo_jwt(token)?;
    let sub = j.kluc("sub")?.text()?;
    let rola = j.kluc("role").and_then(|r| r.text()).unwrap_or_default();
    (!sub.is_empty()).then(|| format!("{sub}|{rola}"))
}

/// Telo JWT (JWS compact, base64url) ako objekt JSON; nepriehľadný token → `None`.
fn telo_jwt(token: &str) -> Option<Json> {
    let mut casti = token.split('.');
    let (_, telo, _) = (casti.next()?, casti.next()?, casti.next()?);
    // base64url: bez `+` a `/`; výplň `=` sa toleruje (doplní sa nanovo)
    let telo = telo.trim_end_matches('=');
    if casti.next().is_some() || telo.is_empty() || telo.len() > 8192 || telo.contains(['+', '/', '=']) {
        return None;
    }
    let mut b64: String = telo
        .chars()
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            c => c,
        })
        .collect();
    while !b64.len().is_multiple_of(4) {
        b64.push('=');
    }
    let j = orchidea_media::json::rozober(&orchidea_siet::korene::z_base64(&b64)?).ok()?;
    matches!(j, Json::Objekt(_)).then_some(j)
}

/// **H93:** koľko ešte platí prístupový token a celá jeho platnosť (na rezervu); `None` = nevie sa (súčasné
/// správanie – obnova až po odpovedi 401).
/// - `prijate` = token prišiel v tomto behu: (čas od prijatia, hodiny pri prijatí) – platnosť podľa monotónnych
///   hodín: `expires_in`, inak `exp − iat`, inak `exp −` hodiny pri prijatí (zlé hodiny tu nevadia),
/// - token z úložiska (po štarte) → len `exp` z JWT voči hodinám `teraz` (s od 1. 1. 1970; čas pred
///   novembrom 2026 = hodiny nie sú nastavené → `None`). Hodiny napred dajú najviac jednu obnovu navyše – nový
///   token už ide podľa monotónnych hodín.
pub fn platnost_tokenu(
    t: &Tokeny,
    prijate: Option<(Duration, Option<u64>)>,
    teraz: Option<u64>,
) -> Option<(Duration, Option<Duration>)> {
    let (exp, iat) = casy_jwt(&t.pristupovy).unwrap_or((None, None));
    let cela = t.plati_s.or_else(|| exp?.checked_sub(iat?)).filter(|&s| s > 0).map(Duration::from_secs);
    let nastavene = |s: Option<u64>| s.filter(|&s| s >= NAJSKORSIE_HODINY_S);
    match prijate {
        Some((od, _)) if cela.is_some() => Some((cela?.saturating_sub(od), cela)),
        Some((od, pri_prijati)) => {
            let zvysok = exp?.checked_sub(nastavene(pri_prijati)?).filter(|&s| s > 0)?;
            Some((Duration::from_secs(zvysok).saturating_sub(od), Some(Duration::from_secs(zvysok))))
        }
        None => Some((Duration::from_secs(exp?.saturating_sub(nastavene(teraz)?)), cela)),
    }
}

/// H93: obnoviť vopred – **H117:** pri známej celej platnosti po [`OBNOVA_PRI_PROMILE`] (80 %) z nej, inak keď do
/// konca ostáva menej ako [`REZERVA_OBNOVY`].
pub fn obnovit_vopred(zostava: Duration, cela: Option<Duration>) -> bool {
    zostava <= rezerva_obnovy(cela)
}

/// H117: koľko pred koncom platnosti sa token obnovuje (20 % celej platnosti, bez nej [`REZERVA_OBNOVY`]).
fn rezerva_obnovy(cela: Option<Duration>) -> Duration {
    cela.map_or(REZERVA_OBNOVY, |c| c * (1000 - OBNOVA_PRI_PROMILE) / 1000)
}

/// H93: s od 1. 1. 1970 z hodín.
fn sekundy(t: Option<SystemTime>) -> Option<u64> {
    t?.duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs())
}

/// **H156 (nález H155 D2):** je dvojica `u` z úložiska **novšia** ako `t` v pamäti? Podľa [`Tokeny::generacia`]
/// (každá nová dvojica zo servera o 1 vyššia); pri rovnosti (súbory spred H156 – obe 0) podľa `iat`, potom `exp`
/// prístupového tokenu JWT ([`casy_jwt`] – čas servera). Nevie sa → nie: staršiu ani rovnako starú dvojicu klient
/// nikdy neprevezme (jej obnovovací token je už minutý – poslať ho = `refresh_token_reused`, odhlásenie zariadenia).
fn novsia_dvojica(u: &Tokeny, t: &Tokeny) -> bool {
    match u.generacia.cmp(&t.generacia) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => {
            let (u_exp, u_iat) = casy_jwt(&u.pristupovy).unwrap_or((None, None));
            let (t_exp, t_iat) = casy_jwt(&t.pristupovy).unwrap_or((None, None));
            match (u_iat, t_iat) {
                (Some(a), Some(b)) if a != b => a > b,
                _ => matches!((u_exp, t_exp), (Some(a), Some(b)) if a > b),
            }
        }
    }
}

/// Odpoveď servera: hlavička a telo na čítanie prúdom.
pub struct Odpoved {
    pub hlavicka: Hlavicka,
    pub telo: Box<dyn Read + Send>,
}

impl std::fmt::Debug for Odpoved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Odpoved({} {})", self.hlavicka.stav, self.hlavicka.dovod)
    }
}

impl Odpoved {
    /// Stavový kód HTTP.
    pub fn stav(&self) -> u16 {
        self.hlavicka.stav
    }

    /// Úspech (2xx).
    pub fn uspech(&self) -> bool {
        (200..300).contains(&self.hlavicka.stav)
    }

    /// Celé telo, najviac `najviac` bajtov (viac je chyba – ochrana pamäte krabičky).
    pub fn cele(&mut self, najviac: usize) -> Result<Vec<u8>, Chyba> {
        let mut v = Vec::new();
        (&mut self.telo)
            .take(najviac as u64 + 1)
            .read_to_end(&mut v)
            .map_err(|e| Chyba::Siet { chyba: http::Chyba::Spojenie(e), odoslane: true })?;
        if v.len() > najviac {
            return Err(Chyba::Odpoved(format!("telo odpovede je väčšie ako {najviac} B")));
        }
        Ok(v)
    }

    /// Rozsah obsahu odpovede 206 (pole `Content-Range`).
    pub fn rozsah(&self) -> Option<RozsahObsahu> {
        rozober_rozsah(self.hlavicka.pole("content-range")?)
    }

    /// Popis chyby z tela (RFC 9457) a pole `Retry-After`; telo sa číta najviac do 64 KiB.
    fn problem(mut self) -> Box<Problem> {
        let stav = self.stav();
        let opakovat_po_s = self.hlavicka.pole("retry-after").and_then(rozober_retry_after);
        let telo = self.cele(NAJVIAC_BAJTOV_CHYBY).unwrap_or_default();
        Box::new(Problem { opakovat_po_s, ..rozober_problem(stav, &telo) })
    }
}

/// Rozsah bajtov v odpovedi 206 (RFC 9110 14.4: `bytes prvý-posledný/celkom`, celkom môže byť `*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RozsahObsahu {
    pub od: u64,
    /// posledný bajt (vrátane)
    pub po: u64,
    pub celkom: Option<u64>,
}

/// Rozloží hodnotu poľa `Content-Range` (len bajty a úplný rozsah, nie `*/dĺžka` odpovede 416).
pub fn rozober_rozsah(t: &str) -> Option<RozsahObsahu> {
    let (jednotka, z) = t.trim().split_once(' ')?;
    if !jednotka.eq_ignore_ascii_case("bytes") {
        return None;
    }
    let (r, celkom) = z.trim().split_once('/')?;
    let (od, po) = r.split_once('-')?;
    let cislo =
        |s: &str| (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten();
    let (od, po): (u64, u64) = (cislo(od)?, cislo(po)?);
    let celkom = if celkom == "*" { None } else { Some(cislo(celkom)?) };
    (od <= po && celkom.is_none_or(|c| po < c)).then_some(RozsahObsahu { od, po, celkom })
}

/// Nová základná adresa servera po presmerovaní `GET {zaklad}/health` na `location` (RFC 9110 10.2.2 – aj
/// relatívna adresa): cieľ musí byť opäť `…/health` (bez otázky) – základ je všetko pred ním. Presmerovanie
/// z `https://` na `http://` ani inam než na `/health` sa neprijme (`None`).
pub fn zaklad_po_presmerovani(zaklad: &str, location: &str) -> Option<String> {
    let z = zaklad.trim_end_matches('/');
    let zdravie = Url::rozober(&format!("{z}/health")).ok()?;
    let ciel = zdravie.spoj(location).ok()?;
    if ciel.cesta.contains('?') {
        return None;
    }
    let cesta = ciel.cesta.strip_suffix("/health")?;
    let novy = Url { cesta: cesta.to_string(), ..ciel };
    let t = novy.to_string();
    (t.len() > "http://".len()).then_some(t)
}

/// Odoslanie jednej požiadavky na server.
pub trait Prenos {
    /// Pošle požiadavku a vráti odpoveď (aj chybový stav – rozhodne klient). Chyba siete musí byť
    /// [`Chyba::Siet`] s pravdivým `odoslane`: `false` len vtedy, keď z požiadavky na server isto nič neodišlo.
    fn posli(
        &mut self,
        metoda: Metoda,
        url: &Url,
        polia: &[(&str, &str)],
        telo: Option<&[u8]>,
    ) -> Result<Odpoved, Chyba>;
}

/// Preklad mena servera na adresy.
pub type Prekladac = Box<dyn FnMut(&str) -> Result<Vec<IpAddr>, http::Chyba> + Send>;

/// Prenos cez sieť: vlastné HTTP/1.1 (`orchidea_siet::http`) a pri `https://` TLS 1.3 s overením servera.
/// Mená prekladá systém ([`http::preloz_systemom`]) alebo prekladač volajúceho (KLÍČ – vlastné DNS).
///
/// H54: cez **bazén trvalých spojení** procesu (`orchidea_siet::bazen`) – GET a HEAD (domov, knižnica, detail,
/// titulky) na znovu použitom spojení bez novej výmeny TLS; POST, PUT, PATCH a DELETE vždy na novom spojení, takže
/// `odoslane: false` ostáva pravdivé (jednorazový obnovovací token sa nikdy nestratí na zavretom starom spojení).
pub struct PrenosSiete {
    /// najdlhšie čakanie na spojenie (TCP, výmena TLS)
    pub cakanie: Duration,
    /// najdlhšia nečinnosť pri čítaní – prúd udalostí bez komentárov servera po nej skončí chybou
    pub necinnost: Duration,
    overenie: Option<Box<dyn Overovac + Send + Sync>>,
    preloz: Prekladac,
}

impl std::fmt::Debug for PrenosSiete {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "PrenosSiete(spojenie {:?}, nečinnosť {:?}, overenie {})",
            self.cakanie,
            self.necinnost,
            self.overenie.is_some()
        )
    }
}

impl PrenosSiete {
    /// `overenie` – overenie servera pre `https://` (napr. `orchidea_siet::x509::Overenie::mozilla` s časom
    /// zo siete, alebo vlastná autorita domácej siete); `None` = len `http://` (`https://` skončí chybou, nikdy
    /// sa nepošle bez overenia).
    pub fn novy(overenie: Option<Box<dyn Overovac + Send + Sync>>) -> PrenosSiete {
        PrenosSiete {
            cakanie: Duration::from_secs(10),
            necinnost: Duration::from_secs(30),
            overenie,
            preloz: Box::new(|m: &str| http::preloz_systemom(m).map_err(http::Chyba::Spojenie)),
        }
    }

    /// Iný prekladač mien (napr. vlastné DNS správcu systému).
    pub fn s_prekladom(mut self, preloz: Prekladac) -> PrenosSiete {
        self.preloz = preloz;
        self
    }

    /// Nové overenie servera (napr. s novým časom zo siete).
    pub fn nastav_overenie(&mut self, overenie: Option<Box<dyn Overovac + Send + Sync>>) {
        self.overenie = overenie;
    }
}

impl Prenos for PrenosSiete {
    fn posli(
        &mut self,
        metoda: Metoda,
        url: &Url,
        polia: &[(&str, &str)],
        telo: Option<&[u8]>,
    ) -> Result<Odpoved, Chyba> {
        let n = http::Nastavenie {
            cakanie: self.cakanie,
            necinnost: self.necinnost,
            presmerovani: 0,
            overenie: self.overenie.as_deref().map(|o| o as &dyn Overovac),
        };
        // kým sa spojenie nenadviaže, z požiadavky nič neodišlo (H54: bazén to povie v `odoslane`)
        let o = orchidea_siet::bazen::ziadaj(
            orchidea_siet::bazen::spolocny(),
            metoda,
            url,
            polia,
            telo,
            &mut *self.preloz,
            &n,
        )
        .map_err(|z| Chyba::Siet { chyba: z.chyba, odoslane: z.odoslane })?;
        Ok(Odpoved { hlavicka: o.hlavicka, telo: Box::new(o.telo) })
    }
}

/// Prúd udalostí servera (`GET /events`) – udalosti postupne, ako prichádzajú.
pub struct PrudUdalosti {
    telo: Box<dyn Read + Send>,
    citac: CitacUdalosti,
    hotove: VecDeque<Udalost>,
    koniec: bool,
}

impl std::fmt::Debug for PrudUdalosti {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PrudUdalosti(čaká {}, koniec {})", self.hotove.len(), self.koniec)
    }
}

impl PrudUdalosti {
    /// Ďalšia udalosť; `None` = server prúd ukončil (nové spojenie s [`PrudUdalosti::posledne_id`] po
    /// [`PrudUdalosti::opakovanie_ms`]). Čaká, kým udalosť príde (najviac nečinnosť prenosu).
    pub fn dalsia(&mut self) -> Result<Option<Udalost>, Chyba> {
        let mut b = [0u8; 2048];
        loop {
            if let Some(u) = self.hotove.pop_front() {
                return Ok(Some(u));
            }
            if self.koniec {
                return Ok(None);
            }
            match self.telo.read(&mut b) {
                Ok(0) => self.koniec = true,
                Ok(n) => self.hotove.extend(self.citac.pridaj(&b[..n])),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(Chyba::Siet { chyba: http::Chyba::Spojenie(e), odoslane: true }),
            }
        }
    }

    /// Posledný identifikátor udalosti – pre nové spojenie ([`Klient::udalosti`]).
    pub fn posledne_id(&self) -> &str {
        self.citac.posledne_id()
    }

    /// Čakanie pred novým spojením podľa servera (ms).
    pub fn opakovanie_ms(&self) -> Option<u64> {
        self.citac.opakovanie_ms()
    }
}

/// Nastaví parameter otázky `k` na `v` (iné parametre aj podpis ostanú; rovnaký parameter sa nahradí).
fn s_parametrom(u: &Url, k: &str, v: &str) -> Url {
    let (cesta, otazka) = u.cesta.split_once('?').unwrap_or((&u.cesta, ""));
    let mut casti: Vec<&str> =
        otazka.split('&').filter(|c| !c.is_empty() && c.split('=').next() != Some(k)).collect();
    let novy = format!("{k}={}", orchidea_media::odkaz::zakoduj(v));
    casti.push(&novy);
    Url { cesta: format!("{cesta}?{}", casti.join("&")), ..u.clone() }
}

/// H71: surové telo odpovede a jej `ETag` (RFC 9110 8.8.3), ak ho server poslal – [`Klient::domov_podmienene`].
pub type TeloSEtag = (Vec<u8>, Option<String>);

/// **H153:** odkiaľ je posledná obnova tokenov ([`Klient::zdroj_obnovy`]) – pre riadok záznamu
/// `S3: token obnovený (zdroj=…)`; tokeny samy nikdy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZdrojObnovy {
    /// nová dvojica zo servera (`POST /auth/refresh`)
    Server,
    /// dvojicu medzitým obnovil iný klient (vlákno, proces) a uložil ju – prevzatá z úložiska bez požiadavky na server
    KartaInyKlient,
}

impl ZdrojObnovy {
    /// Text do záznamu (`server`, `karta_iny_klient`).
    pub fn text(self) -> &'static str {
        match self {
            ZdrojObnovy::Server => "server",
            ZdrojObnovy::KartaInyKlient => "karta_iny_klient",
        }
    }
}

/// **H156 (nález H155 d4):** prečo klient tokeny zabudol ([`Klient::dovod_odhlasenia`]) – pre riadok záznamu, aby sa
/// dal rozlíšiť pád uprostred obnovy (značka) od odmietnutia serverom; tokeny samy nikdy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DovodOdhlasenia {
    /// v úložisku značka „obnova odoslaná“ bez uloženej odpovede – program (tento po štarte alebo iný klient)
    /// skončil uprostred obnovy; token sa už nepošle
    Znacka,
    /// odpoveď na obnovu sa stratila, je nečitateľná alebo neistá (iné 5xx než 500, 502 až 504 a 520 až 530, bez
    /// `Retry-After`) – token je minutý alebo neznámy
    StratenaOdpoved,
    /// server obnovovací token odmietol (4xx) – kód problému (`refresh_token_reused` …), ak ho server dal
    ServerOdmietol(Option<String>),
    /// **H163 (nález H159 D1):** úložisko je pod zámkom **zámerne prázdne** – tokeny zmazali nastavenia (iný server,
    /// odpojenie z telefónu alebo PC); tokeny v pamäti sa zabudnú **bez odoslania** a nič sa neuloží späť
    Zmazane,
}

/// **H163 (nález H159 d5):** kód problému zo servera do záznamu – len `[a-z0-9_.-]`, 1 až 48 znakov (denník sa zhŕňa
/// aj do verejných prehľadov; kód je ľubovoľný text servera), inak „iný kód“.
fn bezpecny_kod(k: &str) -> &str {
    let ok = (1..=48).contains(&k.len())
        && k.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.' | b'-'));
    if ok { k } else { "iný kód" }
}

impl DovodOdhlasenia {
    /// Riadok do záznamu (bez tokenov a adries).
    pub fn text(&self) -> String {
        match self {
            DovodOdhlasenia::Znacka => {
                "S3: pád uprostred obnovy tokenu – značka na karte (nová dvojica sa neuložila) – treba nové párovanie"
                    .into()
            }
            DovodOdhlasenia::StratenaOdpoved => {
                "S3: odpoveď na obnovu tokenu sa stratila alebo je neistá – token sa už nepošle, treba nové párovanie"
                    .into()
            }
            DovodOdhlasenia::ServerOdmietol(k) => format!(
                "S3: server odmietol obnovovací token ({}) – treba nové párovanie",
                k.as_deref().map_or("bez kódu", bezpecny_kod)
            ),
            DovodOdhlasenia::Zmazane => {
                "S3: tokeny na karte zmazané v nastaveniach (iný server alebo odpojenie) – token sa nepošle, treba \
                 nové párovanie"
                    .into()
            }
        }
    }
}

/// H153: čo je v úložisku pod zámkom oproti tokenom v pamäti.
enum VUlozisku {
    /// tá istá dvojica, alebo úložisko nejde prečítať – ako pred H153; **H156 (nález H155 D3):** aj poškodené
    /// úložisko (oba sloty poškodené – chyba `InvalidData`, H163) – obnoviť tokenom v pamäti a novú dvojicu uložiť
    /// (karta sa zahojí); ak dvojicu naozaj odvolal server, odpovie 401 a tokeny sa zabudnú ako doteraz
    Rovnake,
    /// **H163 (nález H159 D1):** úložisko je **zámerne prázdne** (`Ok(None)` – tokeny zmazané v nastaveniach: iný
    /// server, odpojenie) – zabudnúť v pamäti, nič neposlať ani neuložiť (inak by sa zmazané tokeny vrátili na kartu
    /// a obnovovací token starého servera by dostal nový server)
    Zmazane,
    /// inú **novšiu** platnú dvojicu uložil iný klient – prevziať, obnovu neposlať (H156: staršia alebo rovnako
    /// stará = [`VUlozisku::Rovnake`])
    Ina(Tokeny),
    /// **značka odoslanej obnovy iného klienta** (pád uprostred obnovy – odpoveď sa neuložila): tokeny v pamäti
    /// sú minuté alebo neisté – neposlať, zabudnúť (nové párovanie)
    Znacka,
}

/// Klient servera S3.
///
/// Adresu servera dáva volajúci (vlastník ju zadá raz, uloží sa vedľa tokenov) – nikde nie je napísaná.
/// `Debug` adresu ani tokeny nevypíše (nepatria do záznamov ani do zberača meraní).
///
/// **Tokeny:** prístupový token ide v poli `Authorization: Bearer`; pri odpovedi 401 klient raz obnoví tokeny
/// a požiadavku raz zopakuje. Obnova: (1) trvalá značka „obnova odoslaná“, (2) odoslanie obnovovacieho tokenu,
/// (3) nová dvojica sa **uloží skôr, ako sa použije**. Výsledok obnovy:
/// - spojenie sa nenadviazalo, alebo server odpovedal 429, 500, 502 až 504, 520 až 530 či iným 5xx s `Retry-After`
///   (požiadavku nespracoval) → starý token platí ďalej; po 429 a 5xx sa ďalšia obnova odloží
///   ([`Chyba::Odlozene`]) podľa `Retry-After`, inak 5 s, 10 s … najviac 5 min,
/// - odpoveď sa stratila (spojenie spadlo po odoslaní) alebo je neistá (iné 5xx) → token je minutý alebo
///   neznámy: nikdy sa nepošle znova (ani po páde programu – značka), tokeny sa zabudnú a treba nové párovanie
///   ([`Chyba::Odhlasene`]) – radšej to ako odhlásenie celého zariadenia serverom,
/// - server token odmietol (4xx, napr. 401 `refresh_token_reused`) → tokeny sa zabudnú.
///
/// **H93 – obnova vopred:** keď sa dá zistiť, dokedy prístupový token platí ([`platnost_tokenu`] – `expires_in`
/// alebo `exp` z tela JWT), obnoví sa ešte pred požiadavkou, ak do konca ostáva menej ako [`REZERVA_OBNOVY`]
/// (alebo je už po platnosti – predohrev po dlhej pauze) – bez zbytočnej odpovede 401, druhého spojenia
/// a zopakovania. Tie isté pravidlá obnovy ako vyššie; keď obnova vopred nejde (sieť, odklad), požiadavka ide so
/// starým tokenom (a pri 401 už bez druhej obnovy). Bez času platnosti ako doteraz.
///
/// **H153 – viac klientov nad tým istým úložiskom** (dve vlákna S3, Domov a prehrávač): obnova ide pod výhradným
/// zámkom úložiska ([`UlozenieTokenov::zamkni`]) – zamknúť → **znova prečítať úložisko** → iná platná dvojica (obnovil
/// ju iný klient) sa prevezme a obnova sa **nepošle**; tokeny v úložisku so značkou odoslanej obnovy iného klienta =
/// minuté (nepošlú sa) → inak obnova, nová dvojica uložená **pred** uvoľnením zámku. **H156:** nečitateľné
/// (poškodené) úložisko = obnoviť tokenom v pamäti a uložiť (karta sa zahojí, D3). **H163:** zámerne prázdne
/// úložisko (`Ok(None)` – tokeny zmazané v nastaveniach) = zabudnúť bez odoslania
/// ([`DovodOdhlasenia::Zmazane`]). Pri odmietnutí tokenu (napr. `refresh_token_reused`) sa úložisko pred
/// zabudnutím prečíta ešte raz – zabudne sa, len keď je v ňom stále ten minutý. Zdroj poslednej obnovy:
/// [`Klient::zdroj_obnovy`].
pub struct Klient {
    zaklad: Url,
    /// predpona rozhrania (predvolená [`PREDPONA`])
    pub predpona: String,
    /// platforma pri párovaní (predvolená [`PLATFORMA`])
    pub platforma: String,
    /// `app_version` pri obnove tokenov
    pub verzia_aplikacie: String,
    /// najväčšie telo odpovede JSON
    pub najviac_bajtov: usize,
    prenos: Box<dyn Prenos + Send>,
    ulozenie: Box<dyn UlozenieTokenov + Send>,
    tokeny: Option<Tokeny>,
    /// úložisko už bolo prečítané (alebo jeho obsah nahradený)
    nacitane: bool,
    /// nová dvojica, ktorá sa ešte nepodarilo uložiť – nepoužije sa, kým sa neuloží
    cakajuce: Option<Tokeny>,
    /// obnova tokenov nie skôr ako (server bol preťažený – 429, 503)
    odklad_obnovy: Option<Instant>,
    /// odklad po ďalšej odpovedi 429 alebo 5xx bez `Retry-After`
    dalsi_odklad: Duration,
    /// H93: súčasné tokeny prišli v tomto behu – kedy a hodiny vtedy (s od 1. 1. 1970); `None` = z úložiska
    prijate: Option<(Instant, Option<u64>)>,
    /// H93: hodiny pre platnosť tokenu z úložiska (predvolené systémové)
    hodiny: Hodiny,
    /// H93: posledná obnova vopred – koľko token ešte platil (pre záznam volajúceho, [`Klient::obnova_vopred`])
    vopred: Option<Duration>,
    /// H153: zdroj poslednej obnovy (pre záznam volajúceho, [`Klient::zdroj_obnovy`])
    zdroj: Option<ZdrojObnovy>,
    /// H153: zrušenie vlastnej značky „obnova odoslaná“ sa neuložilo – značka v úložisku je naša, token platí
    znacka_nasa: bool,
    /// H156: najvyššia známa generácia dvojice ([`Tokeny::generacia`]) – nová dvojica dostane o 1 vyššiu
    generacia: u64,
    /// H156 (d4): prečo sa tokeny naposledy zabudli (pre záznam volajúceho, [`Klient::dovod_odhlasenia`])
    dovod: Option<DovodOdhlasenia>,
    /// H163 (nález H159 d4): ako dlho trvala posledná obnova zo servera pod zámkom (pre záznam volajúceho,
    /// [`Klient::trvanie_obnovy`])
    trvanie: Option<Duration>,
    /// **H217:** doplnok súhrnov strany ([`Klient::nastav_doplnok`]) – napr. krajiny pôvodu zo zberača
    doplnok: Option<Doplnok>,
}

/// **H217:** doplnok hostiteľa pre každý súhrn strany položiek (pred filtrom krajiny) – server S3 krajinu pôvodu
/// neposiela, hostiteľ ju doplní podľa externých označení ([`SuhrnPolozky::oznacenia`]).
pub type Doplnok = std::sync::Arc<dyn Fn(&mut SuhrnPolozky) + Send + Sync>;

impl std::fmt::Debug for Klient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Klient S3 (adresa …, tokeny {})", self.tokeny.is_some())
    }
}

impl Klient {
    /// Klient servera so základnou adresou `zaklad` (`https://meno:port` alebo s cestou, ak je server za
    /// sprostredkovateľom; bez otázky).
    pub fn novy(
        zaklad: &str,
        prenos: Box<dyn Prenos + Send>,
        ulozenie: Box<dyn UlozenieTokenov + Send>,
    ) -> Result<Klient, Chyba> {
        let mut u = Url::rozober(zaklad).map_err(|_| Chyba::Adresa("neplatná adresa servera".into()))?;
        if u.cesta.contains('?') {
            return Err(Chyba::Adresa("adresa servera nesmie mať otázku (?)".into()));
        }
        while u.cesta.ends_with('/') {
            u.cesta.pop();
        }
        Ok(Klient {
            zaklad: u,
            predpona: PREDPONA.to_string(),
            platforma: PLATFORMA.to_string(),
            verzia_aplikacie: env!("CARGO_PKG_VERSION").to_string(),
            najviac_bajtov: NAJVIAC_BAJTOV_JSON,
            prenos,
            ulozenie,
            tokeny: None,
            nacitane: false,
            cakajuce: None,
            odklad_obnovy: None,
            dalsi_odklad: PRVY_ODKLAD,
            prijate: None,
            hodiny: Box::new(|| Some(SystemTime::now())),
            vopred: None,
            zdroj: None,
            znacka_nasa: false,
            generacia: 0,
            dovod: None,
            trvanie: None,
            doplnok: None,
        })
    }

    /// **H217:** doplnok súhrnov ([`Doplnok`]) – volá sa pre každý súhrn strany položiek ([`Klient::polozky`]) pred
    /// filtrom krajiny; `None` = bez doplnku.
    pub fn nastav_doplnok(&mut self, d: Option<Doplnok>) {
        self.doplnok = d;
    }

    /// H93: hodiny pre platnosť tokenu z úložiska (na krabičke čas zo siete – hodiny po štarte nemusia sedieť).
    pub fn nastav_hodiny(&mut self, hodiny: Hodiny) {
        self.hodiny = hodiny;
    }

    /// **H93:** posledná obnova tokenu vopred od minulého volania – koľko prístupový token ešte platil (záznam
    /// `S3: token obnovený vopred`; token sám nikdy).
    pub fn obnova_vopred(&mut self) -> Option<Duration> {
        self.vopred.take()
    }

    /// **H153:** zdroj poslednej obnovy tokenov od minulého volania – server, alebo prevzaté z úložiska po inom
    /// klientovi (záznam `S3: token obnovený (zdroj=…)`; token sám nikdy).
    pub fn zdroj_obnovy(&mut self) -> Option<ZdrojObnovy> {
        self.zdroj.take()
    }

    /// **H156 (nález H155 d4):** prečo klient od minulého volania zabudol tokeny (značka po páde uprostred obnovy,
    /// stratená odpoveď, odmietnutie serverom) – riadok záznamu [`DovodOdhlasenia::text`]; tokeny samy nikdy.
    pub fn dovod_odhlasenia(&mut self) -> Option<DovodOdhlasenia> {
        self.dovod.take()
    }

    /// **H163 (nález H159 d4):** trvanie poslednej obnovy zo servera ([`ZdrojObnovy::Server`]) od minulého volania –
    /// od získania zámku tokenov po uloženie novej dvojice (koľko zámok držala; KLÍČ podľa toho volí lehotu pri konci
    /// procesu Domova).
    pub fn trvanie_obnovy(&mut self) -> Option<Duration> {
        self.trvanie.take()
    }

    /// **H117 – obnova vopred aj bez požiadavky** (predohrev, budenie vlákna S3): ak prístupový token už má byť
    /// obnovený ([`obnovit_vopred`]), obnoví ho hneď (tie isté pravidlá ako [`Klient::obnov`]) a zapamätá si pre
    /// záznam, koľko ešte platil ([`Klient::obnova_vopred`]). `Ok(false)` = netreba (alebo platnosť nevie).
    pub fn obnov_ak_treba(&mut self) -> Result<bool, Chyba> {
        let t = self.platne_tokeny()?;
        let Some((zostava, cela)) = self.platnost(&t) else { return Ok(false) };
        if !obnovit_vopred(zostava, cela) {
            return Ok(false);
        }
        self.obnov()?;
        self.vopred = Some(zostava);
        Ok(true)
    }

    /// **H117:** o koľko bude treba obnoviť prístupový token ([`obnovit_vopred`]); `Some(0)` = už teraz, `None` =
    /// nevie sa (bez tokenov, platnosť neznáma) – volajúci nemusí budiť.
    pub fn do_obnovy(&mut self) -> Option<Duration> {
        let t = self.platne_tokeny().ok()?;
        let (zostava, cela) = self.platnost(&t)?;
        Some(zostava.saturating_sub(rezerva_obnovy(cela)))
    }

    /// H93: zostávajúca a celá platnosť súčasného prístupového tokenu (`None` = nevie sa).
    fn platnost(&self, t: &Tokeny) -> Option<(Duration, Option<Duration>)> {
        let prijate = self.prijate.map(|(kedy, hodiny)| (kedy.elapsed(), hodiny));
        let teraz = if prijate.is_some() { None } else { sekundy((self.hodiny)()) };
        platnost_tokenu(t, prijate, teraz)
    }

    /// Klient cez sieť ([`PrenosSiete`]).
    pub fn cez_siet(
        zaklad: &str,
        overenie: Option<Box<dyn Overovac + Send + Sync>>,
        ulozenie: Box<dyn UlozenieTokenov + Send>,
    ) -> Result<Klient, Chyba> {
        Klient::novy(zaklad, Box::new(PrenosSiete::novy(overenie)), ulozenie)
    }

    // -------------------------------------------------------------------------------------- adresy

    /// Základ rozhrania s lomkou na konci – voči nemu sa riešia relatívne adresy zo servera.
    fn zaklad_rozhrania(&self) -> Url {
        Url { cesta: format!("{}{}/", self.zaklad.cesta, self.predpona), ..self.zaklad.clone() }
    }

    /// Adresa požiadavky: za predponou rozhrania, alebo od koreňa servera ([`Ziadost::koren`]).
    fn url_rozhrania(&self, z: &Ziadost) -> Result<Url, Chyba> {
        let predpona = if z.koren { "" } else { self.predpona.as_str() };
        self.zaklad
            .spoj(&format!("{}{predpona}{}", self.zaklad.cesta, z.cesta))
            .map_err(|_| Chyba::Adresa("neplatná cesta rozhrania".into()))
    }

    /// Úplná adresa z adresy servera (podpísaný prúd, HLS, obrázok, titulky): relatívna sa rieši voči základu
    /// rozhrania podľa RFC 3986 5.2 (`/…` od koreňa servera, inak za predponou); prechod z `https://` na
    /// `http://` sa neprijme.
    pub fn adresa(&self, odkaz: &str) -> Result<Url, Chyba> {
        self.zaklad_rozhrania().spoj(odkaz).map_err(|e| match e {
            http::Chyba::Zabezpecene(_) => Chyba::Adresa("server ponúkol nezabezpečenú adresu (http)".into()),
            _ => Chyba::Adresa("neplatná adresa zo servera".into()),
        })
    }

    /// Adresa obrázka; `sirka` = náhľad zmenšený serverom na šírku v pixeloch (`?w=`, formát WebP). **\[H\]**
    /// Parameter `w` nie je súčasťou podpisu (pridáva ho klient).
    pub fn adresa_obrazka(&self, odkaz: &str, sirka: Option<u32>) -> Result<Url, Chyba> {
        let u = self.adresa(odkaz)?;
        Ok(match sirka {
            Some(w) => s_parametrom(&u, "w", &w.to_string()),
            None => u,
        })
    }

    /// Adresa titulkov (WebVTT alebo ASS v UTF-8); `posun_ms` posunie časy titulkov (`offset_ms`).
    pub fn adresa_titulkov(&self, odkaz: &str, posun_ms: Option<i64>) -> Result<Url, Chyba> {
        let u = self.adresa(odkaz)?;
        Ok(match posun_ms {
            Some(p) => s_parametrom(&u, "offset_ms", &p.to_string()),
            None => u,
        })
    }

    /// Adresa prúdu z plánu (priamy prúd alebo HLS master); `None` = plán nemá čo prehrať.
    pub fn adresa_planu(&self, plan: &Plan) -> Result<Option<Url>, Chyba> {
        plan.url.as_deref().map(|u| self.adresa(u)).transpose()
    }

    // -------------------------------------------------------------------------------------- tokeny

    fn uloz_cakajuce(&mut self) -> Result<(), Chyba> {
        if let Some(t) = self.cakajuce.take() {
            if let Err(e) = self.ulozenie.uloz(&t) {
                self.cakajuce = Some(t);
                return Err(Chyba::Ulozenie(e));
            }
            self.tokeny = Some(t);
            self.nacitane = true;
        }
        Ok(())
    }

    /// Nová dvojica tokenov: najprv sa uloží, až potom sa použije. H156: dostane generáciu o 1 vyššiu ako
    /// najvyššia známa ([`Tokeny::generacia`]).
    fn prijmi_tokeny(&mut self, mut t: Tokeny) -> Result<(), Chyba> {
        self.generacia += 1;
        t.generacia = self.generacia;
        self.tokeny = None;
        self.nacitane = true;
        self.cakajuce = Some(t);
        // H93: platnosť nového tokenu podľa monotónnych hodín od prijatia
        self.prijate = Some((Instant::now(), sekundy((self.hodiny)())));
        self.uloz_cakajuce()
    }

    /// Zabudne tokeny v pamäti aj v úložisku (zlyhanie mazania nevadí – v úložisku ostane značka obnovy).
    fn zabudni(&mut self) {
        self.zabudni_v_pamati();
        let _ = self.ulozenie.zmaz();
    }

    /// H163: zabudne tokeny len v pamäti – úložisko je už prázdne (zmazané inde), nič sa doň nepíše.
    fn zabudni_v_pamati(&mut self) {
        self.tokeny = None;
        self.cakajuce = None;
        self.prijate = None;
        self.nacitane = true;
    }

    /// Obnovovací token neodišiel alebo ho server nespracoval – platí ďalej, značka sa zruší. Ak sa zrušenie
    /// značky nedá uložiť, v úložisku ostane značka: v tomto behu sa token použije, po novom štarte treba
    /// párovanie (nikdy nie neisto poslaný druhýkrát).
    fn vrat_platny(&mut self, t: Tokeny) {
        // H153: neuložená značka je naša – tento klient vie, že token neodišiel (iný klient ju berie ako minutý)
        self.znacka_nasa = self.ulozenie.uloz(&t).is_err();
        self.tokeny = Some(t);
    }

    /// **H153:** pod zámkom úložiska – čo je v ňom oproti tokenom `t` v pamäti. Chyba čítania = ako pred H153
    /// (tokeny v pamäti).
    fn v_ulozisku(&mut self, t: &Tokeny) -> VUlozisku {
        match self.ulozenie.nacitaj() {
            // H156 (D3): poškodené úložisko (oba sloty – `InvalidData`) alebo karta na chvíľu nečitateľná – platnú
            // dvojicu v pamäti nezahodiť (obnoviť a uložiť – karta sa zahojí; zápis značky na nečitateľnú kartu
            // zlyhá → nič neodíde)
            Err(_) => VUlozisku::Rovnake,
            // H163 (nález H159 D1): zámerne prázdne – tokeny zmazali nastavenia (iný server, odpojenie); vzkriesiť
            // ich obnovou = obnovovací token starého servera by dostal nový server
            Ok(None) => VUlozisku::Zmazane,
            Ok(Some(u)) if u.obnovovaci != t.obnovovaci => {
                if !novsia_dvojica(&u, t) {
                    // H156 (D2): staršia alebo rovnako stará dvojica (kópia z iného oddielu, záložná cesta) – jej
                    // obnovovací token je minutý; nikdy neprevziať – obnoviť vlastnou a uložiť
                    VUlozisku::Rovnake
                } else if u.obnova_odoslana {
                    // iný klient poslal obnovu (aj s naším starším tokenom už minutým) a odpoveď neuložil
                    VUlozisku::Znacka
                } else {
                    VUlozisku::Ina(u)
                }
            }
            Ok(Some(u)) if u.obnova_odoslana && !self.znacka_nasa => VUlozisku::Znacka,
            Ok(Some(_)) => VUlozisku::Rovnake,
        }
    }

    /// **H153:** prevezme dvojicu, ktorú uložil iný klient – ako tokeny z úložiska po štarte (platnosť podľa `exp`
    /// a hodín, H93).
    fn prevezmi(&mut self, u: Tokeny) {
        self.generacia = self.generacia.max(u.generacia);
        self.tokeny = Some(u);
        self.cakajuce = None;
        self.prijate = None;
        self.nacitane = true;
        self.znacka_nasa = false;
        self.zdroj = Some(ZdrojObnovy::KartaInyKlient);
    }

    /// **H153:** server obnovu odmietol alebo odpoveď neprišla – pred zabudnutím úložisko ešte raz: iná platná
    /// dvojica (uložil ju medzitým iný klient – napr. bez zámku) sa prevezme (`true`), inak sa zabudne. H156: len
    /// **novšia** ([`novsia_dvojica`]).
    fn zabudni_minuty(&mut self, t: &Tokeny) -> bool {
        match self.ulozenie.nacitaj() {
            Ok(Some(u)) if u.obnovovaci != t.obnovovaci && !u.obnova_odoslana && novsia_dvojica(&u, t) => {
                self.prevezmi(u);
                return true;
            }
            // H163 (nález H159 D1): úložisko už prázdne (zmazané v nastaveniach) – nič doň nepísať
            Ok(None) => self.zabudni_v_pamati(),
            _ => self.zabudni(),
        }
        false
    }

    fn platne_tokeny(&mut self) -> Result<Tokeny, Chyba> {
        self.uloz_cakajuce()?;
        if self.tokeny.is_none() && !self.nacitane {
            self.tokeny = self.ulozenie.nacitaj().map_err(Chyba::Ulozenie)?;
            self.nacitane = true;
            if let Some(t) = &self.tokeny {
                self.generacia = self.generacia.max(t.generacia);
            }
        }
        let t = self.tokeny.clone().ok_or(Chyba::Nesparovane)?;
        if t.obnova_odoslana {
            // obnovovací token už odišiel a odpoveď sa neuložila – nikdy ho neposlať znova
            self.zabudni();
            self.dovod = Some(DovodOdhlasenia::Znacka);
            return Err(Chyba::Odhlasene(None));
        }
        Ok(t)
    }

    /// Zariadenie je spárované (má tokeny).
    pub fn sparovane(&mut self) -> Result<bool, Chyba> {
        match self.platne_tokeny() {
            Ok(_) => Ok(true),
            Err(Chyba::Nesparovane | Chyba::Odhlasene(_)) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// **H460:** pole `Authorization` pre obrázok servera **bez podpisu** (súhrn z uloženej knižnice na karte – podpis
    /// sa neukladá); server obrázok dá aj s prístupovým tokenom. Len pre adresy tohto servera (volajúci). Bez siete.
    pub fn hlavicka_obrazka(&mut self) -> Option<String> {
        Some(format!("Bearer {}", self.platne_tokeny().ok()?.pristupovy))
    }

    /// **H460:** obrázok servera bez podpisu ([`Klient::hlavicka_obrazka`]); chybový stav → [`Chyba::Server`].
    pub fn otvor_s_tokenom(&mut self, url: &Url) -> Result<Odpoved, Chyba> {
        let b = self.hlavicka_obrazka().ok_or(Chyba::Nesparovane)?;
        let o = self.prenos.posli(Metoda::Get, url, &[("Authorization", &b)], None)?;
        if o.uspech() { Ok(o) } else { Err(Chyba::Server(o.problem())) }
    }

    /// **H460:** odtlačok účtu z uloženého prístupového tokenu ([`ucet_jwt`]) – bez siete; nespárované alebo
    /// nepriehľadný token → `None`.
    pub fn ucet(&mut self) -> Option<String> {
        ucet_jwt(&self.platne_tokeny().ok()?.pristupovy)
    }

    /// Identifikátor zariadenia na serveri (`device_id` z párovania).
    pub fn zariadenie(&mut self) -> Result<Option<String>, Chyba> {
        Ok(self.platne_tokeny()?.zariadenie)
    }

    /// Obnoví tokeny (`POST /auth/refresh`) – volá sa sama pri odpovedi 401 a (H93) pred požiadavkou, keď token
    /// končí; ručne napr. pred dlhým filmom.
    /// Pravidlá výsledku pozri pri [`Klient`].
    pub fn obnov(&mut self) -> Result<(), Chyba> {
        if let Some(kedy) = self.odklad_obnovy {
            let teraz = Instant::now();
            if teraz < kedy {
                return Err(Chyba::Odlozene(kedy - teraz));
            }
        }
        let t = self.platne_tokeny()?;
        // H153: výhradný zámok úložiska do uloženia novej dvojice; pod ním úložisko znova – obnovil už iný klient?
        let _zamok = self.ulozenie.zamkni().map_err(Chyba::Ulozenie)?;
        let od = Instant::now();
        match self.v_ulozisku(&t) {
            VUlozisku::Rovnake => {}
            VUlozisku::Ina(u) => {
                self.prevezmi(u);
                return Ok(());
            }
            VUlozisku::Znacka => {
                self.zabudni();
                self.dovod = Some(DovodOdhlasenia::Znacka);
                return Err(Chyba::Odhlasene(None));
            }
            VUlozisku::Zmazane => {
                self.zabudni_v_pamati();
                self.dovod = Some(DovodOdhlasenia::Zmazane);
                return Err(Chyba::Odhlasene(None));
            }
        }
        // (1) trvalá značka ešte pred odoslaním – po páde programu sa token už nepošle
        let mut oznacene = t.clone();
        oznacene.obnova_odoslana = true;
        self.ulozenie.uloz(&oznacene).map_err(Chyba::Ulozenie)?;
        self.tokeny = Some(oznacene);
        // (2) odoslanie
        let z = ziadosti::obnova(&t.obnovovaci, &self.verzia_aplikacie);
        let mut o = match self.posli(&z, None, &[]) {
            Ok(o) => o,
            Err(e @ (Chyba::Siet { odoslane: false, .. } | Chyba::Adresa(_))) => {
                // nič neodišlo – token platí ďalej
                self.vrat_platny(t);
                return Err(e);
            }
            Err(_) => {
                // odpoveď sa stratila – token je minutý alebo neznámy, nikdy ho neposlať znova
                if self.zabudni_minuty(&t) {
                    return Ok(());
                }
                self.dovod = Some(DovodOdhlasenia::StratenaOdpoved);
                return Err(Chyba::Odhlasene(None));
            }
        };
        let stav = o.stav();
        let retry_after = o.hlavicka.pole("retry-after").is_some();
        if matches!(stav, 429 | 500 | 502 | 503 | 504 | 520..=530) || (stav >= 500 && retry_after) {
            // server požiadavku nespracoval (RFC 6585 4, RFC 9110 15.6.4 a 10.2.3) – token platí, skúsiť neskôr.
            // H493: aj 500, 502, 504 a 520 až 530 (Cloudflare) bez Retry-After – reštart servera za sprostredkovateľom. Ak ju predsa spracoval,
            // na starý token odpovie 4xx a zariadenie sa odhlási vtedy – horšie než odhlásiť hneď to nie je
            let p = o.problem();
            let cakaj = match p.opakovat_po_s {
                Some(s) => Duration::from_secs(s).min(NAJDLHSI_RETRY_AFTER),
                None => self.dalsi_odklad,
            };
            self.dalsi_odklad = (self.dalsi_odklad * 2).min(NAJDLHSI_ODKLAD);
            self.odklad_obnovy = Some(Instant::now() + cakaj);
            self.vrat_platny(t);
            return Err(Chyba::Server(p));
        }
        if !o.uspech() {
            // 4xx = server token odmietol; iné 5xx = neisté – token sa už nepošle. H153: `refresh_token_reused` =
            // obnovil ho iný klient – jeho dvojica v úložisku sa prevezme, zabudne sa len minutá
            let p = o.problem();
            if self.zabudni_minuty(&t) {
                return Ok(());
            }
            self.dovod = Some(if stav < 500 {
                DovodOdhlasenia::ServerOdmietol(p.kod.clone())
            } else {
                DovodOdhlasenia::StratenaOdpoved
            });
            return Err(Chyba::Odhlasene(Some(p)));
        }
        self.odklad_obnovy = None;
        self.dalsi_odklad = PRVY_ODKLAD;
        // (3) nová dvojica – uložiť, až potom použiť
        let nove = o
            .cele(self.najviac_bajtov)
            .ok()
            .and_then(|b| rozober_json(&b).ok())
            .and_then(|j| rozober_tokeny(&j));
        let Some(mut nove) = nove else {
            if self.zabudni_minuty(&t) {
                return Ok(());
            }
            self.dovod = Some(DovodOdhlasenia::StratenaOdpoved);
            return Err(Chyba::Odhlasene(None));
        };
        if nove.zariadenie.is_none() {
            nove.zariadenie = t.zariadenie;
        }
        // (3) uložené ešte pod zámkom (H153) – ďalší klient po ňom už prečíta novú dvojicu; H156: generácia o 1
        // vyššia ako odoslaná dvojica
        self.generacia = self.generacia.max(t.generacia);
        self.prijmi_tokeny(nove)?;
        self.znacka_nasa = false;
        self.zdroj = Some(ZdrojObnovy::Server);
        self.trvanie = Some(od.elapsed());
        Ok(())
    }

    // ------------------------------------------------------------------------------------ odoslanie

    fn posli(
        &mut self,
        z: &Ziadost,
        pristup: Option<&str>,
        navyse: &[(&str, &str)],
    ) -> Result<Odpoved, Chyba> {
        let url = self.url_rozhrania(z)?;
        let bearer = pristup.map(|t| format!("Bearer {t}"));
        let mut polia: Vec<(&str, &str)> = vec![("Accept", z.prijima)];
        if z.telo.is_some() {
            polia.push(("Content-Type", JSON));
        }
        if let Some(b) = &bearer {
            polia.push(("Authorization", b));
        }
        polia.extend_from_slice(navyse);
        self.prenos.posli(z.metoda, &url, &polia, z.telo.as_deref().map(str::as_bytes))
    }

    /// Požiadavka s tokenom: pri 401 jedna obnova a jedno zopakovanie. H93: token blízko konca platnosti (alebo
    /// po nej) sa obnoví vopred – potom pri 401 už nie znova (najviac jedna obnova na požiadavku).
    fn vykonaj(&mut self, z: &Ziadost, navyse: &[(&str, &str)]) -> Result<Odpoved, Chyba> {
        if !z.s_tokenom {
            return self.posli(z, None, navyse);
        }
        let mut t = self.platne_tokeny()?;
        let mut obnovene = false;
        // H156 (nález H155 d1): zámok tokenov drží iný proces – pri 401 sa naň už druhýkrát nečaká
        let mut zamok_obsadeny = None;
        if let Some((zostava, cela)) = self.platnost(&t)
            && obnovit_vopred(zostava, cela)
        {
            match self.obnov() {
                Ok(()) => {
                    obnovene = true;
                    self.vopred = Some(zostava);
                }
                // server zariadenie odhlásil alebo token odmietol – ako pri 401
                Err(e @ Chyba::Odhlasene(_)) => return Err(e),
                Err(Chyba::Ulozenie(e)) if e.kind() == io::ErrorKind::TimedOut => zamok_obsadeny = Some(e),
                // sieť, odklad, preťaženie, úložisko – skúsi sa so starým tokenom (možno ešte platí)
                Err(_) => {}
            }
            t = self.platne_tokeny()?;
        }
        let mut o = self.posli(z, Some(&t.pristupovy), navyse)?;
        if o.stav() != 401 || obnovene {
            return Ok(o);
        }
        if let Some(e) = zamok_obsadeny {
            // starý token server neberie a obnovu drží iný proces – chyba hneď (nie ďalšia lehota zámku)
            return Err(Chyba::Ulozenie(e));
        }
        // H71: krátke telo odpovede 401 dočítať – spojenie sa vráti do bazéna (H54) a požiadavka zopakovaná po
        // obnove tokenov ide po ňom bez novej výmeny TLS (obnova sama ide vždy na novom spojení)
        let _ = o.cele(NAJVIAC_BAJTOV_CHYBY);
        drop(o);
        self.obnov()?;
        let t = self.platne_tokeny()?;
        self.posli(z, Some(&t.pristupovy), navyse)
    }

    /// Telo úspešnej odpovede; chybový stav → [`Chyba::Server`].
    fn telo(&mut self, z: &Ziadost) -> Result<Vec<u8>, Chyba> {
        let mut o = self.vykonaj(z, &[])?;
        if !o.uspech() {
            return Err(Chyba::Server(o.problem()));
        }
        o.cele(self.najviac_bajtov)
    }

    // ------------------------------------------------------------------------------- stav a párovanie

    /// Stav servera (`/health`, `/ready`) – bez prihlásenia.
    pub fn stav(&mut self) -> Result<StavServera, Chyba> {
        let zije = self.posli(&ziadosti::zdravie(), None, &[])?.uspech();
        let pripraveny = zije && self.posli(&ziadosti::pripravenost(), None, &[])?.uspech();
        Ok(StavServera { zije, pripraveny })
    }

    /// `GET /health` bez prihlásenia – stavový kód, pole `Location` (presmerovanie sa nesleduje) a či je odpoveď
    /// stránka HTML (`Content-Type: text/html` – webový klient alebo iná aplikácia na tej ceste, nie rozhranie):
    /// pre zadanie adresy, aby volajúci videl, kam server presmeroval (http → https, iná cesta za sprostredkovateľom).
    pub fn zdravie(&mut self) -> Result<(u16, Option<String>, bool), Chyba> {
        let o = self.posli(&ziadosti::zdravie(), None, &[])?;
        let html = o
            .hlavicka
            .pole("content-type")
            .is_some_and(|t| t.trim().to_ascii_lowercase().starts_with("text/html"));
        Ok((o.stav(), o.hlavicka.pole("location").map(str::to_string), html))
    }

    /// **H147:** `GET /setup` bez prihlásenia a bez tokenu – stav prvého spustenia servera a **šírky náhľadov**
    /// (`image_widths` – [`crate::obrazky`]). Volajúci sa pýta raz za pripojenie (nie pri každom obrázku). Chybový
    /// stav (404 – starší server bez `/setup`, 5xx) → [`Chyba::Server`]; telo, ktoré nie je objekt JSON →
    /// [`Chyba::Odpoved`]. Telo odpovede sa číta najviac 64 kB (malý objekt).
    pub fn nastavenie_servera(&mut self) -> Result<NastavenieServera, Chyba> {
        let mut o = self.posli(&ziadosti::nastavenie(), None, &[])?;
        if !o.uspech() {
            return Err(Chyba::Server(o.problem()));
        }
        rozober_nastavenie_servera(&o.cele(NAJVIAC_BAJTOV_NASTAVENIA)?)
    }

    /// Začne párovanie: kód na obrazovku TV ([`Parovanie::kod`]); vlastník ho potvrdí v telefóne alebo na webe.
    pub fn parovanie_zacni(&mut self, meno_zariadenia: &str) -> Result<Parovanie, Chyba> {
        let platforma = self.platforma.clone();
        let b = self.telo(&ziadosti::parovanie_zacni(meno_zariadenia, &platforma))?;
        rozober_parovanie(&b)
    }

    /// Raz sa opýta na stav párovania. Schválené → tokeny sú už uložené; 410 → [`StavParovania::Prepadol`].
    pub fn parovanie_over(&mut self, kod: &str) -> Result<StavParovania, Chyba> {
        let mut o = self.posli(&ziadosti::parovanie_over(kod), None, &[])?;
        if o.stav() == 410 {
            return Ok(StavParovania::Prepadol);
        }
        if !o.uspech() {
            return Err(Chyba::Server(o.problem()));
        }
        let s = rozober_stav_parovania(&o.cele(self.najviac_bajtov)?)?;
        if let StavParovania::Schvalene(p) = &s {
            // H163 (nález H159 d4): uloženie pod zámkom tokenov – obnova iného klienta ho neprepíše a koniec procesu
            // (KLÍČ: zámok do konca procesu) ho nepreruší v polovici; zámok nejde → uložiť aj tak (schválenie
            // nestratiť – nové tokeny nikto iný nemá)
            let _zamok = self.ulozenie.zamkni().ok();
            // H163 (nález H159 d1): generácia novej dvojice aj podľa úložiska – klient, ktorý kartu nenačítal (chyba
            // karty), nezačne od 1 pod dvojicou iného klienta
            if let Ok(Some(u)) = self.ulozenie.nacitaj() {
                self.generacia = self.generacia.max(u.generacia);
            }
            self.prijmi_tokeny(p.tokeny.clone())?;
        }
        Ok(s)
    }

    /// Čaká na potvrdenie párovania: pred každou otázkou zavolá `spi(interval)` (uspí vlákno; `false` =
    /// zrušené, vráti [`StavParovania::Caka`]). Výpadok siete otázku len odloží; po platnosti kódu
    /// [`StavParovania::Prepadol`].
    pub fn parovanie_cakaj(
        &mut self,
        p: &Parovanie,
        spi: &mut dyn FnMut(Duration) -> bool,
    ) -> Result<StavParovania, Chyba> {
        let limit = p.plati_s.map(Duration::from_secs);
        let mut cakane = Duration::ZERO;
        loop {
            if !spi(p.interval()) {
                return Ok(StavParovania::Caka);
            }
            cakane += p.interval();
            match self.parovanie_over(&p.kod) {
                Ok(StavParovania::Caka) | Err(Chyba::Siet { .. }) => {}
                ine => return ine,
            }
            if limit.is_some_and(|l| cakane >= l) {
                return Ok(StavParovania::Prepadol);
            }
        }
    }

    /// Odhlási zariadenie (`POST /auth/logout`, odpoveď 204) a zabudne tokeny – aj keď server neodpovie.
    pub fn odhlas(&mut self) -> Result<(), Chyba> {
        let r = match self.platne_tokeny() {
            Ok(t) => match self.posli(&ziadosti::odhlasenie(), Some(&t.pristupovy), &[]) {
                Ok(o) if o.uspech() => Ok(()),
                Ok(o) => Err(Chyba::Server(o.problem())),
                Err(e) => Err(e),
            },
            Err(Chyba::Nesparovane | Chyba::Odhlasene(_)) => Ok(()),
            Err(e) => Err(e),
        };
        self.zabudni();
        r
    }

    // --------------------------------------------------------------------------------- rozhranie

    /// Prihlásený používateľ (`GET /me`).
    pub fn ja(&mut self) -> Result<Pouzivatel, Chyba> {
        let b = self.telo(&ziadosti::ja())?;
        rozober_pouzivatela(&rozober_json(&b)?).ok_or_else(|| Chyba::Odpoved("používateľ bez id".into()))
    }

    /// Predvolené jazyky zvuku a titulkov (`GET /me/track-preferences`) ako voľný objekt JSON – podrobný tvar popis
    /// rozhrania neurčuje (**\[H\]**); obrazovka nastavení (C) z neho číta známe kľúče, [`kluce_objektu`] dá do záznamu
    /// len mená kľúčov (nie hodnoty) – tvar sa overí na skúšobnom pripojení vlastníka (žiadosť C, 4. 12. 2026).
    pub fn preferencie_stop(&mut self) -> Result<Json, Chyba> {
        let b = self.telo(&ziadosti::preferencie_stop())?;
        objekt(rozober_json(&b)?)
    }

    /// Uloží predvolené jazyky (`PUT /me/track-preferences`) – objekt v tvare, aký server vrátil, so zmenenými hodnotami.
    pub fn preferencie_stop_uloz(&mut self, telo: &Json) -> Result<(), Chyba> {
        objekt(telo.clone())?;
        self.telo(&ziadosti::preferencie_stop_uloz(telo)).map(drop)
    }

    /// Štýl titulkov (`GET /me/subtitle-style`) ako voľný objekt JSON (**\[H\]** – ako [`Klient::preferencie_stop`]).
    pub fn styl_titulkov(&mut self) -> Result<Json, Chyba> {
        let b = self.telo(&ziadosti::styl_titulkov())?;
        objekt(rozober_json(&b)?)
    }

    /// Uloží štýl titulkov (`PUT /me/subtitle-style`).
    pub fn styl_titulkov_uloz(&mut self, telo: &Json) -> Result<(), Chyba> {
        objekt(telo.clone())?;
        self.telo(&ziadosti::styl_titulkov_uloz(telo)).map(drop)
    }

    /// Uloží profil schopností tohto zariadenia (pri registrácii a pri zmene – napr. iná krabička, meranie siete).
    pub fn schopnosti_uloz(&mut self, s: &Schopnosti) -> Result<(), Chyba> {
        let zariadenie = self
            .zariadenie()?
            .ok_or_else(|| Chyba::Odpoved("server pri párovaní neposlal device_id".into()))?;
        self.telo(&ziadosti::schopnosti_uloz(&zariadenie, s)).map(drop)
    }

    /// Plán prehrávania položky.
    pub fn plan(&mut self, z: &PlanZiadost) -> Result<Plan, Chyba> {
        neprazdne(&z.polozka)?;
        let b = self.telo(&ziadosti::plan(z))?;
        rozober_plan(&b)
    }

    /// Hlásenie priebehu – každých 10 s ([`ziadosti::INTERVAL_PRIEBEHU`]) a pri pauze, posune a konci; vráti
    /// údaje používateľa k položke (pozreté, pozícia …), ak ich server poslal.
    pub fn priebeh(&mut self, p: &Priebeh) -> Result<Option<UdajePouzivatela>, Chyba> {
        neprazdne(&p.polozka)?;
        let b = self.telo(&ziadosti::priebeh(p))?;
        rozober_udaje_po_priebehu(&b)
    }

    /// Domovská obrazovka (riadky, banery, oznamy a súhrny položiek).
    pub fn domov(&mut self) -> Result<Domov, Chyba> {
        let b = self.telo(&ziadosti::domov())?;
        rozober_domov(&b)
    }

    /// **H71:** domov podmienene – s `ETag` z minulej odpovede v poli `If-None-Match` (RFC 9110 13.1.2): `Ok(None)` =
    /// 304, obsah sa nezmenil; inak **surové telo** (rozbor [`rozober_domov`] – volajúci ho zmeria a pri rovnakom
    /// tele vynechá) a nový `ETag`, ak ho server poslal. \[H\] Či server S3 `ETag` posiela, popis rozhrania neurčuje
    /// – bez neho vždy celé telo.
    pub fn domov_podmienene(&mut self, etag: Option<&str>) -> Result<Option<TeloSEtag>, Chyba> {
        let navyse: Vec<(&str, &str)> = etag.map(|e| ("If-None-Match", e)).into_iter().collect();
        let mut o = self.vykonaj(&ziadosti::domov(), &navyse)?;
        if o.stav() == 304 {
            let _ = o.cele(NAJVIAC_BAJTOV_CHYBY);
            return Ok(None);
        }
        if !o.uspech() {
            return Err(Chyba::Server(o.problem()));
        }
        let etag = o.hlavicka.pole("etag").map(str::to_string);
        Ok(Some((o.cele(self.najviac_bajtov)?, etag)))
    }

    /// Rozloženie domova (`GET /me/home-layout`) – poradie a skryté bloky.
    pub fn rozlozenie_domova(&mut self) -> Result<Vec<BlokRozlozenia>, Chyba> {
        let b = self.telo(&ziadosti::rozlozenie_domova())?;
        rozober_rozlozenie(&b)
    }

    /// Uloží rozloženie domova (`PUT /me/home-layout`).
    pub fn rozlozenie_domova_uloz(&mut self, bloky: &[BlokRozlozenia]) -> Result<(), Chyba> {
        self.telo(&ziadosti::rozlozenie_domova_uloz(bloky)).map(drop)
    }

    /// Prepojené služby (`GET /me/integrations`) – skupiny podľa rozšírení servera; mená služieb dáva server.
    pub fn sluzby(&mut self) -> Result<Vec<SkupinaSluzby>, Chyba> {
        let b = self.telo(&ziadosti::sluzby())?;
        rozober_sluzby(&b)
    }

    /// Začne prepojenie účtu služby: kód a adresa pre obrazovku TV (aj ako QR).
    pub fn sluzba_prepoj_zacni(&mut self, skupina: &str) -> Result<KodPrepojenia, Chyba> {
        neprazdne(skupina)?;
        let b = self.telo(&ziadosti::sluzba_prepoj_zacni(skupina))?;
        rozober_kod_prepojenia(&b)
    }

    /// Raz sa opýta na stav prepojenia účtu (`…/account/poll`); stav 410 = kód prepadol.
    pub fn sluzba_prepoj_over(&mut self, skupina: &str) -> Result<PrepojenieUctu, Chyba> {
        neprazdne(skupina)?;
        let mut o = self.vykonaj(&ziadosti::sluzba_prepoj_over(skupina), &[])?;
        if o.stav() == 410 {
            return Ok(PrepojenieUctu { stav: StavPrepojenia::Prepadol, ucet: None, sprava: None });
        }
        if !o.uspech() {
            return Err(Chyba::Server(o.problem()));
        }
        rozober_prepojenie(&o.cele(self.najviac_bajtov)?)
    }

    /// Čaká na prepojenie účtu: pred každou otázkou `spi(interval)` (`false` = zrušené – vráti stav „čaká“);
    /// skončí stavom iným ako „čaká“ (prepojené, zamietnuté, prepadnuté …). Výpadok siete otázku len odloží; po
    /// platnosti kódu „prepadol“.
    pub fn sluzba_prepoj_cakaj(
        &mut self,
        skupina: &str,
        k: &KodPrepojenia,
        spi: &mut dyn FnMut(Duration) -> bool,
    ) -> Result<PrepojenieUctu, Chyba> {
        let caka = || PrepojenieUctu { stav: StavPrepojenia::Caka, ucet: None, sprava: None };
        let limit = k.plati_s.map(Duration::from_secs);
        let mut cakane = Duration::ZERO;
        loop {
            if !spi(k.interval()) {
                return Ok(caka());
            }
            cakane += k.interval();
            match self.sluzba_prepoj_over(skupina) {
                Ok(p) if p.stav != StavPrepojenia::Caka => return Ok(p),
                Ok(_) | Err(Chyba::Siet { .. }) => {}
                Err(e) => return Err(e),
            }
            if limit.is_some_and(|l| cakane >= l) {
                return Ok(PrepojenieUctu { stav: StavPrepojenia::Prepadol, ..caka() });
            }
        }
    }

    /// Stav prepojenia účtu služby (`GET …/account`).
    pub fn sluzba_prepojenie(&mut self, skupina: &str) -> Result<PrepojenieUctu, Chyba> {
        neprazdne(skupina)?;
        let b = self.telo(&ziadosti::sluzba_prepojenie(skupina))?;
        rozober_prepojenie(&b)
    }

    /// Odpojí službu – server zmaže všetky nastavenia používateľa pre skupinu.
    pub fn sluzba_odpoj(&mut self, skupina: &str) -> Result<(), Chyba> {
        neprazdne(skupina)?;
        self.telo(&ziadosti::sluzba_odpoj(skupina)).map(drop)
    }

    /// Uloží nastavenia služby tokenom (`hodnoty` = objekt JSON; prázdny reťazec pri tajomstve ho zmaže, `obnov`
    /// = kľúče na predvolené); vráti skupinu, ak ju server poslal.
    pub fn sluzba_nastav(
        &mut self,
        skupina: &str,
        hodnoty: &Json,
        obnov: &[&str],
    ) -> Result<Option<SkupinaSluzby>, Chyba> {
        neprazdne(skupina)?;
        let b = self.telo(&ziadosti::sluzba_nastav(skupina, hodnoty, obnov))?;
        if b.iter().all(u8::is_ascii_whitespace) { Ok(None) } else { rozober_sluzbu(&b).map(Some) }
    }

    /// Overí nastavenia služby: navrhnuté `(hodnoty, obnov)`, alebo `None` = uložené.
    pub fn sluzba_over(
        &mut self,
        skupina: &str,
        nastavenia: Option<(&Json, &[&str])>,
    ) -> Result<OverenieSluzby, Chyba> {
        neprazdne(skupina)?;
        let b = self.telo(&ziadosti::sluzba_over(skupina, nastavenia))?;
        rozober_overenie_sluzby(&b)
    }

    /// Žánre knižnice (`GET /genres`) – mená tak, ako ich dá server (filter Filmov).
    pub fn zanre(&mut self) -> Result<Vec<String>, Chyba> {
        let b = self.telo(&ziadosti::zanre())?;
        crate::typy::rozober_zanre(&b)
    }

    /// Strana knižnice podľa filtra; ďalšia strana s [`StranaPoloziek::dalsi_kurzor`] vo [`FilterPoloziek::kurzor`].
    pub fn polozky(&mut self, f: &FilterPoloziek) -> Result<StranaPoloziek, Chyba> {
        let b = self.telo(&ziadosti::polozky(f))?;
        let mut s = rozober_stranu(&b)?;
        // H217: krajiny pôvodu od hostiteľa (zberač) pred filtrom krajiny
        if let Some(d) = &self.doplnok {
            s.polozky.iter_mut().for_each(|p| d(p));
        }
        // H121: krajinu pôvodu server filtrovať nevie – strana sa prefiltruje tu (kurzor ostáva serverov)
        if let Some(k) = f.krajina.as_deref() {
            s.polozky.retain(|p| ziadosti::ma_krajinu(p, k));
        }
        // H411: jazyk originálu – tiež len v krabičke
        if let Some(j) = f.jazyk_originalu.as_deref() {
            s.polozky.retain(|p| ziadosti::ma_jazyk_originalu(p, j));
        }
        Ok(s)
    }

    /// Strana zoznamu titulov pre [`crate::ZoznamTitulov`] (aj žánre, ak ich server v zozname pošle).
    pub fn strana_titulov(&mut self, f: &FilterPoloziek) -> Result<crate::tituly::StranaTitulov, Chyba> {
        let b = self.telo(&ziadosti::polozky(f))?;
        crate::tituly::rozober_stranu_titulov(&b)
    }

    /// **H214:** strana knižnice a ku každej položke jej externé označenia zo súhrnu (TMDB, IMDb – ak ich server
    /// v zozname dáva) a polia s označeniami (len mená kľúčov a počty) – párovanie verejných zoznamov.
    pub fn polozky_s_oznaceniami(
        &mut self,
        f: &FilterPoloziek,
    ) -> Result<(StranaPoloziek, Vec<crate::typy::Oznacenia>, crate::typy::PoliaOznaceni), Chyba> {
        let b = self.telo(&ziadosti::polozky(f))?;
        crate::typy::rozober_stranu_s_oznaceniami(&b)
    }

    /// Detail položky (verzie súboru, prúdy, obsadenie).
    pub fn polozka(&mut self, id: &str) -> Result<DetailPolozky, Chyba> {
        neprazdne(id)?;
        let b = self.telo(&ziadosti::polozka(id))?;
        Ok(self.doplnene(rozober_detail(&b)?))
    }

    /// **H217:** detail s doplnkom hostiteľa v súhrne (krajiny pôvodu – štatistika dopozeraných krajín).
    fn doplnene(&self, mut d: DetailPolozky) -> DetailPolozky {
        if let Some(f) = &self.doplnok {
            f(&mut d.suhrn);
        }
        d
    }

    /// Detail a jeho tvar pre denník **bez hodnôt** ([`crate::typy::mena_poli`] – H121: mená všetkých polí
    /// a druhy, predtým pri viac ako 12 poliach len „{32 členov}“) – diagnostika polí, ktoré server posiela (napr.
    /// externé identifikátory pre obľúbené, krajina pôvodu).
    pub fn polozka_s_tvarom(&mut self, id: &str) -> Result<(DetailPolozky, String), Chyba> {
        neprazdne(id)?;
        let b = self.telo(&ziadosti::polozka(id))?;
        let tvar = crate::typy::rozober_json(&b).map(|j| crate::typy::mena_poli(&j)).unwrap_or_default();
        Ok((self.doplnene(rozober_detail(&b)?), tvar))
    }

    /// **H431 K0 (sonda sťahovania, vlákno B 25. 12. 2026):** surové telo `GET /me` ako JSON – sonda z neho dá do
    /// denníka **len mená polí** (či server oznamuje oprávnenie na sťahovanie), nikdy hodnoty.
    pub fn ja_json(&mut self) -> Result<Json, Chyba> {
        let b = self.telo(&ziadosti::ja())?;
        rozober_json(&b)
    }

    /// **H431 K0:** surový detail položky (`GET /items/{id}`) – sonda z neho berie identifikátory a veľkosti verzií
    /// (`versions[]`) a mená polí; do denníka nikdy identifikátor ani názov.
    pub fn polozka_json(&mut self, id: &str) -> Result<Json, Chyba> {
        neprazdne(id)?;
        let b = self.telo(&ziadosti::polozka(id))?;
        rozober_json(&b)
    }

    /// **H431 K0:** plán prehrávania a jeho surový JSON (mená polí plánu – napr. pole oprávnenia vedľa
    /// `download_url`).
    pub fn plan_s_json(&mut self, z: &PlanZiadost) -> Result<(Plan, Json), Chyba> {
        neprazdne(&z.polozka)?;
        let b = self.telo(&ziadosti::plan(z))?;
        Ok((rozober_plan(&b)?, rozober_json(&b)?))
    }

    /// Sezóny seriálu alebo diely sezóny (aj chýbajúce – [`SuhrnPolozky::dostupne`]).
    pub fn deti(&mut self, id: &str) -> Result<Vec<SuhrnPolozky>, Chyba> {
        neprazdne(id)?;
        let b = self.telo(&ziadosti::deti(id))?;
        rozober_deti(&b)
    }

    /// Ako [`Klient::deti`], ale tak, ako odpoveď prišla: uloží sa a rozloží [`crate::typy::rozober_deti`].
    pub fn deti_json(&mut self, id: &str) -> Result<Json, Chyba> {
        neprazdne(id)?;
        let b = self.telo(&ziadosti::deti(id))?;
        rozober_json(&b)
    }

    /// Označí položku ako pozretú (`true`) alebo nepozretú (`POST/DELETE /items/{id}/watched`).
    pub fn pozrete(&mut self, id: &str, pozrete: bool) -> Result<(), Chyba> {
        neprazdne(id)?;
        let o = self.vykonaj(&ziadosti::pozrete(id, pozrete), &[])?;
        if o.uspech() { Ok(()) } else { Err(Chyba::Server(o.problem())) }
    }

    /// H172: požiadavka bez tela odpovede (204) – úspech, inak [`Chyba::Server`]; krátke telo sa dočíta (spojenie
    /// sa vráti do bazéna).
    fn bez_odpovede(&mut self, z: &Ziadost) -> Result<(), Chyba> {
        let mut o = self.vykonaj(z, &[])?;
        if !o.uspech() {
            return Err(Chyba::Server(o.problem()));
        }
        let _ = o.cele(NAJVIAC_BAJTOV_CHYBY);
        Ok(())
    }

    /// **H172:** žánre knižnice s počtom titulov (`GET /genres?kind=…`); `druh` = `movie`, `series`, `None` = oba.
    pub fn zanre_s_poctom(&mut self, druh: Option<&str>) -> Result<Vec<ZanerKniznice>, Chyba> {
        let b = self.telo(&ziadosti::zanre_druhu(druh))?;
        crate::typy::rozober_zanre_s_poctom(&b)
    }

    /// **H172:** titul do obľúbených (`zapnut`) alebo z nich (`PUT/DELETE /items/{id}/favorite`, 204).
    pub fn oblubene(&mut self, id: &str, zapnut: bool) -> Result<(), Chyba> {
        neprazdne(id)?;
        self.bez_odpovede(&ziadosti::oblubene(id, zapnut))
    }

    /// **H172:** titul do zoznamu „chcem vidieť“ (`zapnut`) alebo z neho (`PUT/DELETE /items/{id}/watchlist`, 204).
    pub fn chcem_vidiet(&mut self, id: &str, zapnut: bool) -> Result<(), Chyba> {
        neprazdne(id)?;
        self.bez_odpovede(&ziadosti::chcem_vidiet(id, zapnut))
    }

    /// **H172:** zoznamy používateľa na serveri (`GET /me/lists`): obľúbené, chcem vidieť (server ich vytvorí sám),
    /// vlastné a zdieľané od iných.
    pub fn zoznamy(&mut self) -> Result<Vec<ZoznamServera>, Chyba> {
        let b = self.telo(&ziadosti::zoznamy())?;
        crate::typy::rozober_zoznamy(&b)
    }

    /// **H172:** zoznam a všetky jeho tituly v poradí (`GET /lists/{id}`).
    pub fn zoznam(&mut self, id: &str) -> Result<TitulyZoznamu, Chyba> {
        neprazdne(id)?;
        let b = self.telo(&ziadosti::zoznam(id))?;
        crate::typy::rozober_tituly_zoznamu(&b)
    }

    /// **H212:** zoznam s titulmi a ku každému titulu jeho externé označenia (TMDB, IMDb) zo súhrnu a polia
    /// s označeniami, ktoré server poslal (len mená kľúčov a počty) – verejné zoznamy odporúčaní.
    pub fn zoznam_s_oznaceniami(
        &mut self,
        id: &str,
    ) -> Result<(TitulyZoznamu, Vec<crate::typy::Oznacenia>, crate::typy::PoliaOznaceni), Chyba> {
        neprazdne(id)?;
        let b = self.telo(&ziadosti::zoznam(id))?;
        crate::typy::rozober_tituly_zoznamu_s_oznaceniami(&b)
    }

    /// **H212:** externé označenia položky z detailu (`GET /items/{id}`): súhrn, označenia a polia s označeniami.
    pub fn oznacenia_polozky(
        &mut self,
        id: &str,
    ) -> Result<(SuhrnPolozky, crate::typy::Oznacenia, crate::typy::PoliaOznaceni), Chyba> {
        neprazdne(id)?;
        let b = self.telo(&ziadosti::polozka(id))?;
        crate::typy::rozober_oznacenia_detailu(&b)
    }

    /// **H172:** nový vlastný zoznam (`POST /me/lists` → 201); prázdne meno sa neposiela. Neopakuje sa po chybe siete
    /// (nie je idempotentný – opakovanie by mohlo vytvoriť dva zoznamy).
    pub fn zoznam_novy(
        &mut self,
        meno: &str,
        popis: Option<&str>,
        viditelnost: Option<&ViditelnostZoznamu>,
    ) -> Result<ZoznamServera, Chyba> {
        let meno = meno.trim();
        neprazdne(meno)?;
        let z = ziadosti::zoznam_novy(
            meno,
            popis.filter(|p| !p.trim().is_empty()),
            viditelnost.map(|v| v.text()),
        );
        let b = self.telo(&z)?;
        crate::typy::rozober_novy_zoznam(&b)
    }

    /// **H172:** zmena mena, popisu alebo viditeľnosti zoznamu (`PATCH /lists/{id}`); meno sa oreže a prázdne sa
    /// nepošle (ako pri novom zozname). Vráti zoznam po zmene; server bez tela (204) → `Ok(None)` – zmena prešla,
    /// volajúci si zoznam upraví sám alebo načíta znova (nález H177 d6; server dnes vracia 200 so zoznamom).
    pub fn zoznam_uprav(
        &mut self,
        id: &str,
        meno: Option<&str>,
        popis: Option<&str>,
        viditelnost: Option<&ViditelnostZoznamu>,
    ) -> Result<Option<ZoznamServera>, Chyba> {
        neprazdne(id)?;
        let meno = meno.map(str::trim);
        if let Some(m) = meno {
            neprazdne(m)?;
        }
        let z = ziadosti::zoznam_uprav(id, meno, popis, viditelnost.map(|v| v.text()));
        let mut o = self.vykonaj(&z, &[])?;
        if !o.uspech() {
            return Err(Chyba::Server(o.problem()));
        }
        let b = o.cele(self.najviac_bajtov)?;
        if o.stav() == 204 || b.iter().all(u8::is_ascii_whitespace) {
            return Ok(None);
        }
        crate::typy::rozober_novy_zoznam(&b).map(Some)
    }

    /// **H172:** zmaže vlastný zoznam (`DELETE /lists/{id}`, 204); obľúbené a chcem vidieť server nezmaže (chyba).
    pub fn zoznam_zmaz(&mut self, id: &str) -> Result<(), Chyba> {
        neprazdne(id)?;
        self.bez_odpovede(&ziadosti::zoznam_zmaz(id))
    }

    /// **H172:** titul do zoznamu (`pridat`) alebo zo zoznamu (`PUT/DELETE /lists/{id}/items/{polozka}`, 204).
    pub fn zoznam_polozka(&mut self, zoznam: &str, polozka: &str, pridat: bool) -> Result<(), Chyba> {
        neprazdne(zoznam)?;
        neprazdne(polozka)?;
        self.bez_odpovede(&ziadosti::zoznam_polozka(zoznam, polozka, pridat))
    }

    /// **H172:** nové poradie titulov vlastného zoznamu (`PUT /lists/{id}/order`, 204).
    pub fn zoznam_poradie(&mut self, zoznam: &str, polozky: &[&str]) -> Result<(), Chyba> {
        neprazdne(zoznam)?;
        if polozky.is_empty() || polozky.iter().any(|p| p.is_empty()) {
            return Err(Chyba::Adresa("prázdne poradie zoznamu".into()));
        }
        self.bez_odpovede(&ziadosti::zoznam_poradie(zoznam, polozky))
    }

    /// **H172:** jeden krok zberu kandidátov náhodného výberu ([`crate::kandidati::ZberKandidatov`]) – ďalšia strana
    /// servera (nálezy H177 D1, D2, d2):
    /// - `Ok(Strana)` – strana prišla; `Ok(Hotovo)` – zber je hotový, nič sa neposlalo;
    /// - `Ok(Vyradena)` – kombinácia vyradená, ostatné pokračujú: trvalá chyba 4xx (napr. 400 – neplatný parameter)
    ///   hneď, opakovaná chyba tej istej kombinácie (5xx okrem 503, 404, 410, nečitateľná odpoveď) po
    ///   [`crate::kandidati::NAJVIAC_CHYB_KOMBINACIE`] pokusoch;
    /// - `Err` – dočasná chyba, skúsiť neskôr: preťaženie (429, 503 – počkať [`Chyba::opakovat_po`]), 408, sieť,
    ///   tokeny (401, odhlásené, úložisko) – stav zberu sa nemení; pri opakovanej chybe kombinácie (ešte pod stropom)
    ///   sa chyba započíta a ďalší krok skúsi najprv iné kombinácie.
    pub fn zber_krok(
        &mut self,
        z: &mut crate::kandidati::ZberKandidatov,
    ) -> Result<crate::kandidati::KrokZberu, Chyba> {
        self.zber_krok_strana(z, crate::kandidati::STRANA_KANDIDATOV)
    }

    /// **H181 D1:** ako [`Self::zber_krok`], ale strana najviac `limit` titulov (zber na pozadí – kratšia požiadavka,
    /// príkaz používateľa nečaká dlho).
    pub fn zber_krok_strana(
        &mut self,
        z: &mut crate::kandidati::ZberKandidatov,
        limit: u32,
    ) -> Result<crate::kandidati::KrokZberu, Chyba> {
        use crate::kandidati::KrokZberu;
        let Some(f) = z.dalsia_ziadost_strana(limit) else { return Ok(KrokZberu::Hotovo) };
        let e = match self.polozky(&f) {
            Ok(s) => {
                z.prijmi(&f, s);
                return Ok(KrokZberu::Strana);
            }
            Err(e) => e,
        };
        let stav = e.stav();
        let kombinacie = match (&e, stav) {
            // 401 a tokeny rieši klient a volajúci; preťaženie a sieť sú spoločné, nie chyba kombinácie
            (Chyba::Server(_), Some(401 | 408 | 429 | 503)) => None,
            (Chyba::Server(_), Some(404 | 410)) => Some(false),
            (Chyba::Server(_), Some(s)) if (400..500).contains(&s) => Some(true),
            (Chyba::Server(_), Some(_)) | (Chyba::Odpoved(_), _) => Some(false),
            _ => None,
        };
        match kombinacie {
            Some(true) => {
                z.vynechaj(&f);
                Ok(KrokZberu::Vyradena { stav })
            }
            Some(false) if z.zlyhalo(&f) => Ok(KrokZberu::Vyradena { stav }),
            _ => Err(e),
        }
    }

    /// Ukončí reláciu HLS z plánu ([`Plan::relacia`]); už ukončená (404) nie je chyba.
    pub fn hls_koniec(&mut self, relacia: &str) -> Result<(), Chyba> {
        neprazdne(relacia)?;
        let o = self.vykonaj(&ziadosti::hls_koniec(relacia), &[])?;
        if o.uspech() || o.stav() == 404 { Ok(()) } else { Err(Chyba::Server(o.problem())) }
    }

    /// Prúd udalostí servera; `posledne_id` = [`PrudUdalosti::posledne_id`] z predošlého spojenia
    /// (`Last-Event-ID`).
    pub fn udalosti(&mut self, posledne_id: Option<&str>) -> Result<PrudUdalosti, Chyba> {
        let navyse: Vec<(&str, &str)> =
            posledne_id.filter(|i| !i.is_empty()).map(|i| ("Last-Event-ID", i)).into_iter().collect();
        let o = self.vykonaj(&ziadosti::udalosti(), &navyse)?;
        if !o.uspech() {
            return Err(Chyba::Server(o.problem()));
        }
        let typ = o.hlavicka.pole("content-type").unwrap_or("");
        if !typ.split(';').next().unwrap_or("").trim().eq_ignore_ascii_case(ziadosti::PRUD_UDALOSTI) {
            return Err(Chyba::Odpoved(format!("prúd udalostí má typ „{typ}“")));
        }
        Ok(PrudUdalosti {
            telo: o.telo,
            citac: CitacUdalosti::novy(),
            hotove: VecDeque::new(),
            koniec: false,
        })
    }

    /// Otvorí podpísanú adresu média (priamy prúd, zoznam a úseky HLS, obrázok, titulky) – bez prístupového
    /// tokenu (podpis je v adrese). `rozsah` = bajty od–do (vrátane; `None` do konca) v poli `Range`
    /// (RFC 9110 14.2); `Metoda::Head` = len dĺžka a typ. Chybový stav → [`Chyba::Server`].
    pub fn otvor(
        &mut self,
        url: &Url,
        metoda: Metoda,
        rozsah: Option<(u64, Option<u64>)>,
    ) -> Result<Odpoved, Chyba> {
        let r = rozsah.map(|(od, po)| match po {
            Some(po) => format!("bytes={od}-{po}"),
            None => format!("bytes={od}-"),
        });
        let mut polia: Vec<(&str, &str)> = Vec::new();
        if let Some(r) = &r {
            polia.push(("Range", r));
        }
        let o = self.prenos.posli(metoda, url, &polia, None)?;
        if o.uspech() { Ok(o) } else { Err(Chyba::Server(o.problem())) }
    }

    /// **H93:** overí, ktoré zmenšené obrázky (`?w=`) server dá ([`crate::obrazky`]) – na obrázku `odkaz` pre
    /// kartu širokú `potrebna` bodov; `polia` = polia hlavičky ako pri bežnom sťahovaní (napr. `Accept`):
    /// 1. šírka nahor na [`crate::obrazky::KROK_SIRKY`] – ide → [`SirkyServera::Lubovolne`],
    /// 2. odpoveď 422 alebo 400 → raz najbližšia povolená šírka z tela odpovede, inak zo štandardných – ide →
    ///    [`SirkyServera::Povolene`],
    /// 3. inak (jednoznačné 4xx) originál – ide → [`SirkyServera::Nejdu`].
    ///
    /// Dočasná chyba (sieť, 5xx, 404, 408, 410, 429) → [`SirkyServera::Nezname`] (nerozhodnuté). Najviac tri
    /// požiadavky; telá úspešných odpovedí sa dočítajú (spojenie ostane v bazéne).
    pub fn over_sirky(&mut self, odkaz: &str, potrebna: usize, polia: &[(&str, &str)]) -> OverenieSiriek {
        let mut v = OverenieSiriek::default();
        let jednoznacne = |s: u16| (400..500).contains(&s) && !matches!(s, 404 | 408 | 410 | 429);
        let w1 = SirkyServera::Lubovolne.sirka(potrebna);
        let s1 = self.skus_obrazok(odkaz, w1, polia, &mut v);
        if (200..300).contains(&s1) {
            v.sirky = SirkyServera::Lubovolne;
            return v;
        }
        if matches!(s1, 400 | 422) {
            let mut z = v.chyba.as_ref().map(|(s, b)| povolene_sirky(b, *s, w1)).unwrap_or_default();
            if z.is_empty() {
                z = STANDARDNE_SIRKY.into_iter().filter(|&w| Some(w) != w1).collect();
            }
            let s2 = self.skus_obrazok(odkaz, sirka_na_skusku(&z, potrebna), polia, &mut v);
            if (200..300).contains(&s2) {
                v.sirky = SirkyServera::Povolene(z);
                return v;
            }
            if !jednoznacne(s2) {
                return v;
            }
        } else if !jednoznacne(s1) {
            return v;
        }
        // zmenšené nejdú – rozhodne až originál (inak môže byť chyba v adrese či podpise, nie v šírke)
        if (200..300).contains(&self.skus_obrazok(odkaz, None, polia, &mut v)) {
            v.sirky = SirkyServera::Nejdu;
        }
        v
    }

    /// **H147 – obrázok cez náhľad so zálohou:** podpísaný obrázok `odkaz` ako náhľad šírky `w` (`&w=` za podpis);
    /// keď server náhľad odmietne kódom **403** (podpis kryje aj `w` **\[H\]**), **422 alebo 400** (šírka nie je
    /// povolená), skúsi sa raz **originál** (bez `w`). Bez `w` rovno originál. Výsledok: bajty, šírka, ktorá naozaj
    /// prišla (`None` = originál), a kód odmietnutého náhľadu (do záznamu – adresa nikdy). Iné chyby (sieť, 404,
    /// 5xx) sa vrátia hneď – originál by dopadol rovnako.
    pub fn obrazok(
        &mut self,
        odkaz: &str,
        w: Option<u32>,
        polia: &[(&str, &str)],
        najviac: usize,
    ) -> Result<ObrazokZoServera, Chyba> {
        let mut odmietnuty = None;
        if w.is_some() {
            let u = self.adresa_obrazka(odkaz, w)?;
            let mut o = self.prenos.posli(Metoda::Get, &u, polia, None)?;
            if o.uspech() {
                return Ok(ObrazokZoServera { bajty: o.cele(najviac)?, sirka: w, odmietnuty: None });
            }
            let stav = o.stav();
            if !matches!(stav, 400 | 403 | 422) {
                return Err(Chyba::Server(o.problem()));
            }
            // krátke telo chyby dočítať – spojenie sa vráti do bazéna
            let _ = o.cele(NAJVIAC_BAJTOV_CHYBY_OBRAZKA);
            odmietnuty = Some(stav);
        }
        let u = self.adresa_obrazka(odkaz, None)?;
        let mut o = self.prenos.posli(Metoda::Get, &u, polia, None)?;
        if !o.uspech() {
            return Err(Chyba::Server(o.problem()));
        }
        Ok(ObrazokZoServera { bajty: o.cele(najviac)?, sirka: None, odmietnuty })
    }

    /// H93: jedna skúšobná požiadavka [`Klient::over_sirky`] – stav HTTP (0 = bez odpovede); úspech: obrázok,
    /// prvá chyba 4xx: telo (najviac 8 kB).
    fn skus_obrazok(
        &mut self,
        odkaz: &str,
        w: Option<u32>,
        polia: &[(&str, &str)],
        v: &mut OverenieSiriek,
    ) -> u16 {
        let stav =
            match self.adresa_obrazka(odkaz, w).and_then(|u| self.prenos.posli(Metoda::Get, &u, polia, None))
            {
                Ok(mut o) => {
                    let stav = o.stav();
                    if o.uspech() {
                        match o.cele(NAJVIAC_BAJTOV_OBRAZKA) {
                            Ok(b) => v.obrazok = Some((w, b)),
                            Err(_) => {
                                v.pokusy.push((w, 0));
                                return 0;
                            }
                        }
                    } else {
                        let b = o.cele(NAJVIAC_BAJTOV_CHYBY_OBRAZKA).unwrap_or_default();
                        if (400..500).contains(&stav) && v.chyba.is_none() {
                            v.chyba = Some((stav, b));
                        }
                    }
                    stav
                }
                Err(_) => 0,
            };
        v.pokusy.push((w, stav));
        stav
    }
}

/// H147: najväčšie telo odpovede `GET /setup` (malý objekt).
const NAJVIAC_BAJTOV_NASTAVENIA: usize = 64 << 10;

/// H93: najväčší obrázok pri [`Klient::over_sirky`] (originál plagátu má stovky kB až jednotky MB).
const NAJVIAC_BAJTOV_OBRAZKA: usize = 8 << 20;
/// H93: najväčšie čítané telo chybovej odpovede obrázka.
const NAJVIAC_BAJTOV_CHYBY_OBRAZKA: usize = 8 << 10;

/// **H147:** obrázok zo servera ([`Klient::obrazok`]) – bez adresy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObrazokZoServera {
    pub bajty: Vec<u8>,
    /// šírka náhľadu, ktorá prišla; `None` = originál
    pub sirka: Option<u32>,
    /// náhľad server odmietol týmto kódom (403, 422, 400) a prišiel originál
    pub odmietnuty: Option<u16>,
}

/// **H93:** výsledok [`Klient::over_sirky`] – bez adries (do záznamu len šírky, stavy a bezpečný opis tela).
#[derive(Debug, Default)]
pub struct OverenieSiriek {
    /// nový stav; [`SirkyServera::Nezname`] = nerozhodnuté (dočasná chyba – overí sa nabudúce)
    pub sirky: SirkyServera,
    /// pokusy v poradí: šírka (`None` = originál) a stav HTTP (0 = bez odpovede)
    pub pokusy: Vec<(Option<u32>, u16)>,
    /// prvá chybová odpoveď 4xx: stav a telo (najviac 8 kB) – volajúci z neho do záznamu len bezpečný opis
    pub chyba: Option<(u16, Vec<u8>)>,
    /// posledný stiahnutý obrázok: šírka (`None` = originál) a bajty
    pub obrazok: Option<(Option<u32>, Vec<u8>)>,
}

impl OverenieSiriek {
    /// Pokusy do záznamu: `w 280 → 422, w 300 → 200, originál → 200`.
    pub fn text_pokusov(&self) -> String {
        self.pokusy
            .iter()
            .map(|(w, s)| {
                let w = w.map_or("originál".to_string(), |w| format!("w {w}"));
                if *s == 0 { format!("{w} → bez odpovede") } else { format!("{w} → {s}") }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn neprazdne(id: &str) -> Result<(), Chyba> {
    if id.is_empty() { Err(Chyba::Adresa("prázdny identifikátor".into())) } else { Ok(()) }
}

/// Odpoveď musí byť objekt JSON (inak chyba odpovede).
fn objekt(j: Json) -> Result<Json, Chyba> {
    match j {
        Json::Objekt(_) => Ok(j),
        _ => Err(Chyba::Odpoved("čakal sa objekt JSON".into())),
    }
}

/// Mená kľúčov objektu JSON (vnorené ako `a.b`) – do záznamu tvar odpovede bez hodnôt (žiadosť C, 4. 12. 2026).
pub fn kluce_objektu(j: &Json) -> Vec<String> {
    fn pridaj(j: &Json, predpona: &str, v: &mut Vec<String>) {
        if let Json::Objekt(o) = j {
            for (k, h) in o {
                let meno = if predpona.is_empty() { k.clone() } else { format!("{predpona}.{k}") };
                if matches!(h, Json::Objekt(_)) {
                    pridaj(h, &meno, v);
                } else {
                    v.push(meno);
                }
            }
        }
    }
    let mut v = Vec::new();
    pridaj(j, "", &mut v);
    v
}

#[cfg(test)]
mod skusky {
    /// Žiadosť C (4. 12. 2026): tvar voľných objektov (track-preferences, subtitle-style) do záznamu len ako mená
    /// kľúčov; odpoveď, ktorá nie je objekt, je chyba.
    #[test]
    fn kluce_volneho_objektu_bez_hodnot() {
        let j = rozober_json(br#"{"audio":{"language":"slk","fallback":"eng"},"subtitles":"off","x":1}"#)
            .unwrap();
        assert_eq!(kluce_objektu(&j), ["audio.language", "audio.fallback", "subtitles", "x"]);
        assert!(objekt(j).is_ok());
        assert!(objekt(rozober_json(b"[1,2]").unwrap()).is_err());
        let z = crate::ziadosti::preferencie_stop_uloz(&rozober_json(br#"{"a":"b"}"#).unwrap());
        assert_eq!(
            (z.metoda, z.cesta.as_str(), z.telo.as_deref()),
            (Metoda::Put, "/me/track-preferences", Some(r#"{"a":"b"}"#))
        );
    }

    use super::*;
    use crate::tokeny::PametTokenov;

    struct Nic;
    impl Prenos for Nic {
        fn posli(
            &mut self,
            _: Metoda,
            _: &Url,
            _: &[(&str, &str)],
            _: Option<&[u8]>,
        ) -> Result<Odpoved, Chyba> {
            Err(Chyba::Odpoved("bez siete".into()))
        }
    }

    #[test]
    fn zaklad_po_presmerovani_health() {
        let z = |a: &str, l: &str| zaklad_po_presmerovani(a, l);
        assert_eq!(
            z("http://10.0.0.5:8096", "https://kniznica.example/health").as_deref(),
            Some("https://kniznica.example")
        );
        assert_eq!(
            z("https://kniznica.example/s3", "/s3/health").as_deref(),
            Some("https://kniznica.example/s3")
        );
        assert_eq!(
            z("https://kniznica.example/s3/", "health").as_deref(),
            Some("https://kniznica.example/s3")
        );
        assert_eq!(z("https://kniznica.example", "http://kniznica.example/health"), None, "https → http nie");
        assert_eq!(z("https://kniznica.example", "/login?next=/health"), None, "inam než /health nie");
        assert_eq!(z("http://[fd00::5]:8096", "/health").as_deref(), Some("http://[fd00::5]:8096"));
    }

    fn klient(zaklad: &str) -> Klient {
        Klient::novy(zaklad, Box::new(Nic), Box::new(PametTokenov::default())).unwrap()
    }

    #[test]
    fn adresy_z_odpovedi() {
        let k = klient("https://media.priklad.sk:8443/");
        assert_eq!(
            k.adresa("/api/v1/stream/x?uid=u&exp=9&sig=s").unwrap().to_string(),
            "https://media.priklad.sk:8443/api/v1/stream/x?uid=u&exp=9&sig=s"
        );
        assert_eq!(k.adresa("hls/s1/master.m3u8").unwrap().cesta, "/api/v1/hls/s1/master.m3u8");
        assert!(matches!(k.adresa("http://iny/x"), Err(Chyba::Adresa(_))), "nikdy z https na http");
        let o = k.adresa_obrazka("/api/v1/images/p1?w=10&uid=u&sig=s", Some(320)).unwrap();
        assert_eq!(o.cesta, "/api/v1/images/p1?uid=u&sig=s&w=320");
        assert_eq!(
            k.adresa_obrazka("/api/v1/images/p1", Some(160)).unwrap().cesta,
            "/api/v1/images/p1?w=160"
        );
        assert_eq!(
            k.adresa_titulkov("/api/v1/subtitles/a.vtt?sig=1", Some(-250)).unwrap().cesta,
            "/api/v1/subtitles/a.vtt?sig=1&offset_ms=-250"
        );
        // server za sprostredkovateľom s cestou
        let k = klient("http://10.0.0.5:8080/s3");
        assert_eq!(k.url_rozhrania(&ziadosti::domov()).unwrap().cesta, "/s3/api/v1/home");
        assert_eq!(
            k.url_rozhrania(&ziadosti::zdravie()).unwrap().cesta,
            "/s3/health",
            "stav v koreni servera"
        );
        assert_eq!(k.adresa("stream/x?sig=1").unwrap().cesta, "/s3/api/v1/stream/x?sig=1");
        assert!(Klient::novy("ftp://x", Box::new(Nic), Box::new(PametTokenov::default())).is_err());
        assert!(Klient::novy("http://x/?a=1", Box::new(Nic), Box::new(PametTokenov::default())).is_err());
        assert!(!format!("{k:?}").contains("10.0.0.5"), "adresa servera nejde do záznamu");
    }

    #[test]
    fn rozsahy() {
        assert_eq!(
            rozober_rozsah("bytes 0-99/1000"),
            Some(RozsahObsahu { od: 0, po: 99, celkom: Some(1000) })
        );
        assert_eq!(rozober_rozsah("bytes 100-199/*").unwrap().celkom, None);
        for zly in
            ["bytes */1000", "bytes 5-4/10", "bytes 0-10/10", "items 0-1/2", "bytes 0-x/2", "bytes -1-2/3"]
        {
            assert_eq!(rozober_rozsah(zly), None, "{zly}");
        }
    }

    /// base64url bez výplne (RFC 4648 5) – len pre skúšku.
    fn b64url(d: &[u8]) -> String {
        const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let mut s = String::new();
        for k in d.chunks(3) {
            let x = k.iter().enumerate().fold(0u32, |x, (i, &b)| x | (b as u32) << (16 - 8 * i));
            for i in 0..=k.len() {
                s.push(A[(x >> (18 - 6 * i) & 63) as usize] as char);
            }
        }
        s
    }

    fn jwt(telo: &str) -> String {
        format!("{}.{}.podpis", b64url(br#"{"alg":"HS256","typ":"JWT"}"#), b64url(telo.as_bytes()))
    }

    /// H93: `exp` a `iat` z tela JWT bez overenia podpisu; nepriehľadný alebo poškodený token → `None`.
    #[test]
    fn casy_z_jwt() {
        assert_eq!(
            casy_jwt(&jwt(r#"{"sub":"u1","iat":1800000000,"exp":1800000900}"#)),
            Some((Some(1800000900), Some(1800000000)))
        );
        assert_eq!(casy_jwt(&jwt(r#"{"exp":1800000900.5}"#)), Some((Some(1800000900), None)));
        assert_eq!(casy_jwt(&jwt(r#"{"sub":"u1"}"#)), Some((None, None)));
        for zly in ["A1", "a.b", "a.b.c.d", "a..c", "a.+/+/.c", "a.!!!!.c", &jwt("[1]"), &jwt("nie json")] {
            assert_eq!(casy_jwt(zly), None, "{zly}");
        }
        // výplň `=` sa toleruje
        let t = jwt(r#"{"exp":1800000900}"#);
        let (h, z) = t.split_once('.').unwrap();
        let (telo, podpis) = z.split_once('.').unwrap();
        let mut s_vyplnou = telo.to_string();
        while s_vyplnou.len() % 4 != 0 {
            s_vyplnou.push('=');
        }
        assert_eq!(casy_jwt(&format!("{h}.{s_vyplnou}.{podpis}")), Some((Some(1800000900), None)));
    }

    /// H460: odtlačok účtu z JWT (`sub` a `role`); bez `sub` alebo nepriehľadný token → `None`.
    #[test]
    fn ucet_z_jwt() {
        assert_eq!(ucet_jwt(&jwt(r#"{"sub":"u1","did":"d1","role":"user"}"#)).as_deref(), Some("u1|user"));
        assert_eq!(
            ucet_jwt(&jwt(r#"{"sub":"u1","did":"d2"}"#)).as_deref(),
            Some("u1|"),
            "iné zariadenie – ten istý"
        );
        assert_eq!(ucet_jwt(&jwt(r#"{"did":"d1"}"#)), None);
        assert_eq!(ucet_jwt("nepriehladny"), None);
    }

    /// H93: platnosť – token prijatý v tomto behu podľa monotónnych hodín, z úložiska podľa `exp` a hodín.
    #[test]
    fn platnost_a_rezerva() {
        let s = Duration::from_secs;
        let t =
            |pristupovy: String, plati_s: Option<u64>| Tokeny { pristupovy, plati_s, ..Tokeny::default() };
        let j = jwt(r#"{"iat":1800000000,"exp":1800000900}"#);
        // prijatý pred 850 s, expires_in 900 → ostáva 50 s (< 60 s) → obnoviť
        let p = platnost_tokenu(&t(j.clone(), Some(900)), Some((s(850), None)), None).unwrap();
        assert_eq!(p, (s(50), Some(s(900))));
        assert!(obnovit_vopred(p.0, p.1));
        // prijatý pred 100 s → nie
        let p = platnost_tokenu(&t(j.clone(), Some(900)), Some((s(100), None)), None).unwrap();
        assert!(!obnovit_vopred(p.0, p.1));
        // bez expires_in: exp − iat
        assert_eq!(
            platnost_tokenu(&t(j.clone(), None), Some((s(10), None)), None),
            Some((s(890), Some(s(900))))
        );
        // bez expires_in aj iat: exp − hodiny pri prijatí (zlé hodiny pri prijatí → nevie sa)
        let len_exp = jwt(r#"{"exp":1800000900}"#);
        assert_eq!(
            platnost_tokenu(&t(len_exp.clone(), None), Some((s(100), Some(1_800_000_300))), None),
            Some((s(500), Some(s(600))))
        );
        assert_eq!(platnost_tokenu(&t(len_exp.clone(), None), Some((s(1), Some(1_800_001_000))), None), None);
        assert_eq!(platnost_tokenu(&t(len_exp.clone(), None), Some((s(1), Some(1000))), None), None);
        // z úložiska: exp voči hodinám; po platnosti → 0; hodiny nenastavené → nevie sa
        assert_eq!(
            platnost_tokenu(&t(j.clone(), Some(900)), None, Some(1_800_000_500)),
            Some((s(400), Some(s(900))))
        );
        assert_eq!(platnost_tokenu(&t(j.clone(), Some(900)), None, Some(1_900_000_000)).unwrap().0, s(0));
        assert_eq!(platnost_tokenu(&t(j.clone(), Some(900)), None, Some(86_400)), None);
        assert_eq!(platnost_tokenu(&t(j, Some(900)), None, None), None);
        // nepriehľadný token z úložiska – nevie sa (súčasné správanie: obnova až po 401)
        assert_eq!(platnost_tokenu(&t("A0".into(), Some(900)), None, Some(1_800_000_500)), None);
        // nepriehľadný, ale prijatý teraz s expires_in – monotónne hodiny stačia
        assert_eq!(
            platnost_tokenu(&t("A0".into(), Some(900)), Some((s(0), None)), None),
            Some((s(900), Some(s(900))))
        );
        // H117: rezerva 20 % celej platnosti (obnova pri 80 %), bez nej 60 s
        assert!(obnovit_vopred(s(180), Some(s(900))) && !obnovit_vopred(s(181), Some(s(900))));
        assert!(obnovit_vopred(s(8), Some(s(40))) && !obnovit_vopred(s(9), Some(s(40))));
        assert!(obnovit_vopred(s(720), Some(s(3600))) && !obnovit_vopred(s(721), Some(s(3600))));
        assert!(obnovit_vopred(s(0), None) && obnovit_vopred(s(60), None) && !obnovit_vopred(s(61), None));
        assert_eq!(rezerva_obnovy(Some(s(900))), s(180));
    }

    #[test]
    fn bez_tokenov() {
        let mut k = klient("http://h");
        assert!(matches!(k.domov(), Err(Chyba::Nesparovane)));
        assert!(!k.sparovane().unwrap());
        assert!(matches!(k.polozka(""), Err(Chyba::Adresa(_))));
    }
}
