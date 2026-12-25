//! Údaje rozhrania S3 a ich rozbor z JSON (RFC 8259, [`orchidea_media::json`]).
//!
//! Rozbor je **zhovievavý a dopredu zlučiteľný**: neznáme polia sa ignorujú, chýbajúce voliteľné polia nie sú
//! chyba, neznáma hodnota výčtu sa zachová ako `Iny(text)` (novší server) a neznámy druh bloku domovskej
//! obrazovky sa preskočí. Povinné je len to, bez čoho údaj nemá zmysel (identifikátor položky, tokeny).
//! Časy sú v milisekundách, identifikátory sú reťazce (číslo zo servera sa prevedie na text).
//!
//! Bloky domovskej obrazovky sú voľné objekty – okrem `id` a `type` sa ich polia len odhadujú a celý objekt
//! ostáva obrazovke ([`Blok::surovy`]). Čo popis rozhrania neurčuje, je označené **\[H\]** – overí to až
//! skúšobné pripojenie vlastníka.

use std::collections::BTreeMap;

use orchidea_media::json::{self, Json};

use crate::chyba::Chyba;

// ------------------------------------------------------------------------------------------------ pomôcky

/// Rozloží telo odpovede JSON.
pub fn rozober_json(telo: &[u8]) -> Result<Json, Chyba> {
    json::rozober(telo).map_err(|e| Chyba::Odpoved(e.to_string()))
}

fn text(j: &Json, k: &str) -> Option<String> {
    j.kluc(k).and_then(Json::neprazdny_text)
}

fn cislo<T: TryFrom<u64>>(j: &Json, k: &str) -> Option<T> {
    j.kluc(k).and_then(Json::cele).and_then(|v| T::try_from(v).ok())
}

fn logicka(j: &Json, k: &str) -> Option<bool> {
    j.kluc(k).and_then(Json::logicka)
}

fn desatinne(j: &Json, k: &str) -> Option<f64> {
    j.kluc(k).and_then(Json::desatinne)
}

/// Zoznam textov (pole reťazcov; jeden reťazec sa berie ako zoznam s jedným prvkom).
fn texty(j: &Json, k: &str) -> Vec<String> {
    match j.kluc(k) {
        Some(Json::Pole(p)) => p.iter().filter_map(Json::neprazdny_text).collect(),
        Some(v) => v.neprazdny_text().into_iter().collect(),
        None => Vec::new(),
    }
}

/// Prvky poľa `k` (chýbajúce alebo iný typ = prázdne).
fn pole<'a>(j: &'a Json, k: &str) -> &'a [Json] {
    match j.kluc(k) {
        Some(Json::Pole(p)) => p,
        _ => &[],
    }
}

/// Výčet hodnôt servera: známe hodnoty ako varianty, neznáma ako `Iny(text)` (novší server sa nezlomí).
macro_rules! vycet {
    ($(#[$m:meta])* $meno:ident { $($(#[$vm:meta])* $var:ident = $t:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub enum $meno {
            $($(#[$vm])* $var,)+
            /// hodnota, ktorú tento klient ešte nepozná (novší server) – text, ako prišiel
            Iny(String),
        }

        impl $meno {
            /// Z textu servera; neznáma hodnota → `Iny`.
            pub fn z_textu(t: &str) -> $meno {
                match t {
                    $($t => $meno::$var,)+
                    _ => $meno::Iny(t.to_string()),
                }
            }

            /// Text, ako ho používa server.
            pub fn text(&self) -> &str {
                match self {
                    $($meno::$var => $t,)+
                    $meno::Iny(t) => t,
                }
            }
        }
    };
}

// ------------------------------------------------------------------------------------- chyba RFC 9457

/// Chyba poľa vo vstupe (`errors[]` – `field`, `message`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChybaPola {
    pub pole: String,
    pub sprava: String,
}

/// Popis chyby podľa **RFC 9457** (Problem Details for HTTP APIs): `status`, `code`, `title`, `detail`, `type`
/// a zoznam chýb polí `errors[]`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Problem {
    /// stavový kód (z tela; ak chýba, zo stavového riadku odpovede)
    pub stav: u16,
    /// strojový kód chyby (napr. `refresh_token_reused`)
    pub kod: Option<String>,
    pub nazov: Option<String>,
    pub podrobnosti: Option<String>,
    /// `type` – odkaz URI na druh problému (RFC 9457 3.1.1)
    pub druh: Option<String>,
    pub chyby: Vec<ChybaPola>,
    /// pole `Retry-After` odpovede v sekundách (RFC 9110 10.2.3; dátum HTTP sa neprevádza) – o koľko skúsiť znova
    pub opakovat_po_s: Option<u64>,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.stav)?;
        if let Some(n) = &self.nazov {
            write!(f, " {n}")?;
        }
        if let Some(d) = &self.podrobnosti {
            write!(f, ": {d}")?;
        }
        if let Some(k) = &self.kod {
            write!(f, " ({k})")?;
        }
        Ok(())
    }
}

/// Hodnota poľa `Retry-After` v sekundách (RFC 9110 10.2.3: `delay-seconds`); dátum HTTP → `None`.
pub fn rozober_retry_after(t: &str) -> Option<u64> {
    let t = t.trim();
    (!t.is_empty() && t.len() <= 19 && t.bytes().all(|b| b.is_ascii_digit()))
        .then(|| t.parse().ok())
        .flatten()
}

/// Rozloží chybovú odpoveď. Telo, ktoré nie je JSON (napr. stránka sprostredkovateľa), nie je chyba rozboru –
/// ostane len stavový kód.
pub fn rozober_problem(stav_http: u16, telo: &[u8]) -> Problem {
    let Ok(j) = json::rozober(telo) else {
        return Problem { stav: stav_http, ..Problem::default() };
    };
    Problem {
        stav: cislo(&j, "status").filter(|s| (100..600).contains(s)).unwrap_or(stav_http),
        kod: text(&j, "code"),
        nazov: text(&j, "title"),
        podrobnosti: text(&j, "detail"),
        druh: text(&j, "type"),
        chyby: pole(&j, "errors")
            .iter()
            .map(|e| ChybaPola {
                pole: text(e, "field").unwrap_or_default(),
                sprava: text(e, "message").unwrap_or_default(),
            })
            .collect(),
        opakovat_po_s: None,
    }
}

// ------------------------------------------------------------------------------------- stav servera

/// Stav servera: `/health` (proces žije) a `/ready` (databáza a nástroje servera pripravené).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StavServera {
    pub zije: bool,
    pub pripraveny: bool,
}

/// **H147:** odpoveď `GET /setup` – stav prvého spustenia servera a šírky náhľadov obrázkov. Meno servera
/// (`server_name`) sa zámerne nečíta (nepatrí do záznamov).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NastavenieServera {
    /// `needs_setup` – server ešte nie je nastavený (prvé spustenie); chýba → `false`
    pub potrebuje_nastavenie: bool,
    /// `language` – jazyk servera
    pub jazyk: Option<String>,
    /// `image_widths` – šírky náhľadov, ktoré prijme `GET /images/{id}?w=` (zoradené; prázdne = náhľady nie sú,
    /// aj keď pole chýba alebo je `null` – [`crate::obrazky::sirky_zo_setup`])
    pub sirky_obrazkov: Vec<u32>,
    /// pole `image_widths` v odpovedi bolo (aj prázdne); `false` = chýba alebo `null` (starší server)
    pub sirky_v_odpovedi: bool,
}

/// **H147:** rozloží odpoveď `GET /setup` tolerantne – len objekt JSON je povinný; neznáme polia sa ignorujú.
pub fn rozober_nastavenie_servera(telo: &[u8]) -> Result<NastavenieServera, Chyba> {
    let j = rozober_json(telo)?;
    if !matches!(j, Json::Objekt(_)) {
        return Err(Chyba::Odpoved("nastavenie servera nie je objekt JSON".into()));
    }
    Ok(NastavenieServera {
        potrebuje_nastavenie: logicka(&j, "needs_setup").unwrap_or(false),
        jazyk: text(&j, "language"),
        sirky_obrazkov: crate::obrazky::sirky_zo_setup(&j),
        sirky_v_odpovedi: j.kluc("image_widths").is_some_and(|x| *x != Json::Null),
    })
}

// --------------------------------------------------------------------------- používateľ, tokeny, párovanie

/// Používateľ (`user`, `GET /me`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Pouzivatel {
    pub id: String,
    /// `display_name`
    pub meno: Option<String>,
    /// `language` – jazyk rozhrania
    pub jazyk: Option<String>,
    pub rola: Option<String>,
    /// `owner_id` – vlastník domácnosti (pri spravovaných účtoch)
    pub vlastnik: Option<String>,
    /// `disabled`
    pub zablokovany: bool,
    /// `access_until` – prístup obmedzený do (text, ako ho poslal server)
    pub pristup_do: Option<String>,
}

/// Rozloží používateľa (objekt `user` alebo odpoveď `GET /me`).
pub fn rozober_pouzivatela(j: &Json) -> Option<Pouzivatel> {
    Some(Pouzivatel {
        id: text(j, "id")?,
        meno: text(j, "display_name"),
        jazyk: text(j, "language"),
        rola: text(j, "role"),
        vlastnik: text(j, "owner_id"),
        zablokovany: logicka(j, "disabled").unwrap_or(false),
        pristup_do: text(j, "access_until"),
    })
}

/// Prístupový a obnovovací token zariadenia.
///
/// **Obnovovací token sa mení pri každom použití** a opätovné použitie starého odhlási celé zariadenie – preto
/// [`crate::Klient`] novú dvojicu najprv uloží ([`crate::UlozenieTokenov`]) a až potom ju použije, a ten istý
/// obnovovací token nikdy nepošle dvakrát. `Debug` tokeny nevypíše.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Tokeny {
    /// `access_token` (JWT) – pole `Authorization: Bearer`
    pub pristupovy: String,
    /// `refresh_token` – nepriehľadný, jednorazový
    pub obnovovaci: String,
    /// `expires_in` – platnosť prístupového tokenu v sekundách od vydania
    pub plati_s: Option<u64>,
    /// `device_id` – identifikátor tohto zariadenia na serveri (profil schopností)
    pub zariadenie: Option<String>,
    /// `token_type` (bežne `Bearer`)
    pub druh: Option<String>,
    /// obnovovací token už odišiel na server a odpoveď (nová dvojica) ešte nie je uložená – taký token sa už
    /// nikdy nepošle; ak program skončí v tejto chvíli, po štarte treba nové párovanie
    pub obnova_odoslana: bool,
    /// **H156 (nález H155 D2):** poradové číslo dvojice – každá nová dvojica zo servera (obnova, párovanie) má
    /// o 1 vyššie ako predchádzajúca; zapisuje sa pri každom uložení (pole `generacia`), súbor spred H156 bez
    /// poľa = 0. Klient z úložiska prevezme len **novšiu** dvojicu (staršia má minutý obnovovací token).
    pub generacia: u64,
}

impl std::fmt::Debug for Tokeny {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Tokeny(prístupový …, obnovovací …, platí {:?} s, zariadenie {:?}, obnova odoslaná {}, generácia {})",
            self.plati_s, self.zariadenie, self.obnova_odoslana, self.generacia
        )
    }
}

/// Rozloží tokeny z odpovede (párovanie, obnova); bez `access_token` alebo `refresh_token` → `None`.
pub fn rozober_tokeny(j: &Json) -> Option<Tokeny> {
    Some(Tokeny {
        pristupovy: text(j, "access_token")?,
        obnovovaci: text(j, "refresh_token")?,
        plati_s: cislo(j, "expires_in"),
        zariadenie: text(j, "device_id"),
        druh: text(j, "token_type"),
        obnova_odoslana: false,
        generacia: 0,
    })
}

/// Zápis tokenov pre úložisko (JSON s rovnakými menami ako odpoveď servera).
pub fn tokeny_json(t: &Tokeny) -> Json {
    let mut o = vec![
        ("access_token".to_string(), Json::from(t.pristupovy.as_str())),
        ("refresh_token".to_string(), Json::from(t.obnovovaci.as_str())),
    ];
    if let Some(s) = t.plati_s {
        o.push(("expires_in".into(), s.into()));
    }
    if let Some(z) = &t.zariadenie {
        o.push(("device_id".into(), z.as_str().into()));
    }
    if let Some(d) = &t.druh {
        o.push(("token_type".into(), d.as_str().into()));
    }
    o.push(("obnova_odoslana".into(), t.obnova_odoslana.into()));
    // H156: poradové číslo dvojice – vždy (aj 0), aby bolo vidno, že súbor zapísal klient s porovnaním veku
    o.push(("generacia".into(), t.generacia.into()));
    Json::Objekt(o)
}

/// Tokeny zo zápisu úložiska ([`tokeny_json`]).
pub fn tokeny_z_json(j: &Json) -> Option<Tokeny> {
    let mut t = rozober_tokeny(j)?;
    t.obnova_odoslana = logicka(j, "obnova_odoslana").unwrap_or(false);
    // H156: súbor spred H156 bez poľa = 0
    t.generacia = cislo(j, "generacia").unwrap_or(0);
    Some(t)
}

/// Prihlásenie zariadenia: tokeny a používateľ, ktorý párovanie potvrdil.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prihlasenie {
    pub tokeny: Tokeny,
    pub pouzivatel: Option<Pouzivatel>,
}

/// Rozloží odpoveď s tokenmi (schválené párovanie, obnova).
pub fn rozober_prihlasenie(j: &Json) -> Option<Prihlasenie> {
    Some(Prihlasenie { tokeny: rozober_tokeny(j)?, pouzivatel: j.kluc("user").and_then(rozober_pouzivatela) })
}

/// Začaté párovanie: kód na obrazovku TV a ako často sa pýtať.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parovanie {
    /// kód, ktorý vlastník potvrdí v telefóne alebo na webe
    pub kod: String,
    /// `expires_in` – platnosť kódu v sekundách
    pub plati_s: Option<u64>,
    /// `interval` – najkratší odstup otázok v sekundách (chýba → 5 s, najmenej 1 s)
    pub interval_s: u64,
}

impl Parovanie {
    /// Odstup medzi otázkami na stav párovania.
    pub fn interval(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.interval_s)
    }
}

/// Predvolený odstup otázok na párovanie, ak ho server neuvedie (ako RFC 8628 3.2 – 5 s).
pub const INTERVAL_PAROVANIA_S: u64 = 5;

/// Rozloží odpoveď `POST /auth/pair/start`.
pub fn rozober_parovanie(telo: &[u8]) -> Result<Parovanie, Chyba> {
    let j = rozober_json(telo)?;
    Ok(Parovanie {
        kod: text(&j, "code").ok_or_else(|| Chyba::Odpoved("párovanie bez kódu".into()))?,
        plati_s: cislo(&j, "expires_in"),
        interval_s: cislo(&j, "interval").unwrap_or(INTERVAL_PAROVANIA_S).max(1),
    })
}

/// Stav párovania po otázke `POST /auth/pair/poll`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StavParovania {
    /// vlastník kód ešte nepotvrdil – opýtať sa znova po [`Parovanie::interval`]
    Caka,
    /// potvrdené – tokeny sú už uložené
    Schvalene(Box<Prihlasenie>),
    /// kód prepadol (stav 410) – treba nový kód
    Prepadol,
    /// iný stav, ktorý tento klient nepozná (napr. odmietnuté) – text zo servera
    Iny(String),
}

/// Rozloží úspešnú odpoveď `POST /auth/pair/poll` (stav 410 rieši klient podľa stavového kódu).
pub fn rozober_stav_parovania(telo: &[u8]) -> Result<StavParovania, Chyba> {
    let j = rozober_json(telo)?;
    if let Some(p) = rozober_prihlasenie(&j) {
        return Ok(StavParovania::Schvalene(Box::new(p)));
    }
    Ok(match text(&j, "status").as_deref() {
        Some("pending") | None => StavParovania::Caka,
        Some("expired") => StavParovania::Prepadol,
        Some(s) => StavParovania::Iny(s.to_string()),
    })
}

// ------------------------------------------------------------------------------------- položky knižnice

vycet! {
    /// Druh položky knižnice (`kind`).
    DruhPolozky {
        Film = "movie",
        Serial = "series",
        Sezona = "season",
        Diel = "episode",
    }
}

/// Obrázky položky – podpísané relatívne adresy ([`crate::Klient::adresa_obrazka`], `?w=` = náhľad WebP).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Obrazky {
    /// `poster`
    pub plagat: Option<String>,
    /// `backdrop`
    pub pozadie: Option<String>,
    pub logo: Option<String>,
    /// `still` – záber z dielu
    pub zaber: Option<String>,
}

/// Údaje používateľa k položke (`user_data`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UdajePouzivatela {
    /// `position_ms` – kde prehrávanie skončilo
    pub pozicia_ms: Option<u64>,
    /// `progress` – podiel 0–1
    pub priebeh: Option<f64>,
    /// `watched`
    pub pozrete: bool,
    /// `watch_count`
    pub pocet_pozreti: Option<u32>,
    /// `favorite`
    pub oblubene: bool,
    /// `watchlist` – na pozretie neskôr
    pub na_neskor: bool,
    /// `unwatched_count` – nepozreté diely (seriál, sezóna)
    pub nepozretych: Option<u32>,
    /// **H172:** `started` – titul je pozretý alebo rozpozeraný; pri seriáli a sezóne aspoň jeden diel
    pub zacate: bool,
    /// **H172:** `lists` – id vlastných zoznamov používateľa, v ktorých titul je (obľúbené a chcem vidieť sú
    /// v [`Self::oblubene`] a [`Self::na_neskor`])
    pub zoznamy: Vec<String>,
}

/// H172: najviac id zoznamov pri jednom titule (obrana proti obrovskej odpovedi).
const NAJVIAC_ZOZNAMOV_TITULU: usize = 100;

/// Rozloží údaje používateľa (`user_data` – aj odpoveď na hlásenie priebehu má tento tvar).
pub fn rozober_udaje_pouzivatela(j: &Json) -> UdajePouzivatela {
    // všetky opakovania preč (nie len susedné – nález H177 d1), poradie ostáva
    let mut videne = std::collections::HashSet::new();
    let mut zoznamy = texty(j, "lists");
    zoznamy.retain(|z| videne.insert(z.clone()));
    zoznamy.truncate(NAJVIAC_ZOZNAMOV_TITULU);
    UdajePouzivatela {
        pozicia_ms: cislo(j, "position_ms"),
        priebeh: desatinne(j, "progress").map(|p| p.clamp(0.0, 1.0)),
        pozrete: logicka(j, "watched").unwrap_or(false),
        pocet_pozreti: cislo(j, "watch_count"),
        oblubene: logicka(j, "favorite").unwrap_or(false),
        na_neskor: logicka(j, "watchlist").unwrap_or(false),
        nepozretych: cislo(j, "unwatched_count"),
        zacate: logicka(j, "started").unwrap_or(false),
        zoznamy,
    }
}

/// Súhrn položky (riadky domova, zoznam knižnice, sezóny a diely).
#[derive(Debug, Clone, PartialEq)]
pub struct SuhrnPolozky {
    pub id: String,
    pub druh: DruhPolozky,
    /// `title`
    pub nazov: String,
    /// `original_title`
    pub povodny_nazov: Option<String>,
    pub rok: Option<u32>,
    /// `overview` – popis deja
    pub popis: Option<String>,
    /// `rating`
    pub hodnotenie: Option<f64>,
    pub obrazky: Obrazky,
    /// `available` – súbor je na serveri (chýbajúci diel = `false`)
    pub dostupne: bool,
    /// `badges` – napr. 4K, HDR, Atmos
    pub odznaky: Vec<String>,
    /// **H121:** krajiny pôvodu – protokol servera ich neurčuje (`claude/lyra-s3.md` 2.7), preto tolerantne
    /// z polí [`POLIA_KRAJINY`] (texty alebo objekty s menom či kódom). **H172:** server S3 krajinu pôvodu nemá
    /// (overené čítaním jeho kódu 9. 12. 2026 – ani pole, ani filter) → pri S3 vždy prázdne; krajinu dodá iný
    /// zdroj (register titulov KLÍČa)
    pub krajiny: Vec<String>,
    /// **H411:** jazyk originálu (ISO 639-1, napr. `ko`) – pole `original_language` (TMDB), ak ho server posiela
    /// **\[H\]**; inak ho hostiteľ doplní (zberač) alebo odhadne podľa písma pôvodného názvu
    /// ([`crate::ziadosti::jazyk_originalu`])
    pub jazyk_originalu: Option<String>,
    /// **H411 (vlastník 24. 12.: „pod plagátom český názov, a keď nie je, anglický“):** anglický názov titulu –
    /// server ho v súhrne zatiaľ neposiela (polia [`POLIA_ANGLICKEHO_NAZVU`] sú odhad **\[H\]**); doplní ho hostiteľ
    /// z pamäte zberača (TMDB `title` v en-US, Wikidata `rdfs:label@en`) – obrazovka ho ukáže, keď názov servera
    /// písmo nezobrazí (`orchidea_tv::s3::nazov_polozky`)
    pub anglicky_nazov: Option<String>,
    /// **H217:** externé označenia titulu (TMDB, IMDb), ak ich súhrn nesie ([`rozober_oznacenia`]) – hostiteľ podľa
    /// nich doplní krajiny pôvodu zo zberača (server S3 krajinu neposiela)
    pub oznacenia: Oznacenia,
    /// `locked` – rodičovský zámok (plagát rozmazať)
    pub zamknute: bool,
    pub serial_id: Option<String>,
    pub serial_nazov: Option<String>,
    pub cislo_sezony: Option<u32>,
    pub cislo_dielu: Option<u32>,
    /// `episode_number_end` – dvojdiel a viac v jednom súbore
    pub cislo_dielu_do: Option<u32>,
    /// `versions` – počet verzií súboru (v súhrne číslo, v detaile zoznam)
    pub pocet_verzii: Option<u32>,
    pub pouzivatel: UdajePouzivatela,
}

impl SuhrnPolozky {
    /// **H172:** titul je pozretý. Film a diel podľa `watched`; seriál a sezóna (server pre ne `watched` neposiela –
    /// stav počíta z dielov) = začatý (`started`) a bez nepozretých dielov so súborom (`unwatched_count` 0). Seriál
    /// bez dielov so súborom nie je pozretý (nikdy začatý).
    pub fn pozrety(&self) -> bool {
        let u = &self.pouzivatel;
        match self.druh {
            DruhPolozky::Serial | DruhPolozky::Sezona => u.pozrete || (u.zacate && u.nepozretych == Some(0)),
            _ => u.pozrete,
        }
    }
}

/// **H121:** polia, v ktorých môže server poslať krajinu pôvodu (v tomto poradí; prvé neprázdne platí) – opis
/// servera ich nemá, mená sú odhad podľa bežných knižníc filmov **\[H\]**.
pub const POLIA_KRAJINY: [&str; 5] =
    ["origin_country", "origin_countries", "production_countries", "countries", "country"];

/// **H411:** polia, v ktorých môže server poslať anglický názov (prvé neprázdne platí) – odhad **\[H\]**; zápis
/// súhrnu na kartu používa prvé.
pub const POLIA_ANGLICKEHO_NAZVU: [&str; 3] = ["english_title", "title_en", "en_title"];

/// Najviac krajín jednej položky (obrana proti obrovskej odpovedi).
const NAJVIAC_KRAJIN: usize = 12;

/// **H121:** krajiny pôvodu z prvého neprázdneho poľa [`POLIA_KRAJINY`]: text (aj viac oddelených čiarkou), pole
/// textov alebo objektov (`name`, `english_name`, `iso_3166_1`, `code`, `id`). Bez prázdnych a opakovaných.
fn krajiny(j: &Json) -> Vec<String> {
    for k in POLIA_KRAJINY {
        let hodnoty: Vec<String> = match j.kluc(k) {
            Some(Json::Pole(p)) => p
                .iter()
                .filter_map(|x| {
                    x.neprazdny_text().or_else(|| {
                        ["name", "english_name", "iso_3166_1", "code", "id"].iter().find_map(|m| text(x, m))
                    })
                })
                .collect(),
            Some(o @ Json::Objekt(_)) => ["name", "english_name", "iso_3166_1", "code"]
                .iter()
                .find_map(|m| text(o, m))
                .into_iter()
                .collect(),
            Some(v) => {
                v.neprazdny_text().map(|t| t.split(',').map(str::to_string).collect()).unwrap_or_default()
            }
            None => Vec::new(),
        };
        let mut v: Vec<String> = Vec::new();
        for h in hodnoty {
            let h: String = h.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string();
            if !h.is_empty() && !v.contains(&h) && v.len() < NAJVIAC_KRAJIN {
                v.push(h);
            }
        }
        if !v.is_empty() {
            return v;
        }
    }
    Vec::new()
}

/// Rozloží súhrn položky; bez `id` → `None` (položka sa preskočí).
pub fn rozober_suhrn(j: &Json) -> Option<SuhrnPolozky> {
    suhrn(j, None)
}

/// Súhrn; `predvolene_id` = kľúč mapy `items{}`, ak súhrn pole `id` nemá.
fn suhrn(j: &Json, predvolene_id: Option<&str>) -> Option<SuhrnPolozky> {
    let obrazky = j.kluc("images").map_or_else(Obrazky::default, |o| Obrazky {
        plagat: text(o, "poster"),
        pozadie: text(o, "backdrop"),
        logo: text(o, "logo"),
        zaber: text(o, "still"),
    });
    let pocet_verzii = match j.kluc("versions") {
        Some(Json::Pole(p)) => u32::try_from(p.len()).ok(),
        Some(v) => v.cele().and_then(|v| u32::try_from(v).ok()),
        None => None,
    };
    if !matches!(j, Json::Objekt(_)) {
        return None;
    }
    Some(SuhrnPolozky {
        id: text(j, "id").or_else(|| predvolene_id.filter(|i| !i.is_empty()).map(String::from))?,
        druh: DruhPolozky::z_textu(&text(j, "kind").unwrap_or_default()),
        nazov: text(j, "title").unwrap_or_default(),
        povodny_nazov: text(j, "original_title"),
        rok: cislo(j, "year"),
        popis: text(j, "overview"),
        hodnotenie: desatinne(j, "rating"),
        obrazky,
        dostupne: logicka(j, "available").unwrap_or(true),
        odznaky: texty(j, "badges"),
        krajiny: krajiny(j),
        jazyk_originalu: ["original_language", "originalLanguage"]
            .iter()
            .find_map(|k| text(j, k))
            .map(|t| t.trim().to_ascii_lowercase())
            .filter(|t| (2..=3).contains(&t.len()) && t.chars().all(|c| c.is_ascii_alphabetic())),
        anglicky_nazov: POLIA_ANGLICKEHO_NAZVU.iter().find_map(|k| text(j, k)),
        oznacenia: rozober_oznacenia(j),
        zamknute: logicka(j, "locked").unwrap_or(false),
        serial_id: text(j, "series_id"),
        serial_nazov: text(j, "series_title"),
        cislo_sezony: cislo(j, "season_number"),
        cislo_dielu: cislo(j, "episode_number"),
        cislo_dielu_do: cislo(j, "episode_number_end"),
        pocet_verzii,
        pouzivatel: j.kluc("user_data").map(rozober_udaje_pouzivatela).unwrap_or_default(),
    })
}

/// Strana zoznamu položiek (`GET /items`) a kurzor na ďalšiu.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StranaPoloziek {
    pub polozky: Vec<SuhrnPolozky>,
    /// `next_cursor` – `None` = posledná strana
    pub dalsi_kurzor: Option<String>,
}

/// Rozloží `GET /genres` – tvar protokol neurčuje, preto tolerantne: pole textov alebo objektov (`name`, `title`,
/// `label`, `id`), aj vnorené v `genres` / `items`. Prázdne a opakované mená vynechá, najviac [`NAJVIAC_ZANROV`].
pub fn rozober_zanre(telo: &[u8]) -> Result<Vec<String>, Chyba> {
    let j = rozober_json(telo)?;
    let polozky = match &j {
        Json::Pole(p) => p.as_slice(),
        _ => ["genres", "items"].iter().map(|k| pole(&j, k)).find(|p| !p.is_empty()).unwrap_or(&[]),
    };
    let mut v: Vec<String> = Vec::new();
    for p in polozky {
        let meno = match p {
            Json::Text(t) => Some(t.clone()),
            _ => ["name", "title", "label", "id"].iter().find_map(|k| text(p, k)),
        };
        if let Some(m) = meno.map(|m| m.trim().to_string())
            && !m.is_empty()
            && !v.contains(&m)
            && v.len() < NAJVIAC_ZANROV
        {
            v.push(m);
        }
    }
    Ok(v)
}

/// Najviac žánrov z `GET /genres` (obrana proti obrovskej odpovedi).
pub const NAJVIAC_ZANROV: usize = 200;

/// Rozloží `GET /items`.
pub fn rozober_stranu(telo: &[u8]) -> Result<StranaPoloziek, Chyba> {
    let j = rozober_json(telo)?;
    Ok(StranaPoloziek {
        polozky: pole(&j, "items").iter().filter_map(rozober_suhrn).collect(),
        dalsi_kurzor: text(&j, "next_cursor"),
    })
}

/// **H214:** ako [`rozober_stranu`] a ku každej položke (v rovnakom poradí) jej externé označenia zo súhrnu
/// ([`rozober_oznacenia`]) a polia s označeniami, ktoré server poslal – párovanie verejných zoznamov s knižnicou.
pub fn rozober_stranu_s_oznaceniami(
    telo: &[u8],
) -> Result<(StranaPoloziek, Vec<Oznacenia>, PoliaOznaceni), Chyba> {
    let j = rozober_json(telo)?;
    let (mut polozky, mut oznacenia, mut polia) = (Vec::new(), Vec::new(), PoliaOznaceni::default());
    for x in pole(&j, "items") {
        let Some(p) = rozober_suhrn(x) else { continue };
        let o = rozober_oznacenia(x);
        polia.pridaj(x, &o);
        oznacenia.push(o);
        polozky.push(p);
    }
    Ok((StranaPoloziek { polozky, dalsi_kurzor: text(&j, "next_cursor") }, oznacenia, polia))
}

/// Rozloží `GET /items/{id}/children` (sezóny seriálu, diely sezóny vrátane chýbajúcich) – holé pole súhrnov.
pub fn rozober_deti(telo: &[u8]) -> Result<Vec<SuhrnPolozky>, Chyba> {
    match rozober_json(telo)? {
        Json::Pole(p) => Ok(p.iter().filter_map(rozober_suhrn).collect()),
        _ => Err(Chyba::Odpoved("deti položky nie sú pole".into())),
    }
}

/// **H172:** žáner knižnice s počtom titulov (`GET /genres` – `{name, count}`; meno v jazyku používateľa je
/// hodnota filtra `genre`, počet = filmy a seriály so žánrom, ktoré rola používateľa vidí).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZanerKniznice {
    pub meno: String,
    /// `count` – `None` = server počet neposlal (starší tvar – pole textov)
    pub pocet: Option<u32>,
}

/// **H172:** `GET /genres` aj s počtom titulov – tie isté pravidlá ako [`rozober_zanre`] (tolerantne, bez prázdnych
/// a opakovaných, najviac [`NAJVIAC_ZANROV`]); poradie ako zo servera (podľa počtu titulov).
pub fn rozober_zanre_s_poctom(telo: &[u8]) -> Result<Vec<ZanerKniznice>, Chyba> {
    let j = rozober_json(telo)?;
    let polozky = match &j {
        Json::Pole(p) => p.as_slice(),
        _ => ["genres", "items"].iter().map(|k| pole(&j, k)).find(|p| !p.is_empty()).unwrap_or(&[]),
    };
    let mut v: Vec<ZanerKniznice> = Vec::new();
    for p in polozky {
        let meno = match p {
            Json::Text(t) => Some(t.clone()),
            _ => ["name", "title", "label", "id"].iter().find_map(|k| text(p, k)),
        };
        if let Some(m) = meno.map(|m| m.trim().to_string())
            && !m.is_empty()
            && !v.iter().any(|z| z.meno == m)
            && v.len() < NAJVIAC_ZANROV
        {
            v.push(ZanerKniznice { meno: m, pocet: cislo(p, "count") });
        }
    }
    Ok(v)
}

// ----------------------------------------------------------------------------- H172: zoznamy používateľa

vycet! {
    /// Druh zoznamu používateľa na serveri (`kind`): obľúbené a chcem vidieť má každý používateľ práve jeden
    /// (server ich vytvorí sám pri prvom použití), vlastných ľubovoľne.
    DruhZoznamuServera {
        Oblubene = "favorites",
        ChcemVidiet = "watchlist",
        Vlastny = "custom",
    }
}

vycet! {
    /// Viditeľnosť zoznamu (`visibility`): súkromný, zdieľaný so všetkými používateľmi servera (len čítanie) alebo
    /// zdieľaný na úpravy (položky smie meniť každý).
    ViditelnostZoznamu {
        Sukromny = "private",
        Zdielany = "shared",
        ZdielanyNaUpravy = "shared_edit",
    }
}

/// **H172:** zoznam používateľa na serveri S3 (`GET /me/lists`, `GET /lists/{id}`, `POST /me/lists`).
///
/// **Súkromie:** `Debug` nevypíše meno, popis, majiteľa ani zdroj (rozšírenie servera, s ktorým sa zoznam
/// synchronizuje – meno služby sa nikde nepíše) – len či sú; do záznamu ide najviac druh a počty.
#[derive(Clone, PartialEq, Eq)]
pub struct ZoznamServera {
    pub id: String,
    pub druh: DruhZoznamuServera,
    /// `name` – pri obľúbených a chcem vidieť prázdne (`None`): meno dá klient v jazyku rozhrania
    pub meno: Option<String>,
    /// `description`
    pub popis: Option<String>,
    pub viditelnost: ViditelnostZoznamu,
    /// `own` – zoznam prihláseného používateľa (smie ho premenovať, zdieľať, zmazať)
    pub vlastny: bool,
    /// `can_edit` – smie pridávať, odoberať a radiť tituly (majiteľ alebo zdieľanie na úpravy)
    pub smie_upravit: bool,
    /// `share_count` – s koľkými používateľmi je zdieľaný (len vlastné zoznamy)
    pub zdielany_s: u32,
    /// `owner` – meno majiteľa (zdieľaný zoznam iného používateľa)
    pub majitel: Option<String>,
    /// `item_count` – `None` = server nepovedal
    pub pocet: Option<u32>,
    /// `source` – rozšírenie servera, s ktorým sa zoznam synchronizuje (napr. služba sledovania); `None` = len na
    /// serveri. Text sa nikdy nepíše do záznamu ani na obrazovku (meno služby).
    pub zdroj: Option<String>,
    /// `updated_at` (RFC 3339) – verzia zoznamu pre pamäť (zmenený zoznam = iný čas)
    pub zmeneny: Option<String>,
}

impl std::fmt::Debug for ZoznamServera {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ZoznamServera")
            .field("id", &self.id)
            .field("druh", &self.druh)
            .field("meno", &self.meno.as_ref().map(|_| "…"))
            .field("popis", &self.popis.as_ref().map(|_| "…"))
            .field("viditelnost", &self.viditelnost)
            .field("vlastny", &self.vlastny)
            .field("smie_upravit", &self.smie_upravit)
            .field("zdielany_s", &self.zdielany_s)
            .field("majitel", &self.majitel.as_ref().map(|_| "…"))
            .field("pocet", &self.pocet)
            .field("zdroj", &self.zdroj.is_some())
            .field("zmeneny", &self.zmeneny)
            .finish()
    }
}

impl ZoznamServera {
    /// Synchronizovaný rozšírením servera (štítok „prevzatý“ – bez mena služby).
    pub fn prevzaty(&self) -> bool {
        self.zdroj.is_some()
    }

    /// Zdieľaný – vlastný zoznam zdieľaný s inými alebo zoznam iného používateľa.
    pub fn zdielany(&self) -> bool {
        !self.vlastny || self.zdielany_s > 0 || self.viditelnost != ViditelnostZoznamu::Sukromny
    }
}

/// H172: najdlhšie meno a popis zoznamu (znakov) – dlhšie sa skráti (obrana; obrazovka skracuje sama).
const NAJDLHSIE_MENO_ZOZNAMU: usize = 200;
/// H172: najviac zoznamov v odpovedi a titulov v jednom zozname (obrana proti obrovskej odpovedi).
pub const NAJVIAC_ZOZNAMOV: usize = 500;
pub const NAJVIAC_TITULOV_ZOZNAMU: usize = 10_000;

/// Text bez riadiacich znakov, orezaný a skrátený; prázdny → `None`.
fn cisty_text(j: &Json, k: &str) -> Option<String> {
    let t: String = text(j, k)?.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let t: String = t.trim().chars().take(NAJDLHSIE_MENO_ZOZNAMU).collect();
    (!t.is_empty()).then_some(t)
}

/// **H172:** rozloží jeden zoznam (`ListDto`); bez `id` → `None`. Neznámy druh a viditeľnosť ostanú ako `Iny`.
pub fn rozober_zoznam(j: &Json) -> Option<ZoznamServera> {
    if !matches!(j, Json::Objekt(_)) {
        return None;
    }
    Some(ZoznamServera {
        id: text(j, "id")?,
        druh: DruhZoznamuServera::z_textu(&text(j, "kind").unwrap_or_else(|| "custom".into())),
        meno: cisty_text(j, "name"),
        popis: cisty_text(j, "description"),
        viditelnost: ViditelnostZoznamu::z_textu(&text(j, "visibility").unwrap_or_else(|| "private".into())),
        // bez poľa radšej „cudzí“ – obrazovka neponúkne premenovať ani zmazať (nález H177 d4)
        vlastny: logicka(j, "own").unwrap_or(false),
        smie_upravit: logicka(j, "can_edit").unwrap_or(false),
        zdielany_s: cislo(j, "share_count").unwrap_or(0),
        majitel: cisty_text(j, "owner"),
        pocet: cislo(j, "item_count"),
        zdroj: cisty_text(j, "source"),
        zmeneny: cisty_text(j, "updated_at"),
    })
}

/// **H172:** `GET /me/lists` – holé pole zoznamov (tolerantne aj `{lists: […]}` / `{items: […]}`); zoznamy bez id
/// a opakované id vynechá, najviac [`NAJVIAC_ZOZNAMOV`]. Poradie ako zo servera (vlastné vrátane obľúbených a chcem
/// vidieť, potom zdieľané od iných).
pub fn rozober_zoznamy(telo: &[u8]) -> Result<Vec<ZoznamServera>, Chyba> {
    let j = rozober_json(telo)?;
    let polozky = match &j {
        Json::Pole(p) => p.as_slice(),
        Json::Objekt(_) => {
            ["lists", "items"].iter().map(|k| pole(&j, k)).find(|p| !p.is_empty()).unwrap_or(&[])
        }
        _ => return Err(Chyba::Odpoved("zoznamy nie sú pole".into())),
    };
    let mut v: Vec<ZoznamServera> = Vec::new();
    for z in polozky.iter().filter_map(rozober_zoznam) {
        if !v.iter().any(|x| x.id == z.id) && v.len() < NAJVIAC_ZOZNAMOV {
            v.push(z);
        }
    }
    Ok(v)
}

/// **H172:** zoznam s titulmi (`GET /lists/{id}` – `{list, items}`; tituly v poradí zoznamu, všetky naraz).
/// **Súkromie:** `Debug` ukáže zoznam (bez mien) a len počet titulov – nie ich názvy (nález H177 d8).
#[derive(Clone, PartialEq)]
pub struct TitulyZoznamu {
    pub zoznam: ZoznamServera,
    pub polozky: Vec<SuhrnPolozky>,
}

impl std::fmt::Debug for TitulyZoznamu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TitulyZoznamu")
            .field("zoznam", &self.zoznam)
            .field("titulov", &self.polozky.len())
            .finish()
    }
}

/// **H172:** rozloží `GET /lists/{id}`; bez objektu `list` s `id` → chyba odpovede. Opakované tituly vynechá, najviac
/// [`NAJVIAC_TITULOV_ZOZNAMU`].
pub fn rozober_tituly_zoznamu(telo: &[u8]) -> Result<TitulyZoznamu, Chyba> {
    tituly_zoznamu(telo, false).map(|(t, _, _)| t)
}

/// **H212:** ako [`rozober_tituly_zoznamu`] a ku každému titulu (v rovnakom poradí) jeho externé označenia
/// ([`rozober_oznacenia`]) a polia s označeniami, ktoré server v súhrnoch titulov poslal ([`PoliaOznaceni`]).
pub fn rozober_tituly_zoznamu_s_oznaceniami(
    telo: &[u8],
) -> Result<(TitulyZoznamu, Vec<Oznacenia>, PoliaOznaceni), Chyba> {
    tituly_zoznamu(telo, true)
}

fn tituly_zoznamu(
    telo: &[u8],
    s_oznaceniami: bool,
) -> Result<(TitulyZoznamu, Vec<Oznacenia>, PoliaOznaceni), Chyba> {
    let j = rozober_json(telo)?;
    let zoznam = j
        .kluc("list")
        .and_then(rozober_zoznam)
        .ok_or_else(|| Chyba::Odpoved("zoznam bez „list“ s id".into()))?;
    let mut polozky: Vec<SuhrnPolozky> = Vec::new();
    let mut oznacenia = Vec::new();
    let mut polia = PoliaOznaceni::default();
    let mut zname = std::collections::HashSet::new();
    for x in pole(&j, "items") {
        let Some(p) = rozober_suhrn(x) else { continue };
        if polozky.len() >= NAJVIAC_TITULOV_ZOZNAMU {
            break;
        }
        if zname.insert(p.id.clone()) {
            if s_oznaceniami {
                let o = rozober_oznacenia(x);
                polia.pridaj(x, &o);
                oznacenia.push(o);
            }
            polozky.push(p);
        }
    }
    Ok((TitulyZoznamu { zoznam, polozky }, oznacenia, polia))
}

// ------------------------------------------------------------------------------ H212: externé označenia titulu

/// **H212 – externé označenia titulu** (TMDB a IMDb) pre verejné zoznamy odporúčaní ORCHIDEA.
/// **\[F denník 02, 9. a 10. 12. 2026\]** detail položky (`GET /items/{id}`) ich posiela ako `tmdb_id` (číslo),
/// `imdb_id` (text) a `external_ids` (pole s 5 prvkami – tvar prvkov ešte nie je známy **\[H\]**). Či ich má aj súhrn
/// titulu v zozname (`GET /lists/{id}`), nevedno **\[H\]** – rozbor preto skúša priame polia ([`POLIA_TMDB`],
/// [`POLIA_IMDB`]) aj vnorené ([`POLIA_VNORENE`] – objekt `{"tmdb": 771}`, pole objektov
/// `[{"source": "tmdb", "id": "771"}]` aj textov `["tmdb:771"]`) a [`PoliaOznaceni::popis`] povie, čo server naozaj
/// poslal. TMDB je kladné číslo (aj text s číslicami, aj adresa `…/movie/771-…`), IMDb `tt` a 7 až 10 číslic.
/// `Debug` bez hodnôt (číslo titulu prezradí titul).
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Oznacenia {
    /// TMDB – číslo filmu (`/movie/{id}`) alebo seriálu (`/tv/{id}`) podľa druhu položky
    pub tmdb: Option<u64>,
    /// IMDb (`tt0099785`)
    pub imdb: Option<String>,
}

impl std::fmt::Debug for Oznacenia {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let a = |b: bool| if b { "áno" } else { "nie" };
        write!(f, "Oznacenia(tmdb {}, imdb {})", a(self.tmdb.is_some()), a(self.imdb.is_some()))
    }
}

impl Oznacenia {
    /// Ani TMDB, ani IMDb.
    pub fn ziadne(&self) -> bool {
        self.tmdb.is_none() && self.imdb.is_none()
    }

    /// Doplní chýbajúce označenia z `ine` (napr. súhrn zo zoznamu a detail).
    pub fn doplni(&mut self, ine: Oznacenia) {
        self.tmdb = self.tmdb.or(ine.tmdb);
        self.imdb = self.imdb.take().or(ine.imdb);
    }
}

/// **H212:** priame polia s číslom TMDB (v tomto poradí; prvé platné platí).
pub const POLIA_TMDB: [&str; 4] = ["tmdb_id", "tmdb", "tmdbId", "TmdbId"];
/// **H212:** priame polia s označením IMDb.
pub const POLIA_IMDB: [&str; 4] = ["imdb_id", "imdb", "imdbId", "ImdbId"];
/// **H212:** vnorené polia s označeniami (objekt alebo pole).
pub const POLIA_VNORENE: [&str; 6] =
    ["external_ids", "externalIds", "provider_ids", "ProviderIds", "providerIds", "ids"];
/// Mená poľa so zdrojom v prvku poľa externých označení (`{"source": "tmdb", "id": …}`).
const POLIA_ZDROJA: [&str; 7] = ["source", "provider", "type", "name", "site", "kind", "key"];
/// Mená poľa s hodnotou v prvku poľa externých označení.
const POLIA_HODNOTY: [&str; 5] = ["id", "value", "external_id", "externalId", "url"];
/// Najviac prvkov vnoreného poľa, ktoré sa pozrú (obrana proti obrovskej odpovedi).
const NAJVIAC_PRVKOV_OZNACENI: usize = 32;

/// **H212:** externé označenia položky (súhrn aj detail) – zhovievavo, nič nenájdené = prázdne.
pub fn rozober_oznacenia(j: &Json) -> Oznacenia {
    let mut o = Oznacenia::default();
    for k in POLIA_TMDB {
        if o.tmdb.is_none() {
            o.tmdb = j.kluc(k).and_then(tmdb_z);
        }
    }
    for k in POLIA_IMDB {
        if o.imdb.is_none() {
            o.imdb = j.kluc(k).and_then(imdb_z);
        }
    }
    for k in POLIA_VNORENE {
        if let Some(v) = j.kluc(k) {
            vnorene_oznacenia(v, &mut o);
        }
    }
    o
}

/// Číslo TMDB: kladné celé číslo (aj text), alebo adresa s číslom na konci cesty (`…/movie/771-meno`).
fn tmdb_z(j: &Json) -> Option<u64> {
    if let Some(n) = j.cele() {
        return (n > 0).then_some(n);
    }
    let t = j.neprazdny_text()?;
    if !t.contains('/') {
        return None;
    }
    let posledny = t.trim_end_matches('/').rsplit('/').next()?;
    let cislice: String = posledny.chars().take_while(char::is_ascii_digit).collect();
    cislice.parse().ok().filter(|&n| n > 0)
}

/// Označenie IMDb z hodnoty (text, aj adresa).
fn imdb_z(j: &Json) -> Option<String> {
    j.text().and_then(|t| najdi_imdb(&t))
}

/// Prvé označenie IMDb v texte: `tt` a 7 až 10 číslic, pred ním ani za ním písmeno či číslica.
fn najdi_imdb(t: &str) -> Option<String> {
    let b = t.as_bytes();
    let mut od = 0;
    while let Some(p) = t.get(od..)?.find("tt") {
        let z = od + p;
        let cislic = b[z + 2..].iter().take_while(|c| c.is_ascii_digit()).count();
        let pred = z == 0 || !b[z - 1].is_ascii_alphanumeric();
        let za = b.get(z + 2 + cislic).is_none_or(|c| !c.is_ascii_alphanumeric());
        if pred && za && (7..=10).contains(&cislic) {
            return Some(t[z..z + 2 + cislic].to_string());
        }
        od = z + 2;
    }
    None
}

/// Zdroj podľa mena (`tmdb`, `Tmdb`, `tmdb_id`, `TheMovieDb`, `imdb` …): `Some(true)` = TMDB, `Some(false)` = IMDb.
/// TMDB len presné meno (H218: `TmdbCollection`, `tmdb_rating`, `tmdb_votes` nesú iné číslo – nie číslo titulu);
/// IMDb aj s predponou (hodnota musí mať tvar `tt` a číslice).
fn zdroj_oznacenia(meno: &str) -> Option<bool> {
    let m: String =
        meno.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect();
    match m.as_str() {
        "tmdb" | "tmdbid" | "themoviedb" | "themoviedbid" | "themoviedborg" => Some(true),
        _ if m.starts_with("imdb") => Some(false),
        _ => None,
    }
}

fn prirad_oznacenie(zdroj: &str, h: &Json, o: &mut Oznacenia) {
    match zdroj_oznacenia(zdroj) {
        Some(true) if o.tmdb.is_none() => o.tmdb = tmdb_z(h),
        Some(false) if o.imdb.is_none() => o.imdb = imdb_z(h),
        _ => {}
    }
}

fn vnorene_oznacenia(v: &Json, o: &mut Oznacenia) {
    match v {
        Json::Objekt(m) => {
            for (k, h) in m {
                prirad_oznacenie(k, h, o);
            }
        }
        Json::Pole(p) => {
            for x in p.iter().take(NAJVIAC_PRVKOV_OZNACENI) {
                match x {
                    Json::Objekt(m) => {
                        let zdroj = POLIA_ZDROJA
                            .iter()
                            .find_map(|k| text(x, k).filter(|t| zdroj_oznacenia(t).is_some()));
                        match zdroj {
                            Some(z) => {
                                if let Some(h) = POLIA_HODNOTY.iter().find_map(|k| x.kluc(k)) {
                                    prirad_oznacenie(&z, h, o);
                                }
                            }
                            None => {
                                for (k, h) in m {
                                    prirad_oznacenie(k, h, o);
                                }
                            }
                        }
                    }
                    Json::Text(t) => match t.split_once(':').filter(|(z, _)| zdroj_oznacenia(z).is_some()) {
                        Some((z, h)) => {
                            let h = Json::Text(h.trim().trim_start_matches('/').to_string());
                            prirad_oznacenie(z, &h, o);
                        }
                        None if t.contains("themoviedb") => prirad_oznacenie("tmdb", x, o),
                        None if o.imdb.is_none() => o.imdb = najdi_imdb(t),
                        None => {}
                    },
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

/// Najviac rôznych mien kľúčov v [`PoliaOznaceni`] (riadok denníka ostane krátky).
const NAJVIAC_KLUCOV_OZNACENI: usize = 24;

/// Kľúč objektu položky, ktorý môže niesť externé označenia (podľa mena).
fn kluc_oznaceni(k: &str) -> bool {
    let m = k.to_ascii_lowercase();
    m == "ids" || ["tmdb", "imdb", "tvdb", "external", "provider", "guid"].iter().any(|x| m.contains(x))
}

/// **H212:** ktoré polia s označeniami server poslal – **len mená kľúčov a počty položiek, nikdy hodnoty** (riadok
/// denníka 02 – overenie hypotézy, či súhrn v zozname a detail nesú TMDB a IMDb).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PoliaOznaceni {
    /// položiek spolu
    pub poloziek: u32,
    /// meno kľúča → v koľkých položkách bol (nie `null`); vnorené `external_ids.tmdb`, prvky poľa objektov
    /// `external_ids[].source`, prvky poľa iných hodnôt `external_ids[]:t`
    pub kluce: BTreeMap<String, u32>,
    /// položiek s rozpoznaným TMDB a IMDb
    pub s_tmdb: u32,
    pub s_imdb: u32,
}

impl PoliaOznaceni {
    /// Pridá jednu položku (objekt JSON) a jej rozpoznané označenia.
    pub fn pridaj(&mut self, j: &Json, o: &Oznacenia) {
        self.poloziek += 1;
        self.s_tmdb += u32::from(o.tmdb.is_some());
        self.s_imdb += u32::from(o.imdb.is_some());
        let mut mena = std::collections::BTreeSet::new();
        if let Json::Objekt(m) = j {
            for (k, v) in m.iter().filter(|(k, v)| kluc_oznaceni(k) && !matches!(v, Json::Null)) {
                let k = meno_pola(k);
                mena.insert(k.to_string());
                match v {
                    Json::Objekt(vn) => {
                        for (kk, _) in vn.iter().filter(|(_, vv)| !matches!(vv, Json::Null)).take(16) {
                            mena.insert(format!("{k}.{}", meno_pola(kk)));
                        }
                    }
                    Json::Pole(p) => {
                        for x in p.iter().take(16) {
                            match x {
                                Json::Objekt(vn) => {
                                    for (kk, _) in vn.iter().take(8) {
                                        mena.insert(format!("{k}[].{}", meno_pola(kk)));
                                    }
                                }
                                ine => {
                                    mena.insert(format!("{k}[]:{}", tvar_json(ine, 0)));
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        for m in mena {
            if self.kluce.len() < NAJVIAC_KLUCOV_OZNACENI || self.kluce.contains_key(&m) {
                *self.kluce.entry(m).or_insert(0) += 1;
            }
        }
    }

    /// Pripočíta iné počty (viac zoznamov, detaily).
    pub fn zluc(&mut self, ine: &PoliaOznaceni) {
        self.poloziek += ine.poloziek;
        self.s_tmdb += ine.s_tmdb;
        self.s_imdb += ine.s_imdb;
        for (k, n) in &ine.kluce {
            if self.kluce.len() < NAJVIAC_KLUCOV_OZNACENI || self.kluce.contains_key(k) {
                *self.kluce.entry(k.clone()).or_insert(0) += n;
            }
        }
    }

    /// Riadok bez hodnôt: „položiek 120: tmdb_id 118, imdb_id 115, external_ids[].source 118 · rozpoznané TMDB 118,
    /// IMDb 115“; bez polí „položiek 120: žiadne polia s označeniami“.
    pub fn popis(&self) -> String {
        let kluce = if self.kluce.is_empty() {
            "žiadne polia s označeniami".to_string()
        } else {
            self.kluce.iter().map(|(k, n)| format!("{k} {n}")).collect::<Vec<_>>().join(", ")
        };
        format!("položiek {}: {kluce} · rozpoznané TMDB {}, IMDb {}", self.poloziek, self.s_tmdb, self.s_imdb)
    }
}

/// **H212:** detail položky (`GET /items/{id}`) len na externé označenia: súhrn, označenia a polia s označeniami.
pub fn rozober_oznacenia_detailu(telo: &[u8]) -> Result<(SuhrnPolozky, Oznacenia, PoliaOznaceni), Chyba> {
    let j = rozober_json(telo)?;
    let s = rozober_suhrn(&j).ok_or_else(|| Chyba::Odpoved("detail položky bez id".into()))?;
    let o = rozober_oznacenia(&j);
    let mut p = PoliaOznaceni::default();
    p.pridaj(&j, &o);
    Ok((s, o, p))
}

/// **H172:** rozloží odpoveď na nový zoznam (`POST /me/lists` → 201 `ListDto`).
pub fn rozober_novy_zoznam(telo: &[u8]) -> Result<ZoznamServera, Chyba> {
    rozober_zoznam(&rozober_json(telo)?).ok_or_else(|| Chyba::Odpoved("nový zoznam bez id".into()))
}

/// Osoba v obsadení (`cast[]{name, character, image, person_id}`) alebo v štábe (`crew[]{name, job, image,
/// person_id}`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Osoba {
    /// `person_id`
    pub id: Option<String>,
    /// `name`
    pub meno: String,
    /// `character` (herec) alebo `job` (štáb)
    pub uloha: Option<String>,
    /// `image` – podpísaná relatívna adresa ([`crate::Klient::adresa_obrazka`])
    pub obrazok: Option<String>,
}

fn rozober_osobu(j: &Json, uloha: &str) -> Option<Osoba> {
    Some(Osoba {
        id: text(j, "person_id"),
        meno: text(j, "name")?,
        uloha: text(j, uloha),
        obrazok: text(j, "image"),
    })
}

vycet! {
    /// Druh prúdu v súbore (`kind`).
    DruhPrudu {
        Video = "video",
        Zvuk = "audio",
        Titulky = "subtitle",
        /// príloha (písmo pre titulky ASS a pod.)
        Priloha = "attachment",
    }
}

/// Prúd (stopa) vo verzii súboru (`streams[]`).
#[derive(Debug, Clone, PartialEq)]
pub struct PrudSuboru {
    pub index: Option<u32>,
    pub druh: DruhPrudu,
    /// meno kodeku ako ffprobe (`hevc`, `h264`, `aac`, `eac3` …)
    pub kodek: Option<String>,
    pub profil: Option<String>,
    pub sirka: Option<u32>,
    pub vyska: Option<u32>,
    pub bitova_hlbka: Option<u32>,
    /// `frame_rate` (text – zlomok alebo číslo, ako ho poslal server)
    pub snimkova_frekvencia: Option<String>,
    pub hdr: Vec<String>,
    /// `dv_profile` – profil Dolby Vision
    pub dv_profil: Option<u32>,
    pub kanaly: Option<u32>,
    pub rozlozenie_kanalov: Option<String>,
    pub jazyk: Option<String>,
    pub nazov: Option<String>,
    pub predvoleny: bool,
    pub vynuteny: bool,
    /// `is_sdh` – titulky pre nepočujúcich
    pub sdh: bool,
    /// `is_commentary` – komentár
    pub komentar: bool,
    /// `spatial` – priestorový zvuk (text zo servera)
    pub priestorovy: Option<String>,
}

fn rozober_prud(j: &Json) -> PrudSuboru {
    PrudSuboru {
        index: cislo(j, "index"),
        druh: DruhPrudu::z_textu(&text(j, "kind").unwrap_or_default()),
        kodek: text(j, "codec"),
        profil: text(j, "profile"),
        sirka: cislo(j, "width"),
        vyska: cislo(j, "height"),
        bitova_hlbka: cislo(j, "bit_depth"),
        snimkova_frekvencia: text(j, "frame_rate"),
        hdr: texty(j, "hdr_formats"),
        dv_profil: cislo(j, "dv_profile"),
        kanaly: cislo(j, "channels"),
        rozlozenie_kanalov: text(j, "channel_layout"),
        jazyk: text(j, "language"),
        nazov: text(j, "title"),
        predvoleny: logicka(j, "is_default").unwrap_or(false),
        vynuteny: logicka(j, "is_forced").unwrap_or(false),
        sdh: logicka(j, "is_sdh").unwrap_or(false),
        komentar: logicka(j, "is_commentary").unwrap_or(false),
        priestorovy: text(j, "spatial").filter(|s| s != "false"),
    }
}

/// Externá stopa vedľa súboru (`external_tracks[]`) – titulky alebo zvuk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternaStopa {
    pub id: Option<String>,
    /// `kind` – `subtitle` alebo `audio`
    pub druh: DruhPrudu,
    pub kodek: Option<String>,
    pub jazyk: Option<String>,
    pub nazov: Option<String>,
    pub vynutena: bool,
    /// `source` – odkiaľ stopa pochádza (text zo servera)
    pub zdroj: Option<String>,
    /// `provider` – kto ju dodal (text zo servera)
    pub poskytovatel: Option<String>,
    /// `derived_from_stream` – index prúdu, z ktorého server stopu odvodil
    pub odvodena_z_prudu: Option<u32>,
}

fn rozober_externu(j: &Json) -> ExternaStopa {
    ExternaStopa {
        id: text(j, "id"),
        druh: DruhPrudu::z_textu(&text(j, "kind").unwrap_or_default()),
        kodek: text(j, "codec"),
        jazyk: text(j, "language"),
        nazov: text(j, "title"),
        vynutena: logicka(j, "is_forced").unwrap_or(false),
        zdroj: text(j, "source"),
        poskytovatel: text(j, "provider"),
        odvodena_z_prudu: cislo(j, "derived_from_stream"),
    }
}

vycet! {
    /// Stav verzie súboru (`status`).
    StavVerzie {
        VPoriadku = "ok",
        /// súbor zmizol z disku servera
        Chyba = "missing",
        /// úložisko servera je nedostupné
        Nedostupna = "unreachable",
    }
}

/// Verzia súboru položky (napr. 4K HDR a 1080p).
#[derive(Debug, Clone, PartialEq)]
pub struct Verzia {
    pub id: String,
    /// `label` – napr. „4K HDR“
    pub stitok: Option<String>,
    pub kontajner: Option<String>,
    pub dlzka_ms: Option<u64>,
    /// `size` – bajty
    pub velkost: Option<u64>,
    /// `bitrate` – b/s
    pub bitrate: Option<u64>,
    pub odznaky: Vec<String>,
    pub hdr: Vec<String>,
    /// `resolution_class` – napr. `4k`, `1080p`
    pub trieda_rozlisenia: Option<String>,
    pub stav: StavVerzie,
    pub jazyky_zvuku: Vec<String>,
    pub jazyky_titulkov: Vec<String>,
    pub prudy: Vec<PrudSuboru>,
    pub externe: Vec<ExternaStopa>,
}

fn rozober_verziu(j: &Json) -> Option<Verzia> {
    Some(Verzia {
        id: text(j, "id")?,
        stitok: text(j, "label"),
        kontajner: text(j, "container"),
        dlzka_ms: cislo(j, "duration_ms"),
        velkost: cislo(j, "size"),
        bitrate: cislo(j, "bitrate"),
        odznaky: texty(j, "badges"),
        hdr: texty(j, "hdr_formats"),
        trieda_rozlisenia: text(j, "resolution_class"),
        stav: StavVerzie::z_textu(&text(j, "status").unwrap_or_else(|| "ok".into())),
        jazyky_zvuku: texty(j, "audio_languages"),
        jazyky_titulkov: texty(j, "subtitle_languages"),
        prudy: pole(j, "streams").iter().map(rozober_prud).collect(),
        externe: pole(j, "external_tracks").iter().map(rozober_externu).collect(),
    })
}

/// Detail položky (`GET /items/{id}`).
#[derive(Debug, Clone, PartialEq)]
pub struct DetailPolozky {
    pub suhrn: SuhrnPolozky,
    /// `cast`
    pub herci: Vec<Osoba>,
    /// `crew`
    pub stab: Vec<Osoba>,
    /// `genres` – mená (reťazce alebo objekty s `name`)
    pub zanre: Vec<String>,
    /// `runtime_minutes`
    pub dlzka_min: Option<u32>,
    /// `age_rating` – veková hranica
    pub vekova_hranica: Option<String>,
    /// `next_item_id` – ďalší diel
    pub dalsia_polozka: Option<String>,
    /// `preferred_version_id`
    pub preferovana_verzia: Option<String>,
    pub verzie: Vec<Verzia>,
}

impl DetailPolozky {
    /// **H117 – detail hneď zo súhrnu:** detail len z toho, čo už je v pamäti (karta domova či knižnice – názov,
    /// rok, hodnotenie, popis, obrázky, odznaky, údaje používateľa); herci, štáb, žánre, dĺžka, veková hranica
    /// a verzie prídu s `GET /items/{id}` (doplní ich obrazovka bez zmeny zamerania).
    pub fn zo_suhrnu(suhrn: SuhrnPolozky) -> DetailPolozky {
        DetailPolozky {
            suhrn,
            herci: Vec::new(),
            stab: Vec::new(),
            zanre: Vec::new(),
            dlzka_min: None,
            vekova_hranica: None,
            dalsia_polozka: None,
            preferovana_verzia: None,
            verzie: Vec::new(),
        }
    }
}

/// Rozloží `GET /items/{id}`.
pub fn rozober_detail(telo: &[u8]) -> Result<DetailPolozky, Chyba> {
    let j = rozober_json(telo)?;
    let suhrn = rozober_suhrn(&j).ok_or_else(|| Chyba::Odpoved("detail položky bez id".into()))?;
    Ok(DetailPolozky {
        suhrn,
        herci: pole(&j, "cast").iter().filter_map(|o| rozober_osobu(o, "character")).collect(),
        stab: pole(&j, "crew").iter().filter_map(|o| rozober_osobu(o, "job")).collect(),
        zanre: pole(&j, "genres")
            .iter()
            .filter_map(|g| g.neprazdny_text().or_else(|| text(g, "name")))
            .collect(),
        dlzka_min: cislo(&j, "runtime_minutes"),
        vekova_hranica: text(&j, "age_rating"),
        dalsia_polozka: text(&j, "next_item_id"),
        preferovana_verzia: text(&j, "preferred_version_id"),
        verzie: pole(&j, "versions").iter().filter_map(rozober_verziu).collect(),
    })
}

// ------------------------------------------------------------------------------------------- domov

vycet! {
    /// Druh bloku domovskej obrazovky (`type`).
    DruhBloku {
        /// riadok plagátov
        Riadok = "row",
        /// veľký pás s jednou alebo viac položkami
        Banner = "banner",
        /// oznam servera (text)
        Oznam = "notice",
    }
}

/// Mená polí, ktoré sa skúšajú ako nadpis bloku (v tomto poradí).
const POLIA_NAZVU: [&str; 6] = ["title", "name", "label", "heading", "header", "caption"];
/// Mená polí, ktoré sa skúšajú ako text oznamu (v tomto poradí).
const POLIA_TEXTU: [&str; 4] = ["text", "message", "body", "description"];

/// Blok domovskej obrazovky. Server určuje len `id` a `type` (`row`, `banner`, `notice`); ostatné polia sú voľné,
/// preto sú `nazov`, `polozky` a `text` len **odhad** a celý objekt ostáva v [`Blok::surovy`] – obrazovka si
/// z neho vezme, čo na skutočnom serveri uvidí.
#[derive(Debug, Clone, PartialEq)]
pub struct Blok {
    pub id: String,
    pub druh: DruhBloku,
    /// odhad: prvé neprázdne z polí `title`, `name`, `label`, `heading`, `header`, `caption`
    pub nazov: Option<String>,
    /// odhad: pole bloku s najviac identifikátormi z [`Domov::polozky`] (reťazce alebo objekty s `id`);
    /// ak také nie je, jednotlivé pole s identifikátorom z mapy
    pub polozky: Vec<String>,
    /// odhad: prvé neprázdne z polí `text`, `message`, `body`, `description`
    pub text: Option<String>,
    /// celý objekt bloku zo servera
    pub surovy: Json,
}

/// Domovská obrazovka (`GET /home`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Domov {
    /// bloky známych druhov v poradí servera
    pub bloky: Vec<Blok>,
    /// objekty blokov druhu, ktorý tento klient nepozná (novší server) – na obrazovke sa preskočia
    pub nezname_bloky: Vec<Json>,
    /// súhrny položiek podľa identifikátora (`items{}`)
    pub polozky: BTreeMap<String, SuhrnPolozky>,
    /// `version` – zmena rozloženia
    pub verzia: Option<String>,
    /// **H394 (vlastník 23. 12. 21:40):** novo pridané filmy aj seriály spolu v poradí servera – `GET /items` bez
    /// druhu, `sort=added`, `order=desc` (server: dátum pridania posledného súboru, pri seriáli najnovšieho dielu –
    /// seriál s novým dielom ide dopredu a neopakuje sa). Pre Domov TV; Kinovna ho ako rad neukazuje. Doplní KLÍČ
    /// ([`Domov::nastav_novo_pridane`]), na karte pod kľúčom [`KLUC_NOVO_PRIDANE`].
    pub novo_pridane: Vec<String>,
}

/// **H394:** kľúč zoznamu [`Domov::novo_pridane`] v zápise domova na kartu (server ho neposiela).
pub const KLUC_NOVO_PRIDANE: &str = "orchidea_novo_pridane";

impl Domov {
    /// Diagnostika pre denník **bez názvov a hodnôt**: počty blokov podľa druhu a s kartami, tvar blokov bez
    /// kariet a neznámych blokov (najviac 6) – podľa nej sa upraví odhad polí na skutočnom serveri.
    pub fn diagnostika(&self) -> Vec<String> {
        let mut druhy: BTreeMap<String, usize> = BTreeMap::new();
        for b in &self.bloky {
            *druhy.entry(b.druh.text().to_string()).or_default() += 1;
        }
        for b in &self.nezname_bloky {
            let t = text(b, "type").unwrap_or_default();
            *druhy.entry(format!("iný {}", meno_pola(&t))).or_default() += 1;
        }
        let s_kartami = self.bloky.iter().filter(|b| self.polozky_bloku(b).next().is_some()).count();
        let mut v = vec![format!(
            "domov – blokov {} ({}), s kartami {s_kartami}, položiek {}",
            self.bloky.len() + self.nezname_bloky.len(),
            druhy.iter().map(|(k, n)| format!("{k} {n}")).collect::<Vec<_>>().join(", "),
            self.polozky.len()
        )];
        let bez_kariet = self
            .bloky
            .iter()
            .filter(|b| b.druh != DruhBloku::Oznam && self.polozky_bloku(b).next().is_none())
            .map(|b| (b.druh.text().to_string(), &b.surovy))
            .chain(self.nezname_bloky.iter().map(|b| ("iný".to_string(), b)));
        for (druh, j) in bez_kariet.take(6) {
            let mut t = tvar_json(j, 3);
            if t.len() > 400 {
                let mut k = 400;
                while !t.is_char_boundary(k) {
                    k -= 1;
                }
                t.truncate(k);
                t.push('…');
            }
            v.push(format!("domov – blok {druh} bez kariet: {t}"));
        }
        v
    }

    /// Má aspoň jeden blok karty (spárované položky)?
    pub fn ma_karty(&self) -> bool {
        self.bloky.iter().any(|b| self.polozky_bloku(b).next().is_some())
    }

    /// Záchranné rady KLÍČa, keď sa bloky servera nespárovali (vlastník 6. 12.: Pokračovať v sledovaní · Ďalšia
    /// epizóda · Chcem vidieť · Novo pridané filmy · Novo pridané seriály): prvé tri z `user_data` položiek domova,
    /// novo pridané z knižnice (`sort=added`, `order=desc`). Bloky majú id `orchidea:…` a nadpis bez textu –
    /// nadpis berie obrazovka zo svojho katalógu. Prázdny rad sa nepridá.
    pub fn pridaj_rady_klica(&mut self, novo_filmy: Vec<SuhrnPolozky>, novo_serialy: Vec<SuhrnPolozky>) {
        let polozky = self.polozky_podla_nazvu();
        let rozpozerane = |p: &&SuhrnPolozky| je_rozpozerana(p);
        let pokracovat = self.rozpozerane();
        let dalsi: Vec<String> = polozky
            .iter()
            .filter(|p| p.druh == DruhPolozky::Diel && !p.pouzivatel.pozrete && !rozpozerane(p))
            .map(|p| p.id.clone())
            .take(NAJVIAC_V_RADE_KLICA)
            .collect();
        let chcem: Vec<String> = polozky
            .iter()
            .filter(|p| p.pouzivatel.na_neskor)
            .map(|p| p.id.clone())
            .take(NAJVIAC_V_RADE_KLICA)
            .collect();
        let mut nove = |v: Vec<SuhrnPolozky>| -> Vec<String> {
            v.into_iter()
                .take(NAJVIAC_V_RADE_KLICA)
                .map(|p| {
                    let id = p.id.clone();
                    self.polozky.entry(id.clone()).or_insert(p);
                    id
                })
                .collect()
        };
        let filmy = nove(novo_filmy);
        let serialy = nove(novo_serialy);
        for (id, ids) in [
            ("orchidea:pokracovat", pokracovat),
            ("orchidea:dalsi-diel", dalsi),
            ("orchidea:chcem-vidiet", chcem),
            ("orchidea:novo-filmy", filmy),
            ("orchidea:novo-serialy", serialy),
        ] {
            if !ids.is_empty() {
                self.bloky.push(Blok {
                    id: id.into(),
                    druh: DruhBloku::Riadok,
                    nazov: None,
                    polozky: ids,
                    text: None,
                    surovy: Json::Null,
                });
            }
        }
    }

    /// Položky domova zoradené podľa seriálu, sezóny, dielu a názvu (základ radov KLÍČa).
    fn polozky_podla_nazvu(&self) -> Vec<&SuhrnPolozky> {
        let mut polozky: Vec<&SuhrnPolozky> = self.polozky.values().collect();
        polozky.sort_by_cached_key(|p| {
            (
                p.serial_nazov.clone().unwrap_or_default().to_lowercase(),
                p.cislo_sezony,
                p.cislo_dielu,
                p.nazov.to_lowercase(),
            )
        });
        polozky
    }

    /// **H394:** rozpozerané filmy a diely domova ([`je_rozpozerana`]) v poradí radu KLÍČa „Pokračovať v sledovaní“
    /// – najviac pozretý najprv, najviac [`NAJVIAC_V_RADE_KLICA`]. Ten istý zoznam dáva [`Self::pridaj_rady_klica`] rade
    /// `orchidea:pokracovat` a Domov TV ho ukáže, keď sa bloky servera spárovali (rad KLÍČa vtedy nie je).
    pub fn rozpozerane(&self) -> Vec<String> {
        let mut pokracovat: Vec<&SuhrnPolozky> =
            self.polozky_podla_nazvu().into_iter().filter(|p| je_rozpozerana(p)).collect();
        pokracovat.sort_by(|a, b| {
            b.pouzivatel.priebeh.partial_cmp(&a.pouzivatel.priebeh).unwrap_or(std::cmp::Ordering::Equal)
        });
        pokracovat.into_iter().map(|p| p.id.clone()).take(NAJVIAC_V_RADE_KLICA).collect()
    }

    /// **H394:** novo pridané filmy a seriály (`GET /items` bez druhu, `sort=added`, `order=desc`) – súhrny do
    /// položiek domova (ak tam nie sú), poradie do [`Self::novo_pridane`]; najviac [`NAJVIAC_V_RADE_KLICA`], len
    /// filmy a seriály.
    pub fn nastav_novo_pridane(&mut self, v: Vec<SuhrnPolozky>) {
        self.novo_pridane = v
            .into_iter()
            .filter(|p| matches!(p.druh, DruhPolozky::Film | DruhPolozky::Serial))
            .take(NAJVIAC_V_RADE_KLICA)
            .map(|p| {
                let id = p.id.clone();
                self.polozky.entry(id.clone()).or_insert(p);
                id
            })
            .collect();
    }

    /// Súhrny položiek bloku v poradí (chýbajúce súhrny sa vynechajú).
    pub fn polozky_bloku<'a>(&'a self, b: &'a Blok) -> impl Iterator<Item = &'a SuhrnPolozky> + 'a {
        b.polozky.iter().filter_map(|id| self.polozky.get(id))
    }
}

/// Najviac položiek v rade KLÍČa ([`Domov::pridaj_rady_klica`]).
pub const NAJVIAC_V_RADE_KLICA: usize = 20;

/// **H394:** rozpozeraný film či diel – nie pozretý, priebeh nad 0 a pod 95 % (rad „Pokračovať v sledovaní“).
pub fn je_rozpozerana(p: &SuhrnPolozky) -> bool {
    !p.pouzivatel.pozrete
        && p.pouzivatel.priebeh.is_some_and(|x| x > 0.0 && x < 0.95)
        && matches!(p.druh, DruhPolozky::Film | DruhPolozky::Diel)
}

/// \[H\] mená polí s identifikátorom položky v objekte prvku bloku (v tomto poradí).
const POLIA_ID: [&str; 6] = ["id", "item_id", "itemId", "media_id", "mediaId", "ref"];
/// \[H\] mená vnoreného objektu položky v prvku bloku (`{"item": {"id": …}}`).
const POLIA_VNORENEJ: [&str; 4] = ["item", "media", "target", "entry"];
/// Ako hlboko sa v bloku hľadá pole s položkami (blok → objekt → objekt → pole).
const HLBKA_BLOKU: u8 = 3;

/// Identifikátor prvku poľa bloku: reťazec alebo číslo, objekt s poľom z [`POLIA_ID`] alebo s vnoreným objektom
/// z [`POLIA_VNORENEJ`].
fn identifikator(x: &Json) -> Option<String> {
    x.neprazdny_text()
        .or_else(|| POLIA_ID.iter().find_map(|k| text(x, k)))
        .or_else(|| POLIA_VNORENEJ.iter().find_map(|k| x.kluc(k).and_then(|v| text(v, "id"))))
}

/// Identifikátory z poľa (prvky bez identifikátora sa vynechajú).
fn identifikatory(p: &[Json]) -> Vec<String> {
    p.iter().filter_map(identifikator).collect()
}

/// Všetky polia v hodnote do hĺbky `hlbka` (polia v objektoch aj objekty v poli – len prvé úrovne).
fn polia_v<'a>(v: &'a Json, hlbka: u8, von: &mut Vec<&'a [Json]>) {
    match v {
        Json::Pole(p) => {
            von.push(p);
            if hlbka > 0 {
                for x in p.iter().take(4) {
                    if let Json::Objekt(_) = x {
                        polia_v(x, hlbka - 1, von);
                    }
                }
            }
        }
        Json::Objekt(o) if hlbka > 0 => o.iter().for_each(|(_, x)| polia_v(x, hlbka - 1, von)),
        _ => {}
    }
}

/// Odhad položiek bloku podľa mapy `items{}` (pozri [`Blok::polozky`]): pole kdekoľvek v bloku (do
/// [`HLBKA_BLOKU`]) s najviac identifikátormi z mapy; `aliasy` = kľúč mapy → identifikátor súhrnu, ak sa líšia.
fn polozky_bloku(
    b: &Json,
    polozky: &BTreeMap<String, SuhrnPolozky>,
    aliasy: &BTreeMap<String, String>,
) -> Vec<String> {
    let Json::Objekt(o) = b else { return Vec::new() };
    let kanonicke = |i: String| {
        if polozky.contains_key(&i) { Some(i) } else { aliasy.get(&i).cloned() }
    };
    let mut najlepsie: (usize, Vec<String>) = (0, Vec::new());
    for (_, v) in o.iter().filter(|(k, _)| k != "id" && k != "type") {
        let mut polia = Vec::new();
        polia_v(v, HLBKA_BLOKU, &mut polia);
        for p in polia {
            let ids: Vec<String> =
                identifikatory(p).into_iter().map(|i| kanonicke(i.clone()).unwrap_or(i)).collect();
            let zhoda = ids.iter().filter(|i| polozky.contains_key(*i)).count();
            if zhoda > najlepsie.0 {
                najlepsie = (zhoda, ids);
            }
        }
        if najlepsie.0 == 0
            && let Some(id) = identifikator(v).and_then(kanonicke)
        {
            najlepsie = (0, vec![id]);
        }
    }
    najlepsie.1
}

/// Meno poľa pre denník: len písmená a `_` (najviac 24 znakov), inak `…` – identifikátor alebo hodnota servera
/// ako kľúč mapy sa nevypíše.
fn meno_pola(k: &str) -> &str {
    if !k.is_empty() && k.len() <= 24 && k.chars().all(|c| c.is_ascii_alphabetic() || c == '_') {
        k
    } else {
        "…"
    }
}

/// **H121:** mená polí objektu pre denník **bez hodnôt** – všetky členy (aj viac ako 12, napr. detail položky
/// s 32 poľami), každý s druhom hodnoty ([`tvar_json`] hĺbky 0); iný typ ako objekt = [`tvar_json`].
pub fn mena_poli(j: &Json) -> String {
    match j {
        Json::Objekt(o) => format!(
            "{{{}}}",
            o.iter()
                .map(|(k, v)| format!("{}:{}", meno_pola(k), tvar_json(v, 0)))
                .collect::<Vec<_>>()
                .join(",")
        ),
        _ => tvar_json(j, 0),
    }
}

/// Tvar hodnoty JSON pre denník **bez hodnôt**: mená polí, druhy (`t` text, `n` číslo, `b` áno/nie, `-` null)
/// a dĺžky polí; objekt s viac ako 12 členmi len počtom (mapa podľa identifikátora).
pub fn tvar_json(j: &Json, hlbka: u8) -> String {
    match j {
        Json::Null => "-".into(),
        Json::Bool(_) => "b".into(),
        Json::Cislo(_) => "n".into(),
        Json::Text(_) => "t".into(),
        Json::Pole(p) => match p.first() {
            None => "[0]".into(),
            Some(x) if hlbka > 0 => format!("[{}×{}]", p.len(), tvar_json(x, hlbka - 1)),
            Some(_) => format!("[{}]", p.len()),
        },
        Json::Objekt(o) if o.len() > 12 => format!("{{{} členov}}", o.len()),
        Json::Objekt(o) if hlbka == 0 => {
            format!("{{{}}}", o.iter().map(|(k, _)| meno_pola(k)).collect::<Vec<_>>().join(","))
        }
        Json::Objekt(o) => format!(
            "{{{}}}",
            o.iter()
                .map(|(k, v)| format!("{}:{}", meno_pola(k), tvar_json(v, hlbka - 1)))
                .collect::<Vec<_>>()
                .join(",")
        ),
    }
}

/// Rozloží `GET /home`: súhrny z mapy `items{}` (identifikátor → súhrn), bloky známych druhov s odhadom
/// nadpisu, položiek a textu a s celým objektom; neznámy druh bloku sa preskočí (ostane v `nezname_bloky`).
pub fn rozober_domov(telo: &[u8]) -> Result<Domov, Chyba> {
    let j = rozober_json(telo)?;
    let mut polozky = BTreeMap::new();
    let mut aliasy = BTreeMap::new();
    match j.kluc("items") {
        Some(Json::Objekt(o)) => {
            for (k, v) in o {
                if let Some(s) = suhrn(v, Some(k)) {
                    if s.id != *k {
                        aliasy.insert(k.clone(), s.id.clone());
                    }
                    polozky.insert(s.id.clone(), s);
                }
            }
        }
        Some(Json::Pole(p)) => {
            for s in p.iter().filter_map(rozober_suhrn) {
                polozky.insert(s.id.clone(), s);
            }
        }
        _ => {}
    }
    // H394: novo pridané z karty (zápis KLÍČa) – len id so súhrnom
    let novo_pridane = pole(&j, KLUC_NOVO_PRIDANE)
        .iter()
        .filter_map(|x| x.neprazdny_text())
        .filter(|id| polozky.contains_key(id))
        .collect();
    let mut d = Domov { polozky, verzia: text(&j, "version"), novo_pridane, ..Domov::default() };
    for b in pole(&j, "blocks").iter().filter(|b| matches!(b, Json::Objekt(_))) {
        let druh = DruhBloku::z_textu(&text(b, "type").unwrap_or_default());
        if matches!(druh, DruhBloku::Iny(_)) {
            d.nezname_bloky.push(b.clone());
            continue;
        }
        d.bloky.push(Blok {
            id: text(b, "id").unwrap_or_default(),
            druh,
            nazov: POLIA_NAZVU.iter().find_map(|k| text(b, k)),
            polozky: polozky_bloku(b, &d.polozky, &aliasy),
            text: POLIA_TEXTU.iter().find_map(|k| text(b, k)),
            surovy: b.clone(),
        });
    }
    Ok(d)
}

/// **H71:** domov na uloženie (pamäť krabičky, vlákno A, 7. 12. 2026 – server médií sa otvorí z pamäte): JSON
/// v tvare odpovede servera, ktorý [`rozober_domov`] rozloží späť na ten istý obsah obrazovky – bloky len s `id`,
/// `type`, nadpisom (`title`), textom (`text`) a identifikátormi položiek (`item_ids`), súhrny položiek len so
/// známymi poliami ([`SuhrnPolozky`]); neznáme bloky a celé objekty blokov ([`Blok::surovy`]) nie. Adresy obrázkov
/// prejdú cez `odkaz` – volajúci z nich odstráni podpis (`None` = adresa sa nezapíše). Tokeny ani adresa servera
/// v domove nie sú. Zápis je ustálený (mapa položiek podľa identifikátora) – rovnaký obsah = rovnaký text.
pub fn domov_na_ulozenie(d: &Domov, odkaz: &dyn Fn(&str) -> Option<String>) -> Json {
    let mut o: Vec<(String, Json)> = Vec::new();
    if let Some(v) = &d.verzia {
        o.push(("version".into(), v.as_str().into()));
    }
    let polozky = d.polozky.iter().map(|(id, s)| (id.clone(), suhrn_na_ulozenie(s, odkaz))).collect();
    o.push(("items".into(), Json::Objekt(polozky)));
    let bloky = d
        .bloky
        .iter()
        .map(|b| {
            let mut x: Vec<(String, Json)> =
                vec![("id".into(), b.id.as_str().into()), ("type".into(), b.druh.text().into())];
            if let Some(n) = &b.nazov {
                x.push(("title".into(), n.as_str().into()));
            }
            if let Some(t) = &b.text {
                x.push(("text".into(), t.as_str().into()));
            }
            x.push(("item_ids".into(), Json::Pole(b.polozky.iter().map(|i| i.as_str().into()).collect())));
            Json::Objekt(x)
        })
        .collect();
    o.push(("blocks".into(), Json::Pole(bloky)));
    if !d.novo_pridane.is_empty() {
        let ids = d.novo_pridane.iter().map(|i| i.as_str().into()).collect();
        o.push((KLUC_NOVO_PRIDANE.into(), Json::Pole(ids)));
    }
    Json::Objekt(o)
}

/// H71: desatinné číslo do JSON (`Display` f64 – najkratší zápis bez exponentu, rozbor ho vráti presne).
fn desatinne_json(v: f64) -> Json {
    Json::Cislo(format!("{v}"))
}

/// H71: súhrn položky v tvare servera (len známe polia) – [`domov_na_ulozenie`].
fn suhrn_na_ulozenie(s: &SuhrnPolozky, odkaz: &dyn Fn(&str) -> Option<String>) -> Json {
    let mut o: Vec<(String, Json)> = vec![
        ("id".into(), s.id.as_str().into()),
        ("kind".into(), s.druh.text().into()),
        ("title".into(), s.nazov.as_str().into()),
    ];
    let mut text = |k: &str, v: &Option<String>| {
        if let Some(v) = v {
            o.push((k.into(), v.as_str().into()));
        }
    };
    text("original_title", &s.povodny_nazov);
    text("original_language", &s.jazyk_originalu);
    text("english_title", &s.anglicky_nazov);
    text("overview", &s.popis);
    text("series_id", &s.serial_id);
    text("series_title", &s.serial_nazov);
    let cisla = [
        ("year", s.rok),
        ("season_number", s.cislo_sezony),
        ("episode_number", s.cislo_dielu),
        ("episode_number_end", s.cislo_dielu_do),
        ("versions", s.pocet_verzii),
    ];
    for (k, v) in cisla {
        if let Some(v) = v {
            o.push((k.into(), v.into()));
        }
    }
    if let Some(h) = s.hodnotenie {
        o.push(("rating".into(), desatinne_json(h)));
    }
    let obrazky: Vec<(String, Json)> = [
        ("poster", &s.obrazky.plagat),
        ("backdrop", &s.obrazky.pozadie),
        ("logo", &s.obrazky.logo),
        ("still", &s.obrazky.zaber),
    ]
    .into_iter()
    .filter_map(|(k, v)| Some((k.to_string(), Json::from(odkaz(v.as_deref()?)?))))
    .collect();
    if !obrazky.is_empty() {
        o.push(("images".into(), Json::Objekt(obrazky)));
    }
    o.push(("available".into(), s.dostupne.into()));
    if !s.odznaky.is_empty() {
        o.push(("badges".into(), Json::Pole(s.odznaky.iter().map(|x| x.as_str().into()).collect())));
    }
    // H121: krajiny pôvodu v prvom poli zoznamu (rozbor ich vráti rovnako)
    if !s.krajiny.is_empty() {
        o.push((POLIA_KRAJINY[0].into(), Json::Pole(s.krajiny.iter().map(|x| x.as_str().into()).collect())));
    }
    // H217: externé označenia v prvých priamych poliach (rozbor ich vráti rovnako)
    if let Some(t) = s.oznacenia.tmdb {
        o.push((POLIA_TMDB[0].into(), t.into()));
    }
    if let Some(i) = &s.oznacenia.imdb {
        o.push((POLIA_IMDB[0].into(), i.as_str().into()));
    }
    if s.zamknute {
        o.push(("locked".into(), true.into()));
    }
    let p = &s.pouzivatel;
    let mut u: Vec<(String, Json)> = Vec::new();
    if let Some(x) = p.pozicia_ms {
        u.push(("position_ms".into(), x.into()));
    }
    if let Some(x) = p.priebeh {
        u.push(("progress".into(), desatinne_json(x)));
    }
    u.push(("watched".into(), p.pozrete.into()));
    if let Some(x) = p.pocet_pozreti {
        u.push(("watch_count".into(), x.into()));
    }
    u.push(("favorite".into(), p.oblubene.into()));
    u.push(("watchlist".into(), p.na_neskor.into()));
    if let Some(x) = p.nepozretych {
        u.push(("unwatched_count".into(), x.into()));
    }
    // H172: len zapnuté a neprázdne – starší zápis na karte sa nemení
    if p.zacate {
        u.push(("started".into(), true.into()));
    }
    if !p.zoznamy.is_empty() {
        u.push(("lists".into(), Json::Pole(p.zoznamy.iter().map(|x| x.as_str().into()).collect())));
    }
    o.push(("user_data".into(), Json::Objekt(u)));
    Json::Objekt(o)
}

/// Blok rozloženia domova (`GET/PUT /me/home-layout`): `{id, title, hidden}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlokRozlozenia {
    pub id: String,
    /// `title`
    pub nazov: Option<String>,
    /// `hidden` – používateľ blok skryl
    pub skryty: bool,
}

/// Rozloží `GET /me/home-layout` – holé pole blokov alebo objekt s poľom `blocks` **\[H\]** (obal popis
/// neurčuje).
pub fn rozober_rozlozenie(telo: &[u8]) -> Result<Vec<BlokRozlozenia>, Chyba> {
    let j = rozober_json(telo)?;
    let prvky = match &j {
        Json::Pole(p) => p.as_slice(),
        _ => pole(&j, "blocks"),
    };
    Ok(prvky
        .iter()
        .filter_map(|b| {
            Some(BlokRozlozenia {
                id: text(b, "id")?,
                nazov: text(b, "title"),
                skryty: logicka(b, "hidden").unwrap_or(false),
            })
        })
        .collect())
}

/// Telo `PUT /me/home-layout`: `{"blocks":[{id, title, hidden}…]}` **\[H\]** (obal popis neurčuje).
pub fn rozlozenie_json(bloky: &[BlokRozlozenia]) -> Json {
    let b = bloky
        .iter()
        .map(|b| {
            let mut o = vec![("id".to_string(), Json::from(b.id.as_str()))];
            if let Some(n) = &b.nazov {
                o.push(("title".into(), n.as_str().into()));
            }
            o.push(("hidden".into(), b.skryty.into()));
            Json::Objekt(o)
        })
        .collect();
    Json::Objekt(vec![("blocks".into(), Json::Pole(b))])
}

// ---------------------------------------------------------------------------------- plán prehrávania

vycet! {
    /// Ako server súbor doručí (`method`).
    MetodaPrehravania {
        /// súbor bez zmeny (HTTP s rozsahmi)
        Priamo = "direct",
        /// nový kontajner (HLS fMP4), obraz aj zvuk bez zmeny
        Remux = "remux",
        /// zvuk prekódovaný alebo vygenerovaný, obraz bez zmeny
        PrekodovanieZvuku = "audio_transcode",
        /// toto zariadenie súbor neprehrá (server video neprekóduje)
        Nepodporovane = "unsupported",
    }
}

vycet! {
    /// Čo server robí so zvukom (`audio.mode`).
    RezimZvuku {
        Kopia = "copy",
        /// vygenerovaný (napr. E-AC-3 5.1 z inej stopy)
        Generovany = "generated",
        Prekodovany = "transcode",
    }
}

vycet! {
    /// Či sa zvuková stopa dá prehrať (`audio_options[].playable`).
    Hratelnost {
        Priamo = "direct",
        Generovany = "generated",
        Prekodovany = "transcode",
        Nie = "no",
    }
}

vycet! {
    /// Ako prídu titulky (`subtitles[].delivery`).
    DorucenieTitulkov {
        /// v prúde (kontajner)
        Vlozene = "embedded",
        /// samostatný súbor (`url` – WebVTT alebo ASS)
        Externe = "external",
    }
}

vycet! {
    /// Druh úseku na preskočenie (`segments[].kind`).
    DruhUseku {
        Uvod = "intro",
        /// zhrnutie predošlých dielov
        Zhrnutie = "recap",
        /// záverečné titulky
        Zaver = "credits",
        /// ukážka ďalšieho dielu
        Ukazka = "preview",
        Reklama = "commercial",
    }
}

/// Obraz podľa plánu (`video`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VideoPlanu {
    pub kodek: Option<String>,
    pub sirka: Option<u32>,
    pub vyska: Option<u32>,
    /// `hdr` – formát (text) alebo `true`/`false`, ako ho poslal server
    pub hdr: Option<String>,
}

/// Zvuk podľa plánu (`audio`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZvukPlanu {
    pub rezim: RezimZvuku,
    /// `output_codec`
    pub kodek: Option<String>,
    pub kanaly: Option<u32>,
    /// `source_stream` – index zdrojového prúdu
    pub zdrojovy_prud: Option<u32>,
    pub jazyk: Option<String>,
}

/// Možnosť zvuku na výber (`audio_options[]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoznostZvuku {
    /// `stream` – index zvukovej stopy; hodnota pre [`crate::PlanZiadost::zvukovy_prud`]
    pub prud: Option<u32>,
    /// `playable`
    pub hratelnost: Hratelnost,
    pub kodek: Option<String>,
    pub kanaly: Option<u32>,
    pub jazyk: Option<String>,
    pub nazov: Option<String>,
    /// `is_commentary` – komentár
    pub komentar: bool,
}

/// Titulky podľa plánu (`subtitles[]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitulkyPlanu {
    /// `emb_{súbor}_{index}` (vložené) alebo `ext_{id}` (externé) – hodnota pre [`crate::PlanZiadost::titulky`]
    pub id: String,
    /// `format` – napr. `webvtt`, `ass`, `pgs`
    pub format: Option<String>,
    pub dorucenie: DorucenieTitulkov,
    /// podpísaná adresa súboru titulkov ([`crate::Klient::adresa_titulkov`])
    pub url: Option<String>,
    /// `selected` – server ich vybral podľa nastavení používateľa
    pub vybrane: bool,
    pub vynutene: bool,
    pub sdh: bool,
    pub jazyk: Option<String>,
    pub nazov: Option<String>,
}

/// Úsek na preskočenie (`segments[]{kind, start_ms, end_ms}` v mediálnom čase).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Usek {
    pub druh: DruhUseku,
    pub od_ms: u64,
    pub do_ms: Option<u64>,
}

/// Plán prehrávania (`POST /playback/plan`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub metoda: MetodaPrehravania,
    /// podpísaný priamy prúd alebo HLS master (relatívna adresa – [`crate::Klient::adresa_planu`]); `None` = nedá sa
    pub url: Option<String>,
    pub kontajner: Option<String>,
    pub dlzka_ms: Option<u64>,
    /// `resume_ms` – kde pokračovať
    pub pokracovat_ms: Option<u64>,
    /// `stream_offset_ms` – mediálny čas na začiatku prúdu (HLS začatý uprostred)
    pub posun_prudu_ms: Option<u64>,
    /// `session_id` – relácia HLS; po skončení [`crate::Klient::hls_koniec`]
    pub relacia: Option<String>,
    pub video: Option<VideoPlanu>,
    pub zvuk: Option<ZvukPlanu>,
    pub moznosti_zvuku: Vec<MoznostZvuku>,
    pub titulky: Vec<TitulkyPlanu>,
    /// úseky na preskočenie (úvod, zhrnutie, záver …)
    pub useky: Vec<Usek>,
    /// `next_item_id` – ďalší diel
    pub dalsia_polozka: Option<String>,
    /// `reasons[]` – prečo server zvolil túto metódu (napr. kodek, ktorý zariadenie nevie)
    pub dovody: Vec<String>,
    /// `download_url`
    pub url_stiahnutia: Option<String>,
    /// `resume_source` – prepojená služba, z ktorej je pozícia „pokračovať“ (identifikátor skupiny zo servera);
    /// `None` = pozícia zo samotného servera
    pub zdroj_pokracovania: Option<String>,
}

impl Plan {
    /// Prehrá sa cez HLS (relácia servera, ktorú treba ukončiť) – inak priamy prúd.
    pub fn je_hls(&self) -> bool {
        self.relacia.is_some()
            || self.url.as_deref().is_some_and(|u| u.split('?').next().unwrap_or("").ends_with(".m3u8"))
    }
}

/// Rozloží `POST /playback/plan`.
pub fn rozober_plan(telo: &[u8]) -> Result<Plan, Chyba> {
    let j = rozober_json(telo)?;
    let metoda = text(&j, "method").ok_or_else(|| Chyba::Odpoved("plán bez metódy".into()))?;
    let video = j.kluc("video").filter(|v| matches!(v, Json::Objekt(_))).map(|v| VideoPlanu {
        kodek: text(v, "codec"),
        sirka: cislo(v, "width"),
        vyska: cislo(v, "height"),
        hdr: text(v, "hdr"),
    });
    let zvuk = j.kluc("audio").filter(|v| matches!(v, Json::Objekt(_))).map(|a| ZvukPlanu {
        rezim: RezimZvuku::z_textu(&text(a, "mode").unwrap_or_else(|| "copy".into())),
        kodek: text(a, "output_codec"),
        kanaly: cislo(a, "channels"),
        zdrojovy_prud: cislo(a, "source_stream"),
        jazyk: text(a, "language"),
    });
    Ok(Plan {
        metoda: MetodaPrehravania::z_textu(&metoda),
        url: text(&j, "url"),
        kontajner: text(&j, "container"),
        dlzka_ms: cislo(&j, "duration_ms"),
        pokracovat_ms: cislo(&j, "resume_ms"),
        posun_prudu_ms: cislo(&j, "stream_offset_ms"),
        relacia: text(&j, "session_id"),
        video,
        zvuk,
        moznosti_zvuku: pole(&j, "audio_options")
            .iter()
            .map(|a| MoznostZvuku {
                prud: cislo(a, "stream"),
                hratelnost: Hratelnost::z_textu(&text(a, "playable").unwrap_or_else(|| "no".into())),
                kodek: text(a, "codec"),
                kanaly: cislo(a, "channels"),
                jazyk: text(a, "language"),
                nazov: text(a, "title"),
                komentar: logicka(a, "is_commentary").unwrap_or(false),
            })
            .collect(),
        titulky: pole(&j, "subtitles")
            .iter()
            .filter_map(|t| {
                Some(TitulkyPlanu {
                    id: text(t, "id")?,
                    format: text(t, "format"),
                    dorucenie: DorucenieTitulkov::z_textu(&text(t, "delivery").unwrap_or_default()),
                    url: text(t, "url"),
                    vybrane: logicka(t, "selected").unwrap_or(false),
                    vynutene: logicka(t, "is_forced").unwrap_or(false),
                    sdh: logicka(t, "is_sdh").unwrap_or(false),
                    jazyk: text(t, "language"),
                    nazov: text(t, "title"),
                })
            })
            .collect(),
        useky: pole(&j, "segments")
            .iter()
            .filter_map(|u| {
                Some(Usek {
                    druh: DruhUseku::z_textu(&text(u, "kind")?),
                    od_ms: cislo(u, "start_ms")?,
                    do_ms: cislo(u, "end_ms"),
                })
            })
            .collect(),
        dalsia_polozka: text(&j, "next_item_id"),
        dovody: texty(&j, "reasons"),
        url_stiahnutia: text(&j, "download_url"),
        zdroj_pokracovania: text(&j, "resume_source"),
    })
}

// ------------------------------------------------------------------------------------ hlásenie priebehu

/// Rozloží odpoveď `PUT /playback/progress` – rovnaký tvar ako `user_data` (prázdne telo, napr. 204 = `None`).
pub fn rozober_udaje_po_priebehu(telo: &[u8]) -> Result<Option<UdajePouzivatela>, Chyba> {
    if telo.iter().all(u8::is_ascii_whitespace) {
        return Ok(None);
    }
    Ok(Some(rozober_udaje_pouzivatela(&rozober_json(telo)?)))
}

// --------------------------------------------------------------------------------- prepojené služby

/// Skupina prepojenej služby (rozšírenie servera, `GET /me/integrations`). Klient mená služieb nepozná – všetko
/// je podľa [`SkupinaSluzby::id`] zo servera; nastavenia ostávajú surový JSON (formulár zostaví obrazovka).
#[derive(Debug, Clone, PartialEq)]
pub struct SkupinaSluzby {
    /// identifikátor skupiny – v cestách `/me/integrations/{id}`
    pub id: String,
    /// `title`
    pub nazov: Option<String>,
    /// `description`
    pub popis: Option<String>,
    /// `account_link` – prepojenie účtu kódom ([`crate::Klient::sluzba_prepoj_zacni`]); inak nastavenia tokenom
    pub prepojenie_uctu: bool,
    /// `testable` – nastavenia sa dajú overiť ([`crate::Klient::sluzba_over`])
    pub overitelna: bool,
    /// `schema` – JSON Schema 2020-12 nastavení (surová)
    pub schema: Option<Json>,
    /// `values` – nastavené hodnoty bez tajomstiev (surový objekt)
    pub hodnoty: Json,
    /// `secrets` – pri každom tajomstve len to, či je nastavené
    pub tajomstva: BTreeMap<String, bool>,
    /// `customized` – kľúče, ktoré používateľ zmenil oproti predvoleným
    pub upravene: Vec<String>,
}

impl SkupinaSluzby {
    /// Poradie polí nastavení podľa schémy: pole `x-order` schémy (zoznam kľúčov), inak číslo `x-order` pri
    /// vlastnostiach, inak poradie vlastností v schéme **\[H\]** (kde presne `x-order` je, popis neurčuje).
    /// Vlastnosti, ktoré zoznam nespomína, idú na koniec v poradí schémy.
    pub fn poradie_poli(&self) -> Vec<String> {
        let Some(s) = &self.schema else { return Vec::new() };
        let vlastnosti: Vec<(&String, &Json)> = match s.kluc("properties") {
            Some(Json::Objekt(o)) => o.iter().map(|(k, v)| (k, v)).collect(),
            _ => Vec::new(),
        };
        let mut poradie: Vec<String> = match s.kluc("x-order") {
            Some(Json::Pole(p)) => p.iter().filter_map(Json::neprazdny_text).collect(),
            _ => {
                let mut v: Vec<(u64, usize, String)> = vlastnosti
                    .iter()
                    .enumerate()
                    .map(|(i, (k, p))| (cislo(p, "x-order").unwrap_or(u64::MAX), i, (*k).clone()))
                    .collect();
                v.sort();
                v.into_iter().map(|(_, _, k)| k).collect()
            }
        };
        for (k, _) in vlastnosti {
            if !poradie.contains(k) {
                poradie.push(k.clone());
            }
        }
        poradie
    }
}

fn rozober_skupinu(j: &Json) -> Option<SkupinaSluzby> {
    Some(SkupinaSluzby {
        id: text(j, "id")?,
        nazov: text(j, "title"),
        popis: text(j, "description"),
        prepojenie_uctu: logicka(j, "account_link").unwrap_or(false),
        overitelna: logicka(j, "testable").unwrap_or(false),
        schema: j.kluc("schema").filter(|s| matches!(s, Json::Objekt(_))).cloned(),
        hodnoty: j
            .kluc("values")
            .filter(|s| matches!(s, Json::Objekt(_)))
            .cloned()
            .unwrap_or(Json::Objekt(vec![])),
        tajomstva: match j.kluc("secrets") {
            Some(Json::Objekt(o)) => {
                o.iter().map(|(k, v)| (k.clone(), v.logicka().unwrap_or(false))).collect()
            }
            _ => BTreeMap::new(),
        },
        upravene: texty(j, "customized"),
    })
}

/// Rozloží `GET /me/integrations` – pole skupín alebo jedna skupina (objekt).
pub fn rozober_sluzby(telo: &[u8]) -> Result<Vec<SkupinaSluzby>, Chyba> {
    Ok(match rozober_json(telo)? {
        Json::Pole(p) => p.iter().filter_map(rozober_skupinu).collect(),
        j => rozober_skupinu(&j).into_iter().collect(),
    })
}

/// Rozloží jednu skupinu (odpoveď `PUT /me/integrations/{id}`).
pub fn rozober_sluzbu(telo: &[u8]) -> Result<SkupinaSluzby, Chyba> {
    rozober_skupinu(&rozober_json(telo)?).ok_or_else(|| Chyba::Odpoved("skupina služby bez id".into()))
}

/// Kód na prepojenie účtu služby (`POST /me/integrations/{id}/account`): TV ukáže kód a adresu (aj ako QR),
/// vlastník ich zadá v telefóne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KodPrepojenia {
    /// `user_code`
    pub kod: String,
    /// `verification_url` – kde vlastník kód zadá
    pub adresa_overenia: String,
    /// `expires_in` – platnosť kódu v sekundách
    pub plati_s: Option<u64>,
    /// `interval` – odstup otázok v sekundách (chýba → 5 s, najmenej 1 s)
    pub interval_s: u64,
}

impl KodPrepojenia {
    /// Odstup medzi otázkami na stav prepojenia.
    pub fn interval(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.interval_s)
    }
}

/// Rozloží odpoveď `POST /me/integrations/{id}/account`.
pub fn rozober_kod_prepojenia(telo: &[u8]) -> Result<KodPrepojenia, Chyba> {
    let j = rozober_json(telo)?;
    Ok(KodPrepojenia {
        kod: text(&j, "user_code").ok_or_else(|| Chyba::Odpoved("prepojenie bez kódu".into()))?,
        adresa_overenia: text(&j, "verification_url")
            .ok_or_else(|| Chyba::Odpoved("prepojenie bez adresy overenia".into()))?,
        plati_s: cislo(&j, "expires_in"),
        interval_s: cislo(&j, "interval").unwrap_or(INTERVAL_PAROVANIA_S).max(1),
    })
}

vycet! {
    /// Stav prepojenia účtu služby (`state`).
    StavPrepojenia {
        Odpojene = "disconnected",
        /// kód čaká na potvrdenie
        Caka = "pending",
        Prepojene = "connected",
        /// kód prepadol – treba nový
        Prepadol = "expired",
        /// vlastník prepojenie odmietol
        Zamietnute = "denied",
    }
}

/// Stav prepojenia účtu (`…/account`, `…/account/poll`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrepojenieUctu {
    pub stav: StavPrepojenia,
    /// `account` – meno účtu v službe (po prepojení)
    pub ucet: Option<String>,
    /// `message` – správa servera
    pub sprava: Option<String>,
}

/// Rozloží stav prepojenia účtu.
pub fn rozober_prepojenie(telo: &[u8]) -> Result<PrepojenieUctu, Chyba> {
    let j = rozober_json(telo)?;
    Ok(PrepojenieUctu {
        stav: StavPrepojenia::z_textu(
            &text(&j, "state").ok_or_else(|| Chyba::Odpoved("prepojenie bez stavu".into()))?,
        ),
        ucet: text(&j, "account"),
        sprava: text(&j, "message"),
    })
}

/// Jedna kontrola pri overení nastavení (`items[]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KontrolaSluzby {
    /// `name`
    pub nazov: String,
    pub ok: bool,
    /// `message`
    pub sprava: Option<String>,
}

/// Výsledok overenia nastavení služby (`POST /me/integrations/{id}/test`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverenieSluzby {
    pub ok: bool,
    pub kontroly: Vec<KontrolaSluzby>,
}

/// Rozloží odpoveď `POST /me/integrations/{id}/test`.
pub fn rozober_overenie_sluzby(telo: &[u8]) -> Result<OverenieSluzby, Chyba> {
    let j = rozober_json(telo)?;
    Ok(OverenieSluzby {
        ok: logicka(&j, "ok").unwrap_or(false),
        kontroly: pole(&j, "items")
            .iter()
            .map(|k| KontrolaSluzby {
                nazov: text(k, "name").unwrap_or_default(),
                ok: logicka(k, "ok").unwrap_or(false),
                sprava: text(k, "message"),
            })
            .collect(),
    })
}

/// Telo nastavení služby `{values, reset}` (`PUT /me/integrations/{id}` a `…/test`): `hodnoty` = objekt JSON,
/// prázdny reťazec pri tajomstve ho zmaže; `obnov` = kľúče, ktoré sa vrátia na predvolené.
pub fn nastavenia_sluzby_json(hodnoty: &Json, obnov: &[&str]) -> Json {
    let hodnoty = if matches!(hodnoty, Json::Objekt(_)) { hodnoty.clone() } else { Json::Objekt(vec![]) };
    Json::Objekt(vec![
        ("values".into(), hodnoty),
        ("reset".into(), Json::Pole(obnov.iter().map(|k| Json::from(*k)).collect())),
    ])
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn krajiny_povodu_h121() {
        let s = |t: &str| rozober_suhrn(&rozober_json(t.as_bytes()).unwrap()).unwrap().krajiny;
        assert!(s(r#"{"id":"a"}"#).is_empty(), "server ich neposiela");
        assert_eq!(s(r#"{"id":"a","country":"CZ, SK"}"#), ["CZ", "SK"]);
        assert_eq!(s(r#"{"id":"a","origin_country":[],"countries":["FR","FR",""]}"#), ["FR"]);
        assert_eq!(
            s(r#"{"id":"a","production_countries":[{"iso_3166_1":"US"},{"name":"Česko"}]}"#),
            ["US", "Česko"]
        );
        assert_eq!(s(r#"{"id":"a","country":{"name":"Slovensko"}}"#), ["Slovensko"]);
        // uloženie a rozbor späť (pamäť knižnice H99)
        let p = rozober_suhrn(&rozober_json(br#"{"id":"a","countries":["DE","AT"]}"#).unwrap()).unwrap();
        let j = suhrn_na_ulozenie(&p, &|o| Some(o.to_string()));
        assert_eq!(rozober_suhrn(&j).unwrap().krajiny, ["DE", "AT"]);
        // H217: externé označenia v súhrne – rozbor a uloženie späť (doplnok krajín v krabičke podľa nich)
        let p = rozober_suhrn(
            &rozober_json(br#"{"id":"a","kind":"movie","tmdb_id":771,"imdb_id":"tt0099785"}"#).unwrap(),
        )
        .unwrap();
        assert_eq!((p.oznacenia.tmdb, p.oznacenia.imdb.as_deref()), (Some(771), Some("tt0099785")));
        let j = suhrn_na_ulozenie(&p, &|o| Some(o.to_string()));
        assert_eq!(rozober_suhrn(&j).unwrap(), p);
        // „Krajina neznáma“ (ZZ) = titul bez krajiny
        assert!(crate::ziadosti::ma_krajinu(&p, "zz") && !crate::ziadosti::ma_krajinu(&p, "US"));
        assert!(rozober_suhrn(&rozober_json(br#"{"id":"b"}"#).unwrap()).unwrap().oznacenia.ziadne());
        // mená polí detailu aj pri viac ako 12 poliach, bez hodnôt
        let mut t = String::from("{");
        for i in 0..14 {
            t.push_str(&format!("\"pole_{}\":\"tajne\",", char::from(b'a' + i)));
        }
        t.push_str("\"origin_country\":[\"CZ\"]}");
        let m = mena_poli(&rozober_json(t.as_bytes()).unwrap());
        assert!(m.contains("pole_a:t") && m.contains("origin_country:[1]") && !m.contains("tajne"), "{m}");
    }

    #[test]
    fn problem_rfc9457() {
        let p = rozober_problem(
            400,
            br#"{"type":"about:blank","status":422,"code":"validation_failed","title":"Neplatny vstup",
                "detail":"pole chyba","errors":[{"field":"code","message":"povinne"}],"instance":"/x","nove":1}"#,
        );
        assert_eq!(p.stav, 422, "status z tela má prednosť");
        assert_eq!(p.kod.as_deref(), Some("validation_failed"));
        assert_eq!(p.chyby, [ChybaPola { pole: "code".into(), sprava: "povinne".into() }]);
        assert_eq!(p.to_string(), "422 Neplatny vstup: pole chyba (validation_failed)");
        let p = rozober_problem(502, b"<html>Bad Gateway</html>");
        assert_eq!(p, Problem { stav: 502, ..Problem::default() });
        assert_eq!(rozober_retry_after(" 120 "), Some(120));
        assert_eq!(rozober_retry_after("Wed, 21 Oct 2026 07:28:00 GMT"), None, "dátum HTTP sa neprevádza");
        assert_eq!(rozober_retry_after("-1"), None);
    }

    #[test]
    fn tokeny_a_parovanie() {
        let p = rozober_parovanie(br#"{"code":"ABCD-1234","expires_in":600,"interval":0}"#).unwrap();
        assert_eq!(
            (p.kod.as_str(), p.plati_s, p.interval_s),
            ("ABCD-1234", Some(600), 1),
            "interval najmenej 1 s"
        );
        assert_eq!(rozober_parovanie(br#"{"code":"X"}"#).unwrap().interval_s, INTERVAL_PAROVANIA_S);
        assert!(rozober_parovanie(br#"{"interval":5}"#).is_err());
        assert_eq!(rozober_stav_parovania(br#"{"status":"pending"}"#).unwrap(), StavParovania::Caka);
        assert_eq!(
            rozober_stav_parovania(br#"{"status":"denied"}"#).unwrap(),
            StavParovania::Iny("denied".into())
        );
        let s = rozober_stav_parovania(
            br#"{"access_token":"a.b.c","expires_in":900,"refresh_token":"r1","device_id":17,"token_type":"Bearer",
                "user":{"id":"u1","display_name":"Obyvacka","language":"sk","role":"user","disabled":false,"x":[]}}"#,
        )
        .unwrap();
        let StavParovania::Schvalene(p) = s else { panic!("{s:?}") };
        assert_eq!(p.tokeny.zariadenie.as_deref(), Some("17"), "číslo ako identifikátor");
        assert_eq!(p.pouzivatel.unwrap().meno.as_deref(), Some("Obyvacka"));
        let d = format!("{:?}", p.tokeny);
        assert!(!d.contains("a.b.c") && !d.contains("r1"), "tokeny sa nevypíšu: {d}");
        let mut t = p.tokeny.clone();
        t.obnova_odoslana = true;
        assert_eq!(tokeny_z_json(&rozober_json(tokeny_json(&t).zapis().as_bytes()).unwrap()), Some(t));
    }

    #[test]
    fn domov_bloky_vnorene_a_diagnostika() {
        // [H] iný tvar servera: položky vo vnorenom objekte, prvky `{"item": {"id": …}}`, číselné id, kľúč mapy
        // iný ako id súhrnu; neznámy druh bloku
        let d = rozober_domov(
            br#"{"items":{"k1":{"id":"m1","type":"movie","title":"Tajny film"},
                "m2":{"type":"series","title":"Serial"},"7":{"type":"movie","title":"Sedem"}},
              "blocks":[
                {"id":"b1","type":"row","title":"Novinky","content":{"entries":[{"item":{"id":"k1"}},{"item":{"id":"m2"}}]}},
                {"id":"b2","type":"row","heading":"Cisla","data":{"list":[7,"m2"]}},
                {"id":"b3","type":"row","title":"Prazdny","source":{"query":"tajne"}},
                {"id":"b4","type":"carousel","title":"Tajny pas","item_ids":["k1"]}]}"#,
        )
        .unwrap();
        let ids: Vec<&[String]> = d.bloky.iter().map(|b| b.polozky.as_slice()).collect();
        assert_eq!(ids[0], ["m1", "m2"], "vnorené pole, alias kľúča mapy k1 → m1");
        assert_eq!(ids[1], ["7", "m2"], "číslo ako identifikátor");
        assert!(ids[2].is_empty());
        let diag = d.diagnostika();
        assert_eq!(diag[0], "domov – blokov 4 (iný carousel 1, row 3), s kartami 2, položiek 3");
        assert_eq!(diag[1], "domov – blok row bez kariet: {id:t,type:t,title:t,source:{query:t}}");
        assert_eq!(diag[2], "domov – blok iný bez kariet: {id:t,type:t,title:t,item_ids:[1×t]}");
        let vsetko = diag.join("\n");
        for tajne in ["Tajny", "Prazdny", "tajne", "k1", "Novinky"] {
            assert!(!vsetko.contains(tajne), "hodnota v denníku: {tajne}");
        }
        // mapa podľa identifikátora (veľa členov) len počtom; kľúče s číslicami sa nevypíšu
        let m = format!("{{{}}}", (0..13).map(|i| format!("\"a{i}\":1")).collect::<Vec<_>>().join(","));
        assert_eq!(tvar_json(&rozober_json(m.as_bytes()).unwrap(), 3), "{13 členov}");
        assert_eq!(tvar_json(&rozober_json(br#"{"x9":1,"ok":[]}"#).unwrap(), 3), "{…:n,ok:[0]}");
    }

    #[test]
    fn domov_rady_klica_ked_bloky_nemaju_karty() {
        let mut d = rozober_domov(
            br#"{"items":{
                "f1":{"id":"f1","kind":"movie","title":"B film","user_data":{"progress":0.4}},
                "f2":{"id":"f2","kind":"movie","title":"A film","user_data":{"progress":0.8,"watchlist":true}},
                "f3":{"id":"f3","kind":"movie","title":"Pozrety","user_data":{"progress":0.5,"watched":true}},
                "e1":{"id":"e1","kind":"episode","title":"Diel","series_title":"Serial","season_number":1,"episode_number":2}},
              "blocks":[{"id":"b1","type":"row","title":"Neznamy tvar","source":{"x":1}}]}"#,
        )
        .unwrap();
        assert!(!d.ma_karty());
        let novy = |id: &str| {
            let j =
                rozober_json(format!(r#"{{"id":"{id}","kind":"movie","title":"N"}}"#).as_bytes()).unwrap();
            suhrn(&j, None).unwrap()
        };
        d.pridaj_rady_klica(vec![novy("n1"), novy("f1")], Vec::new());
        let rady: Vec<(&str, &[String])> =
            d.bloky[1..].iter().map(|b| (b.id.as_str(), b.polozky.as_slice())).collect();
        assert_eq!(
            rady,
            [
                ("orchidea:pokracovat", &["f2".to_string(), "f1".to_string()][..]),
                ("orchidea:dalsi-diel", &["e1".to_string()][..]),
                ("orchidea:chcem-vidiet", &["f2".to_string()][..]),
                ("orchidea:novo-filmy", &["n1".to_string(), "f1".to_string()][..]),
            ],
            "rozpozerané podľa priebehu, pozreté nie; prázdny rad (seriály) sa nepridá"
        );
        assert!(d.ma_karty() && d.polozky.contains_key("n1"));
        assert!(d.bloky[1..].iter().all(|b| b.nazov.is_none()), "nadpis z katalógu obrazovky");
    }

    #[test]
    fn domov_volne_bloky() {
        let d = rozober_domov(
            br#"{"version":3,"blocks":[
                {"id":"b1","type":"row","heading":"Pokracovat","style":"poster","entries":["i1",{"id":"i2"},"chyba"],
                 "tags":["novinky","hd"]},
                {"id":"b2","type":"hologram","items":["i1"]},
                {"id":"b3","type":"notice","message":"Udrzba o 22:00","level":"info"},
                {"type":"banner","title":"Tip","item_id":"i2"},
                "nie objekt"],
              "items":{"i1":{"id":"i1","kind":"movie","title":"Film","year":2024,"rating":7.9,
                             "images":{"poster":"/api/v1/images/p1?sig=x"},"user_data":{"progress":0.4}},
                       "i2":{"kind":"episode","title":"Diel","season_number":1,"episode_number":2,
                             "episode_number_end":3,"locked":true,"available":false},
                       "i3":"zly"}}"#,
        )
        .unwrap();
        assert_eq!(d.verzia.as_deref(), Some("3"));
        assert_eq!(d.bloky.len(), 3, "neznámy druh „hologram“ sa preskočí");
        assert_eq!(d.nezname_bloky.len(), 1);
        assert_eq!(d.nezname_bloky[0].kluc("type").and_then(Json::text).as_deref(), Some("hologram"));
        let b = &d.bloky[0];
        assert_eq!(b.nazov.as_deref(), Some("Pokracovat"), "nadpis z voľného poľa");
        assert_eq!(b.polozky, ["i1", "i2", "chyba"], "pole s najviac položkami z items{{}}, nie „tags“");
        assert_eq!(
            b.surovy.kluc("style").and_then(Json::text).as_deref(),
            Some("poster"),
            "celý objekt ostáva"
        );
        let v: Vec<&str> = d.polozky_bloku(b).map(|s| s.nazov.as_str()).collect();
        assert_eq!(v, ["Film", "Diel"]);
        assert_eq!(d.bloky[1].text.as_deref(), Some("Udrzba o 22:00"));
        assert!(d.bloky[1].polozky.is_empty());
        assert_eq!(
            (d.bloky[2].druh.clone(), d.bloky[2].polozky.clone()),
            (DruhBloku::Banner, vec!["i2".to_string()])
        );
        let f = &d.polozky["i1"];
        assert_eq!((f.druh.clone(), f.rok, f.hodnotenie), (DruhPolozky::Film, Some(2024), Some(7.9)));
        assert_eq!(f.pouzivatel.priebeh, Some(0.4));
        let e = &d.polozky["i2"];
        assert_eq!(e.id, "i2", "identifikátor z kľúča mapy");
        assert!(e.zamknute && !e.dostupne);
        assert_eq!((e.cislo_dielu, e.cislo_dielu_do), (Some(2), Some(3)));
        assert_eq!(d.polozky.len(), 2);
    }

    /// H71: domov na uloženie → rozbor dá ten istý obsah obrazovky (bloky bez surového objektu); adresy obrázkov
    /// cez funkciu volajúceho (podpis preč), zápis ustálený.
    #[test]
    fn domov_na_ulozenie_a_spat_h71() {
        let telo = br#"{"version":"7","blocks":[
                {"id":"b1","type":"row","heading":"Pokracovat","entries":["i1",{"id":"i2"},"chyba"],"x":{"y":1}},
                {"id":"b3","type":"notice","message":"Udrzba o 22:00"},
                {"id":"b4","type":"banner","title":"Tip","item_id":"i2"},
                {"id":"b5","type":"hologram","items":["i1"]}],
              "items":{"i1":{"id":"i1","kind":"movie","title":"Film \"A\"","original_title":"Film A","year":2024,
                             "overview":"Dej\nfilmu","rating":7.9,"badges":["4K","HDR"],"versions":2,
                             "images":{"poster":"/api/v1/images/p1?uid=u&sig=x","backdrop":"https://cudzi.example/b.jpg"},
                             "user_data":{"progress":0.4,"position_ms":120000,"watch_count":1,"favorite":true}},
                       "i2":{"kind":"episode","title":"Diel","series_id":"s1","series_title":"Serial",
                             "season_number":1,"episode_number":2,"episode_number_end":3,"locked":true,
                             "available":false,"user_data":{"watched":true,"unwatched_count":4,"watchlist":true}}}}"#;
        let d = rozober_domov(telo).unwrap();
        let bez_podpisu =
            |a: &str| (!a.contains("://")).then(|| a.split('?').next().unwrap_or(a).to_string());
        let j = domov_na_ulozenie(&d, &bez_podpisu).zapis();
        assert!(!j.contains("sig=") && !j.contains("uid=") && !j.contains("cudzi"), "{j}");
        assert!(!j.contains("hologram") && !j.contains("\"x\""), "neznáme bloky a voľné polia nie: {j}");
        let d2 = rozober_domov(j.as_bytes()).unwrap();
        assert_eq!(domov_na_ulozenie(&d2, &bez_podpisu).zapis(), j, "ustálený zápis");
        assert_eq!(d2.verzia, d.verzia);
        type Kostra = Vec<(String, DruhBloku, Option<String>, Option<String>, Vec<String>)>;
        let kostra = |d: &Domov| -> Kostra {
            d.bloky
                .iter()
                .map(|b| (b.id.clone(), b.druh.clone(), b.nazov.clone(), b.text.clone(), b.polozky.clone()))
                .collect()
        };
        assert_eq!(kostra(&d2), kostra(&d));
        let mut ocakavane = d.polozky.clone();
        let i1 = ocakavane.get_mut("i1").unwrap();
        i1.obrazky = Obrazky { plagat: Some("/api/v1/images/p1".into()), ..Obrazky::default() };
        assert_eq!(d2.polozky, ocakavane, "súhrny celé, adresy bez podpisu, cudzia adresa vynechaná");
    }

    /// **H394:** novo pridané filmy aj seriály spolu (poradie servera) – súhrny do položiek domova, len filmy
    /// a seriály, najviac 20; na karte a späť (rovnaký odtlačok zápisu), bez nich zápis ako doteraz.
    #[test]
    fn novo_pridane_h394() {
        let mut d =
            rozober_domov(br#"{"items":{"f1":{"id":"f1","kind":"movie","title":"A"}},"blocks":[]}"#).unwrap();
        let bez_novych = domov_na_ulozenie(&d, &|a| Some(a.to_string())).zapis();
        assert!(!bez_novych.contains(KLUC_NOVO_PRIDANE));
        let s = |id: &str, kind: &str| {
            let j = rozober_json(format!(r#"{{"id":"{id}","kind":"{kind}","title":"T {id}"}}"#).as_bytes())
                .unwrap();
            suhrn(&j, None).unwrap()
        };
        let mut v = vec![s("s1", "series"), s("f1", "movie"), s("e1", "episode"), s("f2", "movie")];
        v.extend((0..30).map(|i| s(&format!("x{i}"), "movie")));
        d.nastav_novo_pridane(v);
        assert_eq!(
            d.novo_pridane[..3],
            ["s1".to_string(), "f1".into(), "f2".into()],
            "bez dielu, poradie servera"
        );
        assert_eq!(d.novo_pridane.len(), NAJVIAC_V_RADE_KLICA);
        assert!(d.polozky.contains_key("s1") && !d.polozky.contains_key("e1"));
        assert_eq!(d.polozky["f1"].nazov, "A", "súhrn domova sa neprepíše");
        let j = domov_na_ulozenie(&d, &|a| Some(a.to_string())).zapis();
        let d2 = rozober_domov(j.as_bytes()).unwrap();
        assert_eq!(d2.novo_pridane, d.novo_pridane);
        assert_eq!(domov_na_ulozenie(&d2, &|a| Some(a.to_string())).zapis(), j, "ustálený zápis");
    }

    #[test]
    fn rozlozenie_domova() {
        let r = rozober_rozlozenie(
            br#"[{"id":"b1","title":"Pokracovat","hidden":false},{"id":"b2","hidden":true},{"x":1}]"#,
        )
        .unwrap();
        assert_eq!(
            r,
            [
                BlokRozlozenia { id: "b1".into(), nazov: Some("Pokracovat".into()), skryty: false },
                BlokRozlozenia { id: "b2".into(), nazov: None, skryty: true },
            ]
        );
        assert_eq!(rozober_rozlozenie(br#"{"blocks":[{"id":"b9"}]}"#).unwrap()[0].id, "b9");
        assert_eq!(
            rozlozenie_json(&r).zapis(),
            r#"{"blocks":[{"id":"b1","title":"Pokracovat","hidden":false},{"id":"b2","hidden":true}]}"#
        );
    }

    #[test]
    fn plan_a_nezname_hodnoty() {
        let p = rozober_plan(
            br#"{"method":"audio_transcode","url":"/api/v1/hls/s1/master.m3u8?uid=u&exp=1&sig=s","container":"mp4",
                "duration_ms":5400000,"resume_ms":60000,"stream_offset_ms":58000,"session_id":"s1",
                "video":{"codec":"hevc","width":3840,"height":2160,"hdr":"hdr10"},
                "audio":{"mode":"generated","output_codec":"eac3","channels":6,"source_stream":2,"language":"ces"},
                "audio_options":[{"stream":1,"playable":"direct","codec":"ac3","is_commentary":true},
                                 {"stream":2,"playable":"telepatia"}],
                "subtitles":[{"id":"emb_f1_3","format":"ass","delivery":"embedded","selected":true},
                             {"id":"ext_9","format":"webvtt","delivery":"external","url":"/api/v1/subtitles/a.vtt?sig=1",
                              "is_forced":true},{"format":"bez id"}],
                "segments":[{"kind":"intro","start_ms":1000,"end_ms":61000},{"kind":"credits","start_ms":5300000},
                            {"kind":"intro"},{"type":"recap","start_ms":0}],
                "next_item_id":"e2","reasons":["audio_codec_unsupported"],"resume_source":"skupina-1","novinka":{"a":1}}"#,
        )
        .unwrap();
        assert_eq!(p.metoda, MetodaPrehravania::PrekodovanieZvuku);
        assert!(p.je_hls());
        assert_eq!(p.zdroj_pokracovania.as_deref(), Some("skupina-1"));
        assert_eq!(p.zvuk.as_ref().unwrap().rezim, RezimZvuku::Generovany);
        assert_eq!((p.moznosti_zvuku[0].prud, p.moznosti_zvuku[0].komentar), (Some(1), true));
        assert_eq!(p.moznosti_zvuku[1].hratelnost, Hratelnost::Iny("telepatia".into()));
        assert_eq!(p.titulky.len(), 2);
        assert_eq!(p.titulky[1].dorucenie, DorucenieTitulkov::Externe);
        assert_eq!(
            p.useky,
            [
                Usek { druh: DruhUseku::Uvod, od_ms: 1000, do_ms: Some(61000) },
                Usek { druh: DruhUseku::Zaver, od_ms: 5_300_000, do_ms: None },
            ]
        );
        let p = rozober_plan(br#"{"method":"teleport","url":null,"resume_source":null}"#).unwrap();
        assert_eq!(p.zdroj_pokracovania, None, "pozícia zo samotného servera");
        assert_eq!((p.metoda.text(), p.url.clone(), p.je_hls()), ("teleport", None, false));
        assert!(rozober_plan(br#"{"url":"/x"}"#).is_err(), "bez metódy");
    }

    #[test]
    fn detail_verzie_a_prudy() {
        let d = rozober_detail(
            br#"{"id":"m1","kind":"movie","title":"Film","genres":["Drama",{"id":3,"name":"Komedia"}],
                "cast":[{"name":"Herec","character":"Postava","image":"/api/v1/images/o1?sig=1","person_id":"p7"},
                        {"bez":"mena"}],
                "crew":[{"name":"Rezia","job":"Director","person_id":8}],
                "runtime_minutes":95,"age_rating":"12","preferred_version_id":"v2",
                "versions":[{"id":"v1","label":"1080p","container":"mkv","duration_ms":5700000,"size":4000000000,
                  "status":"missing","streams":[
                    {"index":0,"kind":"video","codec":"h264","width":1920,"height":1080,"bit_depth":8,"frame_rate":"24000/1001"},
                    {"index":1,"kind":"audio","codec":"eac3","channels":6,"language":"eng","is_default":true,"spatial":"atmos"},
                    {"index":2,"kind":"subtitle","codec":"subrip","language":"slk","is_forced":true},
                    {"index":3,"kind":"data"}],
                  "external_tracks":[{"id":"9","kind":"subtitle","codec":"subrip","language":"ces","title":"CZ",
                    "is_forced":false,"source":"sidecar","provider":"local","derived_from_stream":2}]},
                  {"id":"v2","status":"novy_stav","hdr_formats":["hdr10","dv"]}]}"#,
        )
        .unwrap();
        assert_eq!(d.zanre, ["Drama", "Komedia"]);
        assert_eq!(
            d.herci,
            [Osoba {
                id: Some("p7".into()),
                meno: "Herec".into(),
                uloha: Some("Postava".into()),
                obrazok: Some("/api/v1/images/o1?sig=1".into()),
            }]
        );
        assert_eq!((d.stab[0].uloha.as_deref(), d.stab[0].id.as_deref()), (Some("Director"), Some("8")));
        let v = &d.verzie[0];
        assert_eq!((v.stav.clone(), v.velkost), (StavVerzie::Chyba, Some(4_000_000_000)));
        assert_eq!(v.prudy[0].snimkova_frekvencia.as_deref(), Some("24000/1001"));
        assert_eq!(v.prudy[1].priestorovy.as_deref(), Some("atmos"));
        assert!(v.prudy[2].vynuteny);
        assert_eq!(v.prudy[3].druh, DruhPrudu::Iny("data".into()));
        let x = &v.externe[0];
        assert_eq!(
            (x.druh.clone(), x.kodek.as_deref(), x.odvodena_z_prudu),
            (DruhPrudu::Titulky, Some("subrip"), Some(2))
        );
        assert_eq!((x.zdroj.as_deref(), x.poskytovatel.as_deref()), (Some("sidecar"), Some("local")));
        assert_eq!(d.verzie[1].stav, StavVerzie::Iny("novy_stav".into()));
        assert_eq!(d.verzie[1].hdr, ["hdr10", "dv"]);
        assert_eq!(d.suhrn.pocet_verzii, Some(2));
        assert!(rozober_detail(br#"{"title":"bez id"}"#).is_err());
    }

    #[test]
    fn strany_deti_a_pozretie() {
        let s =
            rozober_stranu(br#"{"items":[{"id":"a","title":"A"},{"title":"bez id"}],"next_cursor":"c2"}"#)
                .unwrap();
        assert_eq!((s.polozky.len(), s.dalsi_kurzor.as_deref()), (1, Some("c2")));
        assert_eq!(rozober_stranu(br#"{"items":[],"next_cursor":null}"#).unwrap().dalsi_kurzor, None);
        assert_eq!(rozober_deti(br#"[{"id":"s1","kind":"season"}]"#).unwrap()[0].druh, DruhPolozky::Sezona);
        assert!(rozober_deti(br#"{"items":[{"id":"e1"}]}"#).is_err(), "deti sú holé pole");
        assert_eq!(rozober_udaje_po_priebehu(b"").unwrap(), None);
        let p =
            rozober_udaje_po_priebehu(br#"{"watched":true,"position_ms":0,"progress":1.7,"watch_count":2}"#)
                .unwrap()
                .unwrap();
        assert_eq!(
            (p.pozrete, p.pozicia_ms, p.priebeh, p.pocet_pozreti),
            (true, Some(0), Some(1.0), Some(2))
        );
        assert!(rozober_udaje_po_priebehu(b"{").is_err());
    }
    #[test]
    fn prepojene_sluzby() {
        let s = rozober_sluzby(
            br#"[{"id":"skupina-1","title":"Sledovanie","description":"Pozrete a zoznamy","account_link":true,
                  "testable":false,"schema":{"type":"object","x-order":["sync","rating"],
                  "properties":{"rating":{"type":"boolean"},"sync":{"type":"boolean"},"lists":{"type":"string"}}},
                  "values":{"sync":true},"secrets":{},"customized":["sync"],"nove":1},
                 {"id":"skupina-2","account_link":false,"testable":true,
                  "schema":{"properties":{"url":{"x-order":2},"api_key":{"x-order":1,"writeOnly":true},"tichy":{}}},
                  "values":{"url":"http://10.0.0.9"},"secrets":{"api_key":true}},
                 {"title":"bez id"}]"#,
        )
        .unwrap();
        assert_eq!(s.len(), 2);
        assert!(s[0].prepojenie_uctu && !s[0].overitelna);
        assert_eq!(s[0].poradie_poli(), ["sync", "rating", "lists"], "x-order schémy, zvyšok na koniec");
        assert_eq!(s[0].upravene, ["sync"]);
        assert_eq!(s[1].poradie_poli(), ["api_key", "url", "tichy"], "x-order pri vlastnostiach");
        assert_eq!(s[1].tajomstva.get("api_key"), Some(&true));
        assert_eq!(s[1].hodnoty.kluc("url").and_then(Json::text).as_deref(), Some("http://10.0.0.9"));
        let jedna = rozober_sluzby(br#"{"id":"skupina-3","account_link":true}"#).unwrap();
        assert_eq!((jedna.len(), jedna[0].poradie_poli().len()), (1, 0), "jeden objekt namiesto poľa");
        assert!(rozober_sluzby(br#"{"title":"bez id"}"#).unwrap().is_empty());

        let k = rozober_kod_prepojenia(
            br#"{"user_code":"AB12-CD34","verification_url":"https://overenie.priklad.sk/kod","expires_in":900,"interval":0}"#,
        )
        .unwrap();
        assert_eq!((k.kod.as_str(), k.interval_s, k.plati_s), ("AB12-CD34", 1, Some(900)));
        assert!(rozober_kod_prepojenia(br#"{"user_code":"X"}"#).is_err());
        let p = rozober_prepojenie(br#"{"state":"connected","account":"divak","message":null}"#).unwrap();
        assert_eq!((p.stav, p.ucet.as_deref(), p.sprava), (StavPrepojenia::Prepojene, Some("divak"), None));
        assert_eq!(
            rozober_prepojenie(br#"{"state":"zaseknute"}"#).unwrap().stav,
            StavPrepojenia::Iny("zaseknute".into())
        );
        assert!(rozober_prepojenie(b"{}").is_err());

        let o = rozober_overenie_sluzby(
            br#"{"ok":false,"items":[{"name":"spojenie","ok":true},
            {"name":"prihlasenie","ok":false,"message":"zly kluc"}]}"#,
        )
        .unwrap();
        assert!(!o.ok && o.kontroly[0].ok && !o.kontroly[1].ok);
        assert_eq!(o.kontroly[1].sprava.as_deref(), Some("zly kluc"));
        let h = Json::Objekt(vec![("api_key".into(), "".into()), ("url".into(), "http://x".into())]);
        assert_eq!(
            nastavenia_sluzby_json(&h, &["sync"]).zapis(),
            r#"{"values":{"api_key":"","url":"http://x"},"reset":["sync"]}"#
        );
        assert_eq!(nastavenia_sluzby_json(&Json::Null, &[]).zapis(), r#"{"values":{},"reset":[]}"#);
    }

    /// Žánre (`GET /genres`): pole textov alebo objektov, aj vnorené; prázdne a opakované vynechá.
    #[test]
    fn zanre_tolerantne() {
        assert_eq!(rozober_zanre(r#"["Akcia","Dráma"," ","Akcia"]"#.as_bytes()).unwrap(), ["Akcia", "Dráma"]);
        assert_eq!(
            rozober_zanre(r#"[{"id":"g1","name":"Komédia"},{"title":"Horor"},{"id":"scifi"}]"#.as_bytes())
                .unwrap(),
            ["Komédia", "Horor", "scifi"]
        );
        assert_eq!(rozober_zanre(br#"{"genres":[{"name":"Dokument"}]}"#).unwrap(), ["Dokument"]);
        assert_eq!(rozober_zanre(r#"{"items":["Rodinný"]}"#.as_bytes()).unwrap(), ["Rodinný"]);
        assert!(rozober_zanre(br#"{}"#).unwrap().is_empty());
        let vela = format!("[{}]", (0..300).map(|i| format!(r#""z{i}""#)).collect::<Vec<_>>().join(","));
        assert_eq!(rozober_zanre(vela.as_bytes()).unwrap().len(), NAJVIAC_ZANROV);
    }

    #[test]
    fn h172_zoznamy_servera() {
        let t = br#"[
          {"id":"f1","kind":"favorites","name":"","description":"","visibility":"private","own":true,
           "can_edit":true,"share_count":0,"owner":"Obyvacka","item_count":3,"source":null,
           "updated_at":"2026-12-09T20:00:00Z"},
          {"id":"w1","kind":"watchlist","name":"","visibility":"private","own":true,"can_edit":true,"item_count":0},
          {"id":"c1","kind":"custom","name":"Na v\u00edkend\n","description":"pre deti","visibility":"shared",
           "own":true,"can_edit":true,"share_count":2,"owner":"Obyvacka","item_count":12,"source":"sluzba-x"},
          {"id":"c2","kind":"buduci_druh","name":"Cudzi","visibility":"shared_edit","own":false,"can_edit":true,
           "owner":"Iny pouzivatel","item_count":1},
          {"kind":"custom","name":"bez id"},
          {"id":"c1","kind":"custom","name":"opakovany"}]"#;
        let z = rozober_zoznamy(t).unwrap();
        let ids: Vec<&str> = z.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, ["f1", "w1", "c1", "c2"], "bez id a opakované id preč");
        assert_eq!(
            (z[0].druh.clone(), z[0].meno.clone(), z[0].pocet),
            (DruhZoznamuServera::Oblubene, None, Some(3))
        );
        assert_eq!(z[1].druh, DruhZoznamuServera::ChcemVidiet);
        assert_eq!(z[2].meno.as_deref(), Some("Na víkend"), "riadiace znaky preč, orezané");
        assert!(z[2].prevzaty() && z[2].zdielany() && !z[0].prevzaty() && !z[0].zdielany());
        assert_eq!(z[2].viditelnost, ViditelnostZoznamu::Zdielany);
        assert_eq!(z[3].druh, DruhZoznamuServera::Iny("buduci_druh".into()), "neznámy druh nezlomí rozbor");
        assert_eq!(
            (z[3].vlastny, z[3].smie_upravit, z[3].viditelnost.clone()),
            (false, true, ViditelnostZoznamu::ZdielanyNaUpravy)
        );
        // súkromie: Debug bez mena, popisu, majiteľa a mena služby
        let d = format!("{:?}", z[2]);
        assert!(
            !d.contains("víkend") && !d.contains("deti") && !d.contains("Obyvacka") && !d.contains("sluzba"),
            "{d}"
        );
        assert!(d.contains("zdroj: true"), "{d}");
        // tolerantne aj obal
        let x = &rozober_zoznamy(br#"{"lists":[{"id":"x","updated_at":"2026-12-09\u0007"}]}"#).unwrap()[0];
        assert_eq!(x.druh, DruhZoznamuServera::Vlastny);
        assert_eq!((x.vlastny, x.smie_upravit), (false, false), "bez own a can_edit nič neponúknuť");
        assert_eq!(x.zmeneny.as_deref(), Some("2026-12-09"), "riadiace znaky preč");
        assert!(rozober_zoznamy(b"7").is_err());

        let t =
            br#"{"list":{"id":"f1","kind":"favorites","name":"","own":true,"can_edit":true,"item_count":2},
          "items":[{"id":"m1","kind":"movie","title":"A","user_data":{"watched":true,"favorite":true,
                     "lists":["c1","c2","c1"],"started":true}},
                   {"id":"s1","kind":"series","title":"S","user_data":{"started":true,"unwatched_count":0,
                     "favorite":true}},
                   {"id":"s2","kind":"series","title":"T","user_data":{"started":false,"unwatched_count":0}},
                   {"id":"s3","kind":"series","title":"U","user_data":{"started":true,"unwatched_count":4}},
                   {"id":"m1","kind":"movie","title":"A znova"}]}"#;
        let tz = rozober_tituly_zoznamu(t).unwrap();
        assert_eq!(tz.zoznam.id, "f1");
        let d = format!("{tz:?}");
        assert!(
            d.contains("titulov: 4") && !d.contains("A znova") && !d.contains("nazov"),
            "Debug bez názvov: {d}"
        );
        let ids: Vec<&str> = tz.polozky.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["m1", "s1", "s2", "s3"]);
        let u = &tz.polozky[0].pouzivatel;
        assert_eq!(
            (u.oblubene, u.zacate, u.zoznamy.clone()),
            (true, true, vec!["c1".to_string(), "c2".to_string()])
        );
        let pozrete: Vec<bool> = tz.polozky.iter().map(SuhrnPolozky::pozrety).collect();
        assert_eq!(pozrete, [true, true, false, false], "seriál: začatý a bez nepozretých dielov");
        assert!(rozober_tituly_zoznamu(br#"{"items":[]}"#).is_err(), "bez list");
        assert_eq!(rozober_novy_zoznam(br#"{"id":"c9","kind":"custom","name":"Novy"}"#).unwrap().id, "c9");
        assert!(rozober_novy_zoznam(br#"{"name":"bez id"}"#).is_err());
    }

    #[test]
    fn h172_udaje_pouzivatela_na_karte_a_spat() {
        let j = rozober_json(
            br#"{"version":"1","blocks":[{"id":"b","type":"row","item_ids":["s1","m2"]}],"items":{
              "s1":{"id":"s1","kind":"series","title":"S","user_data":{"started":true,"unwatched_count":0,"lists":["c1"]}},
              "m2":{"id":"m2","kind":"movie","title":"M","user_data":{"watched":false}}}}"#,
        )
        .unwrap();
        let d = rozober_domov(j.zapis().as_bytes()).unwrap();
        let ulozene = domov_na_ulozenie(&d, &|o: &str| Some(o.to_string())).zapis();
        assert!(!ulozene.contains("\"started\":false") && !ulozene.contains("\"lists\":[]"), "{ulozene}");
        let d2 = rozober_domov(ulozene.as_bytes()).unwrap();
        assert_eq!(d2.polozky["s1"].pouzivatel, d.polozky["s1"].pouzivatel);
        assert!(d2.polozky["s1"].pozrety() && !d2.polozky["m2"].pozrety());
    }

    #[test]
    fn h172_zanre_s_poctom() {
        let z = rozober_zanre_s_poctom(
            r#"[{"name":"Dráma","count":120},{"name":"Horor","count":84},
            {"name":" "},{"name":"Horor","count":1},"Komédia"]"#
                .as_bytes(),
        )
        .unwrap();
        let v: Vec<(&str, Option<u32>)> = z.iter().map(|x| (x.meno.as_str(), x.pocet)).collect();
        assert_eq!(v, [("Dráma", Some(120)), ("Horor", Some(84)), ("Komédia", None)]);
    }

    /// **H212:** externé označenia – tvar detailu z denníka 02 (`tmdb_id` číslo, `imdb_id` text), vnorené objekty,
    /// polia objektov a textov, adresy; neplatné hodnoty vynechané; `Debug` a riadok denníka bez hodnôt.
    #[test]
    fn h212_externe_oznacenia_tolerantne() {
        let o = |t: &str| rozober_oznacenia(&rozober_json(t.as_bytes()).unwrap());
        // tvar detailu 02 (hodnoty sú verejne známy príklad)
        let d = o(
            r#"{"id":"a","tmdb_id":771,"imdb_id":"tt0099785","external_ids":[{"source":"tmdb","id":"9"}]}"#,
        );
        assert_eq!((d.tmdb, d.imdb.as_deref()), (Some(771), Some("tt0099785")), "priame polia majú prednosť");
        let v = o(
            r#"{"id":"a","external_ids":[{"source":"imdb","id":"tt0944947"},{"provider":"Tmdb","value":"1399"}]}"#,
        );
        assert_eq!((v.tmdb, v.imdb.as_deref()), (Some(1399), Some("tt0944947")));
        let m = o(r#"{"id":"a","provider_ids":{"Tmdb":"771","Imdb":"tt0099785","Tvdb":"5"}}"#);
        assert_eq!((m.tmdb, m.imdb.as_deref()), (Some(771), Some("tt0099785")));
        let t = o(r#"{"id":"a","external_ids":["tmdb://771","https://www.imdb.com/title/tt0099785/"]}"#);
        assert_eq!((t.tmdb, t.imdb.as_deref()), (Some(771), Some("tt0099785")));
        let u = o(
            r#"{"id":"a","ids":[{"name":"TMDB","url":"https://www.themoviedb.org/movie/771-home-alone"}]}"#,
        );
        assert_eq!(u.tmdb, Some(771));
        for zle in [
            r#"{"tmdb_id":0,"imdb_id":"tt12"}"#,
            r#"{"tmdb_id":"abc","imdb_id":"xtt0099785"}"#,
            r#"{"tmdb_id":null,"imdb_id":null,"external_ids":null}"#,
            r#"{"external_ids":[{"source":"tvdb","id":"5"}],"imdb":"tt00997851234"}"#,
            r#"{"provider_ids":{"TmdbCollection":"1234"},"external_ids":{"tmdb_rating":7,"tmdb_votes":812}}"#,
        ] {
            assert!(o(zle).ziadne(), "{zle}");
        }
        assert_eq!(format!("{d:?}"), "Oznacenia(tmdb áno, imdb áno)");
        let mut a = Oznacenia { tmdb: None, imdb: Some("tt0099785".into()) };
        a.doplni(Oznacenia { tmdb: Some(771), imdb: Some("tt1".into()) });
        assert_eq!((a.tmdb, a.imdb.as_deref()), (Some(771), Some("tt0099785")));
        // polia s označeniami: len mená kľúčov a počty
        let mut p = PoliaOznaceni::default();
        for t in [
            r#"{"id":"a","title":"Sám doma","tmdb_id":771,"imdb_id":"tt0099785","external_ids":[{"source":"tmdb","id":"771"}]}"#,
            r#"{"id":"b","title":"X","tmdb_id":null,"external_ids":["tmdb:1"]}"#,
            r#"{"id":"c","title":"Y"}"#,
        ] {
            let j = rozober_json(t.as_bytes()).unwrap();
            p.pridaj(&j, &rozober_oznacenia(&j));
        }
        let r = p.popis();
        assert_eq!(
            r,
            "položiek 3: external_ids 2, external_ids[].id 1, external_ids[].source 1, external_ids[]:t 1, \
             imdb_id 1, tmdb_id 1 · rozpoznané TMDB 2, IMDb 1"
        );
        assert!(!r.contains("771") && !r.contains("Sám"), "{r}");
        let mut z = PoliaOznaceni::default();
        z.zluc(&p);
        z.zluc(&p);
        assert_eq!((z.poloziek, z.s_tmdb, z.kluce["tmdb_id"]), (6, 4, 2));
        assert_eq!(
            PoliaOznaceni::default().popis(),
            "položiek 0: žiadne polia s označeniami · rozpoznané TMDB 0, IMDb 0"
        );
    }

    /// **H212:** zoznam s označeniami – rovnaké tituly ako bez nich (opakovaný titul raz), označenia v poradí titulov;
    /// detail len na označenia.
    #[test]
    fn h212_zoznam_a_detail_s_oznaceniami() {
        let t = br#"{"list":{"id":"z1","kind":"custom","name":"VIANOCE"},"items":[
            {"id":"m1","kind":"movie","title":"Film","year":1990,"tmdb_id":771},
            {"id":"s1","kind":"series","title":"Serial","year":2011},
            {"id":"m1","kind":"movie","title":"Film"},{"kind":"movie"}]}"#;
        let (z, o, p) = rozober_tituly_zoznamu_s_oznaceniami(t).unwrap();
        assert_eq!(z, rozober_tituly_zoznamu(t).unwrap());
        assert_eq!(z.polozky.len(), 2);
        assert_eq!((o.len(), o[0].tmdb, o[1].ziadne()), (2, Some(771), true));
        assert_eq!((p.poloziek, p.s_tmdb), (2, 1));
        let (s, o, p) = rozober_oznacenia_detailu(
            br#"{"id":"s1","kind":"series","title":"Serial","year":2011,"tmdb_id":1399,"imdb_id":"tt0944947","external_ids":[]}"#,
        )
        .unwrap();
        assert_eq!((s.id.as_str(), s.druh.clone(), o.tmdb), ("s1", DruhPolozky::Serial, Some(1399)));
        assert!(p.popis().starts_with("položiek 1: external_ids 1, imdb_id 1, tmdb_id 1"), "{}", p.popis());
        assert!(rozober_oznacenia_detailu(br#"{"title":"bez id"}"#).is_err());
    }

    /// **H214:** strana knižnice s označeniami – rovnaká strana ako bez nich, označenia v poradí položiek.
    #[test]
    fn h214_strana_s_oznaceniami() {
        let t = br#"{"items":[
            {"id":"m1","kind":"movie","title":"Film","year":1990,"tmdb_id":771,"imdb_id":"tt0099785"},
            {"kind":"movie"},
            {"id":"s1","kind":"series","title":"Serial","year":2011}],"next_cursor":"c2"}"#;
        let (s, o, p) = rozober_stranu_s_oznaceniami(t).unwrap();
        assert_eq!(s, rozober_stranu(t).unwrap());
        assert_eq!((s.polozky.len(), s.dalsi_kurzor.as_deref()), (2, Some("c2")));
        assert_eq!(
            (o.len(), o[0].tmdb, o[0].imdb.as_deref(), o[1].ziadne()),
            (2, Some(771), Some("tt0099785"), true)
        );
        assert_eq!((p.poloziek, p.s_tmdb, p.s_imdb), (2, 1, 1));
    }
}
