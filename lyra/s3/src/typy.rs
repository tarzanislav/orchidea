//! Údaje rozhrania S3 a ich rozbor z JSON (RFC 8259, [`orchidea_media::json`]).
//!
//! Rozbor je **zhovievavý a dopredu zlučiteľný**: neznáme polia sa ignorujú, chýbajúce voliteľné polia nie sú
//! chyba, neznáma hodnota výčtu sa zachová ako `Iny(text)` (novší server) a neznámy druh bloku domovskej
//! obrazovky sa preskočí. Povinné je len to, bez čoho údaj nemá zmysel (identifikátor položky, tokeny).
//! Časy sú v milisekundách, identifikátory sú reťazce (číslo zo servera sa prevedie na text).
//!
//! Mená polí, ktoré popis rozhrania neuvádza presne (napr. začiatok a koniec úseku, polia bloku domova,
//! herci), sú označené **\[H\]** – overí ich až skúšobné pripojenie vlastníka.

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
    }
}

// ------------------------------------------------------------------------------------- stav servera

/// Stav servera: `/health` (proces žije) a `/ready` (databáza a nástroje servera pripravené).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StavServera {
    pub zije: bool,
    pub pripraveny: bool,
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
}

impl std::fmt::Debug for Tokeny {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Tokeny(prístupový …, obnovovací …, platí {:?} s, zariadenie {:?}, obnova odoslaná {})",
            self.plati_s, self.zariadenie, self.obnova_odoslana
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
    Json::Objekt(o)
}

/// Tokeny zo zápisu úložiska ([`tokeny_json`]).
pub fn tokeny_z_json(j: &Json) -> Option<Tokeny> {
    let mut t = rozober_tokeny(j)?;
    t.obnova_odoslana = logicka(j, "obnova_odoslana").unwrap_or(false);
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
}

fn rozober_udaje_pouzivatela(j: &Json) -> UdajePouzivatela {
    UdajePouzivatela {
        pozicia_ms: cislo(j, "position_ms"),
        priebeh: desatinne(j, "progress").map(|p| p.clamp(0.0, 1.0)),
        pozrete: logicka(j, "watched").unwrap_or(false),
        pocet_pozreti: cislo(j, "watch_count"),
        oblubene: logicka(j, "favorite").unwrap_or(false),
        na_neskor: logicka(j, "watchlist").unwrap_or(false),
        nepozretych: cislo(j, "unwatched_count"),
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

/// Rozloží súhrn položky; bez `id` → `None` (položka sa preskočí).
pub fn rozober_suhrn(j: &Json) -> Option<SuhrnPolozky> {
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
    Some(SuhrnPolozky {
        id: text(j, "id")?,
        druh: DruhPolozky::z_textu(&text(j, "kind").unwrap_or_default()),
        nazov: text(j, "title").unwrap_or_default(),
        povodny_nazov: text(j, "original_title"),
        rok: cislo(j, "year"),
        popis: text(j, "overview"),
        hodnotenie: desatinne(j, "rating"),
        obrazky,
        dostupne: logicka(j, "available").unwrap_or(true),
        odznaky: texty(j, "badges"),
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

/// Rozloží `GET /items`.
pub fn rozober_stranu(telo: &[u8]) -> Result<StranaPoloziek, Chyba> {
    let j = rozober_json(telo)?;
    Ok(StranaPoloziek {
        polozky: pole(&j, "items").iter().filter_map(rozober_suhrn).collect(),
        dalsi_kurzor: text(&j, "next_cursor"),
    })
}

/// Rozloží `GET /items/{id}/children` (sezóny seriálu, diely sezóny vrátane chýbajúcich) – pole položiek
/// alebo objekt s poľom `items` **\[H\]**.
pub fn rozober_deti(telo: &[u8]) -> Result<Vec<SuhrnPolozky>, Chyba> {
    let j = rozober_json(telo)?;
    let prvky = match &j {
        Json::Pole(p) => p.as_slice(),
        _ => pole(&j, "items"),
    };
    Ok(prvky.iter().filter_map(rozober_suhrn).collect())
}

/// Osoba v obsadení alebo štábe **\[H\]** (`id`, `name`, `character` alebo `role`, `job`, obrázok `image`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Osoba {
    pub id: Option<String>,
    pub meno: String,
    /// postava (herec) alebo funkcia (štáb)
    pub uloha: Option<String>,
    pub obrazok: Option<String>,
}

fn rozober_osobu(j: &Json) -> Option<Osoba> {
    if let Some(m) = j.neprazdny_text() {
        return Some(Osoba { id: None, meno: m, uloha: None, obrazok: None });
    }
    Some(Osoba {
        id: text(j, "id"),
        meno: text(j, "name")?,
        uloha: text(j, "character").or_else(|| text(j, "role")).or_else(|| text(j, "job")),
        obrazok: text(j, "image").or_else(|| text(j, "photo")),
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

/// Externá stopa (titulky vedľa súboru) **\[H\]** – `id`, `language`, `format`, `title`, `is_forced`, `is_sdh`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternaStopa {
    pub id: Option<String>,
    pub jazyk: Option<String>,
    pub format: Option<String>,
    pub nazov: Option<String>,
    pub vynutena: bool,
    pub sdh: bool,
}

fn rozober_externu(j: &Json) -> ExternaStopa {
    ExternaStopa {
        id: text(j, "id"),
        jazyk: text(j, "language"),
        format: text(j, "format").or_else(|| text(j, "codec")),
        nazov: text(j, "title"),
        vynutena: logicka(j, "is_forced").unwrap_or(false),
        sdh: logicka(j, "is_sdh").unwrap_or(false),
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

/// Rozloží `GET /items/{id}`.
pub fn rozober_detail(telo: &[u8]) -> Result<DetailPolozky, Chyba> {
    let j = rozober_json(telo)?;
    let suhrn = rozober_suhrn(&j).ok_or_else(|| Chyba::Odpoved("detail položky bez id".into()))?;
    Ok(DetailPolozky {
        suhrn,
        herci: pole(&j, "cast").iter().filter_map(rozober_osobu).collect(),
        stab: pole(&j, "crew").iter().filter_map(rozober_osobu).collect(),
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

/// Blok domovskej obrazovky. Polia okrem `id` a `type` **\[H\]**: `title`, `items` (identifikátory alebo
/// objekty s `id`), `text` alebo `message`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blok {
    pub id: String,
    pub druh: DruhBloku,
    pub nazov: Option<String>,
    /// identifikátory položiek – súhrny sú v [`Domov::polozky`]
    pub polozky: Vec<String>,
    pub text: Option<String>,
}

/// Domovská obrazovka (`GET /home`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Domov {
    /// bloky v poradí; neznáme druhy sú už vynechané
    pub bloky: Vec<Blok>,
    /// súhrny položiek podľa identifikátora (`items{}`)
    pub polozky: BTreeMap<String, SuhrnPolozky>,
    /// `version` – zmena rozloženia
    pub verzia: Option<String>,
}

impl Domov {
    /// Súhrny položiek bloku v poradí (chýbajúce súhrny sa vynechajú).
    pub fn polozky_bloku<'a>(&'a self, b: &'a Blok) -> impl Iterator<Item = &'a SuhrnPolozky> + 'a {
        b.polozky.iter().filter_map(|id| self.polozky.get(id))
    }
}

/// Rozloží `GET /home`: neznámy druh bloku (novší server) sa preskočí, súhrny položiek z `items{}` (objekt podľa
/// identifikátora; pole súhrnov sa tiež prijme).
pub fn rozober_domov(telo: &[u8]) -> Result<Domov, Chyba> {
    let j = rozober_json(telo)?;
    let mut polozky = BTreeMap::new();
    if let Some(p) = j.kluc("items") {
        for s in p.prvky().into_iter().filter_map(rozober_suhrn) {
            polozky.insert(s.id.clone(), s);
        }
    }
    let bloky = pole(&j, "blocks")
        .iter()
        .filter_map(|b| {
            let druh = DruhBloku::z_textu(&text(b, "type")?);
            if matches!(druh, DruhBloku::Iny(_)) {
                return None;
            }
            Some(Blok {
                id: text(b, "id").unwrap_or_default(),
                druh,
                nazov: text(b, "title"),
                polozky: pole(b, "items")
                    .iter()
                    .filter_map(|p| p.neprazdny_text().or_else(|| text(p, "id")))
                    .collect(),
                text: text(b, "text").or_else(|| text(b, "message")),
            })
        })
        .collect();
    Ok(Domov { bloky, polozky, verzia: text(&j, "version") })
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
    /// Druh úseku na preskočenie (`segments[]`).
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

/// Možnosť zvuku na výber (`audio_options[]`); polia okrem `playable` **\[H\]**.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoznostZvuku {
    /// index prúdu (`index` alebo `stream`) – hodnota pre [`crate::PlanZiadost::zvukovy_prud`]
    pub index: Option<u32>,
    pub hratelnost: Hratelnost,
    pub kodek: Option<String>,
    pub kanaly: Option<u32>,
    pub jazyk: Option<String>,
    pub nazov: Option<String>,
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

/// Úsek na preskočenie; mená polí `type`, `start_ms`, `end_ms` **\[H\]**.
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
                index: cislo(a, "index").or_else(|| cislo(a, "stream")),
                hratelnost: Hratelnost::z_textu(&text(a, "playable").unwrap_or_else(|| "no".into())),
                kodek: text(a, "codec"),
                kanaly: cislo(a, "channels"),
                jazyk: text(a, "language"),
                nazov: text(a, "title"),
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
                    druh: DruhUseku::z_textu(&text(u, "type").or_else(|| text(u, "kind"))?),
                    od_ms: cislo(u, "start_ms")?,
                    do_ms: cislo(u, "end_ms"),
                })
            })
            .collect(),
        dalsia_polozka: text(&j, "next_item_id"),
        dovody: texty(&j, "reasons"),
        url_stiahnutia: text(&j, "download_url"),
    })
}

// ------------------------------------------------------------------------------------ hlásenie priebehu

/// Stav pozretia, ktorý server vráti po hlásení priebehu (polia ako `user_data` **\[H\]**).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StavPozretia {
    pub pozrete: Option<bool>,
    pub pozicia_ms: Option<u64>,
    pub priebeh: Option<f64>,
}

/// Rozloží odpoveď `PUT /playback/progress` (prázdne telo = `None`).
pub fn rozober_stav_pozretia(telo: &[u8]) -> Result<Option<StavPozretia>, Chyba> {
    if telo.iter().all(u8::is_ascii_whitespace) {
        return Ok(None);
    }
    let j = rozober_json(telo)?;
    let u = j.kluc("user_data").unwrap_or(&j);
    Ok(Some(StavPozretia {
        pozrete: logicka(u, "watched"),
        pozicia_ms: cislo(u, "position_ms"),
        priebeh: desatinne(u, "progress").map(|p| p.clamp(0.0, 1.0)),
    }))
}

#[cfg(test)]
mod skusky {
    use super::*;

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
    fn domov_s_neznamym_blokom() {
        let d = rozober_domov(
            br#"{"version":3,"blocks":[
                {"id":"b1","type":"row","title":"Pokracovat","items":["i1",{"id":"i2"},"chyba"]},
                {"id":"b2","type":"hologram","items":["i1"]},
                {"id":"b3","type":"notice","message":"Udrzba o 22:00"},
                {"type":"banner","items":["i2"]}],
              "items":{"i1":{"id":"i1","kind":"movie","title":"Film","year":2024,"rating":7.9,
                             "images":{"poster":"/api/v1/images/p1?sig=x"},"user_data":{"progress":0.4}},
                       "i2":{"id":"i2","kind":"episode","title":"Diel","season_number":1,"episode_number":2,
                             "episode_number_end":3,"locked":true,"available":false}}}"#,
        )
        .unwrap();
        assert_eq!(d.verzia.as_deref(), Some("3"));
        assert_eq!(d.bloky.len(), 3, "neznámy druh „hologram“ sa preskočí");
        assert_eq!(d.bloky[0].polozky, ["i1", "i2", "chyba"]);
        let v: Vec<&str> = d.polozky_bloku(&d.bloky[0]).map(|s| s.nazov.as_str()).collect();
        assert_eq!(v, ["Film", "Diel"]);
        assert_eq!(d.bloky[1].text.as_deref(), Some("Udrzba o 22:00"));
        assert_eq!(d.bloky[2].druh, DruhBloku::Banner);
        let f = &d.polozky["i1"];
        assert_eq!((f.druh.clone(), f.rok, f.hodnotenie), (DruhPolozky::Film, Some(2024), Some(7.9)));
        assert_eq!(f.pouzivatel.priebeh, Some(0.4));
        let e = &d.polozky["i2"];
        assert!(e.zamknute && !e.dostupne);
        assert_eq!((e.cislo_dielu, e.cislo_dielu_do), (Some(2), Some(3)));
    }

    #[test]
    fn plan_a_nezname_hodnoty() {
        let p = rozober_plan(
            br#"{"method":"audio_transcode","url":"/api/v1/hls/s1/master.m3u8?uid=u&exp=1&sig=s","container":"mp4",
                "duration_ms":5400000,"resume_ms":60000,"stream_offset_ms":58000,"session_id":"s1",
                "video":{"codec":"hevc","width":3840,"height":2160,"hdr":"hdr10"},
                "audio":{"mode":"generated","output_codec":"eac3","channels":6,"source_stream":2,"language":"ces"},
                "audio_options":[{"index":1,"playable":"direct","codec":"ac3"},{"index":2,"playable":"telepatia"}],
                "subtitles":[{"id":"emb_f1_3","format":"ass","delivery":"embedded","selected":true},
                             {"id":"ext_9","format":"webvtt","delivery":"external","url":"/api/v1/subtitles/a.vtt?sig=1",
                              "is_forced":true},{"format":"bez id"}],
                "segments":[{"type":"intro","start_ms":1000,"end_ms":61000},{"type":"credits","start_ms":5300000},
                            {"type":"intro"}],
                "next_item_id":"e2","reasons":["audio_codec_unsupported"],"novinka":{"a":1}}"#,
        )
        .unwrap();
        assert_eq!(p.metoda, MetodaPrehravania::PrekodovanieZvuku);
        assert!(p.je_hls());
        assert_eq!(p.zvuk.as_ref().unwrap().rezim, RezimZvuku::Generovany);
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
        let p = rozober_plan(br#"{"method":"teleport","url":null}"#).unwrap();
        assert_eq!((p.metoda.text(), p.url.clone(), p.je_hls()), ("teleport", None, false));
        assert!(rozober_plan(br#"{"url":"/x"}"#).is_err(), "bez metódy");
    }

    #[test]
    fn detail_verzie_a_prudy() {
        let d = rozober_detail(
            br#"{"id":"m1","kind":"movie","title":"Film","genres":["Drama",{"id":3,"name":"Komedia"}],
                "cast":[{"name":"Herec","character":"Postava"},{"bez":"mena"}],"crew":[{"name":"Rezia","job":"Director"}],
                "runtime_minutes":95,"age_rating":"12","preferred_version_id":"v2",
                "versions":[{"id":"v1","label":"1080p","container":"mkv","duration_ms":5700000,"size":4000000000,
                  "status":"missing","streams":[
                    {"index":0,"kind":"video","codec":"h264","width":1920,"height":1080,"bit_depth":8,"frame_rate":"24000/1001"},
                    {"index":1,"kind":"audio","codec":"eac3","channels":6,"language":"eng","is_default":true,"spatial":"atmos"},
                    {"index":2,"kind":"subtitle","codec":"subrip","language":"slk","is_forced":true},
                    {"index":3,"kind":"data"}],
                  "external_tracks":[{"id":"9","language":"ces","format":"srt"}]},
                  {"id":"v2","status":"novy_stav","hdr_formats":["hdr10","dv"]}]}"#,
        )
        .unwrap();
        assert_eq!(d.zanre, ["Drama", "Komedia"]);
        assert_eq!(d.herci.len(), 1);
        assert_eq!(d.stab[0].uloha.as_deref(), Some("Director"));
        let v = &d.verzie[0];
        assert_eq!((v.stav.clone(), v.velkost), (StavVerzie::Chyba, Some(4_000_000_000)));
        assert_eq!(v.prudy[0].snimkova_frekvencia.as_deref(), Some("24000/1001"));
        assert_eq!(v.prudy[1].priestorovy.as_deref(), Some("atmos"));
        assert!(v.prudy[2].vynuteny);
        assert_eq!(v.prudy[3].druh, DruhPrudu::Iny("data".into()));
        assert_eq!(v.externe[0].format.as_deref(), Some("srt"));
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
        assert_eq!(rozober_deti(br#"{"items":[{"id":"e1"}]}"#).unwrap().len(), 1);
        assert_eq!(rozober_stav_pozretia(b"").unwrap(), None);
        let p =
            rozober_stav_pozretia(br#"{"watched":true,"position_ms":0,"progress":1.7}"#).unwrap().unwrap();
        assert_eq!(p, StavPozretia { pozrete: Some(true), pozicia_ms: Some(0), priebeh: Some(1.0) });
        assert!(rozober_stav_pozretia(b"{").is_err());
    }
}
