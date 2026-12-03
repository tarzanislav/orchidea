//! Údaje rozhrania služby sledovania pozretého a ich rozbor z JSON (RFC 8259, [`orchidea_media::json`]).
//!
//! **Identifikátory sú zameniteľné:** služba prijme objekt s ktorýmkoľvek z kľúčov – vlastné id služby, `tmdb`,
//! `imdb`, `tvdb`, `trakt` (skúša ich v tomto poradí). Cieľ požiadavky ([`Ciel`]) je film `{"movie": {…}}`,
//! seriál `{"show": {…}}`, diel `{"show": {…}, "episode": {"season": S, "number": N}}` alebo celá sezóna
//! `{"show": {…}, "season": S}`.
//!
//! **Rozbor odpovedí je zhovievavý:** opis rozhrania mená polí v odpovediach neuvádza (len mená schém), preto sa
//! známe polia len odhadujú z bežných mien, neznáme sa ignorujú, chýbajúce voliteľné nie sú chyba a **celý objekt
//! ostáva v poli `surovy`** – obrazovka si vezme, čo potrebuje. Odhady sú **\[H\]** – overí ich až skúšobné
//! pripojenie vlastníka. Tajné texty (tokeny) sa zo surového JSON odstránia ([`bez_tajomstiev`]).

use orchidea_media::json::{self, Json};

use crate::chyba::Chyba;

// ------------------------------------------------------------------------------------------------ pomôcky

/// Rozloží telo odpovede JSON; prázdne telo (204) je `null`.
pub fn rozober_json(telo: &[u8]) -> Result<Json, Chyba> {
    if telo.iter().all(u8::is_ascii_whitespace) {
        return Ok(Json::Null);
    }
    json::rozober(telo).map_err(|e| Chyba::Odpoved(e.to_string()))
}

/// Prvý neprázdny text spomedzi kľúčov.
fn text(j: &Json, kluce: &[&str]) -> Option<String> {
    kluce.iter().find_map(|k| j.kluc(k).and_then(Json::neprazdny_text))
}

/// Prvé celé nezáporné číslo spomedzi kľúčov (aj číslo zapísané ako text).
fn cislo<T: TryFrom<u64>>(j: &Json, kluce: &[&str]) -> Option<T> {
    kluce.iter().find_map(|k| j.kluc(k).and_then(Json::cele).and_then(|v| T::try_from(v).ok()))
}

/// Prvé desatinné číslo spomedzi kľúčov.
fn desatinne(j: &Json, kluce: &[&str]) -> Option<f64> {
    kluce.iter().find_map(|k| j.kluc(k).and_then(Json::desatinne))
}

/// Prvá logická hodnota spomedzi kľúčov (len `true`/`false` a 0/1 – nie počty).
fn logicka(j: &Json, kluce: &[&str]) -> Option<bool> {
    kluce.iter().find_map(|k| match j.kluc(k)? {
        Json::Bool(b) => Some(*b),
        Json::Cislo(c) | Json::Text(c) if c == "0" || c == "1" => Some(c == "1"),
        Json::Text(t) => match t.as_str() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        },
        _ => None,
    })
}

/// Prvý vnorený objekt spomedzi kľúčov.
fn objekt<'a>(j: &'a Json, kluce: &[&str]) -> Option<&'a Json> {
    kluce.iter().find_map(|k| j.kluc(k).filter(|v| matches!(v, Json::Objekt(_))))
}

/// Rok z poľa `year` alebo zo začiatku dátumu (`2019-05-01`).
fn rok(j: &Json) -> Option<u32> {
    cislo(j, &["year"]).or_else(|| {
        let d = text(j, &["release_date", "first_air_date", "released", "first_aired", "air_date"])?;
        d.get(..4).filter(|r| r.bytes().all(|b| b.is_ascii_digit()))?.parse().ok()
    })
}

/// Počet z hodnoty: číslo, dĺžka poľa, alebo súčet v objekte (napr. `{"movies": 2, "episodes": 1}`).
fn pocet(j: &Json) -> u32 {
    match j {
        Json::Pole(p) => p.len() as u32,
        Json::Objekt(o) => o.iter().map(|(_, v)| pocet(v)).fold(0u32, u32::saturating_add),
        v => v.cele().map(|c| c.min(u32::MAX as u64) as u32).unwrap_or(0),
    }
}

/// Kľúče, pod ktorými môže byť tajný text – zo surového JSON sa vždy odstránia.
const TAJNE_KLUCE: [&str; 10] = [
    "token",
    "secret",
    "access_token",
    "refresh_token",
    "api_key",
    "apikey",
    "plain_text",
    "plaintext",
    "password",
    "key",
];

/// Kópia JSON bez tajných textov (kľúče [`TAJNE_KLUCE`] v ľubovoľnej hĺbke) – surový JSON sa smie vypísať.
pub fn bez_tajomstiev(j: &Json) -> Json {
    match j {
        Json::Objekt(o) => Json::Objekt(
            o.iter()
                .filter(|(k, _)| !TAJNE_KLUCE.contains(&k.to_ascii_lowercase().as_str()))
                .map(|(k, v)| (k.clone(), bez_tajomstiev(v)))
                .collect(),
        ),
        Json::Pole(p) => Json::Pole(p.iter().map(bez_tajomstiev).collect()),
        v => v.clone(),
    }
}

/// Prvky zoznamu z odpovede: holé pole, alebo prvé pole pod jedným z bežných obalov (`items`, `results` …).
pub fn prvky_zoznamu(j: &Json) -> Vec<&Json> {
    const OBALY: [&str; 16] = [
        "items",
        "results",
        "data",
        "entries",
        "history",
        "movies",
        "shows",
        "episodes",
        "watchlist",
        "favorites",
        "ratings",
        "lists",
        "tokens",
        "genres",
        "seasons",
        "upcoming",
    ];
    match j {
        Json::Pole(p) => p.iter().collect(),
        Json::Objekt(_) => OBALY
            .iter()
            .find_map(|k| match j.kluc(k) {
                Some(Json::Pole(p)) => Some(p.iter().collect()),
                _ => None,
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// Výčet hodnôt služby: známe hodnoty ako varianty, neznáma ako `Iny(text)` (novšia služba sa nezlomí).
macro_rules! vycet {
    ($(#[$m:meta])* $meno:ident { $($(#[$vm:meta])* $var:ident = $t:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub enum $meno {
            $($(#[$vm])* $var,)+
            /// hodnota, ktorú tento klient ešte nepozná – text, ako prišiel
            Iny(String),
        }

        impl $meno {
            /// Z textu služby; neznáma hodnota → `Iny`.
            pub fn z_textu(t: &str) -> $meno {
                match t {
                    $($t => $meno::$var,)+
                    _ => $meno::Iny(t.to_string()),
                }
            }

            /// Text, ako ho používa služba.
            pub fn text(&self) -> &str {
                match self {
                    $($meno::$var => $t,)+
                    $meno::Iny(t) => t,
                }
            }
        }
    };
}

/// `Default` pre údaje so surovým JSON (`Json` nemá predvolenú hodnotu – tu `null`).
macro_rules! predvolene_so_surovym {
    ($meno:ident { $($pole:ident),* $(,)? }) => {
        impl Default for $meno {
            fn default() -> $meno {
                $meno { $($pole: Default::default(),)* surovy: Json::Null }
            }
        }
    };
}

predvolene_so_surovym!(Polozka {
    druh,
    nazov,
    povodny_nazov,
    rok,
    ids,
    diel,
    sezona,
    postup,
    cas,
    hodnotenie,
    plagat,
    popis
});
predvolene_so_surovym!(Pouzivatel { id, meno, jazyk });
predvolene_so_surovym!(StavTitulu {
    pozrete,
    postup,
    pozreti,
    pozretych_dielov,
    dielov,
    dalsi_diel,
    naposledy,
    miesto_ms
});
predvolene_so_surovym!(OdpovedScrobble { akcia, postup, pozrete });
predvolene_so_surovym!(StavZaradenia { je, hodnotenie });
predvolene_so_surovym!(Statistiky { filmov, dielov, minut });

// ------------------------------------------------------------------------------------------ tajný text

/// Tajný text (osobný token, nový token rozhrania): `Debug` ho nikdy nevypíše a `Display` nemá.
#[derive(Clone, PartialEq, Eq)]
pub struct Tajomstvo(String);

impl Tajomstvo {
    /// Tajný text; prázdny alebo s riadiacimi znakmi (nedá sa poslať v poli hlavičky) → `None`.
    pub fn nove(t: &str) -> Option<Tajomstvo> {
        let t = t.trim();
        (!t.is_empty() && !t.chars().any(char::is_control)).then(|| Tajomstvo(t.to_string()))
    }

    /// Tajný text – len na uloženie do úložiska krabičky a do poľa `Authorization`, nikdy do záznamu.
    pub fn odhal(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Tajomstvo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Tajomstvo(…)")
    }
}

// ------------------------------------------------------------------------------------- chyba služby

/// Popis chybovej odpovede služby (tolerantne: RFC 9457 `code`/`detail`/`title` aj `error`/`message`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Problem {
    /// stavový kód HTTP
    pub stav: u16,
    /// strojový kód chyby (`code`, `error`)
    pub kod: Option<String>,
    /// správa pre človeka (`message`, `detail`, `error_description`, `title`) – najviac 200 znakov
    pub sprava: Option<String>,
    /// pole `Retry-After` v sekundách (RFC 9110 10.2.3) – o koľko skúsiť znova
    pub opakovat_po_s: Option<u64>,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.stav)?;
        if let Some(s) = &self.sprava {
            write!(f, ": {s}")?;
        }
        if let Some(k) = &self.kod {
            write!(f, " ({k})")?;
        }
        if let Some(s) = self.opakovat_po_s {
            write!(f, ", znova o {s} s")?;
        }
        Ok(())
    }
}

/// Rozloží chybovú odpoveď. Telo, ktoré nie je JSON (stránka sprostredkovateľa), nie je chyba – ostane stav.
pub fn rozober_problem(stav: u16, telo: &[u8]) -> Problem {
    let Ok(j) = json::rozober(telo) else {
        return Problem { stav, ..Problem::default() };
    };
    let vnutro = objekt(&j, &["error"]).unwrap_or(&j);
    let skrat = |t: String| t.chars().take(200).collect::<String>();
    Problem {
        stav,
        kod: text(vnutro, &["code", "error"]).or_else(|| text(&j, &["code"])),
        sprava: text(vnutro, &["message", "detail", "error_description", "title"]).map(skrat),
        opakovat_po_s: None,
    }
}

// ------------------------------------------------------------------------------------- identifikátory

/// Identifikátory titulu – stačí jeden; posielajú sa len zadané.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Identifikatory {
    /// vlastné (vnútorné) id služby – kľúč `id` **\[H\]**; číslice sa posielajú ako číslo
    pub id: Option<String>,
    pub tmdb: Option<u64>,
    /// `tt…`
    pub imdb: Option<String>,
    pub tvdb: Option<u64>,
    pub trakt: Option<u64>,
}

/// Číslo, ak je text len z číslic (najviac 19), inak text – vnútorné id služby **\[H\]**.
fn cislo_alebo_text(t: &str) -> Json {
    if !t.is_empty() && t.len() <= 19 && t.bytes().all(|b| b.is_ascii_digit()) && !t.starts_with("0")
        || t == "0"
    {
        Json::Cislo(t.to_string())
    } else {
        Json::from(t)
    }
}

impl Identifikatory {
    pub fn tmdb(n: u64) -> Identifikatory {
        Identifikatory { tmdb: Some(n), ..Identifikatory::default() }
    }

    /// Identifikátor TMDb z textu (napr. `tmdb_id` z poskytovateľa IPTV) – len číslice, inak `None`.
    pub fn tmdb_z_textu(t: &str) -> Option<Identifikatory> {
        Json::from(t.trim()).cele().filter(|&n| n > 0).map(Identifikatory::tmdb)
    }

    pub fn imdb(t: &str) -> Identifikatory {
        Identifikatory { imdb: Some(t.trim().to_string()), ..Identifikatory::default() }
    }

    pub fn tvdb(n: u64) -> Identifikatory {
        Identifikatory { tvdb: Some(n), ..Identifikatory::default() }
    }

    pub fn trakt(n: u64) -> Identifikatory {
        Identifikatory { trakt: Some(n), ..Identifikatory::default() }
    }

    /// Vlastné (vnútorné) id služby.
    pub fn vlastne(t: &str) -> Identifikatory {
        Identifikatory { id: Some(t.trim().to_string()), ..Identifikatory::default() }
    }

    /// Nie je zadaný žiadny identifikátor.
    pub fn prazdne(&self) -> bool {
        self.dvojice().is_empty()
    }

    /// Zadané identifikátory v poradí, v akom ich služba skúša: vlastné id, `tmdb`, `imdb`, `tvdb`, `trakt`.
    pub fn dvojice(&self) -> Vec<(&'static str, String)> {
        let mut v = Vec::new();
        if let Some(i) = self.id.as_deref().filter(|i| !i.is_empty()) {
            v.push(("id", i.to_string()));
        }
        if let Some(n) = self.tmdb {
            v.push(("tmdb", n.to_string()));
        }
        if let Some(i) = self.imdb.as_deref().filter(|i| !i.is_empty()) {
            v.push(("imdb", i.to_string()));
        }
        if let Some(n) = self.tvdb {
            v.push(("tvdb", n.to_string()));
        }
        if let Some(n) = self.trakt {
            v.push(("trakt", n.to_string()));
        }
        v
    }

    /// Objekt JSON len so zadanými identifikátormi (`tmdb`, `tvdb`, `trakt` ako čísla, `imdb` ako text).
    pub fn json(&self) -> Json {
        Json::Objekt(
            self.dvojice()
                .into_iter()
                .map(|(k, v)| {
                    let h = match k {
                        "imdb" => Json::from(v),
                        "id" => cislo_alebo_text(&v),
                        _ => Json::Cislo(v),
                    };
                    (k.to_string(), h)
                })
                .collect(),
        )
    }

    /// Identifikátory z objektu: vnorený `ids` (ExternalIDs) aj priame kľúče (`tmdb`, `tmdb_id`, `imdb_id` …);
    /// `tmdb` môže byť číslo aj text.
    pub fn z_json(j: &Json) -> Identifikatory {
        let mut i = Identifikatory::default();
        for o in [objekt(j, &["ids", "external_ids"]), Some(j)].into_iter().flatten() {
            i.id = i.id.or_else(|| text(o, &["id"]));
            i.tmdb = i.tmdb.or_else(|| cislo(o, &["tmdb", "tmdb_id"]));
            i.imdb = i.imdb.or_else(|| text(o, &["imdb", "imdb_id"]));
            i.tvdb = i.tvdb.or_else(|| cislo(o, &["tvdb", "tvdb_id"]));
            i.trakt = i.trakt.or_else(|| cislo(o, &["trakt", "trakt_id"]));
        }
        i
    }

    /// Ten istý titul: aspoň jeden spoločný identifikátor sa zhoduje a žiadny spoločný sa nelíši.
    pub fn zhoda(&self, o: &Identifikatory) -> bool {
        let a = self.dvojice();
        let b = o.dvojice();
        let spolocne: Vec<bool> =
            a.iter().filter_map(|(k, v)| b.iter().find(|(m, _)| m == k).map(|(_, w)| v == w)).collect();
        !spolocne.is_empty() && spolocne.iter().all(|&z| z)
    }
}

// ------------------------------------------------------------------------------------------------ ciele

vycet! {
    /// Druh titulu (`type`, `kind`, `media_type`).
    DruhMedia {
        Film = "movie",
        Serial = "show",
        Sezona = "season",
        Diel = "episode",
    }
}

impl DruhMedia {
    /// Z textu služby, aj bežné inotvary (`tv`, `series`).
    pub fn z_textu_volne(t: &str) -> DruhMedia {
        match t.trim().to_ascii_lowercase().as_str() {
            "tv" | "series" | "tvshow" => DruhMedia::Serial,
            m => DruhMedia::z_textu(m),
        }
    }
}

/// Cieľ požiadavky podľa externých (alebo vlastných) identifikátorov.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ciel {
    /// `{"movie": {…}}`
    Film(Identifikatory),
    /// celý seriál `{"show": {…}}`
    Serial(Identifikatory),
    /// celá sezóna `{"show": {…}, "season": S}`
    Sezona { serial: Identifikatory, sezona: u32 },
    /// diel `{"show": {…}, "episode": {"season": S, "number": N}}`
    Diel { serial: Identifikatory, sezona: u32, cislo: u32 },
}

impl Ciel {
    /// Druh cieľa.
    pub fn druh(&self) -> DruhMedia {
        match self {
            Ciel::Film(_) => DruhMedia::Film,
            Ciel::Serial(_) => DruhMedia::Serial,
            Ciel::Sezona { .. } => DruhMedia::Sezona,
            Ciel::Diel { .. } => DruhMedia::Diel,
        }
    }

    /// Identifikátory filmu alebo seriálu.
    pub fn identifikatory(&self) -> &Identifikatory {
        match self {
            Ciel::Film(i) | Ciel::Serial(i) => i,
            Ciel::Sezona { serial, .. } | Ciel::Diel { serial, .. } => serial,
        }
    }

    /// Polia cieľa do tela požiadavky (ďalšie polia – `action`, `rating` … – pridá volajúci).
    pub fn polia(&self) -> Vec<(String, Json)> {
        match self {
            Ciel::Film(i) => vec![("movie".into(), i.json())],
            Ciel::Serial(i) => vec![("show".into(), i.json())],
            Ciel::Sezona { serial, sezona } => {
                vec![("show".into(), serial.json()), ("season".into(), Json::from(*sezona))]
            }
            Ciel::Diel { serial, sezona, cislo } => vec![
                ("show".into(), serial.json()),
                (
                    "episode".into(),
                    Json::Objekt(vec![
                        ("season".into(), Json::from(*sezona)),
                        ("number".into(), Json::from(*cislo)),
                    ]),
                ),
            ],
        }
    }

    /// Cieľ ako objekt JSON.
    pub fn json(&self) -> Json {
        Json::Objekt(self.polia())
    }

    /// Cieľ z objektu JSON ([`Ciel::json`]); bez identifikátorov → `None`.
    pub fn z_json(j: &Json) -> Option<Ciel> {
        let c = if let Some(m) = objekt(j, &["movie"]) {
            Ciel::Film(Identifikatory::z_json(m))
        } else {
            let serial = Identifikatory::z_json(objekt(j, &["show"])?);
            match (objekt(j, &["episode"]), cislo(j, &["season"])) {
                (Some(e), _) => {
                    Ciel::Diel { serial, sezona: cislo(e, &["season"])?, cislo: cislo(e, &["number"])? }
                }
                (None, Some(sezona)) => Ciel::Sezona { serial, sezona },
                (None, None) => Ciel::Serial(serial),
            }
        };
        (!c.identifikatory().prazdne()).then_some(c)
    }

    /// Ten istý titul (rovnaký druh, sezóna a diel, zhodné identifikátory – [`Identifikatory::zhoda`]).
    pub fn rovnaky_titul(&self, o: &Ciel) -> bool {
        let miesto = |c: &Ciel| match c {
            Ciel::Sezona { sezona, .. } => (Some(*sezona), None),
            Ciel::Diel { sezona, cislo, .. } => (Some(*sezona), Some(*cislo)),
            _ => (None, None),
        };
        self.druh() == o.druh()
            && miesto(self) == miesto(o)
            && self.identifikatory().zhoda(o.identifikatory())
    }
}

/// Akcia prehrávania (scrobble).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Akcia {
    /// začiatok prehrávania
    Start,
    /// pauza (aj priebežné uloženie miesta)
    Pauza,
    /// koniec alebo zastavenie – nad ~80 % služba označí pozreté
    Stop,
    /// odobrať z rozpozeraných bez označenia pozretého (`clear`)
    Zrus,
}

impl Akcia {
    pub fn text(self) -> &'static str {
        match self {
            Akcia::Start => "start",
            Akcia::Pauza => "pause",
            Akcia::Stop => "stop",
            Akcia::Zrus => "clear",
        }
    }

    pub fn z_textu(t: &str) -> Option<Akcia> {
        Some(match t {
            "start" => Akcia::Start,
            "pause" => Akcia::Pauza,
            "stop" => Akcia::Stop,
            "clear" => Akcia::Zrus,
            _ => return None,
        })
    }
}

/// Postup v percentách pre službu: obmedzený na 0–100 (NaN = 0), zaokrúhlený na jedno desatinné miesto.
pub fn postup_percent(p: f64) -> f64 {
    if p.is_nan() { 0.0 } else { (p.clamp(0.0, 100.0) * 10.0).round() / 10.0 }
}

/// Postup ako číslo JSON s jedným desatinným miestom (`42.5`, `100.0`).
pub fn postup_json(p: f64) -> Json {
    Json::Cislo(format!("{:.1}", postup_percent(p)))
}

/// Hodnotenie titulu 1–10 (ovládačom po dopozeraní).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Hodnotenie(u8);

impl Hodnotenie {
    /// Hodnotenie 1–10; iná hodnota → [`Chyba::Vstup`] (nič sa nepošle).
    pub fn nove(h: u8) -> Result<Hodnotenie, Chyba> {
        if (1..=10).contains(&h) {
            Ok(Hodnotenie(h))
        } else {
            Err(Chyba::Vstup("hodnotenie musí byť 1–10"))
        }
    }

    pub fn hodnota(self) -> u8 {
        self.0
    }
}

// -------------------------------------------------------------------------------------------- položky

/// Diel pri položke (história, rozpozerané, ďalší diel, kalendár).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DielPolozky {
    pub sezona: Option<u32>,
    pub cislo: Option<u32>,
    pub nazov: Option<String>,
    pub ids: Identifikatory,
    /// `first_aired`, `air_date` – kedy diel vyšiel alebo vyjde
    pub vysiel: Option<String>,
}

/// Voľná položka odpovede – titul katalógu, záznam histórie, rozpozerané, ďalší diel, položka zoznamu,
/// „chcem vidieť“, obľúbené, hodnotenie, kalendár. Polia sa odhadujú **\[H\]**, celý objekt je v
/// [`Polozka::surovy`].
#[derive(Debug, Clone, PartialEq)]
pub struct Polozka {
    /// druh: z vnoreného `movie`/`show`/`episode` alebo z `type`, `kind`, `media_type`
    pub druh: Option<DruhMedia>,
    /// názov filmu alebo seriálu (`title`, `name`) – pri dieli názov seriálu, názov dielu v [`DielPolozky`]
    pub nazov: Option<String>,
    /// `original_title`, `original_name`
    pub povodny_nazov: Option<String>,
    pub rok: Option<u32>,
    /// identifikátory filmu alebo seriálu
    pub ids: Identifikatory,
    /// pri dieli (aj ďalší diel seriálu)
    pub diel: Option<DielPolozky>,
    /// pri sezóne
    pub sezona: Option<u32>,
    /// postup v percentách (`progress`, `percent`) **\[H\]**
    pub postup: Option<f64>,
    /// čas záznamu (`watched_at`, `paused_at`, `listed_at`, `rated_at`, `updated_at` …) – text ako prišiel
    pub cas: Option<String>,
    /// hodnotenie (`rating`) – pri zozname hodnotení hodnotenie používateľa
    pub hodnotenie: Option<f64>,
    /// adresa plagátu (`poster`, `poster_url`, `images.poster`)
    pub plagat: Option<String>,
    /// popis deja (`overview`, `description`) – s `extended=full`
    pub popis: Option<String>,
    /// celý objekt (bez tajných textov)
    pub surovy: Json,
}

fn plagat(j: &Json) -> Option<String> {
    text(j, &["poster", "poster_url", "poster_path", "image"]).or_else(|| {
        let o = objekt(j, &["images"])?;
        match o.kluc("poster")? {
            Json::Objekt(p) => p.iter().find_map(|(_, v)| v.neprazdny_text()),
            v => v.neprazdny_text(),
        }
    })
}

fn diel(j: &Json) -> DielPolozky {
    DielPolozky {
        sezona: cislo(j, &["season", "season_number"]),
        cislo: cislo(j, &["number", "episode_number", "episode"]),
        nazov: text(j, &["title", "name"]),
        ids: Identifikatory::z_json(j),
        vysiel: text(j, &["first_aired", "air_date", "aired_at"]),
    }
}

/// Rozloží položku; nie objekt → `None`.
pub fn rozober_polozku(j: &Json) -> Option<Polozka> {
    if !matches!(j, Json::Objekt(_)) {
        return None;
    }
    let film = objekt(j, &["movie"]);
    let serial = objekt(j, &["show"]);
    let vnoreny_diel = objekt(j, &["episode", "next_episode", "next"]);
    let (vnutro, druh) = match (film, serial) {
        (Some(m), _) => (m, Some(DruhMedia::Film)),
        (None, Some(s)) => {
            let d = if vnoreny_diel.is_some() {
                DruhMedia::Diel
            } else if cislo::<u32>(j, &["season"]).is_some() {
                DruhMedia::Sezona
            } else {
                DruhMedia::Serial
            };
            (s, Some(d))
        }
        (None, None) => {
            let druh = text(j, &["type", "kind", "media_type"])
                .map(|t| DruhMedia::z_textu_volne(&t))
                .or_else(|| {
                    // diel sezóny z katalógu: sezóna a číslo bez druhu
                    (cislo::<u32>(j, &["season", "season_number"]).is_some()
                        && cislo::<u32>(j, &["number", "episode_number"]).is_some())
                    .then_some(DruhMedia::Diel)
                });
            (j, druh)
        }
    };
    let diel = match vnoreny_diel {
        Some(e) => Some(diel(e)),
        None if druh == Some(DruhMedia::Diel) && film.is_none() && serial.is_none() => Some(diel(j)),
        None => None,
    };
    // pri plochom dieli je názov dielu v `title` a názov seriálu v `show_title` **[H]**
    let nazov = if serial.is_none() && druh == Some(DruhMedia::Diel) {
        text(j, &["show_title", "show_name", "series_title"]).or_else(|| text(vnutro, &["title", "name"]))
    } else {
        text(vnutro, &["title", "name"])
    };
    let ids = if serial.is_none() && film.is_none() && druh == Some(DruhMedia::Diel) {
        objekt(j, &["show_ids"]).map(Identifikatory::z_json).unwrap_or_default()
    } else {
        Identifikatory::z_json(vnutro)
    };
    Some(Polozka {
        druh: druh.clone(),
        nazov,
        povodny_nazov: text(vnutro, &["original_title", "original_name"]),
        rok: rok(vnutro),
        ids,
        diel,
        sezona: if druh == Some(DruhMedia::Sezona) { cislo(j, &["season", "season_number"]) } else { None },
        postup: desatinne(j, &["progress", "percent", "percentage"])
            .or_else(|| desatinne(vnutro, &["progress", "percent"])),
        cas: text(
            j,
            &[
                "watched_at",
                "paused_at",
                "listed_at",
                "rated_at",
                "favorited_at",
                "added_at",
                "updated_at",
                "last_watched_at",
                "first_aired",
                "air_date",
                "release_date",
            ],
        ),
        hodnotenie: desatinne(j, &["rating"]).or_else(|| desatinne(vnutro, &["rating"])),
        plagat: plagat(vnutro).or_else(|| plagat(j)),
        popis: text(vnutro, &["overview", "description"]),
        surovy: bez_tajomstiev(j),
    })
}

/// Rozloží zoznam položiek (holé pole alebo obal – [`prvky_zoznamu`]); prvky, ktoré nie sú objekt, vynechá.
pub fn rozober_polozky(j: &Json) -> Vec<Polozka> {
    prvky_zoznamu(j).into_iter().filter_map(rozober_polozku).collect()
}

/// Jedna položka alebo prvá zo zoznamu (detail titulu, import podľa TMDb, preklad externého id); obal
/// `item`, `result`, `data` sa rozbalí.
pub fn rozober_jednu(j: &Json) -> Option<Polozka> {
    match j {
        Json::Pole(_) => rozober_polozky(j).into_iter().next(),
        _ => match objekt(j, &["item", "result", "data"]) {
            Some(v) if text(j, &["title", "name"]).is_none() => rozober_polozku(v),
            _ => rozober_polozku(j),
        },
    }
}

// ---------------------------------------------------------------------------------------- používateľ

/// Používateľ (`GET /auth/me`, `GET /auth/profile`). `Debug` vypíše len id (meno a e-mail nepatria do záznamu).
#[derive(Clone, PartialEq)]
pub struct Pouzivatel {
    pub id: Option<String>,
    /// `username`, `name`, `display_name`
    pub meno: Option<String>,
    /// `language`, `locale` – jazyk rozhrania
    pub jazyk: Option<String>,
    /// celý objekt (bez tajných textov)
    pub surovy: Json,
}

impl std::fmt::Debug for Pouzivatel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Pouzivatel(id {:?}, meno {})", self.id, if self.meno.is_some() { "…" } else { "-" })
    }
}

/// Rozloží používateľa (aj v obale `user`).
pub fn rozober_pouzivatela(j: &Json) -> Pouzivatel {
    let u = objekt(j, &["user", "profile", "data"]).unwrap_or(j);
    Pouzivatel {
        id: text(u, &["id", "uuid", "user_id"]),
        meno: text(u, &["username", "name", "display_name", "login"]),
        jazyk: text(u, &["language", "locale", "lang"]),
        surovy: bez_tajomstiev(j),
    }
}

// ------------------------------------------------------------------------------------------- stav titulu

/// Stav pozretia titulu (WatchState, PlaybackProgress) – polia **\[H\]**, celý objekt v `surovy`.
#[derive(Debug, Clone, PartialEq)]
pub struct StavTitulu {
    /// `watched`, `is_watched`, `completed` (logická hodnota)
    pub pozrete: Option<bool>,
    /// postup v percentách (`progress`, `percent`, `percentage`)
    pub postup: Option<f64>,
    /// počet pozretí (`plays`, `play_count`, `watch_count`)
    pub pozreti: Option<u32>,
    /// pri seriáli: pozreté diely (`watched_episodes`, `completed` ako číslo)
    pub pozretych_dielov: Option<u32>,
    /// pri seriáli: diely spolu (`total`, `total_episodes`, `aired`)
    pub dielov: Option<u32>,
    /// pri seriáli: ďalší diel na pozretie (`next_episode`, `next`)
    pub dalsi_diel: Option<DielPolozky>,
    /// `last_watched_at`, `watched_at`
    pub naposledy: Option<String>,
    /// miesto v dieli/filme v sekundách (`position`, `position_seconds`) alebo milisekundách (`position_ms`)
    pub miesto_ms: Option<u64>,
    pub surovy: Json,
}

/// Rozloží stav titulu (aj v obale `state`, `progress`, `watch_state`).
pub fn rozober_stav(j: &Json) -> StavTitulu {
    let mut kde: Vec<&Json> = vec![j];
    kde.extend(objekt(j, &["state", "watch_state", "progress", "data"]));
    let mut s = StavTitulu { surovy: bez_tajomstiev(j), ..StavTitulu::default() };
    for o in kde {
        // `completed` je raz logická hodnota (film), raz počet pozretých dielov (seriál) – tu len logická
        s.pozrete =
            s.pozrete.or_else(|| logicka(o, &["watched", "is_watched", "is_completed"])).or_else(|| match o
                .kluc("completed")
            {
                Some(Json::Bool(b)) => Some(*b),
                _ => None,
            });
        s.postup = s.postup.or_else(|| desatinne(o, &["progress", "percent", "percentage"]));
        s.pozreti = s.pozreti.or_else(|| cislo(o, &["plays", "play_count", "watch_count", "times_watched"]));
        s.pozretych_dielov = s.pozretych_dielov.or_else(|| {
            cislo(o, &["watched_episodes", "episodes_watched", "watched_count"]).or_else(|| {
                (!matches!(o.kluc("completed"), Some(Json::Bool(_)))).then(|| cislo(o, &["completed"]))?
            })
        });
        s.dielov = s.dielov.or_else(|| cislo(o, &["total", "total_episodes", "aired", "episode_count"]));
        s.dalsi_diel =
            s.dalsi_diel.take().or_else(|| objekt(o, &["next_episode", "next", "next_up"]).map(diel));
        s.naposledy =
            s.naposledy.take().or_else(|| text(o, &["last_watched_at", "watched_at", "updated_at"]));
        s.miesto_ms = s.miesto_ms.or_else(|| {
            cislo::<u64>(o, &["position_ms"]).or_else(|| {
                cislo::<u64>(o, &["position", "position_seconds"]).map(|s| s.saturating_mul(1000))
            })
        });
    }
    // pozreté diely a spolu – seriál je pozretý, keď sú všetky
    if s.pozrete.is_none()
        && let (Some(p), Some(n)) = (s.pozretych_dielov, s.dielov)
        && n > 0
    {
        s.pozrete = Some(p >= n);
    }
    s
}

// ------------------------------------------------------------------------------------------- scrobble

/// Odpoveď na prehrávanie (scrobble) – polia **\[H\]**.
#[derive(Debug, Clone, PartialEq)]
pub struct OdpovedScrobble {
    /// `action` – ako ju služba zaznamenala
    pub akcia: Option<String>,
    /// `progress` v percentách
    pub postup: Option<f64>,
    /// `watched` – stop nad ~80 % označil pozreté
    pub pozrete: Option<bool>,
    pub surovy: Json,
}

pub fn rozober_scrobble(j: &Json) -> OdpovedScrobble {
    OdpovedScrobble {
        akcia: text(j, &["action", "status"]),
        postup: desatinne(j, &["progress", "percent"]),
        pozrete: logicka(j, &["watched", "marked_watched", "is_watched"]),
        surovy: bez_tajomstiev(j),
    }
}

// ---------------------------------------------------------------------------------------- hromadne

/// Výsledok hromadného označenia (`/sync/watched`, `/sync/unwatched`) – počty **\[H\]**.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VysledokSync {
    /// pridané (`added`, `inserted`) – číslo, pole alebo súčet v objekte
    pub pridane: u32,
    /// odobraté (`deleted`, `removed`)
    pub odobrane: u32,
    /// nenájdené (`not_found`, `missing`)
    pub nenajdene: u32,
    /// odpovede všetkých dávok (bez tajných textov)
    pub surovy: Vec<Json>,
}

pub fn rozober_sync(j: &Json) -> VysledokSync {
    let s = |kluce: &[&str]| kluce.iter().find_map(|k| j.kluc(k)).map(pocet).unwrap_or(0);
    VysledokSync {
        pridane: s(&["added", "inserted", "created"]),
        odobrane: s(&["deleted", "removed"]),
        nenajdene: s(&["not_found", "missing", "unknown"]),
        surovy: vec![bez_tajomstiev(j)],
    }
}

// ------------------------------------------------------------------------------------------- zoznamy

vycet! {
    /// Viditeľnosť zoznamu (`visibility`) **\[H\]**.
    Viditelnost {
        Sukromny = "private",
        Verejny = "public",
        Priatelia = "friends",
    }
}

/// Vlastný zoznam (CustomList).
#[derive(Debug, Clone, PartialEq)]
pub struct Zoznam {
    pub id: String,
    pub nazov: Option<String>,
    pub popis: Option<String>,
    pub viditelnost: Option<Viditelnost>,
    /// `item_count` – **celkový** počet položiek (podľa neho končí stránkovanie detailu)
    pub pocet: Option<u32>,
    pub surovy: Json,
}

/// Rozloží zoznam; bez `id` (ani `slug`) → `None`.
pub fn rozober_zoznam(j: &Json) -> Option<Zoznam> {
    let z = objekt(j, &["list"]).unwrap_or(j);
    Some(Zoznam {
        id: text(z, &["id", "slug"])?,
        nazov: text(z, &["name", "title"]),
        popis: text(z, &["description"]),
        viditelnost: text(z, &["visibility", "privacy"]).map(|t| Viditelnost::z_textu(&t)),
        pocet: cislo(z, &["item_count", "items_count"]).or_else(|| cislo(j, &["item_count", "total"])),
        surovy: bez_tajomstiev(j),
    })
}

/// Detail zoznamu – údaje a jedna strana položiek.
#[derive(Debug, Clone, PartialEq)]
pub struct DetailZoznamu {
    pub zoznam: Zoznam,
    pub polozky: Vec<Polozka>,
}

pub fn rozober_detail_zoznamu(j: &Json) -> Option<DetailZoznamu> {
    let zoznam = rozober_zoznam(j)?;
    let polozky = match objekt(j, &["list"]) {
        Some(z) if !matches!(j.kluc("items"), Some(Json::Pole(_))) => rozober_polozky(z),
        _ => match j.kluc("items") {
            Some(p @ Json::Pole(_)) => rozober_polozky(p),
            _ => Vec::new(),
        },
    };
    // surový objekt zoznamu bez položiek (tie sú rozobraté vedľa)
    let surovy = match zoznam.surovy {
        Json::Objekt(o) => Json::Objekt(o.into_iter().filter(|(k, _)| k != "items").collect()),
        v => v,
    };
    Some(DetailZoznamu { zoznam: Zoznam { surovy, ..zoznam }, polozky })
}

// ------------------------------------------------------------------------------------------- katalóg

/// Žáner katalógu.
#[derive(Debug, Clone, PartialEq)]
pub struct Zaner {
    pub id: Option<String>,
    /// `name`, `title` – preložený podľa `lang`, ak ho služba má
    pub nazov: Option<String>,
    pub surovy: Json,
}

pub fn rozober_zanre(j: &Json) -> Vec<Zaner> {
    prvky_zoznamu(j)
        .into_iter()
        .filter_map(|z| match z {
            Json::Objekt(_) => Some(Zaner {
                id: text(z, &["id", "slug"]),
                nazov: text(z, &["name", "title"]),
                surovy: z.clone(),
            }),
            v => v.neprazdny_text().map(|t| Zaner { id: None, nazov: Some(t), surovy: v.clone() }),
        })
        .collect()
}

/// Sezóna seriálu v katalógu.
#[derive(Debug, Clone, PartialEq)]
pub struct SezonaKatalogu {
    pub cislo: Option<u32>,
    pub nazov: Option<String>,
    /// `episode_count`
    pub dielov: Option<u32>,
    pub ids: Identifikatory,
    pub surovy: Json,
}

/// Seriál so sezónami (`GET /catalog/shows/{id}`).
#[derive(Debug, Clone, PartialEq)]
pub struct DetailSerialu {
    pub serial: Polozka,
    pub sezony: Vec<SezonaKatalogu>,
}

pub fn rozober_detail_serialu(j: &Json) -> Option<DetailSerialu> {
    let s = objekt(j, &["show"]).filter(|_| j.kluc("title").is_none()).unwrap_or(j);
    let mut serial = rozober_polozku(s)?;
    serial.druh.get_or_insert(DruhMedia::Serial);
    let sezony = match s.kluc("seasons").or_else(|| j.kluc("seasons")) {
        Some(Json::Pole(p)) => p
            .iter()
            .filter(|z| matches!(z, Json::Objekt(_)))
            .map(|z| SezonaKatalogu {
                cislo: cislo(z, &["number", "season_number", "season"]),
                nazov: text(z, &["title", "name"]),
                dielov: cislo(z, &["episode_count", "episodes_count", "aired_episodes"]).or_else(|| match z
                    .kluc("episodes")
                {
                    Some(Json::Pole(e)) => Some(e.len() as u32),
                    _ => None,
                }),
                ids: Identifikatory::z_json(z),
                surovy: z.clone(),
            })
            .collect(),
        _ => Vec::new(),
    };
    Some(DetailSerialu { serial, sezony })
}

// ---------------------------------------------------------------------- stav zaradenia, štatistiky

/// Stav titulu v „chcem vidieť“, obľúbených alebo hodnoteniach (`…/status`) – polia **\[H\]**.
#[derive(Debug, Clone, PartialEq)]
pub struct StavZaradenia {
    /// titul je v zozname (alebo je ohodnotený)
    pub je: Option<bool>,
    /// hodnotenie 1–10 (pri hodnoteniach)
    pub hodnotenie: Option<u8>,
    pub surovy: Json,
}

pub fn rozober_stav_zaradenia(j: &Json) -> StavZaradenia {
    let hodnotenie = match j.kluc("rating") {
        Some(Json::Objekt(_)) => j.kluc("rating").and_then(|r| cislo(r, &["rating", "value", "score"])),
        _ => cislo(j, &["rating", "value", "score"]),
    }
    .filter(|h| (1..=10).contains(h));
    let je = match j {
        Json::Bool(b) => Some(*b),
        _ => logicka(
            j,
            &[
                "in_watchlist",
                "in_favorites",
                "is_favorite",
                "favorite",
                "favorited",
                "watchlisted",
                "in_list",
                "listed",
                "exists",
                "present",
                "rated",
                "is_rated",
                "status",
            ],
        ),
    }
    .or(hodnotenie.map(|_| true));
    StavZaradenia { je, hodnotenie, surovy: bez_tajomstiev(j) }
}

/// Štatistiky sledovania (`GET /tracking/stats`) – polia **\[H\]**, celý objekt v `surovy`.
#[derive(Debug, Clone, PartialEq)]
pub struct Statistiky {
    /// pozreté filmy (`movies` ako číslo, `movies.watched`, `movies_watched`)
    pub filmov: Option<u64>,
    /// pozreté diely
    pub dielov: Option<u64>,
    /// čas pozerania v minútach (`minutes`, `watch_time_minutes`, `total_minutes`)
    pub minut: Option<u64>,
    pub surovy: Json,
}

impl Statistiky {
    /// Číslo zo surového JSON po ceste kľúčov (napr. `["shows", "watched"]`).
    pub fn cislo(&self, cesta: &[&str]) -> Option<u64> {
        cesta.iter().try_fold(&self.surovy, |j, k| j.kluc(k))?.cele()
    }
}

pub fn rozober_statistiky(j: &Json) -> Statistiky {
    let pocet = |k: &str, plochy: &str| {
        j.kluc(k)
            .and_then(|v| v.cele().or_else(|| v.kluc("watched").or_else(|| v.kluc("plays"))?.cele()))
            .or_else(|| j.kluc(plochy)?.cele())
    };
    Statistiky {
        filmov: pocet("movies", "movies_watched"),
        dielov: pocet("episodes", "episodes_watched"),
        minut: cislo(j, &["minutes", "watch_time_minutes", "total_minutes", "watched_minutes"]),
        surovy: bez_tajomstiev(j),
    }
}

// ------------------------------------------------------------------------------------- tokeny rozhrania

/// Token rozhrania v zozname (`GET /tokens` – bez tajomstiev).
#[derive(Debug, Clone, PartialEq)]
pub struct TokenRozhrania {
    pub id: String,
    pub nazov: Option<String>,
    /// `created_at`
    pub vytvoreny: Option<String>,
    /// `last_used_at`
    pub naposledy: Option<String>,
    /// `expires_at`
    pub plati_do: Option<String>,
    /// celý objekt bez tajných textov
    pub surovy: Json,
}

pub fn rozober_token_rozhrania(j: &Json) -> Option<TokenRozhrania> {
    let t = objekt(j, &["token_info", "api_token"]).unwrap_or(j);
    Some(TokenRozhrania {
        id: text(t, &["id", "uuid", "token_id"])?,
        nazov: text(t, &["name", "label", "title"]),
        vytvoreny: text(t, &["created_at", "created"]),
        naposledy: text(t, &["last_used_at", "last_used"]),
        plati_do: text(t, &["expires_at", "expires"]),
        surovy: bez_tajomstiev(j),
    })
}

/// Nový token rozhrania – tajný text služba vráti **len raz**; `Debug` ho nevypíše.
#[derive(Debug, Clone, PartialEq)]
pub struct NovyToken {
    pub token: TokenRozhrania,
    pub tajomstvo: Tajomstvo,
}

/// Rozloží odpoveď `POST /tokens`; bez tajného textu alebo id → `None` (chyba odpoveď neopíše – mohla by
/// obsahovať tajomstvo).
pub fn rozober_novy_token(j: &Json) -> Option<NovyToken> {
    let tajne = ["token", "secret", "plain_text", "plaintext", "access_token", "key", "value"];
    let najdi = |o: &Json| {
        tajne.iter().find_map(|k| match o.kluc(k)? {
            Json::Text(t) => Tajomstvo::nove(t),
            _ => None,
        })
    };
    let tajomstvo = najdi(j).or_else(|| najdi(objekt(j, &["token", "api_token", "data"])?))?;
    let mut token = rozober_token_rozhrania(j)
        .or_else(|| rozober_token_rozhrania(objekt(j, &["token", "api_token", "data"])?))?;
    // „value“ nie je v zozname tajných kľúčov všeobecne – tu áno
    if let Json::Objekt(o) = &mut token.surovy {
        o.retain(|(k, _)| k != "value");
    }
    Some(NovyToken { token, tajomstvo })
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn j(t: &str) -> Json {
        json::rozober(t.as_bytes()).unwrap()
    }

    #[test]
    fn identifikatory_a_ciele() {
        let i = Identifikatory { tmdb: Some(603), imdb: Some("tt0133093".into()), ..Default::default() };
        assert_eq!(i.json().zapis(), r#"{"tmdb":603,"imdb":"tt0133093"}"#);
        assert_eq!(Identifikatory::vlastne("42").json().zapis(), r#"{"id":42}"#);
        assert_eq!(Identifikatory::vlastne("ab-1").json().zapis(), r#"{"id":"ab-1"}"#);
        assert_eq!(
            Identifikatory::vlastne("007").json().zapis(),
            r#"{"id":"007"}"#,
            "úvodná nula ostane text"
        );
        assert!(Identifikatory::default().prazdne());
        assert_eq!(Identifikatory::tmdb_z_textu(" 1399 "), Some(Identifikatory::tmdb(1399)));
        assert_eq!(Identifikatory::tmdb_z_textu("x"), None);
        // tmdb ako text aj číslo, ids vnorené aj ploché
        let r = Identifikatory::z_json(&j(r#"{"ids":{"tmdb":"1399","trakt":1390},"imdb_id":"tt0944947"}"#));
        assert_eq!((r.tmdb, r.trakt, r.imdb.as_deref()), (Some(1399), Some(1390), Some("tt0944947")));

        let d = Ciel::Diel { serial: Identifikatory::tmdb(1399), sezona: 1, cislo: 2 };
        assert_eq!(d.json().zapis(), r#"{"show":{"tmdb":1399},"episode":{"season":1,"number":2}}"#);
        let s = Ciel::Sezona { serial: Identifikatory::tvdb(121361), sezona: 3 };
        assert_eq!(s.json().zapis(), r#"{"show":{"tvdb":121361},"season":3}"#);
        for c in [d.clone(), s, Ciel::Film(i.clone()), Ciel::Serial(Identifikatory::trakt(1))] {
            assert_eq!(Ciel::z_json(&c.json()), Some(c.clone()), "{c:?}");
        }
        assert_eq!(Ciel::z_json(&j(r#"{"movie":{}}"#)), None, "bez identifikátorov");
        // ten istý titul podľa spoločného identifikátora
        let a = Ciel::Film(Identifikatory::tmdb(603));
        assert!(a.rovnaky_titul(&Ciel::Film(i.clone())));
        assert!(!a.rovnaky_titul(&Ciel::Film(Identifikatory::imdb("tt0133093"))), "bez spoločného kľúča");
        assert!(!a.rovnaky_titul(&Ciel::Serial(Identifikatory::tmdb(603))), "iný druh");
        assert!(!d.rovnaky_titul(&Ciel::Diel { serial: Identifikatory::tmdb(1399), sezona: 1, cislo: 3 }));
    }

    #[test]
    fn postup_a_hodnotenie() {
        assert_eq!(postup_json(42.46).zapis(), "42.5");
        assert_eq!(postup_json(130.0).zapis(), "100.0");
        assert_eq!(postup_json(-3.0).zapis(), "0.0");
        assert_eq!(postup_json(f64::NAN).zapis(), "0.0");
        assert!(Hodnotenie::nove(0).is_err() && Hodnotenie::nove(11).is_err());
        assert_eq!(Hodnotenie::nove(10).unwrap().hodnota(), 10);
        assert_eq!(Akcia::z_textu("clear"), Some(Akcia::Zrus));
        assert_eq!(Akcia::z_textu("seek"), None);
    }

    #[test]
    fn polozky_tolerantne() {
        // záznam histórie s vnoreným seriálom a dielom
        let p = rozober_polozku(&j(r#"{"id":9,"watched_at":"2026-12-01T20:00:00Z","type":"episode",
            "show":{"title":"Skusobny serial","year":2011,"ids":{"tmdb":1399}},
            "episode":{"season":1,"number":2,"title":"Druhy","ids":{"tmdb":63057}},"nove_pole":[1]}"#))
        .unwrap();
        assert_eq!(p.druh, Some(DruhMedia::Diel));
        assert_eq!(
            (p.nazov.as_deref(), p.rok, p.ids.tmdb),
            (Some("Skusobny serial"), Some(2011), Some(1399))
        );
        let d = p.diel.unwrap();
        assert_eq!(
            (d.sezona, d.cislo, d.nazov.as_deref(), d.ids.tmdb),
            (Some(1), Some(2), Some("Druhy"), Some(63057))
        );
        assert_eq!(p.cas.as_deref(), Some("2026-12-01T20:00:00Z"));
        // plochý titul katalógu
        let p = rozober_polozku(&j(r#"{"id":"m1","type":"movie","title":"Film","release_date":"2019-05-01",
            "tmdb_id":"550","poster_url":"/p.jpg","overview":"Dej","progress":37.5}"#))
        .unwrap();
        assert_eq!(p.druh, Some(DruhMedia::Film));
        assert_eq!((p.rok, p.ids.tmdb, p.ids.id.as_deref()), (Some(2019), Some(550), Some("m1")));
        assert_eq!(
            (p.plagat.as_deref(), p.popis.as_deref(), p.postup),
            (Some("/p.jpg"), Some("Dej"), Some(37.5))
        );
        // obaly zoznamov
        assert_eq!(rozober_polozky(&j(r#"{"results":[{"title":"A"},3,{"title":"B"}]}"#)).len(), 2);
        assert_eq!(rozober_polozky(&j(r#"[{"movie":{"title":"A"}}]"#))[0].druh, Some(DruhMedia::Film));
        assert!(rozober_polozky(&j(r#"{"nic":1}"#)).is_empty());
        // plochý nadchádzajúci diel
        let p = rozober_polozku(&j(r#"{"type":"episode","show_title":"S","title":"D","season_number":2,
            "episode_number":5,"air_date":"2026-12-24","show_ids":{"tmdb":7}}"#))
        .unwrap();
        assert_eq!((p.nazov.as_deref(), p.ids.tmdb), (Some("S"), Some(7)));
        assert_eq!(p.diel.as_ref().map(|d| (d.sezona, d.cislo)), Some((Some(2), Some(5))));
    }

    #[test]
    fn stav_sync_zaradenie() {
        let s = rozober_stav(&j(r#"{"watched":false,"progress":{"completed":3,"total":10},
            "next_episode":{"season":1,"number":4}}"#));
        assert_eq!((s.pozrete, s.pozretych_dielov, s.dielov), (Some(false), Some(3), Some(10)));
        assert_eq!(s.dalsi_diel.map(|d| (d.sezona, d.cislo)), Some((Some(1), Some(4))));
        let s = rozober_stav(&j(r#"{"completed":10,"aired":10,"plays":2}"#));
        assert_eq!((s.pozrete, s.pozreti), (Some(true), Some(2)));
        let s = rozober_stav(&j(r#"{"state":{"is_watched":true,"position":90}}"#));
        assert_eq!((s.pozrete, s.miesto_ms), (Some(true), Some(90_000)));

        let v = rozober_sync(&j(
            r#"{"added":{"movies":2,"episodes":3},"not_found":{"movies":[{"tmdb":1}],"episodes":[]}}"#,
        ));
        assert_eq!((v.pridane, v.nenajdene), (5, 1));
        let v = rozober_sync(&j(r#"{"removed":4,"not_found":0}"#));
        assert_eq!((v.pridane, v.odobrane, v.nenajdene), (0, 4, 0));

        assert_eq!(rozober_stav_zaradenia(&j(r#"{"in_watchlist":true}"#)).je, Some(true));
        assert_eq!(rozober_stav_zaradenia(&j("false")).je, Some(false));
        let h = rozober_stav_zaradenia(&j(r#"{"rating":{"value":8}}"#));
        assert_eq!((h.je, h.hodnotenie), (Some(true), Some(8)));
        assert_eq!(rozober_stav_zaradenia(&j(r#"{"rating":42}"#)).hodnotenie, None, "mimo 1–10");
    }

    #[test]
    fn zoznamy_a_katalog() {
        let d = rozober_detail_zoznamu(&j(r#"{"id":5,"name":"Vecer","visibility":"private","item_count":3,
            "items":[{"movie":{"title":"A","ids":{"tmdb":1}}},{"show":{"title":"B"}}]}"#))
        .unwrap();
        assert_eq!((d.zoznam.id.as_str(), d.zoznam.pocet, d.polozky.len()), ("5", Some(3), 2));
        assert_eq!(d.zoznam.viditelnost, Some(Viditelnost::Sukromny));
        assert_eq!(rozober_zoznam(&j(r#"{"name":"bez id"}"#)), None);
        let s = rozober_detail_serialu(&j(
            r#"{"id":"s1","title":"Serial","seasons":[{"number":1,"episode_count":8},
            {"season_number":2,"episodes":[{},{}]}]}"#,
        ))
        .unwrap();
        assert_eq!(s.serial.druh, Some(DruhMedia::Serial));
        assert_eq!(
            s.sezony.iter().map(|z| (z.cislo, z.dielov)).collect::<Vec<_>>(),
            [(Some(1), Some(8)), (Some(2), Some(2))]
        );
        let z = rozober_zanre(&j(r#"{"genres":[{"id":18,"name":"Drama"},"Komedia"]}"#));
        assert_eq!(z.iter().map(|z| z.nazov.clone().unwrap()).collect::<Vec<_>>(), ["Drama", "Komedia"]);
        let st = rozober_statistiky(&j(r#"{"movies":{"watched":12},"episodes_watched":40,"minutes":3000}"#));
        assert_eq!((st.filmov, st.dielov, st.minut), (Some(12), Some(40), Some(3000)));
        assert_eq!(st.cislo(&["movies", "watched"]), Some(12));
    }

    #[test]
    fn tajomstva_sa_nevypisu() {
        let n =
            rozober_novy_token(&j(r#"{"id":"t1","name":"krabicka 1","token":"TAJNE-123","created_at":"x"}"#))
                .unwrap();
        assert_eq!(n.tajomstvo.odhal(), "TAJNE-123");
        let vypis = format!("{n:?}");
        assert!(!vypis.contains("TAJNE-123"), "{vypis}");
        let n = rozober_novy_token(&j(r#"{"token":{"id":7,"value":"TAJNE-456"}}"#)).unwrap();
        assert_eq!((n.token.id.as_str(), n.tajomstvo.odhal()), ("7", "TAJNE-456"));
        assert!(!format!("{n:?}").contains("TAJNE-456"));
        assert_eq!(rozober_novy_token(&j(r#"{"id":"t1"}"#)), None);
        assert!(Tajomstvo::nove("a\r\nX-Iny: 1").is_none() && Tajomstvo::nove("  ").is_none());
        let p =
            rozober_pouzivatela(&j(r#"{"user":{"id":3,"username":"Janko","email":"e@x"},"api_key":"K"}"#));
        assert_eq!(p.id.as_deref(), Some("3"));
        assert!(!format!("{p:?}").contains("Janko") && !format!("{p:?}").contains('K'));
        assert_eq!(p.surovy.kluc("api_key"), None);
        let pr = rozober_problem(429, br#"{"error":{"code":"rate_limited","message":"pomalsie"}}"#);
        assert_eq!((pr.kod.as_deref(), pr.sprava.as_deref()), (Some("rate_limited"), Some("pomalsie")));
        assert_eq!(rozober_problem(502, b"<html>").stav, 502);
    }
}
