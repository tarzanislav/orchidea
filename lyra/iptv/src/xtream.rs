//! **Xtream – filmy (VOD), seriály a krátky program** – doplnok k živým staniciam v `orchidea_media::xtream`
//! (vlákno D; ten súbor sa nemení – tu sú len nové, oddelené časti).
//!
//! **Zdroj:** rozhranie `player_api.php` **nemá normu ani verejnú špecifikáciu** – mená akcií a polí sú
//! **zaužívaná prax** (opisy v dokumentácii prehrávačov a poskytovateľov; kód iných klientov sa nečítal). Rozbor
//! je preto tolerantný: číslo aj ako text, `null`, chýbajúce polia, prázdne zoznamy ako `[]` aj `{}`; čo LÝRA
//! nepotrebuje, sa ignoruje. Každé použité pole je pri poli nižšie; body označené **\[H\]** sú hypotézy, ktoré overí
//! až skúšobné pripojenie vlastníka.
//!
//! Akcie: `get_vod_categories`, `get_vod_streams` (`category_id`), `get_vod_info` (`vod_id`),
//! `get_series_categories`, `get_series` (`category_id`), `get_series_info` (`series_id`), `get_short_epg`
//! (`stream_id`, `limit`); program XMLTV celej služby je `xmltv.php`. Adresy prúdov:
//! `{server}/movie/{meno}/{heslo}/{id}.{prípona}`, `{server}/series/{meno}/{heslo}/{id dielu}.{prípona}` – prípona
//! z `container_extension`.
//!
//! **H406 (24. 12. 2026):** na žiadosť vlastníka sa porovnalo **správanie** verejného klienta (filmy Xtream: HLS
//! podľa prípony a obsahu, prípona z podrobností, potom zo zoznamu) s LÝROU – len opis správania, **nič sa
//! neprevzalo** (žiadny kód ani text). Poistka HLS je vlastná (`lyra_prud::s3::poistka_vod`).
//!
//! Vlastník: IPTV a Xtream v LÝRE, 4. 12. 2026 (úloha I1).

use orchidea_media::json::{self, Json};
use orchidea_media::odkaz;
use orchidea_media::xtream::PrihlasenieXtream;

use crate::chyba::Chyba;
use crate::model::TajnaAdresa;
use crate::xmltv::Relacia;

/// Prípona filmu alebo dielu, keď ju služba neuvedie (H406: film – ani v podrobnostiach, ani v položke zoznamu;
/// doplní KLÍČ). **\[H\]**
pub const PRIPONA_VOD: &str = "mp4";
/// Najviac položiek v jednej odpovedi (filmy, seriály, diely) – ochrana pamäte krabičky.
pub const NAJVIAC_POLOZIEK: usize = 200_000;

/// Druh obsahu služby (kategórie sú pre každý zvlášť).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhObsahu {
    Zive,
    Filmy,
    Serialy,
}

impl DruhObsahu {
    /// Akcia `player_api.php` so zoznamom kategórií.
    pub fn akcia_kategorii(self) -> &'static str {
        match self {
            DruhObsahu::Zive => "get_live_categories",
            DruhObsahu::Filmy => "get_vod_categories",
            DruhObsahu::Serialy => "get_series_categories",
        }
    }
}

// ------------------------------------------------------------------------------------------------- adresy

/// Prípona prúdu: len písmená a číslice (najviac 8), inak `nahrada` – prípona zo služby ide do adresy.
pub fn bezpecna_pripona<'a>(pripona: Option<&'a str>, nahrada: &'a str) -> &'a str {
    pripona
        .map(str::trim)
        .filter(|p| !p.is_empty() && p.len() <= 8 && p.bytes().all(|b| b.is_ascii_alphanumeric()))
        .unwrap_or(nahrada)
}

fn adresa_prudu(p: &PrihlasenieXtream, druh: &str, id: &str, pripona: &str) -> TajnaAdresa {
    TajnaAdresa::nova(format!(
        "{}/{druh}/{}/{}/{}.{}",
        p.server,
        odkaz::zakoduj(&p.meno),
        odkaz::zakoduj(&p.heslo),
        odkaz::zakoduj(id),
        odkaz::zakoduj(pripona)
    ))
}

/// Živá stanica: `{server}/live/{meno}/{heslo}/{id}.{prípona}` (prípona podľa
/// [`orchidea_media::xtream::UcetXtream::pripona`] – `ts`, ak ho služba dovolí, rozhodnutie D5).
pub fn adresa_zivej(p: &PrihlasenieXtream, stream_id: u64, pripona: &str) -> TajnaAdresa {
    TajnaAdresa::nova(p.adresa_prudu(stream_id, pripona))
}

/// Film: `{server}/movie/{meno}/{heslo}/{stream_id}.{container_extension}`.
pub fn adresa_filmu(p: &PrihlasenieXtream, f: &FilmXtream) -> TajnaAdresa {
    adresa_prudu(p, "movie", &f.id.to_string(), bezpecna_pripona(f.pripona.as_deref(), PRIPONA_VOD))
}

/// Diel seriálu: `{server}/series/{meno}/{heslo}/{id dielu}.{container_extension}`.
pub fn adresa_dielu(p: &PrihlasenieXtream, d: &DielXtream) -> TajnaAdresa {
    adresa_prudu(p, "series", &d.id, bezpecna_pripona(d.pripona.as_deref(), PRIPONA_VOD))
}

/// Čas `start` adresy archívu Xtream: `RRRR-MM-DD:HH-MM`. `t` sú sekundy „UTC“ už posunuté o pásmo servera
/// (služby čítajú `start` v miestnom čase servera **\[H\]**); sekundy sa zahodia.
pub fn cas_archivu(t: i64) -> String {
    let (r, m, d) = orchidea_pomocky::datum::datum_z_dni(t.div_euclid(86_400));
    let s = t.rem_euclid(86_400);
    format!("{r:04}-{m:02}-{d:02}:{:02}-{:02}", s / 3600, s / 60 % 60)
}

/// **H467** (presunuté zo sondy archívu H464): štandardné adresy archívu Xtream v poradí skúšania –
/// `timeshift/…/.ts`, `streaming/timeshift.php`, `timeshift/…/.m3u8`; `start` z [`cas_archivu`], `dlzka_min`
/// v minútach. Prvá časť dvojice je krátke slovo formy (`ts`, `php`, `m3u8`) do denníka.
pub fn adresy_archivu(
    p: &PrihlasenieXtream,
    id: u64,
    start: &str,
    dlzka_min: i64,
) -> [(&'static str, TajnaAdresa); 3] {
    let (m, h) = (odkaz::zakoduj(&p.meno), odkaz::zakoduj(&p.heslo));
    let s = &p.server;
    [
        ("ts", TajnaAdresa::nova(format!("{s}/timeshift/{m}/{h}/{dlzka_min}/{start}/{id}.ts"))),
        (
            "php",
            TajnaAdresa::nova(format!(
                "{s}/streaming/timeshift.php?username={m}&password={h}&stream={id}&start={start}&duration={dlzka_min}"
            )),
        ),
        ("m3u8", TajnaAdresa::nova(format!("{s}/timeshift/{m}/{h}/{dlzka_min}/{start}/{id}.m3u8"))),
    ]
}

/// Program XMLTV celej služby: `{server}/xmltv.php?username=…&password=…`.
pub fn adresa_xmltv(p: &PrihlasenieXtream) -> String {
    format!(
        "{}/xmltv.php?username={}&password={}",
        p.server,
        odkaz::zakoduj(&p.meno),
        odkaz::zakoduj(&p.heslo)
    )
}

// ------------------------------------------------------------------------------------- pomocné rozbory

fn text(j: &Json, k: &str) -> Option<String> {
    j.kluc(k).and_then(Json::neprazdny_text)
}

fn prvy_text(j: &Json, kluce: &[&str]) -> Option<String> {
    kluce.iter().find_map(|k| text(j, k))
}

fn cislo_u32(j: &Json, k: &str) -> Option<u32> {
    j.kluc(k).and_then(Json::cele).and_then(|v| u32::try_from(v).ok())
}

/// Čas v sekundách od 1970 (UTC), kladný.
fn cas(j: &Json, k: &str) -> Option<i64> {
    j.kluc(k).and_then(Json::cele_so_znamienkom).filter(|&t| t > 0)
}

/// Hodnotenie – číslo alebo text s číslom; 0 a záporné = neuvedené.
fn hodnotenie(j: &Json, k: &str) -> Option<f64> {
    j.kluc(k).and_then(Json::desatinne).filter(|&h| h > 0.0)
}

/// Kategórie: `category_id` a ďalšie z `category_ids`.
fn kategorie(j: &Json) -> Vec<String> {
    let mut v: Vec<String> = text(j, "category_id").into_iter().collect();
    for k in j.kluc("category_ids").map(Json::prvky).unwrap_or_default() {
        if let Some(k) = k.neprazdny_text()
            && !v.contains(&k)
        {
            v.push(k);
        }
    }
    v
}

/// Zoznam adries (`backdrop_path` je pole, niekedy jeden text). **\[H\]**
fn adresy(j: &Json, k: &str) -> Vec<String> {
    match j.kluc(k) {
        Some(Json::Pole(p)) => p.iter().filter_map(Json::neprazdny_text).collect(),
        Some(t) => t.neprazdny_text().into_iter().collect(),
        None => Vec::new(),
    }
}

/// Trvanie: `duration_secs` (sekundy), inak `duration` v tvare `hh:mm:ss`.
fn trvanie(j: &Json) -> Option<u32> {
    if let Some(s) = cislo_u32(j, "duration_secs").filter(|&s| s > 0) {
        return Some(s);
    }
    let t = text(j, "duration")?;
    let mut s = 0u32;
    for c in t.split(':') {
        s = s.checked_mul(60)?.checked_add(c.trim().parse().ok()?)?;
    }
    (s > 0).then_some(s)
}

/// Pole položiek odpovede (aj objekt s položkami ako hodnotami); viac ako [`NAJVIAC_POLOZIEK`] je chyba.
fn polozky(j: &Json) -> Result<Vec<&Json>, Chyba> {
    let v = j.prvky();
    if v.len() > NAJVIAC_POLOZIEK {
        return Err(Chyba::Limit(format!("odpoveď má viac ako {NAJVIAC_POLOZIEK} položiek")));
    }
    Ok(v)
}

// ---------------------------------------------------------------------------------------------- filmy

/// Film (`get_vod_streams`, `movie_data` v `get_vod_info`).
#[derive(Debug, Clone, PartialEq)]
pub struct FilmXtream {
    /// `stream_id` – číslo prúdu v adrese
    pub id: u64,
    /// `num` – poradie v službe
    pub cislo: Option<u32>,
    /// `name`
    pub meno: String,
    /// `stream_icon` – plagát
    pub plagat: Option<String>,
    /// `category_id` a `category_ids`
    pub kategorie: Vec<String>,
    /// `rating` (bežne 0–10) **\[H\]** – stupnica nie je istá
    pub hodnotenie: Option<f64>,
    /// `rating_5based` (0–5)
    pub hodnotenie_5: Option<f64>,
    /// `added` – kedy služba film pridala (sekundy od 1970)
    pub pridane: Option<i64>,
    /// `container_extension` – prípona v adrese prúdu (`mkv`, `mp4` …)
    pub pripona: Option<String>,
    /// `year` **\[H\]** – nie všetky služby ho majú
    pub rok: Option<u32>,
    /// `tmdb` alebo `tmdb_id` – identifikátor v katalógu TMDB (pre sledovanie pozretého) **\[H\]**
    pub tmdb: Option<String>,
}

fn film(j: &Json) -> Option<FilmXtream> {
    let id = j.kluc("stream_id").and_then(Json::cele)?;
    Some(FilmXtream {
        id,
        cislo: cislo_u32(j, "num"),
        meno: text(j, "name").unwrap_or_else(|| format!("Film {id}")),
        plagat: text(j, "stream_icon"),
        kategorie: kategorie(j),
        hodnotenie: hodnotenie(j, "rating"),
        hodnotenie_5: hodnotenie(j, "rating_5based"),
        pridane: cas(j, "added"),
        pripona: text(j, "container_extension"),
        rok: cislo_u32(j, "year").filter(|&r| (1870..3000).contains(&r)),
        tmdb: prvy_text(j, &["tmdb", "tmdb_id"]).filter(|t| t != "0"),
    })
}

/// Rozloží zoznam filmov (`get_vod_streams`); položky bez `stream_id` sa vynechajú.
pub fn rozober_filmy(odpoved: &[u8]) -> Result<Vec<FilmXtream>, Chyba> {
    let j = json::rozober(odpoved)?;
    Ok(polozky(&j)?.into_iter().filter_map(film).collect())
}

/// Podrobnosti filmu (`get_vod_info`: `info` a `movie_data`).
#[derive(Debug, Clone, PartialEq)]
pub struct DetailFilmu {
    pub film: FilmXtream,
    /// `info.plot` alebo `info.description`
    pub popis: Option<String>,
    /// `info.genre`
    pub zaner: Option<String>,
    /// `info.director`
    pub reziser: Option<String>,
    /// `info.cast` alebo `info.actors`
    pub herci: Option<String>,
    /// `info.releasedate` alebo `info.release_date` – text, ako ho služba poslala (bežne `RRRR-MM-DD`)
    pub datum: Option<String>,
    /// `info.duration_secs`, inak `info.duration` (`hh:mm:ss`)
    pub trvanie_s: Option<u32>,
    /// `info.cover_big` alebo `info.movie_image` – väčší plagát
    pub plagat_velky: Option<String>,
    /// `info.backdrop_path` – pozadia
    pub pozadia: Vec<String>,
    /// `info.youtube_trailer` – identifikátor ukážky (len údaj)
    pub ukazka: Option<String>,
    /// `info.country`
    pub krajina: Option<String>,
    /// `info.o_name` – pôvodný názov **\[H\]**, dávajú ho len niektoré služby
    pub povodny: Option<String>,
}

/// Rozloží podrobnosti filmu (`get_vod_info`); `id` = žiadané `vod_id` (ak `movie_data` chýba). Prázdne `info`
/// môže byť `[]` **\[H\]**.
pub fn rozober_detail_filmu(odpoved: &[u8], id: u64) -> Result<DetailFilmu, Chyba> {
    let j = json::rozober(odpoved)?;
    if !matches!(j, Json::Objekt(_)) {
        return Err(Chyba::Odpoved("get_vod_info: čakal sa objekt".into()));
    }
    let prazdny = Json::Objekt(Vec::new());
    let info = j.kluc("info").filter(|i| matches!(i, Json::Objekt(_))).unwrap_or(&prazdny);
    let data = j.kluc("movie_data").filter(|i| matches!(i, Json::Objekt(_)));
    let mut f = data.and_then(film).unwrap_or_else(|| FilmXtream {
        id,
        cislo: None,
        meno: text(info, "name").unwrap_or_else(|| format!("Film {id}")),
        plagat: None,
        kategorie: Vec::new(),
        hodnotenie: None,
        hodnotenie_5: None,
        pridane: None,
        pripona: None,
        rok: None,
        tmdb: None,
    });
    if f.hodnotenie.is_none() {
        f.hodnotenie = hodnotenie(info, "rating");
    }
    if f.tmdb.is_none() {
        f.tmdb = text(info, "tmdb_id").filter(|t| t != "0");
    }
    if f.plagat.is_none() {
        f.plagat = prvy_text(info, &["movie_image", "cover_big"]);
    }
    Ok(DetailFilmu {
        popis: prvy_text(info, &["plot", "description"]),
        zaner: text(info, "genre"),
        reziser: text(info, "director"),
        herci: prvy_text(info, &["cast", "actors"]),
        datum: prvy_text(info, &["releasedate", "release_date"]),
        trvanie_s: trvanie(info),
        plagat_velky: prvy_text(info, &["cover_big", "movie_image"]),
        pozadia: adresy(info, "backdrop_path"),
        ukazka: text(info, "youtube_trailer"),
        krajina: text(info, "country"),
        povodny: text(info, "o_name"),
        film: f,
    })
}

// -------------------------------------------------------------------------------------------- seriály

/// Seriál (`get_series`, `info` v `get_series_info`).
#[derive(Debug, Clone, PartialEq)]
pub struct SerialXtream {
    /// `series_id`
    pub id: u64,
    /// `num`
    pub cislo: Option<u32>,
    /// `name`
    pub meno: String,
    /// `cover` – obal
    pub obal: Option<String>,
    /// `plot`
    pub popis: Option<String>,
    /// `genre`
    pub zaner: Option<String>,
    /// `cast`
    pub herci: Option<String>,
    /// `director`
    pub reziser: Option<String>,
    /// `releaseDate` alebo `release_date` – text zo služby
    pub datum: Option<String>,
    /// `rating`
    pub hodnotenie: Option<f64>,
    /// `rating_5based`
    pub hodnotenie_5: Option<f64>,
    /// `last_modified` – posledná zmena (sekundy od 1970)
    pub zmenene: Option<i64>,
    /// `backdrop_path`
    pub pozadia: Vec<String>,
    /// `youtube_trailer`
    pub ukazka: Option<String>,
    /// `category_id` a `category_ids`
    pub kategorie: Vec<String>,
    /// `tmdb` alebo `tmdb_id` **\[H\]**
    pub tmdb: Option<String>,
}

fn serial(j: &Json, id: Option<u64>) -> Option<SerialXtream> {
    let id = j.kluc("series_id").and_then(Json::cele).or(id)?;
    Some(SerialXtream {
        id,
        cislo: cislo_u32(j, "num"),
        meno: text(j, "name").unwrap_or_else(|| format!("Seriál {id}")),
        obal: text(j, "cover"),
        popis: prvy_text(j, &["plot", "description"]),
        zaner: text(j, "genre"),
        herci: prvy_text(j, &["cast", "actors"]),
        reziser: text(j, "director"),
        datum: prvy_text(j, &["releaseDate", "release_date", "releasedate"]),
        hodnotenie: hodnotenie(j, "rating"),
        hodnotenie_5: hodnotenie(j, "rating_5based"),
        zmenene: cas(j, "last_modified"),
        pozadia: adresy(j, "backdrop_path"),
        ukazka: text(j, "youtube_trailer"),
        kategorie: kategorie(j),
        tmdb: prvy_text(j, &["tmdb", "tmdb_id"]).filter(|t| t != "0"),
    })
}

/// Rozloží zoznam seriálov (`get_series`); položky bez `series_id` sa vynechajú.
pub fn rozober_serialy(odpoved: &[u8]) -> Result<Vec<SerialXtream>, Chyba> {
    let j = json::rozober(odpoved)?;
    Ok(polozky(&j)?.into_iter().filter_map(|s| serial(s, None)).collect())
}

/// Sezóna (`seasons` v `get_series_info`).
#[derive(Debug, Clone, PartialEq)]
pub struct SezonaXtream {
    /// `season_number`
    pub cislo: u32,
    /// `name`
    pub meno: Option<String>,
    /// `episode_count`
    pub pocet_dielov: Option<u32>,
    /// `overview`
    pub popis: Option<String>,
    /// `air_date` – text zo služby
    pub datum: Option<String>,
    /// `cover_big` alebo `cover`
    pub obal: Option<String>,
}

/// Diel (`episodes` v `get_series_info`).
#[derive(Debug, Clone, PartialEq)]
pub struct DielXtream {
    /// `id` – identifikátor dielu v adrese prúdu (bežne číslice v texte)
    pub id: String,
    /// `season`, inak kľúč sezóny v `episodes`
    pub sezona: u32,
    /// `episode_num`
    pub cislo: Option<u32>,
    /// `title`, inak `info.name`
    pub meno: String,
    /// `container_extension`
    pub pripona: Option<String>,
    /// `info.plot`
    pub popis: Option<String>,
    /// `info.movie_image` – obrázok dielu
    pub obrazok: Option<String>,
    /// `info.releasedate` alebo `info.air_date` – text zo služby
    pub datum: Option<String>,
    /// `info.duration_secs`, inak `info.duration`
    pub trvanie_s: Option<u32>,
    /// `info.rating`
    pub hodnotenie: Option<f64>,
    /// `added`
    pub pridane: Option<i64>,
}

/// Podrobnosti seriálu (`get_series_info`).
#[derive(Debug, Clone, PartialEq)]
pub struct DetailSerialu {
    pub serial: SerialXtream,
    /// sezóny podľa čísla (aj tie, ktoré služba uviedla len pri dieloch)
    pub sezony: Vec<SezonaXtream>,
    /// diely podľa sezóny a čísla
    pub diely: Vec<DielXtream>,
}

impl DetailSerialu {
    /// Diely sezóny v poradí.
    pub fn diely_sezony(&self, sezona: u32) -> impl Iterator<Item = &DielXtream> {
        self.diely.iter().filter(move |d| d.sezona == sezona)
    }
}

/// Diel z objektu; `sezona` = kľúč sezóny v `episodes`.
fn diel(j: &Json, sezona: Option<u32>) -> Option<DielXtream> {
    let id = text(j, "id")?;
    let prazdny = Json::Objekt(Vec::new());
    let info = j.kluc("info").filter(|i| matches!(i, Json::Objekt(_))).unwrap_or(&prazdny);
    let sezona = cislo_u32(j, "season").or(sezona).unwrap_or(0);
    let cislo = cislo_u32(j, "episode_num");
    Some(DielXtream {
        meno: text(j, "title")
            .or_else(|| text(info, "name"))
            .unwrap_or_else(|| format!("S{sezona:02}E{:02}", cislo.unwrap_or(0))),
        id,
        sezona,
        cislo,
        pripona: text(j, "container_extension"),
        popis: prvy_text(info, &["plot", "description"]),
        obrazok: prvy_text(info, &["movie_image", "cover_big"]),
        datum: prvy_text(info, &["releasedate", "air_date", "release_date"]),
        trvanie_s: trvanie(info),
        hodnotenie: hodnotenie(info, "rating"),
        pridane: cas(j, "added"),
    })
}

/// Rozloží podrobnosti seriálu (`get_series_info`); `id` = žiadané `series_id`. `episodes` býva objekt
/// `{"1": [diely], "2": [...]}`, niektoré služby posielajú pole polí alebo jedno pole dielov **\[H\]** – berú sa
/// všetky tri tvary.
pub fn rozober_detail_serialu(odpoved: &[u8], id: u64) -> Result<DetailSerialu, Chyba> {
    let j = json::rozober(odpoved)?;
    if !matches!(j, Json::Objekt(_)) {
        return Err(Chyba::Odpoved("get_series_info: čakal sa objekt".into()));
    }
    let prazdny = Json::Objekt(Vec::new());
    let info = j.kluc("info").filter(|i| matches!(i, Json::Objekt(_))).unwrap_or(&prazdny);
    // so zadaným identifikátorom je seriál vždy (aj z prázdneho `info`)
    let Some(serial) = serial(info, Some(id)).map(|s| SerialXtream { id, ..s }) else {
        return Err(Chyba::Odpoved("get_series_info: seriál bez identifikátora".into()));
    };
    let mut diely: Vec<DielXtream> = Vec::new();
    let mut pridaj = |d: Option<DielXtream>| -> Result<(), Chyba> {
        if let Some(d) = d {
            if diely.len() >= NAJVIAC_POLOZIEK {
                return Err(Chyba::Limit(format!("seriál má viac ako {NAJVIAC_POLOZIEK} dielov")));
            }
            diely.push(d);
        }
        Ok(())
    };
    match j.kluc("episodes") {
        Some(Json::Objekt(o)) => {
            for (k, v) in o {
                let s = k.trim().parse::<u32>().ok();
                for d in v.prvky() {
                    pridaj(diel(d, s))?;
                }
            }
        }
        Some(Json::Pole(p)) => {
            for v in p {
                match v {
                    Json::Pole(_) => {
                        for d in v.prvky() {
                            pridaj(diel(d, None))?;
                        }
                    }
                    d => pridaj(diel(d, None))?,
                }
            }
        }
        _ => {}
    }
    diely.sort_by_key(|d| (d.sezona, d.cislo.unwrap_or(u32::MAX)));
    let mut sezony: Vec<SezonaXtream> = Vec::new();
    for s in j.kluc("seasons").map(Json::prvky).unwrap_or_default() {
        let Some(cislo) = cislo_u32(s, "season_number") else { continue };
        if sezony.iter().any(|x| x.cislo == cislo) {
            continue;
        }
        sezony.push(SezonaXtream {
            cislo,
            meno: text(s, "name"),
            pocet_dielov: cislo_u32(s, "episode_count"),
            popis: text(s, "overview"),
            datum: text(s, "air_date"),
            obal: prvy_text(s, &["cover_big", "cover"]),
        });
    }
    for d in &diely {
        if !sezony.iter().any(|x| x.cislo == d.sezona) {
            sezony.push(SezonaXtream {
                cislo: d.sezona,
                meno: None,
                pocet_dielov: None,
                popis: None,
                datum: None,
                obal: None,
            });
        }
    }
    sezony.sort_by_key(|s| s.cislo);
    Ok(DetailSerialu { serial, sezony, diely })
}

// ------------------------------------------------------------------------------------- krátky program

/// Text programu Xtream: v praxi kódovaný Base64 (RFC 4648, 4) **\[H\]**; ak to nie je platné Base64 s textom
/// UTF-8 bez riadiacich znakov, berie sa ako obyčajný text.
pub fn text_programu(t: &str) -> String {
    let cisty: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    if !cisty.is_empty() {
        let mut s = cisty.clone();
        while !s.len().is_multiple_of(4) {
            s.push('=');
        }
        if let Some(b) = orchidea_siet::korene::z_base64(&s)
            && let Ok(t) = String::from_utf8(b)
            && !t.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
        {
            return t.trim().to_string();
        }
    }
    t.trim().to_string()
}

/// Dni od 1. 1. 1970 pre dátum gregoriánskeho kalendára.
/// Spoločný balík pomôcok (H423); mesiac 1–12 a deň 1–31 overí volajúci.
pub(crate) fn dni_od_1970(rok: i64, mesiac: i64, den: i64) -> i64 {
    orchidea_pomocky::datum::dni_z_datumu(rok, mesiac as u32, den as u32)
}

/// `RRRR-MM-DD hh:mm:ss` ako UTC (pole `start`/`end` bez časového pásma). **\[H\]** Služba ho píše v pásme
/// servera (`server_info.timezone`) – použije sa len vtedy, keď chýba `start_timestamp`.
fn cas_textom(t: &str) -> Option<i64> {
    let (d, c) = t.trim().split_once(' ')?;
    let d: Vec<i64> = d.split('-').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let c: Vec<i64> = c.split(':').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let ([r, m, den], [h, min, s]) = (d.as_slice(), c.as_slice()) else { return None };
    let platne = (1..=12).contains(m) && (1..=31).contains(den) && *h < 24 && *min < 60 && *s <= 60;
    platne.then(|| dni_od_1970(*r, *m, *den) * 86_400 + h * 3600 + min * 60 + s)
}

/// Rozloží krátky program stanice (`get_short_epg`: `{"epg_listings": [...]}`): `title` a `description`
/// ([`text_programu`]), `start_timestamp`/`stop_timestamp` (sekundy od 1970), inak `start`/`end` (**\[H\]**
/// pásmo), `epg_id` alebo `channel_id`, `has_archive`. Relácie bez času sa vynechajú; výsledok je zoradený.
pub fn rozober_kratke_epg(odpoved: &[u8]) -> Result<Vec<Relacia>, Chyba> {
    let j = json::rozober(odpoved)?;
    let zoznam = match j.kluc("epg_listings") {
        Some(z) => z,
        None if matches!(j, Json::Pole(_)) => &j,
        None => return Err(Chyba::Odpoved("get_short_epg: odpoveď bez epg_listings".into())),
    };
    let mut v = Vec::new();
    for r in polozky(zoznam)? {
        let zaciatok = cas(r, "start_timestamp").or_else(|| text(r, "start").as_deref().and_then(cas_textom));
        let koniec = cas(r, "stop_timestamp").or_else(|| text(r, "end").as_deref().and_then(cas_textom));
        let Some(zaciatok) = zaciatok else { continue };
        v.push(Relacia {
            kanal: prvy_text(r, &["channel_id", "epg_id"]).unwrap_or_default(),
            zaciatok,
            koniec: koniec.filter(|&k| k > zaciatok),
            nazov: text(r, "title").map(|t| text_programu(&t)).unwrap_or_default(),
            podnazov: None,
            popis: text(r, "description").map(|t| text_programu(&t)).filter(|t| !t.is_empty()),
            kategorie: Vec::new(),
            epizoda: None,
            ikona: None,
            archiv: r.kluc("has_archive").and_then(Json::logicka).unwrap_or(false),
        });
    }
    v.sort_by_key(|r| r.zaciatok);
    Ok(v)
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn p() -> PrihlasenieXtream {
        PrihlasenieXtream::nove("http://iptv.example:8080", "ján", "Tajne/1")
    }

    #[test]
    fn filmy_a_adresy() {
        let f = rozober_filmy(
            r#"[{"num":1,"name":"Film A","stream_type":"movie","stream_id":"501","stream_icon":"http://iptv.example/a.jpg",
            "rating":"7.4","rating_5based":3.7,"added":"1764000000","category_id":"10","category_ids":[10,11],
            "container_extension":"mkv","custom_sid":null,"direct_source":"","tmdb":"603","year":"1999"},
            {"name":"Bez čísla"},{"stream_id":502,"name":null,"rating":0,"container_extension":"../x","tmdb_id":0}]"#.as_bytes(),
        )
        .unwrap();
        assert_eq!(f.len(), 2);
        assert_eq!(
            (f[0].id, f[0].kategorie.clone(), f[0].hodnotenie, f[0].rok, f[0].tmdb.as_deref()),
            (501, vec!["10".to_string(), "11".to_string()], Some(7.4), Some(1999), Some("603"))
        );
        assert_eq!((f[1].meno.as_str(), f[1].hodnotenie, f[1].tmdb.clone()), ("Film 502", None, None));
        let a = adresa_filmu(&p(), &f[0]);
        assert_eq!(a.odkaz(), "http://iptv.example:8080/movie/j%C3%A1n/Tajne%2F1/501.mkv");
        assert_eq!(a.na_zobrazenie(), "http://iptv.example:8080/movie/…/…/501.mkv");
        assert!(adresa_filmu(&p(), &f[1]).odkaz().ends_with("/502.mp4"), "zlá prípona → mp4");
        assert_eq!(
            adresa_xmltv(&p()),
            "http://iptv.example:8080/xmltv.php?username=j%C3%A1n&password=Tajne%2F1"
        );
        assert!(rozober_filmy(b"{}").unwrap().is_empty());
        assert!(rozober_filmy(b"<html>").is_err());
    }

    #[test]
    fn archiv_cas_a_adresy() {
        // 26. 12. 2026 20:05:59 UTC → sekundy sa zahodia
        assert_eq!(cas_archivu(1_798_315_559), "2026-12-26:20-05");
        assert_eq!(cas_archivu(0), "1970-01-01:00-00");
        let p = PrihlasenieXtream::nove("http://127.0.0.1:8080", "ján", "Tajne/1");
        let a = adresy_archivu(&p, 42, "2026-12-26:20-05", 75);
        let formy: Vec<&str> = a.iter().map(|(f, _)| *f).collect();
        assert_eq!(formy, ["ts", "php", "m3u8"]);
        assert_eq!(
            a[0].1.odkaz(),
            "http://127.0.0.1:8080/timeshift/j%C3%A1n/Tajne%2F1/75/2026-12-26:20-05/42.ts"
        );
        assert_eq!(
            a[1].1.odkaz(),
            "http://127.0.0.1:8080/streaming/timeshift.php?username=j%C3%A1n&password=Tajne%2F1&stream=42&start=2026-12-26:20-05&duration=75"
        );
        assert!(a[2].1.odkaz().ends_with("/75/2026-12-26:20-05/42.m3u8"));
        for (_, x) in &a {
            let d = format!("{x:?}");
            assert!(!d.contains("Tajne") && !d.contains("j%C3%A1n"), "heslo v Debug: {d}");
        }
    }

    #[test]
    fn detail_filmu() {
        let d = rozober_detail_filmu(
            br#"{"info":{"movie_image":"http://iptv.example/m.jpg","tmdb_id":"603","backdrop_path":["http://iptv.example/b1.jpg"],
            "youtube_trailer":"abc","genre":"Sci-Fi","plot":"Dej.","cast":"A, B","director":"C","releasedate":"1999-03-31",
            "duration_secs":"8160","duration":"02:16:00","rating":"8.7","country":"US"},
            "movie_data":{"stream_id":501,"name":"Film A","added":"1764000000","category_id":"10","container_extension":"mkv"}}"#,
            501,
        )
        .unwrap();
        assert_eq!((d.film.meno.as_str(), d.film.pripona.as_deref()), ("Film A", Some("mkv")));
        assert_eq!(
            (d.trvanie_s, d.film.hodnotenie, d.film.tmdb.as_deref()),
            (Some(8160), Some(8.7), Some("603"))
        );
        assert_eq!(d.pozadia, ["http://iptv.example/b1.jpg"]);
        assert_eq!(d.film.plagat.as_deref(), Some("http://iptv.example/m.jpg"));
        let d = rozober_detail_filmu(br#"{"info":[],"movie_data":[]}"#, 7).unwrap();
        assert_eq!((d.film.id, d.film.meno.as_str(), d.trvanie_s), (7, "Film 7", None));
        let d =
            rozober_detail_filmu(br#"{"info":{"duration":"01:30:05","backdrop_path":"http://x/y.jpg"}}"#, 8)
                .unwrap();
        assert_eq!((d.trvanie_s, d.pozadia.len()), (Some(5405), 1));
        assert!(rozober_detail_filmu(b"[]", 1).is_err());
    }

    #[test]
    fn serialy_sezony_a_diely() {
        let s = rozober_serialy(
            r#"[{"num":1,"name":"Seriál","series_id":"77","cover":"http://iptv.example/c.jpg","plot":"P","releaseDate":"2020-01-01",
            "last_modified":"1764000000","rating":"8","rating_5based":4,"backdrop_path":[],"category_id":"3"},{"name":"bez id"}]"#.as_bytes(),
        )
        .unwrap();
        assert_eq!((s.len(), s[0].id, s[0].datum.as_deref()), (1, 77, Some("2020-01-01")));
        let d = rozober_detail_serialu(
            r#"{"seasons":[{"air_date":"2020-01-01","episode_count":2,"id":1,"name":"Séria 1","overview":"","season_number":1,"cover_big":"http://iptv.example/s1.jpg"}],
            "info":{"name":"Seriál","cover":"http://iptv.example/c.jpg","plot":"P","genre":"Dráma","category_id":"3"},
            "episodes":{"2":[{"id":"9002","episode_num":"1","title":"S2 D1","container_extension":"mp4","info":{"duration_secs":1800},"season":2}],
            "1":[{"id":"9001","episode_num":2,"title":"S1 D2","container_extension":"mkv","info":{"plot":"x","duration":"00:45:00","movie_image":"http://iptv.example/e.jpg"},"season":1},
                 {"id":9000,"episode_num":1,"title":"S1 D1","container_extension":"mkv","info":[]}]}}"#.as_bytes(),
            77,
        )
        .unwrap();
        assert_eq!(
            (d.serial.id, d.serial.meno.as_str(), d.serial.zaner.as_deref()),
            (77, "Seriál", Some("Dráma"))
        );
        assert_eq!(d.sezony.iter().map(|s| s.cislo).collect::<Vec<_>>(), [1, 2], "sezóna 2 len z dielov");
        assert_eq!(d.sezony[0].pocet_dielov, Some(2));
        let ids: Vec<&str> = d.diely.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, ["9000", "9001", "9002"]);
        assert_eq!(d.diely_sezony(1).count(), 2);
        assert_eq!(d.diely[1].trvanie_s, Some(2700));
        assert_eq!(
            adresa_dielu(&p(), &d.diely[1]).odkaz(),
            "http://iptv.example:8080/series/j%C3%A1n/Tajne%2F1/9001.mkv"
        );
        // pole polí a pole dielov
        let d = rozober_detail_serialu(
            br#"{"info":[],"episodes":[[{"id":"1","season":1,"episode_num":1}],{"id":"2","season":3,"episode_num":1}]}"#,
            5,
        )
        .unwrap();
        assert_eq!((d.serial.meno.as_str(), d.diely.len(), d.sezony.len()), ("Seriál 5", 2, 2));
        assert!(rozober_detail_serialu(b"null", 5).is_err());
    }

    #[test]
    fn kratke_epg_base64_aj_text() {
        // „Vá text“ a „Večerné správy o 19:00“ v Base64; „Správy“ bez doplnenia a so zalomením riadka
        let r = rozober_kratke_epg(
            r#"{"epg_listings":[
            {"id":"1","epg_id":"5","title":"VsOhIHRleHQ=","lang":"","start":"2026-12-04 20:00:00","end":"2026-12-04 20:30:00",
             "description":"VmXEjWVybsOpIHNwcsOhdnkgbyAxOTowMA==","channel_id":"lipka.sk","start_timestamp":"1796410800",
             "stop_timestamp":"1796412600","has_archive":1},
            {"id":"0","title":"U3By\nw6F2eQ","start":"2026-12-04 18:00:00","end":"2026-12-04 19:00:00","channel_id":"lipka.sk"},
            {"title":"Obyčajný text!","start_timestamp":"1796412600"},
            {"title":"bez času"}]}"#.as_bytes(),
        )
        .unwrap();
        assert_eq!(r.len(), 3);
        assert_eq!(
            (r[0].nazov.as_str(), r[0].zaciatok, r[0].koniec),
            ("Správy", 1_796_407_200, Some(1_796_410_800))
        );
        assert_eq!(
            (r[1].nazov.as_str(), r[1].zaciatok),
            ("Vá text", 1_796_410_800),
            "časová pečiatka má prednosť"
        );
        assert_eq!(r[1].popis.as_deref(), Some("Večerné správy o 19:00"));
        assert_eq!(r[1].kanal, "lipka.sk");
        assert!(r[1].archiv && !r[0].archiv);
        assert_eq!(r[2].nazov, "Obyčajný text!", "obyčajný text ostane");
        assert_eq!(text_programu("News"), "News", "krátky text, ktorý je náhodou Base64");
        assert!(rozober_kratke_epg(b"{}").is_err());
        assert!(rozober_kratke_epg(b"[]").unwrap().is_empty());
    }

    #[test]
    fn kalendar() {
        assert_eq!(dni_od_1970(1970, 1, 1), 0);
        assert_eq!(dni_od_1970(2000, 3, 1), 11_017);
        assert_eq!(dni_od_1970(2026, 12, 4), 20_791);
        assert_eq!(cas_textom("2026-12-04 19:00:00"), Some(1_796_410_800));
        assert_eq!(cas_textom("2026-13-04 19:00:00"), None);
    }
}
