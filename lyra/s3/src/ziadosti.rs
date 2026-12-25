//! Požiadavky rozhrania S3 – **čisté**: z údajov vznikne metóda, cesta a telo JSON, nič sa neposiela.
//! Odoslanie, token a obnovu robí [`crate::Klient`]; vďaka tomu sa tvar každej požiadavky dá overiť bez siete.
//!
//! Cesty sú za predponou rozhrania ([`crate::PREDPONA`], `/api/v1`) – okrem stavu servera (`/health`, `/ready`),
//! ktorý je v koreni servera ([`Ziadost::koren`]); identifikátory v ceste sa kódujú podľa RFC 3986 (§2.1,
//! [`orchidea_media::odkaz::zakoduj`]).

use orchidea_media::json::Json;
use orchidea_media::odkaz::zakoduj;
use orchidea_siet::http::Metoda;

use crate::schopnosti::Schopnosti;
use crate::typy::{BlokRozlozenia, nastavenia_sluzby_json, rozlozenie_json};

/// Typ tela požiadavky a odpovede rozhrania.
pub const JSON: &str = "application/json";
/// Typ odpovede s chybou (RFC 9457) – klient ju prijíma spolu s JSON.
pub const PRIJIMA_JSON: &str = "application/json, application/problem+json";
/// Typ prúdu udalostí (WHATWG HTML – server-sent events).
pub const PRUD_UDALOSTI: &str = "text/event-stream";

/// Jedna požiadavka na rozhranie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ziadost {
    pub metoda: Metoda,
    /// cesta za predponou rozhrania (začína „/“), aj s otázkou
    pub cesta: String,
    /// cesta je od koreňa servera, bez predpony rozhrania (`/health`, `/ready`)
    pub koren: bool,
    /// telo JSON
    pub telo: Option<String>,
    /// posiela sa s prístupovým tokenom (`Authorization: Bearer`)
    pub s_tokenom: bool,
    /// pole `Accept`
    pub prijima: &'static str,
}

impl Ziadost {
    fn nova(metoda: Metoda, cesta: String, telo: Option<Json>, s_tokenom: bool) -> Ziadost {
        Ziadost {
            metoda,
            cesta,
            koren: false,
            telo: telo.map(|t| t.zapis()),
            s_tokenom,
            prijima: PRIJIMA_JSON,
        }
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

/// Objekt JSON z dvojíc; `None` sa vynechá.
fn objekt(polia: Vec<(&str, Option<Json>)>) -> Json {
    Json::Objekt(polia.into_iter().filter_map(|(k, v)| Some((k.to_string(), v?))).collect())
}

/// `GET /health` v koreni servera – proces servera žije.
pub fn zdravie() -> Ziadost {
    Ziadost { koren: true, ..Ziadost::nova(Metoda::Get, "/health".into(), None, false) }
}

/// `GET /ready` v koreni servera – databáza a nástroje servera sú pripravené.
pub fn pripravenost() -> Ziadost {
    Ziadost { koren: true, ..Ziadost::nova(Metoda::Get, "/ready".into(), None, false) }
}

/// **H147:** `GET /setup` – stav prvého spustenia servera a šírky náhľadov obrázkov (`image_widths`); bez
/// prihlásenia, bez tokenu.
pub fn nastavenie() -> Ziadost {
    Ziadost::nova(Metoda::Get, "/setup".into(), None, false)
}

/// `POST /auth/pair/start` – nový kód párovania pre obrazovku TV.
pub fn parovanie_zacni(meno_zariadenia: &str, platforma: &str) -> Ziadost {
    let telo =
        objekt(vec![("device_name", Some(meno_zariadenia.into())), ("platform", Some(platforma.into()))]);
    Ziadost::nova(Metoda::Post, "/auth/pair/start".into(), Some(telo), false)
}

/// `POST /auth/pair/poll` – stav párovania kódu.
pub fn parovanie_over(kod: &str) -> Ziadost {
    Ziadost::nova(
        Metoda::Post,
        "/auth/pair/poll".into(),
        Some(objekt(vec![("code", Some(kod.into()))])),
        false,
    )
}

/// `POST /auth/refresh` – nová dvojica tokenov za obnovovací token (ten sa tým minie).
pub fn obnova(obnovovaci: &str, verzia_aplikacie: &str) -> Ziadost {
    let telo = objekt(vec![
        ("refresh_token", Some(obnovovaci.into())),
        ("app_version", Some(verzia_aplikacie.into())),
    ]);
    Ziadost::nova(Metoda::Post, "/auth/refresh".into(), Some(telo), false)
}

/// `POST /auth/logout` – odhlásenie zariadenia (bez tela, odpoveď 204).
pub fn odhlasenie() -> Ziadost {
    Ziadost::nova(Metoda::Post, "/auth/logout".into(), None, true)
}

/// `GET /me` – prihlásený používateľ.
pub fn ja() -> Ziadost {
    Ziadost::nova(Metoda::Get, "/me".into(), None, true)
}

/// `GET /me/track-preferences` – predvolené jazyky zvuku a titulkov používateľa (rozhranie 2.8). Tvar odpovede popis
/// rozhrania podrobne neurčuje – číta sa ako voľný objekt JSON ([`crate::Klient::preferencie_stop`]) **\[H\]**.
pub fn preferencie_stop() -> Ziadost {
    Ziadost::nova(Metoda::Get, "/me/track-preferences".into(), None, true)
}

/// `PUT /me/track-preferences` – uloží predvolené jazyky (telo je objekt JSON v tvare, aký vrátil server).
pub fn preferencie_stop_uloz(telo: &Json) -> Ziadost {
    Ziadost::nova(Metoda::Put, "/me/track-preferences".into(), Some(telo.clone()), true)
}

/// `GET /me/subtitle-style` – štýl titulkov používateľa (rozhranie 2.8; voľný objekt JSON **\[H\]**).
pub fn styl_titulkov() -> Ziadost {
    Ziadost::nova(Metoda::Get, "/me/subtitle-style".into(), None, true)
}

/// `PUT /me/subtitle-style` – uloží štýl titulkov (telo v tvare, aký vrátil server).
pub fn styl_titulkov_uloz(telo: &Json) -> Ziadost {
    Ziadost::nova(Metoda::Put, "/me/subtitle-style".into(), Some(telo.clone()), true)
}

/// `PUT /devices/{id}/capabilities` – profil schopností zariadenia.
pub fn schopnosti_uloz(zariadenie: &str, s: &Schopnosti) -> Ziadost {
    Ziadost::nova(Metoda::Put, format!("/devices/{}/capabilities", usek(zariadenie)), Some(s.json()), true)
}

/// Žiadosť o plán prehrávania.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlanZiadost {
    /// `media_item_id` – film alebo diel
    pub polozka: String,
    /// `media_file_id` – konkrétna verzia súboru (inak preferovaná)
    pub subor: Option<String>,
    /// `start_ms` – začať od
    pub zaciatok_ms: Option<u64>,
    /// `audio_stream` – index zvukového prúdu ([`crate::MoznostZvuku::prud`])
    pub zvukovy_prud: Option<u32>,
    /// `subtitle` – identifikátor titulkov ([`crate::TitulkyPlanu::id`])
    pub titulky: Option<String>,
    /// `capabilities` – profil len pre túto žiadosť (inak uložený profil zariadenia)
    pub schopnosti: Option<Schopnosti>,
    /// `device_id`
    pub zariadenie: Option<String>,
}

impl PlanZiadost {
    /// Plán pre položku s predvolenými voľbami servera.
    pub fn pre(polozka: &str) -> PlanZiadost {
        PlanZiadost { polozka: polozka.to_string(), ..PlanZiadost::default() }
    }
}

/// `POST /playback/plan`.
pub fn plan(z: &PlanZiadost) -> Ziadost {
    let telo = objekt(vec![
        ("media_item_id", Some(z.polozka.as_str().into())),
        ("media_file_id", z.subor.as_deref().map(Json::from)),
        ("start_ms", z.zaciatok_ms.map(Json::from)),
        ("audio_stream", z.zvukovy_prud.map(Json::from)),
        ("subtitle", z.titulky.as_deref().map(Json::from)),
        ("capabilities", z.schopnosti.as_ref().map(Schopnosti::json)),
        ("device_id", z.zariadenie.as_deref().map(Json::from)),
    ]);
    Ziadost::nova(Metoda::Post, "/playback/plan".into(), Some(telo), true)
}

/// Udalosť hlásenia priebehu (`event`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UdalostPriebehu {
    Start,
    /// pravidelne každých [`INTERVAL_PRIEBEHU`]
    Priebeh,
    Pauza,
    Posun,
    Stop,
}

impl UdalostPriebehu {
    pub fn text(self) -> &'static str {
        match self {
            UdalostPriebehu::Start => "start",
            UdalostPriebehu::Priebeh => "progress",
            UdalostPriebehu::Pauza => "pause",
            UdalostPriebehu::Posun => "seek",
            UdalostPriebehu::Stop => "stop",
        }
    }
}

/// Ako často hlásiť priebeh počas prehrávania (navyše pri pauze, posune a konci).
pub const INTERVAL_PRIEBEHU: std::time::Duration = std::time::Duration::from_secs(10);

/// Hlásenie priebehu prehrávania.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Priebeh {
    /// `media_item_id`
    pub polozka: String,
    /// `media_file_id`
    pub subor: Option<String>,
    pub pozicia_ms: u64,
    pub dlzka_ms: Option<u64>,
    pub udalost: UdalostPriebehu,
    /// `session_id` – relácia HLS z plánu
    pub relacia: Option<String>,
    /// `audio_language` – ISO 639-2 (napr. `slk`, `ces`, `eng`)
    pub jazyk_zvuku: Option<String>,
    /// `subtitle_language`
    pub jazyk_titulkov: Option<String>,
}

impl Priebeh {
    /// Hlásenie bez voliteľných polí.
    pub fn nove(polozka: &str, pozicia_ms: u64, udalost: UdalostPriebehu) -> Priebeh {
        Priebeh {
            polozka: polozka.to_string(),
            subor: None,
            pozicia_ms,
            dlzka_ms: None,
            udalost,
            relacia: None,
            jazyk_zvuku: None,
            jazyk_titulkov: None,
        }
    }
}

/// `PUT /playback/progress`.
pub fn priebeh(p: &Priebeh) -> Ziadost {
    let telo = objekt(vec![
        ("media_item_id", Some(p.polozka.as_str().into())),
        ("media_file_id", p.subor.as_deref().map(Json::from)),
        ("position_ms", Some(p.pozicia_ms.into())),
        ("duration_ms", p.dlzka_ms.map(Json::from)),
        ("event", Some(p.udalost.text().into())),
        ("session_id", p.relacia.as_deref().map(Json::from)),
        ("audio_language", p.jazyk_zvuku.as_deref().map(Json::from)),
        ("subtitle_language", p.jazyk_titulkov.as_deref().map(Json::from)),
    ]);
    Ziadost::nova(Metoda::Put, "/playback/progress".into(), Some(telo), true)
}

/// `GET /home` – domovská obrazovka.
pub fn domov() -> Ziadost {
    Ziadost::nova(Metoda::Get, "/home".into(), None, true)
}

/// `GET /me/home-layout` – rozloženie domova (poradie a skryté bloky).
pub fn rozlozenie_domova() -> Ziadost {
    Ziadost::nova(Metoda::Get, "/me/home-layout".into(), None, true)
}

/// `PUT /me/home-layout` – nové rozloženie domova ([`crate::typy::rozlozenie_json`]).
pub fn rozlozenie_domova_uloz(bloky: &[BlokRozlozenia]) -> Ziadost {
    Ziadost::nova(Metoda::Put, "/me/home-layout".into(), Some(rozlozenie_json(bloky)), true)
}

/// `GET /me/integrations` – prepojené služby (skupiny podľa rozšírení servera).
pub fn sluzby() -> Ziadost {
    Ziadost::nova(Metoda::Get, "/me/integrations".into(), None, true)
}

fn cesta_sluzby(skupina: &str, za: &str) -> String {
    format!("/me/integrations/{}{za}", usek(skupina))
}

/// `POST /me/integrations/{skupina}/account` – nový kód na prepojenie účtu služby.
pub fn sluzba_prepoj_zacni(skupina: &str) -> Ziadost {
    Ziadost::nova(Metoda::Post, cesta_sluzby(skupina, "/account"), None, true)
}

/// `POST /me/integrations/{skupina}/account/poll` – stav prepojenia (každých `interval` s, kým čaká).
pub fn sluzba_prepoj_over(skupina: &str) -> Ziadost {
    Ziadost::nova(Metoda::Post, cesta_sluzby(skupina, "/account/poll"), None, true)
}

/// `GET /me/integrations/{skupina}/account` – stav prepojenia účtu.
pub fn sluzba_prepojenie(skupina: &str) -> Ziadost {
    Ziadost::nova(Metoda::Get, cesta_sluzby(skupina, "/account"), None, true)
}

/// `DELETE /me/integrations/{skupina}` – odpojenie (zmaže všetky nastavenia používateľa pre skupinu).
pub fn sluzba_odpoj(skupina: &str) -> Ziadost {
    Ziadost::nova(Metoda::Delete, cesta_sluzby(skupina, ""), None, true)
}

/// `PUT /me/integrations/{skupina}` – nastavenia tokenom `{values, reset}` ([`nastavenia_sluzby_json`]).
pub fn sluzba_nastav(skupina: &str, hodnoty: &Json, obnov: &[&str]) -> Ziadost {
    Ziadost::nova(Metoda::Put, cesta_sluzby(skupina, ""), Some(nastavenia_sluzby_json(hodnoty, obnov)), true)
}

/// `POST /me/integrations/{skupina}/test` – overenie nastavení: navrhnuté `{values, reset}`, alebo `null` =
/// uložené nastavenia.
pub fn sluzba_over(skupina: &str, nastavenia: Option<(&Json, &[&str])>) -> Ziadost {
    let telo = nastavenia.map_or(Json::Null, |(h, o)| nastavenia_sluzby_json(h, o));
    Ziadost::nova(Metoda::Post, cesta_sluzby(skupina, "/test"), Some(telo), true)
}

/// Filter zoznamu položiek (`GET /items`); prázdne polia sa neposielajú.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FilterPoloziek {
    /// `kind` – `movie` alebo `series` ([`crate::DruhPolozky::text`]); **H172:** bez druhu server vráti filmy aj
    /// seriály (nie sezóny a diely – overené v kóde servera 9. 12. 2026)
    pub druh: Option<String>,
    /// `q` – hľadaný text
    pub hladaj: Option<String>,
    /// `genre`
    pub zaner: Option<String>,
    /// `person`
    pub osoba: Option<String>,
    /// `year`
    pub rok: Option<u32>,
    /// `resolution` – napr. `4k`
    pub rozlisenie: Option<String>,
    /// `hdr` **\[H\]** (posiela sa `true`/`false`)
    pub hdr: Option<bool>,
    /// `atmos` **\[H\]** (posiela sa `true`/`false`)
    pub atmos: Option<bool>,
    /// `audio_lang` – **jedna** hodnota (ISO 639-1/639-2); H172: hodnotu s čiarkou server nepreloží a filter
    /// potichu vynechá – viac jazykov len cez [`crate::kandidati::kombinacie`]
    pub jazyk_zvuku: Option<String>,
    /// `subtitle_lang`
    pub jazyk_titulkov: Option<String>,
    /// **H121: krajina pôvodu – len v krabičke**, server ju nevie (`claude/lyra-s3.md` 2.7): neposiela sa,
    /// [`crate::Klient::polozky`] stranu prefiltruje podľa [`crate::SuhrnPolozky::krajiny`] ([`ma_krajinu`])
    pub krajina: Option<String>,
    /// **H411: jazyk originálu – len v krabičke** (ISO 639-1), server ho nevie: neposiela sa, [`crate::Klient::polozky`]
    /// stranu prefiltruje ([`ma_jazyk_originalu`])
    pub jazyk_originalu: Option<String>,
    /// `sort` – `title`, `year`, `added`, `rating`
    pub triedenie: Option<String>,
    /// `order` – `asc`, `desc`
    pub poradie: Option<String>,
    /// `limit` – 1 až 200 (mimo rozsah sa obmedzí)
    pub limit: Option<u32>,
    /// `cursor` – z [`crate::StranaPoloziek::dalsi_kurzor`]
    pub kurzor: Option<String>,
}

/// **H121:** má položka krajinu pôvodu `k` (bez ohľadu na veľkosť písmen)? Filter krajiny v krabičke – server ho
/// nevie ([`FilterPoloziek::krajina`]).
pub fn ma_krajinu(p: &crate::SuhrnPolozky, k: &str) -> bool {
    let k = k.trim();
    // H217: „Krajina neznáma“ (kód ZZ vlastnej tabuľky krajín) = titul bez krajiny pôvodu
    if k.eq_ignore_ascii_case("ZZ") {
        return p.krajiny.is_empty();
    }
    // H411: titul bez krajiny pôvodu – odhad podľa písma pôvodného názvu ([`krajina_podla_pisma`])
    if p.krajiny.is_empty() {
        return krajina_podla_pisma(p).is_some_and(|x| x.eq_ignore_ascii_case(k));
    }
    p.krajiny.iter().any(|x| x.trim().eq_ignore_ascii_case(k) || x.trim().to_lowercase() == k.to_lowercase())
}

/// **H411 (vlastník 24. 12.: „vyhľadávanie nájde kórejský film, ktorý filter Krajina nenájde“):** krajina pôvodu
/// titulu, o ktorom pamäť krajín nič nevie (server S3 krajinu neposiela, zberač ju ešte nezistil), **odhadnutá
/// podľa písma** pôvodného názvu – len písma jedinej krajiny: hangul → `KR`, kana → `JP`, thajské → `TH`,
/// gréčtina → `GR`, hebrejské → `IL` **\[H\]** (čínske znaky a azbuku majú viaceré krajiny – nie). Len na filter;
/// krajinu titulu (detail, štatistika) to nemení.
pub fn krajina_podla_pisma(p: &crate::SuhrnPolozky) -> Option<&'static str> {
    let j = p.povodny_nazov.as_deref().and_then(jazyk_podla_pisma).or_else(|| jazyk_podla_pisma(&p.nazov))?;
    [("ko", "KR"), ("ja", "JP"), ("th", "TH"), ("el", "GR"), ("he", "IL")]
        .iter()
        .find(|(x, _)| *x == j)
        .map(|(_, k)| *k)
}

/// **H411 (vlastník 24. 12.: filter „Jazyk originálu“ – jazyk, v ktorom bol film natočený, nie jazyk zvukovej
/// stopy):** jazyk originálu titulu (ISO 639-1). Zdroj v tomto poradí:
/// 1. [`crate::SuhrnPolozky::jazyk_originalu`] – od servera (`original_language`) alebo doplnený hostiteľom
///    (zberač – TMDB `original_language`, Wikidata P364);
/// 2. **odhad podľa písma** pôvodného názvu (inak názvu): hangul → `ko`, kana → `ja`, čínske znaky bez kany → `zh`,
///    azbuka → `ru` (`uk` pri і ї є ґ, `sr` pri ђ ћ џ љ њ ј, `bg` pri ъ bez ы), gréčtina → `el`, thajské písmo → `th`,
///    hebrejské → `he`, arabské → `ar`, dévanágarí → `hi`. Z latinky sa jazyk spoľahlivo neodhadne (rovnaké písmená
///    má veľa jazykov) – len písmená, ktoré má jediný bežný jazyk: ř ů ě → `cs`, ő ű → `hu`, ł → `pl`,
///    ğ ı ş → `tr`, ã õ → `pt` **\[H\]**. Inak `None` – hostiteľ môže skúsiť krajinu pôvodu (KLÍČ).
///
/// Jazyk zvukovej stopy sa **nepoužíva** – dabing (český, slovenský) by jazyk originálu skreslil.
pub fn jazyk_originalu(p: &crate::SuhrnPolozky) -> Option<String> {
    if let Some(j) = p.jazyk_originalu.as_deref().map(str::trim).filter(|j| !j.is_empty()) {
        return Some(j.to_ascii_lowercase());
    }
    p.povodny_nazov
        .as_deref()
        .and_then(jazyk_podla_pisma)
        .or_else(|| jazyk_podla_pisma(&p.nazov))
        .map(String::from)
}

/// **H411:** jazyk textu podľa písma ([`jazyk_originalu`], bod 2).
pub fn jazyk_podla_pisma(t: &str) -> Option<&'static str> {
    let ma = |od: u32, po: u32| t.chars().any(|c| (od..=po).contains(&(c as u32)));
    if ma(0xAC00, 0xD7A3) || ma(0x1100, 0x11FF) || ma(0x3131, 0x318E) {
        return Some("ko");
    }
    if ma(0x3040, 0x30FF) {
        return Some("ja");
    }
    if ma(0x4E00, 0x9FFF) || ma(0x3400, 0x4DBF) {
        return Some("zh");
    }
    let m = t.to_lowercase();
    let je = |z: &str| m.chars().any(|c| z.contains(c));
    if ma(0x0400, 0x04FF) {
        return Some(if je("іїєґ") {
            "uk"
        } else if je("ђћџљњј") {
            "sr"
        } else if je("ъ") && !je("ыэё") {
            "bg"
        } else {
            "ru"
        });
    }
    let pisma: [(u32, u32, &str); 5] = [
        (0x0370, 0x03FF, "el"),
        (0x0E00, 0x0E7F, "th"),
        (0x0590, 0x05FF, "he"),
        (0x0600, 0x06FF, "ar"),
        (0x0900, 0x097F, "hi"),
    ];
    if let Some(&(_, _, j)) = pisma.iter().find(|(od, po, _)| ma(*od, *po)) {
        return Some(j);
    }
    let latinka: [(&str, &str); 5] = [("řůě", "cs"), ("őű", "hu"), ("ł", "pl"), ("ğış", "tr"), ("ãõ", "pt")];
    latinka.iter().find(|(z, _)| je(z)).map(|(_, j)| *j)
}

/// **H411:** má položka jazyk originálu `j` (ISO 639-1, bez ohľadu na veľkosť písmen)? Filter v krabičke.
pub fn ma_jazyk_originalu(p: &crate::SuhrnPolozky, j: &str) -> bool {
    jazyk_originalu(p).is_some_and(|x| x.eq_ignore_ascii_case(j.trim()))
}

/// `GET /genres` – žánre knižnice (filter Filmov, dohoda C/F 7. 12.).
pub fn zanre() -> Ziadost {
    Ziadost::nova(Metoda::Get, "/genres".into(), None, true)
}

/// `GET /items` s filtrom a kurzorom.
pub fn polozky(f: &FilterPoloziek) -> Ziadost {
    let ano_nie = |b: bool| if b { "true" } else { "false" }.to_string();
    let parametre: [(&str, Option<String>); 14] = [
        ("kind", f.druh.clone()),
        ("q", f.hladaj.clone()),
        ("genre", f.zaner.clone()),
        ("person", f.osoba.clone()),
        ("year", f.rok.map(|r| r.to_string())),
        ("resolution", f.rozlisenie.clone()),
        ("hdr", f.hdr.map(ano_nie)),
        ("atmos", f.atmos.map(ano_nie)),
        ("audio_lang", f.jazyk_zvuku.clone()),
        ("subtitle_lang", f.jazyk_titulkov.clone()),
        ("sort", f.triedenie.clone()),
        ("order", f.poradie.clone()),
        ("limit", f.limit.map(|l| l.clamp(1, 200).to_string())),
        ("cursor", f.kurzor.clone()),
    ];
    let otazka: Vec<String> = parametre
        .iter()
        .filter_map(|(k, v)| Some(format!("{k}={}", zakoduj(v.as_deref().filter(|v| !v.is_empty())?))))
        .collect();
    let cesta = if otazka.is_empty() { "/items".to_string() } else { format!("/items?{}", otazka.join("&")) };
    Ziadost::nova(Metoda::Get, cesta, None, true)
}

/// `GET /items/{id}` – detail položky.
pub fn polozka(id: &str) -> Ziadost {
    Ziadost::nova(Metoda::Get, format!("/items/{}", usek(id)), None, true)
}

/// `GET /items/{id}/children` – sezóny seriálu alebo diely sezóny.
pub fn deti(id: &str) -> Ziadost {
    Ziadost::nova(Metoda::Get, format!("/items/{}/children", usek(id)), None, true)
}

/// `POST /items/{id}/watched` (`pozrete = true`) alebo `DELETE` – označiť položku ako pozretú / nepozretú.
pub fn pozrete(id: &str, pozrete: bool) -> Ziadost {
    let m = if pozrete { Metoda::Post } else { Metoda::Delete };
    Ziadost::nova(m, format!("/items/{}/watched", usek(id)), None, true)
}

/// **H172:** `GET /genres?kind=…` – žánre knižnice s počtom titulov; `druh` = `movie` alebo `series`, `None` = oba.
pub fn zanre_druhu(druh: Option<&str>) -> Ziadost {
    let cesta = match druh.filter(|d| !d.is_empty()) {
        Some(d) => format!("/genres?kind={}", zakoduj(d)),
        None => "/genres".into(),
    };
    Ziadost::nova(Metoda::Get, cesta, None, true)
}

// ------------------------------------------------------------------------- H172: zoznamy a označenia

/// `PUT /items/{id}/favorite` (`zapnut`) alebo `DELETE` – titul do obľúbených používateľa / z nich (204).
pub fn oblubene(id: &str, zapnut: bool) -> Ziadost {
    let m = if zapnut { Metoda::Put } else { Metoda::Delete };
    Ziadost::nova(m, format!("/items/{}/favorite", usek(id)), None, true)
}

/// `PUT /items/{id}/watchlist` (`zapnut`) alebo `DELETE` – titul do zoznamu „chcem vidieť“ / z neho (204).
pub fn chcem_vidiet(id: &str, zapnut: bool) -> Ziadost {
    let m = if zapnut { Metoda::Put } else { Metoda::Delete };
    Ziadost::nova(m, format!("/items/{}/watchlist", usek(id)), None, true)
}

/// `GET /me/lists` – zoznamy prihláseného používateľa (obľúbené, chcem vidieť, vlastné) a zdieľané od iných.
pub fn zoznamy() -> Ziadost {
    Ziadost::nova(Metoda::Get, "/me/lists".into(), None, true)
}

/// `GET /lists/{id}` – zoznam a všetky jeho tituly v poradí zoznamu.
pub fn zoznam(id: &str) -> Ziadost {
    Ziadost::nova(Metoda::Get, format!("/lists/{}", usek(id)), None, true)
}

/// `POST /me/lists` `{name, description?, visibility?}` – nový vlastný zoznam (201). **Nie je idempotentný** – po
/// chybe siete sa neopakuje (vrstva siete opakuje len idempotentné požiadavky).
pub fn zoznam_novy(meno: &str, popis: Option<&str>, viditelnost: Option<&str>) -> Ziadost {
    let telo = objekt(vec![
        ("name", Some(meno.into())),
        ("description", popis.map(Json::from)),
        ("visibility", viditelnost.map(Json::from)),
    ]);
    Ziadost::nova(Metoda::Post, "/me/lists".into(), Some(telo), true)
}

/// `PATCH /lists/{id}` – zmena mena, popisu alebo viditeľnosti (len majiteľ; pri obľúbených a chcem vidieť len
/// viditeľnosť); `None` = nemení sa.
pub fn zoznam_uprav(id: &str, meno: Option<&str>, popis: Option<&str>, viditelnost: Option<&str>) -> Ziadost {
    let telo = objekt(vec![
        ("name", meno.map(Json::from)),
        ("description", popis.map(Json::from)),
        ("visibility", viditelnost.map(Json::from)),
    ]);
    Ziadost::nova(Metoda::Patch, format!("/lists/{}", usek(id)), Some(telo), true)
}

/// `DELETE /lists/{id}` – zmaže vlastný zoznam (obľúbené a chcem vidieť sa zmazať nedajú – server odmietne).
pub fn zoznam_zmaz(id: &str) -> Ziadost {
    Ziadost::nova(Metoda::Delete, format!("/lists/{}", usek(id)), None, true)
}

/// `PUT /lists/{id}/items/{polozka}` (`pridat`) alebo `DELETE` – titul do zoznamu / zo zoznamu (204).
pub fn zoznam_polozka(zoznam: &str, polozka: &str, pridat: bool) -> Ziadost {
    let m = if pridat { Metoda::Put } else { Metoda::Delete };
    Ziadost::nova(m, format!("/lists/{}/items/{}", usek(zoznam), usek(polozka)), None, true)
}

/// `PUT /lists/{id}/order` `{items: […]}` – nové poradie titulov vlastného zoznamu.
pub fn zoznam_poradie(zoznam: &str, polozky: &[&str]) -> Ziadost {
    let telo = objekt(vec![("items", Some(Json::Pole(polozky.iter().map(|p| Json::from(*p)).collect())))]);
    Ziadost::nova(Metoda::Put, format!("/lists/{}/order", usek(zoznam)), Some(telo), true)
}

/// `DELETE /hls/{id}` – koniec relácie HLS (server prestane pripravovať úseky).
pub fn hls_koniec(relacia: &str) -> Ziadost {
    Ziadost::nova(Metoda::Delete, format!("/hls/{}", usek(relacia)), None, true)
}

/// `GET /events` – prúd udalostí servera (`text/event-stream`).
pub fn udalosti() -> Ziadost {
    Ziadost { prijima: PRUD_UDALOSTI, ..Ziadost::nova(Metoda::Get, "/events".into(), None, true) }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// **H411:** jazyk originálu podľa písma (vymyslené názvy) – latinka bez jednoznačných písmen nevedno.
    #[test]
    fn jazyk_originalu_podla_pisma() {
        for (t, j) in [
            ("고요한 밤", Some("ko")),
            ("しずかな よる", Some("ja")),
            ("静夜", Some("zh")),
            ("Тихая ночь", Some("ru")),
            ("Тиха ніч", Some("uk")),
            ("Ήσυχη νύχτα", Some("el")),
            ("Tichá noc ve dvoře", Some("cs")),
            ("Csendes éjszakő", Some("hu")),
            ("Silent Night", None),
            ("Tichá noc", None),
        ] {
            assert_eq!(jazyk_podla_pisma(t), j, "{t}");
        }
    }

    #[test]
    fn tvar_poziadaviek() {
        let z = parovanie_zacni("Obývačka \"TV\"", "linux");
        assert_eq!((z.metoda, z.cesta.as_str(), z.s_tokenom), (Metoda::Post, "/auth/pair/start", false));
        assert_eq!(z.telo.as_deref(), Some(r#"{"device_name":"Obývačka \"TV\"","platform":"linux"}"#));
        assert_eq!(
            obnova("r1", "0.1.0").telo.as_deref(),
            Some(r#"{"refresh_token":"r1","app_version":"0.1.0"}"#)
        );
        let p = plan(&PlanZiadost {
            zaciatok_ms: Some(0),
            titulky: Some("ext_9".into()),
            ..PlanZiadost::pre("m1")
        });
        assert_eq!(p.telo.as_deref(), Some(r#"{"media_item_id":"m1","start_ms":0,"subtitle":"ext_9"}"#));
        assert!(p.s_tokenom);
        let mut pr = Priebeh::nove("m1", 61_000, UdalostPriebehu::Pauza);
        pr.jazyk_zvuku = Some("slk".into());
        pr.relacia = Some("s1".into());
        let z = priebeh(&pr);
        assert_eq!((z.metoda, z.cesta.as_str()), (Metoda::Put, "/playback/progress"));
        assert_eq!(
            z.telo.as_deref(),
            Some(
                r#"{"media_item_id":"m1","position_ms":61000,"event":"pause","session_id":"s1","audio_language":"slk"}"#
            )
        );
        assert_eq!(udalosti().prijima, PRUD_UDALOSTI);
        assert!(zdravie().koren && pripravenost().koren && !domov().koren, "stav servera je v koreni");
        let z = odhlasenie();
        assert_eq!(
            (z.metoda, z.cesta.as_str(), z.telo.clone(), z.s_tokenom),
            (Metoda::Post, "/auth/logout", None, true)
        );
        let b = [BlokRozlozenia { id: "b1".into(), nazov: None, skryty: true }];
        let z = rozlozenie_domova_uloz(&b);
        assert_eq!((z.metoda, z.cesta.as_str()), (Metoda::Put, "/me/home-layout"));
        assert_eq!(z.telo.as_deref(), Some(r#"{"blocks":[{"id":"b1","hidden":true}]}"#));
        let z = sluzba_prepoj_over("skupina/1");
        assert_eq!(
            (z.metoda, z.cesta.as_str(), z.telo.clone()),
            (Metoda::Post, "/me/integrations/skupina%2F1/account/poll", None)
        );
        assert_eq!(sluzba_odpoj("s").metoda, Metoda::Delete);
        assert_eq!(sluzba_odpoj("s").cesta, "/me/integrations/s");
        assert_eq!(sluzba_over("s", None).telo.as_deref(), Some("null"), "overenie uložených nastavení");
        let h = Json::Objekt(vec![("api_key".into(), "".into())]);
        let z = sluzba_nastav("s", &h, &["sync"]);
        assert_eq!(
            (z.metoda, z.telo.as_deref()),
            (Metoda::Put, Some(r#"{"values":{"api_key":""},"reset":["sync"]}"#))
        );
        assert_eq!(hls_koniec("s/1").cesta, "/hls/s%2F1");
        assert_eq!(
            (pozrete("m1", true).metoda, pozrete("m1", true).cesta.as_str()),
            (Metoda::Post, "/items/m1/watched")
        );
        assert_eq!(pozrete("m1", false).metoda, Metoda::Delete);
        assert_eq!(polozka("..").cesta, "/items/%2E%2E", "identifikátor nikdy neskočí v ceste");
        assert_eq!(deti("serial 1").cesta, "/items/serial%201/children");
        assert_eq!(schopnosti_uloz("17", &Schopnosti::nove()).metoda, Metoda::Put);
        assert_eq!(schopnosti_uloz("17", &Schopnosti::nove()).cesta, "/devices/17/capabilities");
    }

    #[test]
    fn h172_zoznamy_a_oznacenia() {
        let t = |z: Ziadost| (z.metoda, z.cesta, z.telo, z.s_tokenom);
        assert_eq!(t(oblubene("m 1", true)), (Metoda::Put, "/items/m%201/favorite".into(), None, true));
        assert_eq!(oblubene("m1", false).metoda, Metoda::Delete);
        assert_eq!(t(chcem_vidiet("m1", true)), (Metoda::Put, "/items/m1/watchlist".into(), None, true));
        assert_eq!(chcem_vidiet("m1", false).metoda, Metoda::Delete);
        assert_eq!(t(zoznamy()), (Metoda::Get, "/me/lists".into(), None, true));
        assert_eq!(zoznam("..").cesta, "/lists/%2E%2E", "identifikátor nikdy neskočí v ceste");
        assert_eq!(
            t(zoznam_novy("Na víkend", None, None)),
            (Metoda::Post, "/me/lists".into(), Some(r#"{"name":"Na víkend"}"#.into()), true)
        );
        assert_eq!(
            zoznam_novy("A", Some("pre deti"), Some("shared")).telo.as_deref(),
            Some(r#"{"name":"A","description":"pre deti","visibility":"shared"}"#)
        );
        assert_eq!(
            t(zoznam_uprav("z1", None, None, Some("private"))),
            (Metoda::Patch, "/lists/z1".into(), Some(r#"{"visibility":"private"}"#.into()), true)
        );
        assert_eq!(t(zoznam_zmaz("z1")), (Metoda::Delete, "/lists/z1".into(), None, true));
        assert_eq!(
            t(zoznam_polozka("z/1", "m1", true)),
            (Metoda::Put, "/lists/z%2F1/items/m1".into(), None, true)
        );
        assert_eq!(zoznam_polozka("z1", "m1", false).metoda, Metoda::Delete);
        assert_eq!(
            t(zoznam_poradie("z1", &["b", "a"])),
            (Metoda::Put, "/lists/z1/order".into(), Some(r#"{"items":["b","a"]}"#.into()), true)
        );
        assert_eq!(zanre_druhu(None).cesta, "/genres");
        assert_eq!(zanre_druhu(Some("movie")).cesta, "/genres?kind=movie");
        assert_eq!(zanre_druhu(Some("")).cesta, "/genres");
    }

    #[test]
    fn filter_poloziek() {
        assert_eq!(polozky(&FilterPoloziek::default()).cesta, "/items");
        let f = FilterPoloziek {
            druh: Some("movie".into()),
            hladaj: Some("Čierna & biela".into()),
            hdr: Some(true),
            triedenie: Some("added".into()),
            poradie: Some("desc".into()),
            limit: Some(500),
            kurzor: Some("eyJ4IjoxfQ==".into()),
            zaner: Some(String::new()),
            ..FilterPoloziek::default()
        };
        assert_eq!(
            polozky(&f).cesta,
            "/items?kind=movie&q=%C4%8Cierna%20%26%20biela&hdr=true&sort=added&order=desc&limit=200&cursor=eyJ4IjoxfQ%3D%3D"
        );
        assert_eq!(polozky(&FilterPoloziek { limit: Some(0), ..Default::default() }).cesta, "/items?limit=1");
    }
}
