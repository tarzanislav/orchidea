//! Požiadavky rozhrania služby sledovania pozretého – **čisté**: z údajov vznikne metóda, cesta s otázkou a telo
//! JSON, nič sa neposiela. Odoslanie, token a šetrné opakovanie robí [`crate::Klient`].
//!
//! Cesty sú za predponou rozhrania ([`crate::PREDPONA`], `/api/v1`) – okrem stavu služby (`/health`), ktorý je
//! v koreni ([`Ziadost::koren`]). Identifikátory v ceste sa kódujú podľa RFC 3986 (§2.1) a `.`/`..` nikdy
//! neskočia v ceste. Stránkovanie `limit` sa obmedzí na strop koncového bodu ([`Strop`]) už v klientovi.

use orchidea_media::json::Json;
use orchidea_media::odkaz::zakoduj;
use orchidea_siet::http::Metoda;

use crate::typy::{Akcia, Ciel, DruhMedia, Hodnotenie, Identifikatory, Viditelnost, postup_json};

/// Typ tela požiadavky a odpovede rozhrania.
pub const JSON: &str = "application/json";
/// Pole `Accept` – JSON aj popis chyby podľa RFC 9457.
pub const PRIJIMA_JSON: &str = "application/json, application/problem+json";

/// Smie klient požiadavku po chybe siete zopakovať sám?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opakovanie {
    /// čítanie alebo idempotentná zmena (GET, PUT, DELETE) – raz zopakovať aj po odoslaní
    Bezpecne,
    /// prehrávanie (scrobble) – rovnaké telo len vtedy, keď spojenie zlyhalo **pred** odoslaním
    PredOdoslanim,
    /// neidempotentná zmena (POST, PATCH) – po chybe siete nikdy samo
    Nikdy,
}

/// Jedna požiadavka na rozhranie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ziadost {
    pub metoda: Metoda,
    /// cesta za predponou rozhrania (začína „/“), aj s otázkou
    pub cesta: String,
    /// cesta je od koreňa služby, bez predpony a bez tokenu (`/health`)
    pub koren: bool,
    /// telo JSON
    pub telo: Option<String>,
    /// opakovanie po chybe siete (429 sa opakuje vždy – služba požiadavku nespracovala)
    pub opakovanie: Opakovanie,
}

impl Ziadost {
    fn nova(metoda: Metoda, cesta: String, telo: Option<Json>) -> Ziadost {
        let opakovanie = match metoda {
            Metoda::Get | Metoda::Head | Metoda::Put | Metoda::Delete => Opakovanie::Bezpecne,
            Metoda::Post | Metoda::Patch => Opakovanie::Nikdy,
        };
        Ziadost { metoda, cesta, koren: false, telo: telo.map(|t| t.zapis()), opakovanie }
    }

    fn get(cesta: String) -> Ziadost {
        Ziadost::nova(Metoda::Get, cesta, None)
    }
}

/// Úsek cesty z identifikátora: kódovanie RFC 3986 a „.“, „..“ ako `%2E` (nikdy nie skok v ceste, §5.2.4).
pub fn usek(id: &str) -> String {
    match zakoduj(id).as_str() {
        "." => "%2E".into(),
        ".." => "%2E%2E".into(),
        z => z.to_string(),
    }
}

/// Cesta s otázkou; prázdne hodnoty sa vynechajú.
fn s_otazkou(cesta: &str, parametre: &[(&str, Option<String>)]) -> String {
    let casti: Vec<String> = parametre
        .iter()
        .filter_map(|(k, v)| Some(format!("{k}={}", zakoduj(v.as_deref().filter(|v| !v.is_empty())?))))
        .collect();
    if casti.is_empty() { cesta.to_string() } else { format!("{cesta}?{}", casti.join("&")) }
}

/// Objekt JSON z polí cieľa a ďalších dvojíc; `None` sa vynechá.
fn telo_ciela(c: &Ciel, navyse: Vec<(&str, Option<Json>)>) -> Json {
    let mut o = c.polia();
    o.extend(navyse.into_iter().filter_map(|(k, v)| Some((k.to_string(), v?))));
    Json::Objekt(o)
}

fn objekt(polia: Vec<(&str, Option<Json>)>) -> Json {
    Json::Objekt(polia.into_iter().filter_map(|(k, v)| Some((k.to_string(), v?))).collect())
}

// ------------------------------------------------------------------------------------------ stránkovanie

/// Strop stránkovania koncového bodu: predvolený a najväčší `limit` (väčší služba oreže – klient ho preto
/// obmedzí sám, aby „kratšia strana = koniec“ platilo).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Strop {
    pub predvolene: u32,
    pub najviac: u32,
}

/// História sledovania.
pub const STROP_HISTORIE: Strop = Strop { predvolene: 100, najviac: 200 };
/// „Chcem vidieť“.
pub const STROP_CHCEM_VIDIET: Strop = Strop { predvolene: 50, najviac: 500 };
/// Hodnotenia.
pub const STROP_HODNOTENI: Strop = Strop { predvolene: 50, najviac: 100 };
/// Rozpozerané filmy, diely aj seriály.
pub const STROP_ROZPOZERANYCH: Strop = Strop { predvolene: 20, najviac: 100 };
/// Ďalší diel na pozretie (`next-up`).
pub const STROP_DALSICH_DIELOV: Strop = Strop { predvolene: 12, najviac: 500 };
/// Položky vlastného zoznamu (detail zoznamu).
pub const STROP_POLOZIEK_ZOZNAMU: Strop = Strop { predvolene: 500, najviac: 500 };
/// Hľadanie zoznamov (koncový bod LÝRA zatiaľ nepoužíva).
pub const STROP_HLADANIA_ZOZNAMOV: Strop = Strop { predvolene: 30, najviac: 50 };
/// Koncové body bez uvedeného stropu (hľadanie a objavovanie v katalógu, filter, obľúbené, kalendár) –
/// opatrne pod najmenším známym stropom **\[H\]**.
pub const STROP_NEZNAMY: Strop = Strop { predvolene: 20, najviac: 50 };

/// Strana zoznamu: `limit` (bez neho predvolený služby), `offset` a `extended=full` (popis, pozadie,
/// hodnotenie, dĺžka, pôvodný názov, rok a stav – bez neho len najnutnejšie polia).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Strana {
    pub limit: Option<u32>,
    pub offset: u32,
    pub uplne: bool,
}

impl Strana {
    /// Prvá strana s počtom položiek.
    pub fn prva(limit: u32) -> Strana {
        Strana { limit: Some(limit), ..Strana::default() }
    }

    /// Tá istá strana s `extended=full`.
    pub fn uplne(self) -> Strana {
        Strana { uplne: true, ..self }
    }

    /// `limit` obmedzený na 1 až strop koncového bodu.
    pub fn limit_v(&self, strop: Strop) -> Option<u32> {
        self.limit.map(|l| l.clamp(1, strop.najviac))
    }

    fn parametre(&self, strop: Strop) -> [(&'static str, Option<String>); 3] {
        [
            ("limit", self.limit_v(strop).map(|l| l.to_string())),
            ("offset", (self.offset > 0).then(|| self.offset.to_string())),
            ("extended", self.uplne.then(|| "full".to_string())),
        ]
    }
}

/// Zoznam GET so stranou, jazykom a ďalšími parametrami.
fn zoznam_get(
    cesta: &str,
    strana: &Strana,
    strop: Strop,
    jazyk: Option<&str>,
    ine: &[(&str, Option<String>)],
) -> Ziadost {
    let mut p: Vec<(&str, Option<String>)> = ine.to_vec();
    p.extend(strana.parametre(strop));
    p.push(("lang", jazyk.map(String::from)));
    Ziadost::get(s_otazkou(cesta, &p))
}

/// Parametre otázky pre cieľ: `type`, identifikátory, pri dieli `season` a `number`, pri sezóne `season`.
pub fn otazka_ciela(c: &Ciel) -> Vec<(&'static str, Option<String>)> {
    let mut p: Vec<(&'static str, Option<String>)> = vec![("type", Some(c.druh().text().to_string()))];
    p.extend(c.identifikatory().dvojice().into_iter().map(|(k, v)| (k, Some(v))));
    match c {
        Ciel::Sezona { sezona, .. } => p.push(("season", Some(sezona.to_string()))),
        Ciel::Diel { sezona, cislo, .. } => {
            p.push(("season", Some(sezona.to_string())));
            p.push(("number", Some(cislo.to_string())));
        }
        _ => {}
    }
    p
}

// ------------------------------------------------------------------------------------------ účet a stav

/// `GET /health` v koreni služby – bez tokenu.
pub fn zdravie() -> Ziadost {
    Ziadost { koren: true, ..Ziadost::get("/health".into()) }
}

/// `GET /auth/me` – overenie tokenu a prihlásený používateľ.
pub fn ja() -> Ziadost {
    Ziadost::get("/auth/me".into())
}

/// `PATCH /auth/me` – zmena údajov účtu (polia podľa volajúceho, napr. jazyk) **\[H\]**.
pub fn uprav_ja(zmeny: &[(&str, Json)]) -> Ziadost {
    let o = Json::Objekt(zmeny.iter().map(|(k, v)| (k.to_string(), v.clone())).collect());
    Ziadost::nova(Metoda::Patch, "/auth/me".into(), Some(o))
}

/// `GET /auth/profile` – profil používateľa.
pub fn profil() -> Ziadost {
    Ziadost::get("/auth/profile".into())
}

/// `POST /auth/logout` – odhlásenie; zruší aj použitý token.
pub fn odhlasenie() -> Ziadost {
    Ziadost::nova(Metoda::Post, "/auth/logout".into(), None)
}

/// `GET /tokens` – tokeny rozhrania (bez tajomstiev).
pub fn tokeny() -> Ziadost {
    Ziadost::get("/tokens".into())
}

/// `POST /tokens` – nový token rozhrania (tajný text služba vráti len raz).
pub fn token_vytvor(nazov: &str) -> Ziadost {
    Ziadost::nova(Metoda::Post, "/tokens".into(), Some(objekt(vec![("name", Some(nazov.into()))])))
}

/// `DELETE /tokens/{id}` – zrušenie tokenu rozhrania.
pub fn token_zrus(id: &str) -> Ziadost {
    Ziadost::nova(Metoda::Delete, format!("/tokens/{}", usek(id)), None)
}

// --------------------------------------------------------------------------------------------- katalóg

/// Druh katalógu – filmy alebo seriály.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhKatalogu {
    Filmy,
    Serialy,
}

impl DruhKatalogu {
    /// Úsek cesty katalógu (`movies`, `shows`).
    pub fn usek(self) -> &'static str {
        match self {
            DruhKatalogu::Filmy => "movies",
            DruhKatalogu::Serialy => "shows",
        }
    }

    /// Úsek cesty žánrov (`movie`, `tv`).
    pub fn zanre(self) -> &'static str {
        match self {
            DruhKatalogu::Filmy => "movie",
            DruhKatalogu::Serialy => "tv",
        }
    }
}

/// Externý identifikátor na preklad na titul služby.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExterneId {
    Tmdb(u64),
    /// `tt…`
    Imdb(String),
}

/// `GET /catalog/lookup?tmdb=…|imdb=…` – preklad externého id na titul služby.
pub fn vyhladaj_id(id: &ExterneId, jazyk: Option<&str>) -> Ziadost {
    let (k, v) = match id {
        ExterneId::Tmdb(n) => ("tmdb", n.to_string()),
        ExterneId::Imdb(t) => ("imdb", t.trim().to_string()),
    };
    Ziadost::get(s_otazkou("/catalog/lookup", &[(k, Some(v)), ("lang", jazyk.map(String::from))]))
}

/// `GET /catalog/{movies|shows}/search?q=` – hľadanie podľa názvu.
pub fn hladaj(druh: DruhKatalogu, otazka: &str, strana: &Strana, jazyk: Option<&str>) -> Ziadost {
    let cesta = format!("/catalog/{}/search", druh.usek());
    zoznam_get(&cesta, strana, STROP_NEZNAMY, jazyk, &[("q", Some(otazka.trim().to_string()))])
}

/// Druh objavovania filmov.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Objav {
    Trendy,
    Popularne,
    Nove,
}

impl Objav {
    pub fn text(self) -> &'static str {
        match self {
            Objav::Trendy => "trending",
            Objav::Popularne => "popular",
            Objav::Nove => "new",
        }
    }
}

/// `GET /catalog/movies/discover?kind=trending|popular|new`.
pub fn objav(druh: Objav, strana: &Strana, jazyk: Option<&str>) -> Ziadost {
    zoznam_get(
        "/catalog/movies/discover",
        strana,
        STROP_NEZNAMY,
        jazyk,
        &[("kind", Some(druh.text().into()))],
    )
}

/// `GET /catalog/movies/{id}` alebo `/catalog/shows/{id}` (seriál so sezónami) – podľa vnútorného id.
pub fn titul(druh: DruhKatalogu, id: &str, jazyk: Option<&str>) -> Ziadost {
    let cesta = format!("/catalog/{}/{}", druh.usek(), usek(id));
    Ziadost::get(s_otazkou(&cesta, &[("lang", jazyk.map(String::from))]))
}

/// `GET /catalog/shows/{id}/seasons/{num}` – diely sezóny.
pub fn sezona(id: &str, sezona: u32, jazyk: Option<&str>) -> Ziadost {
    let cesta = format!("/catalog/shows/{}/seasons/{sezona}", usek(id));
    Ziadost::get(s_otazkou(&cesta, &[("lang", jazyk.map(String::from))]))
}

/// `GET /catalog/{movies|shows}/tmdb/{tmdbId}` – import (preklad) titulu podľa TMDb.
pub fn import_tmdb(druh: DruhKatalogu, tmdb: u64, jazyk: Option<&str>) -> Ziadost {
    let cesta = format!("/catalog/{}/tmdb/{tmdb}", druh.usek());
    Ziadost::get(s_otazkou(&cesta, &[("lang", jazyk.map(String::from))]))
}

/// `GET /catalog/genres/{movie|tv}` – žánre.
pub fn zanre(druh: DruhKatalogu, jazyk: Option<&str>) -> Ziadost {
    let cesta = format!("/catalog/genres/{}", druh.zanre());
    Ziadost::get(s_otazkou(&cesta, &[("lang", jazyk.map(String::from))]))
}

/// Filter katalógu (žáner, rok, poradie) – mená parametrov `genre`, `year`, `sort` **\[H\]**.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FilterKatalogu {
    pub zaner: Option<String>,
    pub rok: Option<u32>,
    pub poradie: Option<String>,
}

/// `GET /catalog/{movies|shows}/filter`.
pub fn filtruj(druh: DruhKatalogu, f: &FilterKatalogu, strana: &Strana, jazyk: Option<&str>) -> Ziadost {
    let cesta = format!("/catalog/{}/filter", druh.usek());
    let ine =
        [("genre", f.zaner.clone()), ("year", f.rok.map(|r| r.to_string())), ("sort", f.poradie.clone())];
    zoznam_get(&cesta, strana, STROP_NEZNAMY, jazyk, &ine)
}

// ------------------------------------------------------------------------------------------ prehrávanie

/// `POST /scrobble` – prehrávanie podľa externých id: `action` a `progress` v percentách (0–100, jedno
/// desatinné miesto).
pub fn scrobble(c: &Ciel, akcia: Akcia, postup: f64) -> Ziadost {
    let telo =
        telo_ciela(c, vec![("action", Some(akcia.text().into())), ("progress", Some(postup_json(postup)))]);
    Ziadost {
        opakovanie: Opakovanie::PredOdoslanim,
        ..Ziadost::nova(Metoda::Post, "/scrobble".into(), Some(telo))
    }
}

/// Titul podľa vnútorného id služby pre prehrávanie (film alebo diel).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VnutornyTitul {
    Film(String),
    Diel(String),
}

impl VnutornyTitul {
    fn cesta(&self) -> String {
        match self {
            VnutornyTitul::Film(id) => format!("/scrobble/movies/{}", usek(id)),
            VnutornyTitul::Diel(id) => format!("/scrobble/episodes/{}", usek(id)),
        }
    }

    pub fn id(&self) -> &str {
        match self {
            VnutornyTitul::Film(id) | VnutornyTitul::Diel(id) => id,
        }
    }
}

/// `POST /scrobble/movies/{id}` alebo `/scrobble/episodes/{id}` – prehrávanie podľa vnútorného id
/// (start, pause, stop; stop ≥ 80 % = pozreté).
pub fn scrobble_vnutorne(t: &VnutornyTitul, akcia: Akcia, postup: f64) -> Ziadost {
    let telo = objekt(vec![("action", Some(akcia.text().into())), ("progress", Some(postup_json(postup)))]);
    Ziadost { opakovanie: Opakovanie::PredOdoslanim, ..Ziadost::nova(Metoda::Post, t.cesta(), Some(telo)) }
}

/// `GET` tej istej adresy – rozpozerané miesto titulu.
pub fn miesto_vnutorne(t: &VnutornyTitul) -> Ziadost {
    Ziadost::get(t.cesta())
}

// ------------------------------------------------------------------------------------------- pozreté

/// `POST /watched` – označiť pozreté (film, diel, sezóna, celý seriál).
pub fn pozrete(c: &Ciel) -> Ziadost {
    Ziadost::nova(Metoda::Post, "/watched".into(), Some(c.json()))
}

/// `DELETE /watched` – zrušiť pozreté.
pub fn zrus_pozrete(c: &Ciel) -> Ziadost {
    Ziadost::nova(Metoda::Delete, "/watched".into(), Some(c.json()))
}

/// Hromadné označenie: filmy a diely (`{movies: [ids…], episodes: [{show, season, number}…]}`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HromadnePozrete {
    pub filmy: Vec<Identifikatory>,
    /// (seriál, sezóna, diel)
    pub diely: Vec<(Identifikatory, u32, u32)>,
}

impl HromadnePozrete {
    pub fn dlzka(&self) -> usize {
        self.filmy.len() + self.diely.len()
    }

    /// Rozdelí na dávky po najviac `n` položkách (filmy, potom diely).
    pub fn davky(&self, n: usize) -> Vec<HromadnePozrete> {
        let n = n.max(1);
        let mut v: Vec<HromadnePozrete> = Vec::new();
        let mut d = HromadnePozrete::default();
        for f in &self.filmy {
            if d.dlzka() == n {
                v.push(std::mem::take(&mut d));
            }
            d.filmy.push(f.clone());
        }
        for e in &self.diely {
            if d.dlzka() == n {
                v.push(std::mem::take(&mut d));
            }
            d.diely.push(e.clone());
        }
        if d.dlzka() > 0 {
            v.push(d);
        }
        v
    }

    pub fn json(&self) -> Json {
        let filmy = Json::Pole(self.filmy.iter().map(Identifikatory::json).collect());
        let diely = Json::Pole(
            self.diely
                .iter()
                .map(|(s, se, n)| {
                    Json::Objekt(vec![
                        ("show".into(), s.json()),
                        ("season".into(), Json::from(*se)),
                        ("number".into(), Json::from(*n)),
                    ])
                })
                .collect(),
        );
        Json::Objekt(vec![("movies".into(), filmy), ("episodes".into(), diely)])
    }
}

/// `POST /sync/watched` (`pridat`) alebo `POST /sync/unwatched`.
pub fn sync(pridat: bool, h: &HromadnePozrete) -> Ziadost {
    let cesta = if pridat { "/sync/watched" } else { "/sync/unwatched" };
    Ziadost::nova(Metoda::Post, cesta.into(), Some(h.json()))
}

/// `GET /state?type=movie|show|episode&<id>=…` – stav titulu; pri seriáli `total` = počet dielov (postup
/// a ďalší diel), pri dieli `season` a `number`.
pub fn stav(c: &Ciel, dielov: Option<u32>) -> Ziadost {
    let mut p = otazka_ciela(c);
    if matches!(c, Ciel::Serial(_)) {
        p.push(("total", dielov.map(|d| d.to_string())));
    }
    Ziadost::get(s_otazkou("/state", &p))
}

/// `POST /progress` – postup seriálu s id v tele (to isté ako stav seriálu). Len čítanie – smie sa zopakovať.
pub fn postup_serialu(serial: &Identifikatory, dielov: Option<u32>) -> Ziadost {
    let telo = objekt(vec![("show", Some(serial.json())), ("total", dielov.map(Json::from))]);
    Ziadost {
        opakovanie: Opakovanie::Bezpecne,
        ..Ziadost::nova(Metoda::Post, "/progress".into(), Some(telo))
    }
}

// ------------------------------------------------------------------------------- sledovanie podľa id

/// Cieľ podľa vnútorného id služby.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VnutornyCiel {
    Film(String),
    Diel(String),
    Serial(String),
    Sezona { serial: String, sezona: u32 },
}

/// `POST` (`pridat`) alebo `DELETE /tracking/{movies|episodes|shows}/{id}[/seasons/{num}]/watch`.
pub fn pozrete_vnutorne(c: &VnutornyCiel, pridat: bool) -> Ziadost {
    let cesta = match c {
        VnutornyCiel::Film(id) => format!("/tracking/movies/{}/watch", usek(id)),
        VnutornyCiel::Diel(id) => format!("/tracking/episodes/{}/watch", usek(id)),
        VnutornyCiel::Serial(id) => format!("/tracking/shows/{}/watch", usek(id)),
        VnutornyCiel::Sezona { serial, sezona } => {
            format!("/tracking/shows/{}/seasons/{sezona}/watch", usek(serial))
        }
    };
    Ziadost::nova(if pridat { Metoda::Post } else { Metoda::Delete }, cesta, None)
}

/// `GET /tracking/movies/{id}/state` – stav filmu.
pub fn stav_filmu_vnutorne(id: &str) -> Ziadost {
    Ziadost::get(format!("/tracking/movies/{}/state", usek(id)))
}

/// `GET /tracking/shows/{id}/progress` – postup seriálu a ďalší diel.
pub fn postup_serialu_vnutorne(id: &str, jazyk: Option<&str>) -> Ziadost {
    let cesta = format!("/tracking/shows/{}/progress", usek(id));
    Ziadost::get(s_otazkou(&cesta, &[("lang", jazyk.map(String::from))]))
}

/// `GET /tracking/next-up` – ďalší diel pre každý rozpozeraný seriál.
pub fn dalsie_diely(strana: &Strana, jazyk: Option<&str>) -> Ziadost {
    zoznam_get("/tracking/next-up", strana, STROP_DALSICH_DIELOV, jazyk, &[])
}

/// `GET /tracking/stats` – štatistiky.
pub fn statistiky() -> Ziadost {
    Ziadost::get("/tracking/stats".into())
}

/// `GET /tracking/history` – `kind` = movie | episode | show.
pub fn historia(druh: Option<&DruhMedia>, strana: &Strana, jazyk: Option<&str>) -> Ziadost {
    let ine = [("kind", druh.map(|d| d.text().to_string()))];
    zoznam_get("/tracking/history", strana, STROP_HISTORIE, jazyk, &ine)
}

/// Druh rozpozeraných.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rozpozerane {
    Filmy,
    Diely,
    /// seriály s postupom
    Serialy,
}

/// `GET /scrobble/continue`, `/scrobble/episodes/continue`, `/scrobble/shows/continue`.
pub fn rozpozerane(druh: Rozpozerane, strana: &Strana, jazyk: Option<&str>) -> Ziadost {
    let cesta = match druh {
        Rozpozerane::Filmy => "/scrobble/continue",
        Rozpozerane::Diely => "/scrobble/episodes/continue",
        Rozpozerane::Serialy => "/scrobble/shows/continue",
    };
    zoznam_get(cesta, strana, STROP_ROZPOZERANYCH, jazyk, &[])
}

// ------------------------------------------------------------- chcem vidieť, obľúbené, hodnotenia, kalendár

/// Zbierka titulov používateľa s rovnakým tvarom rozhrania: zoznam, pridanie, odobratie a stav titulu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zbierka {
    /// „chcem vidieť“ (`/watchlist`)
    ChcemVidiet,
    /// obľúbené (`/favorites`)
    Oblubene,
}

impl Zbierka {
    fn cesta(self) -> &'static str {
        match self {
            Zbierka::ChcemVidiet => "/watchlist",
            Zbierka::Oblubene => "/favorites",
        }
    }

    fn strop(self) -> Strop {
        match self {
            Zbierka::ChcemVidiet => STROP_CHCEM_VIDIET,
            Zbierka::Oblubene => STROP_NEZNAMY,
        }
    }
}

/// `GET /watchlist` alebo `/favorites`.
pub fn zbierka(z: Zbierka, strana: &Strana, jazyk: Option<&str>) -> Ziadost {
    zoznam_get(z.cesta(), strana, z.strop(), jazyk, &[])
}

/// `POST` (`pridat`) alebo `DELETE /watchlist|/favorites` s cieľom v tele.
pub fn zbierka_zmen(z: Zbierka, c: &Ciel, pridat: bool) -> Ziadost {
    Ziadost::nova(if pridat { Metoda::Post } else { Metoda::Delete }, z.cesta().into(), Some(c.json()))
}

/// `GET /watchlist/status` alebo `/favorites/status` – cieľ v otázke ako pri stave **\[H\]**.
pub fn zbierka_stav(z: Zbierka, c: &Ciel) -> Ziadost {
    Ziadost::get(s_otazkou(&format!("{}/status", z.cesta()), &otazka_ciela(c)))
}

/// `GET /ratings` – hodnotenia používateľa.
pub fn hodnotenia(strana: &Strana, jazyk: Option<&str>) -> Ziadost {
    zoznam_get("/ratings", strana, STROP_HODNOTENI, jazyk, &[])
}

/// `PUT /ratings` – nastaví alebo prepíše hodnotenie (1–10) – `rating` v tele **\[H\]**.
pub fn hodnot(c: &Ciel, h: Hodnotenie) -> Ziadost {
    Ziadost::nova(
        Metoda::Put,
        "/ratings".into(),
        Some(telo_ciela(c, vec![("rating", Some(u32::from(h.hodnota()).into()))])),
    )
}

/// `DELETE /ratings` – zruší hodnotenie titulu.
pub fn hodnotenie_zrus(c: &Ciel) -> Ziadost {
    Ziadost::nova(Metoda::Delete, "/ratings".into(), Some(c.json()))
}

/// `GET /ratings/status` – hodnotenie titulu.
pub fn hodnotenie_stav(c: &Ciel) -> Ziadost {
    Ziadost::get(s_otazkou("/ratings/status", &otazka_ciela(c)))
}

/// `GET /calendar/upcoming` – nadchádzajúce diely sledovaných seriálov.
pub fn kalendar(strana: &Strana, jazyk: Option<&str>) -> Ziadost {
    zoznam_get("/calendar/upcoming", strana, STROP_NEZNAMY, jazyk, &[])
}

// ---------------------------------------------------------------------------------------- vlastné zoznamy

/// `GET /lists` – vlastné zoznamy.
pub fn zoznamy(jazyk: Option<&str>) -> Ziadost {
    Ziadost::get(s_otazkou("/lists", &[("lang", jazyk.map(String::from))]))
}

/// `GET /lists/{id}` – detail so stranou položiek (`item_count` = celkový počet).
pub fn zoznam(id: &str, strana: &Strana, jazyk: Option<&str>) -> Ziadost {
    zoznam_get(&format!("/lists/{}", usek(id)), strana, STROP_POLOZIEK_ZOZNAMU, jazyk, &[])
}

/// Údaje zoznamu pri vytvorení (`name` povinné) alebo zmene (len zadané).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UdajeZoznamu {
    pub nazov: Option<String>,
    pub popis: Option<String>,
    pub viditelnost: Option<Viditelnost>,
}

impl UdajeZoznamu {
    fn json(&self) -> Json {
        objekt(vec![
            ("name", self.nazov.as_deref().map(Json::from)),
            ("description", self.popis.as_deref().map(Json::from)),
            ("visibility", self.viditelnost.as_ref().map(|v| Json::from(v.text()))),
        ])
    }
}

/// `POST /lists` – nový zoznam.
pub fn zoznam_vytvor(u: &UdajeZoznamu) -> Ziadost {
    Ziadost::nova(Metoda::Post, "/lists".into(), Some(u.json()))
}

/// `PATCH /lists/{id}` – zmena názvu, popisu alebo viditeľnosti.
pub fn zoznam_uprav(id: &str, u: &UdajeZoznamu) -> Ziadost {
    Ziadost::nova(Metoda::Patch, format!("/lists/{}", usek(id)), Some(u.json()))
}

/// `DELETE /lists/{id}`.
pub fn zoznam_zmaz(id: &str) -> Ziadost {
    Ziadost::nova(Metoda::Delete, format!("/lists/{}", usek(id)), None)
}

/// `POST /lists/{id}/copy` – kópia verejného zoznamu.
pub fn zoznam_kopiruj(id: &str) -> Ziadost {
    Ziadost::nova(Metoda::Post, format!("/lists/{}/copy", usek(id)), None)
}

/// `POST /lists/{id}/items` – pridanie titulu podľa externých id (telo ako cieľ) **\[H\]**.
pub fn zoznam_pridaj(id: &str, c: &Ciel) -> Ziadost {
    Ziadost::nova(Metoda::Post, format!("/lists/{}/items", usek(id)), Some(c.json()))
}

/// Položka vlastného zoznamu: `media_type` a `media_id` (vnútorné id služby).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolozkaZoznamu {
    pub druh: DruhMedia,
    pub id: String,
}

impl PolozkaZoznamu {
    fn polia(&self, pozicia: Option<u32>) -> Json {
        objekt(vec![
            ("media_type", Some(self.druh.text().into())),
            (
                "media_id",
                Some(Identifikatory::vlastne(&self.id).json().kluc("id").cloned().unwrap_or(Json::Null)),
            ),
            ("position", pozicia.map(Json::from)),
        ])
    }
}

/// `DELETE /lists/{id}/items` – `media_type` a `media_id` v tele.
pub fn zoznam_odober(id: &str, p: &PolozkaZoznamu) -> Ziadost {
    Ziadost::nova(Metoda::Delete, format!("/lists/{}/items", usek(id)), Some(p.polia(None)))
}

/// `PUT /lists/{id}/items/position` – nové poradie položky (od 0) **\[H\]**.
pub fn zoznam_poradie(id: &str, p: &PolozkaZoznamu, pozicia: u32) -> Ziadost {
    Ziadost::nova(Metoda::Put, format!("/lists/{}/items/position", usek(id)), Some(p.polia(Some(pozicia))))
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn film() -> Ciel {
        Ciel::Film(Identifikatory::tmdb(603))
    }

    #[test]
    fn tvar_poziadaviek() {
        let z = scrobble(&film(), Akcia::Pauza, 42.46);
        assert_eq!(
            (z.metoda, z.cesta.as_str(), z.opakovanie),
            (Metoda::Post, "/scrobble", Opakovanie::PredOdoslanim)
        );
        assert_eq!(z.telo.as_deref(), Some(r#"{"movie":{"tmdb":603},"action":"pause","progress":42.5}"#));
        let d = Ciel::Diel { serial: Identifikatory::imdb("tt0944947"), sezona: 1, cislo: 2 };
        let z = stav(&d, Some(10));
        assert_eq!(z.cesta, "/state?type=episode&imdb=tt0944947&season=1&number=2", "total len pri seriáli");
        let z = stav(&Ciel::Serial(Identifikatory::tmdb(1399)), Some(73));
        assert_eq!(z.cesta, "/state?type=show&tmdb=1399&total=73");
        assert_eq!(zrus_pozrete(&film()).metoda, Metoda::Delete);
        assert_eq!(zrus_pozrete(&film()).telo.as_deref(), Some(r#"{"movie":{"tmdb":603}}"#));
        assert_eq!(pozrete(&film()).opakovanie, Opakovanie::Nikdy);
        let z = postup_serialu(&Identifikatory::tmdb(1399), None);
        assert_eq!((z.cesta.as_str(), z.telo.as_deref()), ("/progress", Some(r#"{"show":{"tmdb":1399}}"#)));
        assert!(zdravie().koren && !ja().koren);
        assert_eq!(uprav_ja(&[("language", "sk".into())]).metoda, Metoda::Patch);
        assert_eq!(token_zrus("a/b").cesta, "/tokens/a%2Fb");
        assert_eq!(
            titul(DruhKatalogu::Serialy, "..", None).cesta,
            "/catalog/shows/%2E%2E",
            "nikdy skok v ceste"
        );
        assert_eq!(sezona("s1", 2, Some("cs-CZ")).cesta, "/catalog/shows/s1/seasons/2?lang=cs-CZ");
        assert_eq!(import_tmdb(DruhKatalogu::Filmy, 550, None).cesta, "/catalog/movies/tmdb/550");
        assert_eq!(zanre(DruhKatalogu::Serialy, None).cesta, "/catalog/genres/tv");
        assert_eq!(
            vyhladaj_id(&ExterneId::Imdb("tt1".into()), Some("sk")).cesta,
            "/catalog/lookup?imdb=tt1&lang=sk"
        );
        let f = FilterKatalogu { zaner: Some("18".into()), rok: Some(2019), poradie: Some("popular".into()) };
        assert_eq!(
            filtruj(DruhKatalogu::Filmy, &f, &Strana::prva(500), None).cesta,
            "/catalog/movies/filter?genre=18&year=2019&sort=popular&limit=50",
            "neznámy strop – opatrne 50"
        );
        assert_eq!(
            hladaj(DruhKatalogu::Filmy, " Čierna & biela ", &Strana::default(), None).cesta,
            "/catalog/movies/search?q=%C4%8Cierna%20%26%20biela"
        );
        assert_eq!(
            objav(Objav::Trendy, &Strana::default(), None).cesta,
            "/catalog/movies/discover?kind=trending"
        );
    }

    #[test]
    fn stropy_strankovania() {
        let s = Strana { limit: Some(1000), offset: 200, uplne: true };
        assert_eq!(
            historia(Some(&DruhMedia::Diel), &s, Some("sk")).cesta,
            "/tracking/history?kind=episode&limit=200&offset=200&extended=full&lang=sk"
        );
        assert_eq!(
            rozpozerane(Rozpozerane::Diely, &Strana::prva(500), None).cesta,
            "/scrobble/episodes/continue?limit=100"
        );
        assert_eq!(
            rozpozerane(Rozpozerane::Serialy, &Strana::default(), None).cesta,
            "/scrobble/shows/continue"
        );
        assert_eq!(dalsie_diely(&Strana::prva(9999), None).cesta, "/tracking/next-up?limit=500");
        assert_eq!(zbierka(Zbierka::ChcemVidiet, &Strana::prva(0), None).cesta, "/watchlist?limit=1");
        assert_eq!(hodnotenia(&Strana::prva(500), None).cesta, "/ratings?limit=100");
        assert_eq!(zoznam("7", &Strana::prva(900).uplne(), None).cesta, "/lists/7?limit=500&extended=full");
        assert_eq!(STROP_HLADANIA_ZOZNAMOV.najviac, 50);
    }

    #[test]
    fn vnutorne_id_zbierky_zoznamy() {
        let z = scrobble_vnutorne(&VnutornyTitul::Diel("e9".into()), Akcia::Stop, 81.0);
        assert_eq!(
            (z.cesta.as_str(), z.telo.as_deref()),
            ("/scrobble/episodes/e9", Some(r#"{"action":"stop","progress":81.0}"#))
        );
        assert_eq!(miesto_vnutorne(&VnutornyTitul::Film("m1".into())).metoda, Metoda::Get);
        let s = VnutornyCiel::Sezona { serial: "s1".into(), sezona: 2 };
        assert_eq!(pozrete_vnutorne(&s, true).cesta, "/tracking/shows/s1/seasons/2/watch");
        assert_eq!(pozrete_vnutorne(&VnutornyCiel::Diel("e1".into()), false).metoda, Metoda::Delete);
        assert_eq!(stav_filmu_vnutorne("m1").cesta, "/tracking/movies/m1/state");
        assert_eq!(postup_serialu_vnutorne("s1", None).cesta, "/tracking/shows/s1/progress");
        assert_eq!(zbierka_stav(Zbierka::Oblubene, &film()).cesta, "/favorites/status?type=movie&tmdb=603");
        assert_eq!(zbierka_zmen(Zbierka::ChcemVidiet, &film(), false).metoda, Metoda::Delete);
        let z = hodnot(&film(), Hodnotenie::nove(8).unwrap());
        assert_eq!(
            (z.metoda, z.telo.as_deref()),
            (Metoda::Put, Some(r#"{"movie":{"tmdb":603},"rating":8}"#))
        );
        assert_eq!(hodnotenie_stav(&film()).cesta, "/ratings/status?type=movie&tmdb=603");
        let u = UdajeZoznamu {
            nazov: Some("Vecer".into()),
            viditelnost: Some(Viditelnost::Sukromny),
            ..Default::default()
        };
        assert_eq!(zoznam_vytvor(&u).telo.as_deref(), Some(r#"{"name":"Vecer","visibility":"private"}"#));
        assert_eq!(
            zoznam_uprav("5", &UdajeZoznamu { popis: Some("x".into()), ..Default::default() })
                .telo
                .as_deref(),
            Some(r#"{"description":"x"}"#)
        );
        let p = PolozkaZoznamu { druh: DruhMedia::Film, id: "77".into() };
        assert_eq!(zoznam_odober("5", &p).telo.as_deref(), Some(r#"{"media_type":"movie","media_id":77}"#));
        assert_eq!(
            zoznam_poradie("5", &p, 0).telo.as_deref(),
            Some(r#"{"media_type":"movie","media_id":77,"position":0}"#)
        );
        assert_eq!(zoznam_kopiruj("5").cesta, "/lists/5/copy");
    }

    #[test]
    fn hromadne_v_davkach() {
        let h = HromadnePozrete {
            filmy: (1..=3).map(Identifikatory::tmdb).collect(),
            diely: vec![(Identifikatory::tmdb(1399), 1, 1), (Identifikatory::tmdb(1399), 1, 2)],
        };
        assert_eq!(
            sync(
                true,
                &HromadnePozrete { filmy: vec![Identifikatory::tmdb(1)], diely: vec![h.diely[0].clone()] }
            )
            .telo
            .as_deref(),
            Some(r#"{"movies":[{"tmdb":1}],"episodes":[{"show":{"tmdb":1399},"season":1,"number":1}]}"#)
        );
        let d = h.davky(2);
        assert_eq!(
            d.iter().map(|d| (d.filmy.len(), d.diely.len())).collect::<Vec<_>>(),
            [(2, 0), (1, 1), (0, 1)]
        );
        assert_eq!(sync(false, &h).cesta, "/sync/unwatched");
    }
}
