//! Odpovede doplnkov a ich rozbor podľa popisu protokolu (`docs/api/responses/meta.md`, `stream.md`,
//! `subtitles.md`, `docs/api/requests/*.md`).
//!
//! Rozbor je **zhovievavý**: neznáme polia sa ignorujú, chýbajúce voliteľné polia nie sú chyba. Položka bez
//! povinného poľa (`id`, `type`, `name` pri náhľade a detaile; `id` pri dieli; adresa pri titulkoch) sa
//! vynechá a započíta do `vynechane`. Chyba je len telo, ktoré nie je objekt JSON, alebo zoznam, ktorý nie je
//! pole.
//!
//! **Prúdy:** LÝRA prehrá len priamy prúd HTTP alebo HTTPS (`url`). Ostatné druhy sa rozoberú a označia ako
//! nepodporované ([`Podpora`]): BitTorrent (`infoHash`, `fileIdx`) – **rozhodnutie vlastníka zo 4. 12. 2026:
//! žiadne torrenty** (chladný systém, zákonnosť); YouTube (`ytId`); Usenet (`nzbUrl`); archívy (`rarUrls` …);
//! iné protokoly (`ftp`, `rtmp`, `magnet:` …); `externalUrl` = „otvoriť inde“; a adresa na toto zariadenie
//! (`127.0.0.1`, `localhost` – doplnok nesmie posielať prehrávač na miestne služby krabičky).
//!
//! Adresy prúdov a titulkov môžu niesť tokeny (služby doplnkov) – `Debug` ich nevypíše, hodnoty polí
//! `proxyHeaders` tiež nie.

use orchidea_media::json::Json;
use orchidea_siet::http::Url;

use crate::adresa::je_miestna;
use crate::chyba::Chyba;
use crate::pomocky::{cislo, logicka, logicka_ak_je, rozober_json, text, texty};

/// Štandardná veľkosť strany katalógu – kratšia strana je posledná (popis protokolu, `skip`).
pub const VELKOST_STRANY: usize = 100;
/// Najviac polí hlavičky prúdu (`proxyHeaders.request`).
pub const NAJVIAC_POLI_HLAVICKY: usize = 32;
/// Najdlhšia hodnota poľa hlavičky prúdu.
pub const NAJDLHSIA_HODNOTA_POLA: usize = 8 << 10;

// ------------------------------------------------------------------------------------------------ meta

/// Tvar plagátu (`posterShape`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum TvarPlagatu {
    /// `poster` – 1 : 0,675 (predvolený)
    #[default]
    Plagat,
    /// `square` – 1 : 1
    Stvorec,
    /// `landscape` – 1 : 1,77
    NaSirku,
    /// iná hodnota (novší popis)
    Iny(String),
}

impl TvarPlagatu {
    fn z_textu(t: Option<String>) -> TvarPlagatu {
        match t.as_deref() {
            None | Some("poster") => TvarPlagatu::Plagat,
            Some("square") => TvarPlagatu::Stvorec,
            Some("landscape") => TvarPlagatu::NaSirku,
            Some(i) => TvarPlagatu::Iny(i.to_string()),
        }
    }
}

/// Náhľad položky v katalógu (Meta Preview Object).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NahladMeta {
    pub id: String,
    /// `movie`, `series`, `channel`, `tv` …
    pub typ: String,
    pub nazov: String,
    /// adresa plagátu (popis ho žiada, ale chýbajúci sa prijme)
    pub plagat: Option<String>,
    pub tvar_plagatu: TvarPlagatu,
    pub zanre: Vec<String>,
    /// `imdbRating` (0.0 – 10.0 ako text)
    pub hodnotenie: Option<String>,
    /// `releaseInfo` – rok alebo roky (`2000-2014`, `2000-`)
    pub roky: Option<String>,
    pub popis: Option<String>,
    /// živé vysielanie – typ `tv` alebo `behaviorHints.isLive`
    pub zive: bool,
}

/// Diel (Video Object) – epizóda seriálu, video kanála alebo relácia programu TV.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Video {
    /// identifikátor dielu – podľa neho sa žiadajú prúdy a titulky
    pub id: String,
    /// `title` (starší tvar `name`)
    pub nazov: String,
    /// `released` – ISO 8601; chýba pri dieloch bez známeho dátumu
    pub vydane: Option<String>,
    /// `thumbnail`
    pub nahlad: Option<String>,
    /// `season`
    pub seria: Option<u32>,
    /// `episode`
    pub epizoda: Option<u32>,
    /// `overview`
    pub prehlad: Option<String>,
    /// `available`
    pub dostupne: Option<bool>,
    /// `streams` – ak sú, **iné doplnky sa na prúdy tohto dielu nepýtajú** (popis protokolu)
    pub prudy: Vec<Prud>,
    /// `startTime`, `endTime` – relácia programu TV (ISO 8601)
    pub zaciatok: Option<String>,
    pub koniec: Option<String>,
}

/// Podrobnosti položky (Meta Object).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meta {
    pub id: String,
    pub typ: String,
    pub nazov: String,
    pub plagat: Option<String>,
    pub tvar_plagatu: TvarPlagatu,
    pub pozadie: Option<String>,
    pub logo: Option<String>,
    pub popis: Option<String>,
    /// `releaseInfo`
    pub roky: Option<String>,
    /// `released` – ISO 8601
    pub vydane: Option<String>,
    pub zanre: Vec<String>,
    pub reziseri: Vec<String>,
    pub obsadenie: Vec<String>,
    pub hodnotenie: Option<String>,
    /// `runtime` – text pre človeka (`120m`)
    pub dlzka: Option<String>,
    pub jazyk: Option<String>,
    pub krajina: Option<String>,
    pub videa: Vec<Video>,
    /// `behaviorHints.defaultVideoId`
    pub predvolene_video: Option<String>,
    /// živé vysielanie – typ `tv` alebo `behaviorHints.isLive`
    pub zive: bool,
    /// `behaviorHints.hasScheduledVideos` – diely sú program TV, nie epizódy
    pub program: bool,
}

impl Meta {
    /// Série (`season`) vzostupne, bez opakovania.
    pub fn serie(&self) -> Vec<u32> {
        let mut s: Vec<u32> = self.videa.iter().filter_map(|v| v.seria).collect();
        s.sort_unstable();
        s.dedup();
        s
    }

    /// Diely série `seria` podľa čísla epizódy (bez čísla na konci, v poradí doplnku).
    pub fn diely(&self, seria: u32) -> Vec<&Video> {
        let mut d: Vec<&Video> = self.videa.iter().filter(|v| v.seria == Some(seria)).collect();
        d.sort_by_key(|v| v.epizoda.unwrap_or(u32::MAX));
        d
    }

    /// Identifikátor, podľa ktorého sa žiadajú prúdy bez výberu dielu: živé vysielanie = kanál (aj keď `videos`
    /// je program); `defaultVideoId`; bez dielov = identifikátor položky (film). `None` = treba vybrať diel.
    pub fn id_prudov(&self) -> Option<&str> {
        if self.zive || self.program {
            return Some(&self.id);
        }
        if let Some(v) = self.predvolene_video.as_deref().filter(|p| self.videa.iter().any(|v| v.id == *p)) {
            return Some(v);
        }
        self.videa.is_empty().then_some(self.id.as_str())
    }
}

fn zive(j: &Json, typ: &str) -> bool {
    typ == "tv" || j.kluc("behaviorHints").is_some_and(|n| logicka(n, "isLive"))
}

/// Náhľad z objektu; bez `id`, `type` alebo `name` = `None`.
pub fn rozober_nahlad(j: &Json) -> Option<NahladMeta> {
    let typ = text(j, "type")?;
    Some(NahladMeta {
        id: text(j, "id")?,
        nazov: text(j, "name")?,
        plagat: text(j, "poster"),
        tvar_plagatu: TvarPlagatu::z_textu(text(j, "posterShape")),
        zanre: texty(j, "genres"),
        hodnotenie: text(j, "imdbRating"),
        roky: text(j, "releaseInfo"),
        popis: text(j, "description"),
        zive: zive(j, &typ),
        typ,
    })
}

fn rozober_video(j: &Json) -> Option<Video> {
    Some(Video {
        id: text(j, "id")?,
        nazov: text(j, "title").or_else(|| text(j, "name")).unwrap_or_default(),
        vydane: text(j, "released"),
        nahlad: text(j, "thumbnail"),
        seria: cislo(j, "season"),
        epizoda: cislo(j, "episode"),
        prehlad: text(j, "overview"),
        dostupne: logicka_ak_je(j, "available"),
        prudy: match j.kluc("streams") {
            Some(Json::Pole(p)) => p.iter().filter_map(rozober_prud).collect(),
            _ => Vec::new(),
        },
        zaciatok: text(j, "startTime"),
        koniec: text(j, "endTime"),
    })
}

/// Podrobnosti z objektu; bez `id`, `type` alebo `name` = `None`. Diely bez `id` sa vynechajú.
pub fn rozober_meta_objekt(j: &Json) -> Option<Meta> {
    let typ = text(j, "type")?;
    let n = j.kluc("behaviorHints").cloned().unwrap_or(Json::Null);
    Some(Meta {
        id: text(j, "id")?,
        nazov: text(j, "name")?,
        plagat: text(j, "poster"),
        tvar_plagatu: TvarPlagatu::z_textu(text(j, "posterShape")),
        pozadie: text(j, "background"),
        logo: text(j, "logo"),
        popis: text(j, "description"),
        roky: text(j, "releaseInfo"),
        vydane: text(j, "released"),
        zanre: texty(j, "genres"),
        reziseri: texty(j, "director"),
        obsadenie: texty(j, "cast"),
        hodnotenie: text(j, "imdbRating"),
        dlzka: text(j, "runtime"),
        jazyk: text(j, "language"),
        krajina: text(j, "country"),
        videa: match j.kluc("videos") {
            Some(Json::Pole(p)) => p.iter().filter_map(rozober_video).collect(),
            _ => Vec::new(),
        },
        predvolene_video: text(&n, "defaultVideoId"),
        zive: zive(j, &typ),
        program: logicka(&n, "hasScheduledVideos"),
        typ,
    })
}

/// Telo musí byť objekt JSON.
fn objekt_odpovede(telo: &[u8]) -> Result<Json, Chyba> {
    let j = rozober_json(telo)?;
    if !matches!(j, Json::Objekt(_)) {
        return Err(Chyba::Odpoved("odpoveď nie je objekt JSON".into()));
    }
    Ok(j)
}

/// Pole `k` odpovede: chýba alebo `null` = prázdne; iný typ ako pole = chyba.
fn pole_odpovede<'a>(j: &'a Json, k: &str) -> Result<&'a [Json], Chyba> {
    match j.kluc(k) {
        None | Some(Json::Null) => Ok(&[]),
        Some(Json::Pole(p)) => Ok(p),
        Some(_) => Err(Chyba::Odpoved(format!("„{k}“ nie je pole"))),
    }
}

/// Odpoveď `meta`: `{ "meta": { … } }`; `{ "meta": {} }` alebo `null` = položku doplnok nepozná. Príklad
/// v popise protokolu má pole s jedným objektom – prijme sa prvý.
pub fn rozober_meta(telo: &[u8]) -> Result<Option<Meta>, Chyba> {
    let j = objekt_odpovede(telo)?;
    Ok(match j.kluc("meta") {
        Some(Json::Pole(p)) => p.first().and_then(rozober_meta_objekt),
        Some(m) => rozober_meta_objekt(m),
        None => None,
    })
}

/// Strana katalógu.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StranaKatalogu {
    /// `metas` – náhľady
    pub polozky: Vec<NahladMeta>,
    /// `metasDetailed` – celé podrobnosti (program TV pre deň `date`)
    pub podrobne: Vec<Meta>,
    /// položky bez povinného poľa
    pub vynechane: usize,
    /// `cacheMaxAge` – ako dlho smie klient odpoveď použiť (s)
    pub uchovat_s: Option<u64>,
}

impl StranaKatalogu {
    /// Počet položiek strany vrátane vynechaných (pre stránkovanie – `skip` počíta položky doplnku).
    pub fn pocet(&self) -> usize {
        self.polozky.len() + self.podrobne.len() + self.vynechane
    }
}

/// Odpoveď `catalog`: `{ "metas": [ … ] }` alebo pri programe TV `{ "metasDetailed": [ … ] }`.
pub fn rozober_katalog(telo: &[u8]) -> Result<StranaKatalogu, Chyba> {
    let j = objekt_odpovede(telo)?;
    let mut s = StranaKatalogu { uchovat_s: cislo(&j, "cacheMaxAge"), ..Default::default() };
    for m in pole_odpovede(&j, "metas")? {
        match rozober_nahlad(m) {
            Some(n) => s.polozky.push(n),
            None => s.vynechane += 1,
        }
    }
    for m in pole_odpovede(&j, "metasDetailed")? {
        match rozober_meta_objekt(m) {
            Some(n) => s.podrobne.push(n),
            None => s.vynechane += 1,
        }
    }
    Ok(s)
}

// ----------------------------------------------------------------------------------------------- prúdy

/// Druh prúdu podľa poľa, ktoré ho určuje (popis protokolu: „One of the following must be passed“). Ak je ich
/// viac, platí prvé v poradí `url`, `ytId`, `infoHash`, `nzbUrl`, archívy, `externalUrl` **\[H\]**.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DruhPrudu {
    /// `url` s `http://` alebo `https://` – priamy prúd
    Http,
    /// `url` s iným protokolom – schéma malými písmenami (`ftp`, `rtmp`, `magnet` …), prázdna = bez schémy
    InyProtokol(String),
    /// `ytId` – video YouTube
    YouTube,
    /// `infoHash` (a `fileIdx`) – BitTorrent
    Torrent,
    /// `nzbUrl` – Usenet
    Usenet,
    /// `rarUrls`, `zipUrls`, `7zipUrls`, `tgzUrls`, `tarUrls` – súbor v archíve
    Archiv,
    /// `externalUrl` – stránka alebo aplikácia mimo prehrávača
    Externy,
    /// žiadne známe pole
    Neznamy,
}

/// Dôvod, prečo LÝRA prúd neprehrá.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nepodporovane {
    /// BitTorrent – rozhodnutie vlastníka 4. 12. 2026: nikdy (chladný systém, zákonnosť)
    Torrent,
    YouTube,
    Usenet,
    Archiv,
    /// `externalUrl` – „otvoriť inde“
    OtvoritInde,
    /// iný protokol ako HTTP(S)
    InyProtokol,
    /// adresa vedie na toto zariadenie (`127.0.0.1`, `localhost`)
    MiestnaAdresa,
    /// adresa sa nedá rozobrať (napr. meno a heslo v adrese)
    NeplatnaAdresa,
    /// prúd neurčuje žiadny známy spôsob
    Neznamy,
}

/// Či sa prúd (titulky) dá prehrať.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Podpora {
    Prehratelny,
    Nepodporovany(Nepodporovane),
}

/// Polia hlavičky požiadavky prúdu (`behaviorHints.proxyHeaders.request`) – `Debug` ukáže len mená, nikdy
/// hodnoty (bývajú v nich tokeny a súkromné údaje).
#[derive(Clone, PartialEq, Eq, Default)]
pub struct HlavickyPrudu(Vec<(String, String)>);

impl std::fmt::Debug for HlavickyPrudu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mena: Vec<&str> = self.0.iter().map(|(k, _)| k.as_str()).collect();
        write!(f, "HlavickyPrudu({mena:?})")
    }
}

/// Polia, ktoré nastavuje len klient HTTP (rámec správy a spojenie, RFC 9112, RFC 9110 §7.6.1).
const VLASTNE_POLIA: [&str; 9] = [
    "host",
    "connection",
    "content-length",
    "transfer-encoding",
    "te",
    "trailer",
    "upgrade",
    "keep-alive",
    "proxy-connection",
];

/// Znak mena poľa (`tchar`, RFC 9110 §5.6.2).
fn je_tchar(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b)
}

impl HlavickyPrudu {
    /// Polia z objektu `request`: meno podľa RFC 9110 §5.6.2, hodnota text bez CR, LF a NUL (RFC 9110 §5.5);
    /// polia rámca správy a spojenia sa vynechajú; najviac [`NAJVIAC_POLI_HLAVICKY`].
    fn z_json(j: Option<&Json>) -> HlavickyPrudu {
        let Some(Json::Objekt(o)) = j else { return HlavickyPrudu::default() };
        let mut v: Vec<(String, String)> = Vec::new();
        for (k, h) in o {
            let Json::Text(h) = h else { continue };
            let platne = !k.is_empty()
                && k.bytes().all(je_tchar)
                && h.len() <= NAJDLHSIA_HODNOTA_POLA
                && !h.bytes().any(|b| matches!(b, b'\r' | b'\n' | 0));
            if platne
                && !VLASTNE_POLIA.iter().any(|m| k.eq_ignore_ascii_case(m))
                && v.len() < NAJVIAC_POLI_HLAVICKY
            {
                v.push((k.clone(), h.trim().to_string()));
            }
        }
        HlavickyPrudu(v)
    }

    /// Polia pre požiadavku na prúd (meno, hodnota) – hodnoty nikdy do záznamu.
    pub fn polia(&self) -> Vec<(&str, &str)> {
        self.0.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Nápovedy prúdu (`behaviorHints`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NapovedyPrudu {
    /// `notWebReady` – nie je MP4 cez HTTPS (pre LÝRU nevadí – prehrá aj MKV, TS, HTTP)
    pub nie_pre_web: bool,
    /// `bingeGroup` – ďalší diel s rovnakou skupinou sa môže vybrať sám
    pub skupina: Option<String>,
    /// `proxyHeaders.request` – polia hlavičky požiadavky na prúd
    pub hlavicky: HlavickyPrudu,
    /// `filename` – meno súboru (pre titulky)
    pub meno_suboru: Option<String>,
    /// `videoSize` – veľkosť v bajtoch (pre titulky)
    pub velkost: Option<u64>,
    /// `videoHash` – odtlačok OpenSubtitles (pre titulky)
    pub odtlacok: Option<String>,
    /// `countryWhitelist` – krajiny ISO 3166-1 alpha-3, kde je prúd dostupný
    pub krajiny: Vec<String>,
}

/// Prúd (Stream Object). Adresa je skrytá – [`Prud::adresa`] ju dá len pre prehrateľný prúd.
#[derive(Clone, PartialEq, Eq)]
pub struct Prud {
    pub druh: DruhPrudu,
    pub podpora: Podpora,
    /// adresa prúdu – len pri prehrateľnom prúde HTTP(S)
    url: Option<Url>,
    /// `externalUrl` – len ukázať („otvoriť inde“)
    externa: Option<String>,
    /// `name` – zvyčajne kvalita
    pub nazov: Option<String>,
    /// `description` (starší `title`)
    pub popis: Option<String>,
    /// `subtitles` – titulky k tomuto prúdu
    pub titulky: Vec<Titulky>,
    pub napovedy: NapovedyPrudu,
}

impl std::fmt::Debug for Prud {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let host = self.url.as_ref().map(|u| u.hostitel.as_str()).unwrap_or("-");
        write!(
            f,
            "Prud({:?}, {:?}, hostiteľ {host}, titulky {}, {:?})",
            self.druh,
            self.podpora,
            self.titulky.len(),
            self.napovedy.hlavicky
        )
    }
}

impl Prud {
    /// LÝRA prúd prehrá (priamy HTTP(S), nie na toto zariadenie).
    pub fn prehratelny(&self) -> bool {
        self.podpora == Podpora::Prehratelny
    }

    /// Adresa na prehratie – len prehrateľný prúd; **nikdy do záznamu ani na obrazovku** (môže niesť token).
    pub fn adresa(&self) -> Option<&Url> {
        self.url.as_ref().filter(|_| self.prehratelny())
    }

    /// `externalUrl` – odkaz „otvoriť inde“; LÝRA ho neotvára, obrazovka ho smie len ukázať.
    pub fn externa_adresa(&self) -> Option<&str> {
        self.externa.as_deref()
    }
}

/// Schéma adresy malými písmenami (RFC 3986 §3.1), ak je.
fn schema(t: &str) -> Option<String> {
    let (s, _) = t.split_once(':')?;
    let mut z = s.chars();
    (z.next().is_some_and(|c| c.is_ascii_alphabetic())
        && z.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')))
    .then(|| s.to_ascii_lowercase())
}

/// Priama adresa HTTP(S): prehrateľná, alebo dôvod, prečo nie.
fn adresa_http(t: &str) -> Result<Url, Nepodporovane> {
    let u = Url::rozober(t).map_err(|_| Nepodporovane::NeplatnaAdresa)?;
    if je_miestna(&u) {
        return Err(Nepodporovane::MiestnaAdresa);
    }
    Ok(u)
}

/// Prúd z objektu; nikdy `None` pre objekt – neznámy druh sa označí [`DruhPrudu::Neznamy`].
pub fn rozober_prud(j: &Json) -> Option<Prud> {
    if !matches!(j, Json::Objekt(_)) {
        return None;
    }
    let ma = |k: &str| j.kluc(k).is_some_and(|v| !matches!(v, Json::Null));
    let mut url = None;
    let mut externa = None;
    let (druh, podpora) = if let Some(u) = text(j, "url") {
        match schema(&u).as_deref() {
            Some("http" | "https") => match adresa_http(&u) {
                Ok(a) => {
                    url = Some(a);
                    (DruhPrudu::Http, Podpora::Prehratelny)
                }
                Err(d) => (DruhPrudu::Http, Podpora::Nepodporovany(d)),
            },
            s => (
                DruhPrudu::InyProtokol(s.unwrap_or_default().to_string()),
                Podpora::Nepodporovany(Nepodporovane::InyProtokol),
            ),
        }
    } else if ma("ytId") {
        (DruhPrudu::YouTube, Podpora::Nepodporovany(Nepodporovane::YouTube))
    } else if ma("infoHash") {
        (DruhPrudu::Torrent, Podpora::Nepodporovany(Nepodporovane::Torrent))
    } else if ma("nzbUrl") {
        (DruhPrudu::Usenet, Podpora::Nepodporovany(Nepodporovane::Usenet))
    } else if ["rarUrls", "zipUrls", "7zipUrls", "tgzUrls", "tarUrls"].iter().any(|k| ma(k)) {
        (DruhPrudu::Archiv, Podpora::Nepodporovany(Nepodporovane::Archiv))
    } else if let Some(e) = text(j, "externalUrl") {
        externa = Some(e);
        (DruhPrudu::Externy, Podpora::Nepodporovany(Nepodporovane::OtvoritInde))
    } else {
        (DruhPrudu::Neznamy, Podpora::Nepodporovany(Nepodporovane::Neznamy))
    };
    let n = j.kluc("behaviorHints").cloned().unwrap_or(Json::Null);
    Some(Prud {
        druh,
        podpora,
        url,
        externa,
        nazov: text(j, "name"),
        popis: text(j, "description").or_else(|| text(j, "title")),
        titulky: match j.kluc("subtitles") {
            Some(Json::Pole(p)) => p.iter().filter_map(rozober_titulky).collect(),
            _ => Vec::new(),
        },
        napovedy: NapovedyPrudu {
            nie_pre_web: logicka(&n, "notWebReady"),
            skupina: text(&n, "bingeGroup"),
            hlavicky: HlavickyPrudu::z_json(n.kluc("proxyHeaders").and_then(|p| p.kluc("request"))),
            meno_suboru: text(&n, "filename"),
            velkost: cislo(&n, "videoSize"),
            odtlacok: text(&n, "videoHash"),
            krajiny: texty(&n, "countryWhitelist"),
        },
    })
}

/// Zoznam položiek odpovede (prúdy, titulky).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zoznam<T> {
    pub polozky: Vec<T>,
    /// položky, ktoré sa nedali rozobrať (nie objekt, chýba povinné pole)
    pub vynechane: usize,
    /// `cacheMaxAge` (s)
    pub uchovat_s: Option<u64>,
}

impl<T> Default for Zoznam<T> {
    fn default() -> Self {
        Zoznam { polozky: Vec::new(), vynechane: 0, uchovat_s: None }
    }
}

fn rozober_zoznam<T>(telo: &[u8], k: &str, f: fn(&Json) -> Option<T>) -> Result<Zoznam<T>, Chyba> {
    let j = objekt_odpovede(telo)?;
    let mut z = Zoznam { uchovat_s: cislo(&j, "cacheMaxAge"), ..Zoznam::default() };
    for p in pole_odpovede(&j, k)? {
        match f(p) {
            Some(x) => z.polozky.push(x),
            None => z.vynechane += 1,
        }
    }
    Ok(z)
}

/// Odpoveď `stream`: `{ "streams": [ … ] }` – v poradí doplnku (od najlepšej kvality).
pub fn rozober_prudy(telo: &[u8]) -> Result<Zoznam<Prud>, Chyba> {
    rozober_zoznam(telo, "streams", rozober_prud)
}

// --------------------------------------------------------------------------------------------- titulky

/// Titulky (Subtitles Object). Adresa je skrytá – [`Titulky::adresa`].
#[derive(Clone, PartialEq, Eq)]
pub struct Titulky {
    /// `id` – rozlíši viac titulkov v tom istom jazyku (popis ho žiada, chýbajúci sa prijme)
    pub id: Option<String>,
    /// `lang` – kód ISO 639-2, inak text na zobrazenie
    pub jazyk: String,
    /// `label` – popis namiesto mena jazyka
    pub popis: Option<String>,
    pub podpora: Podpora,
    url: Option<Url>,
}

impl std::fmt::Debug for Titulky {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Titulky({:?}, {:?})", self.jazyk, self.podpora)
    }
}

impl Titulky {
    /// Adresa súboru titulkov (SRT, WebVTT, ASS …) – len prehrateľné; nikdy do záznamu.
    pub fn adresa(&self) -> Option<&Url> {
        self.url.as_ref().filter(|_| self.podpora == Podpora::Prehratelny)
    }
}

/// Titulky z objektu; bez `url` = `None`.
pub fn rozober_titulky(j: &Json) -> Option<Titulky> {
    let u = text(j, "url")?;
    let (url, podpora) = match schema(&u).as_deref() {
        Some("http" | "https") => match adresa_http(&u) {
            Ok(a) => (Some(a), Podpora::Prehratelny),
            Err(d) => (None, Podpora::Nepodporovany(d)),
        },
        _ => (None, Podpora::Nepodporovany(Nepodporovane::InyProtokol)),
    };
    Some(Titulky {
        id: text(j, "id"),
        jazyk: text(j, "lang").unwrap_or_default(),
        popis: text(j, "label"),
        podpora,
        url,
    })
}

/// Odpoveď `subtitles`: `{ "subtitles": [ … ] }`.
pub fn rozober_zoznam_titulkov(telo: &[u8]) -> Result<Zoznam<Titulky>, Chyba> {
    rozober_zoznam(telo, "subtitles", rozober_titulky)
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn katalog_s_vynechanou_polozkou_a_cacheom() {
        let s = rozober_katalog(
            r#"{"metas":[
                {"id":"tt1254207","type":"movie","name":"Big Buck Bunny","poster":"https://doplnok.example/p.jpg",
                 "posterShape":"poster","genres":["Animácia"],"imdbRating":"6.4","releaseInfo":"2008","x":1},
                {"id":"bez_mena","type":"movie"},
                {"id":"k1","type":"tv","name":"Kanál","posterShape":"square"},
                {"id":"k2","type":"channel","name":"Kanál 2","posterShape":"vlnka","behaviorHints":{"isLive":true}},
                7
            ],"cacheMaxAge":3600}"#.as_bytes(),
        )
        .unwrap();
        assert_eq!(s.polozky.len(), 3);
        assert_eq!(s.vynechane, 2);
        assert_eq!(s.pocet(), 5);
        assert_eq!(s.uchovat_s, Some(3600));
        assert_eq!(s.polozky[0].hodnotenie.as_deref(), Some("6.4"));
        assert_eq!(s.polozky[0].zanre, ["Animácia"]);
        assert!(!s.polozky[0].zive);
        assert!(s.polozky[1].zive && s.polozky[1].tvar_plagatu == TvarPlagatu::Stvorec);
        assert!(s.polozky[2].zive && s.polozky[2].tvar_plagatu == TvarPlagatu::Iny("vlnka".into()));
        assert_eq!(rozober_katalog(b"{}").unwrap(), StranaKatalogu::default());
        assert!(matches!(rozober_katalog(br#"{"metas":{}}"#), Err(Chyba::Odpoved(_))));
        assert!(matches!(rozober_katalog(b"[]"), Err(Chyba::Odpoved(_))));
    }

    #[test]
    fn meta_prazdna_pole_aj_objekt() {
        assert_eq!(rozober_meta(br#"{"meta":{}}"#).unwrap(), None);
        assert_eq!(rozober_meta(br#"{"meta":null}"#).unwrap(), None);
        assert_eq!(rozober_meta(br#"{}"#).unwrap(), None);
        let m = rozober_meta(br#"{"meta":[{"id":"x1","type":"movie","name":"X"}]}"#).unwrap().unwrap();
        assert_eq!(m.id_prudov(), Some("x1"));
    }

    #[test]
    fn prudy_kazdeho_druhu() {
        let z = rozober_prudy(
            r#"{"streams":[
              {"url":"https://cdn.doplnok.example/v/1.mkv?token=tajne","name":"1080p","title":"starý popis",
               "behaviorHints":{"notWebReady":true,"bingeGroup":"d-1080p","filename":"film.mkv","videoSize":1234567890123,
                 "proxyHeaders":{"request":{"User-Agent":"LYRA","Referer":"https://doplnok.example/","Host":"x",
                   "Zle Meno":"a","X-Zle":"a\r\nb","X-Cislo":5},"response":{"Content-Type":"video/x-matroska"}}}},
              {"url":"http://192.168.1.5:8080/a.mp4","description":"domov"},
              {"infoHash":"6366e0a6d44d49c8fa09c04669375c024e42bf7e","fileIdx":3,"sources":["dht:x"]},
              {"ytId":"P6AaSMfXHbA"},
              {"externalUrl":"https://stranka.example/film"},
              {"nzbUrl":"https://doplnok.example/a.nzb","servers":["nntps://meno:heslo@news.example:563/4"]},
              {"zipUrls":[{"url":"https://doplnok.example/a.zip"}]},
              {"url":"rtmp://doplnok.example/live"},
              {"url":"magnet:?xt=urn:btih:abc"},
              {"url":"http://127.0.0.1:8080/prud/3"},
              {"url":"https://meno:heslo@doplnok.example/a.mp4"},
              {"url":"cesta/bez/schemy.mp4"},
              {"name":"nič"},
              "nie objekt"
            ]}"#.as_bytes(),
        )
        .unwrap();
        assert_eq!(z.vynechane, 1);
        let p = &z.polozky;
        assert_eq!(p.len(), 13);
        assert!(p[0].prehratelny() && p[0].druh == DruhPrudu::Http);
        assert_eq!(p[0].adresa().unwrap().cesta, "/v/1.mkv?token=tajne");
        assert_eq!(p[0].popis.as_deref(), Some("starý popis"));
        let n = &p[0].napovedy;
        assert!(n.nie_pre_web);
        assert_eq!(n.skupina.as_deref(), Some("d-1080p"));
        assert_eq!(n.velkost, Some(1_234_567_890_123));
        assert_eq!(n.meno_suboru.as_deref(), Some("film.mkv"));
        assert_eq!(n.hlavicky.polia(), [("User-Agent", "LYRA"), ("Referer", "https://doplnok.example/")]);
        assert!(p[1].prehratelny() && p[1].popis.as_deref() == Some("domov"));
        let ocakavane = [
            (DruhPrudu::Torrent, Nepodporovane::Torrent),
            (DruhPrudu::YouTube, Nepodporovane::YouTube),
            (DruhPrudu::Externy, Nepodporovane::OtvoritInde),
            (DruhPrudu::Usenet, Nepodporovane::Usenet),
            (DruhPrudu::Archiv, Nepodporovane::Archiv),
            (DruhPrudu::InyProtokol("rtmp".into()), Nepodporovane::InyProtokol),
            (DruhPrudu::InyProtokol("magnet".into()), Nepodporovane::InyProtokol),
            (DruhPrudu::Http, Nepodporovane::MiestnaAdresa),
            (DruhPrudu::Http, Nepodporovane::NeplatnaAdresa),
            (DruhPrudu::InyProtokol(String::new()), Nepodporovane::InyProtokol),
            (DruhPrudu::Neznamy, Nepodporovane::Neznamy),
        ];
        for (i, (druh, dovod)) in ocakavane.into_iter().enumerate() {
            let x = &p[i + 2];
            assert_eq!(x.druh, druh, "{i}");
            assert_eq!(x.podpora, Podpora::Nepodporovany(dovod), "{i}");
            assert!(!x.prehratelny() && x.adresa().is_none(), "{i}");
        }
        assert_eq!(p[4].externa_adresa(), Some("https://stranka.example/film"));
        // Debug nevypíše adresu, token ani hodnoty hlavičky
        let d = format!("{z:?}");
        for tajne in ["tajne", "LYRA", "heslo", "6366e0a6", "1.mkv", "stranka.example/film"] {
            assert!(!d.contains(tajne), "{tajne}: {d}");
        }
    }

    #[test]
    fn prud_s_url_aj_torrentom_je_http() {
        let p = rozober_prud(
            &orchidea_media::json::rozober(br#"{"url":"https://doplnok.example/a.mp4","infoHash":"ab"}"#)
                .unwrap(),
        )
        .unwrap();
        assert_eq!(p.druh, DruhPrudu::Http);
        assert!(p.prehratelny());
    }

    #[test]
    fn titulky_len_http_a_nie_na_toto_zariadenie() {
        let z = rozober_zoznam_titulkov(
            br#"{"subtitles":[
              {"id":"1","url":"https://titulky.example/a.srt","lang":"slo","label":"Slovensky [CC]"},
              {"url":"https://titulky.example/b.srt","lang":"cze"},
              {"id":"3","url":"http://127.0.0.1:8080/titulky/3.srt","lang":"eng"},
              {"id":"4","url":"ftp://titulky.example/c.srt","lang":"eng"},
              {"id":"bez_url","lang":"eng"}
            ]}"#,
        )
        .unwrap();
        assert_eq!(z.vynechane, 1);
        let t = &z.polozky;
        assert_eq!(t[0].adresa().unwrap().to_string(), "https://titulky.example/a.srt");
        assert_eq!(t[0].popis.as_deref(), Some("Slovensky [CC]"));
        assert_eq!(t[1].adresa().unwrap().to_string(), "https://titulky.example/b.srt");
        assert_eq!(t[1].id, None);
        assert_eq!(t[2].podpora, Podpora::Nepodporovany(Nepodporovane::MiestnaAdresa));
        assert_eq!(t[3].podpora, Podpora::Nepodporovany(Nepodporovane::InyProtokol));
        assert!(t[3].adresa().is_none());
        assert!(!format!("{z:?}").contains("titulky.example"));
    }

    #[test]
    fn schemy() {
        assert_eq!(schema("HTTPS://a").as_deref(), Some("https"));
        assert_eq!(schema("magnet:?x").as_deref(), Some("magnet"));
        assert_eq!(schema("a/b:c"), None);
        assert_eq!(schema("1x:y"), None);
        assert_eq!(schema(":x"), None);
    }
}
