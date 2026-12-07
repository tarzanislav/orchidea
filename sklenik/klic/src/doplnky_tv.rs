//! **H31 – doplnky LÝRY v procese `klic --tv`** (vlákno A, 6. 12. 2026): hostiteľ obrazoviek doplnkov od C
//! (`orchidea_tv::doplnky` – správa, prehľad katalógov, zoznam prúdov) nad klientom doplnkov od D (`lyra-doplnky`)
//! a zbierkou na karte (`doplnky.rs`, `DOPLNKY/` – dva sloty s poradím a CRC-32, spôsob R429). Rovnaký vzor ako
//! IPTV (`iptv.rs`, vlákno F) a S3: sieť a karta len vo vlákne `doplnky`, kreslenie v slučke `klic --tv`.
//!
//! ```text
//! Nastavenia → Doplnky LÝRY ──▶ RelaciaDoplnkov (obrazovky C) ──▶ vlákno doplnkov ──▶ lyra_doplnky::Klient
//!                                   │                                │
//!                                   │                                ├─▶ karta DOPLNKY/ (zbierka, R429)
//!                                   └─▶ prúd ──▶ UlohaS3 bez servera ──▶ klic --prehraj --s3 (D)
//! ```
//!
//! - **Začiatok:** prázdna zbierka (alebo bez katalógov) → správa doplnkov; inak prehľad katalógov s tlačidlom
//!   **Spravovať doplnky**. Späť zo správy → prehľad (ak už sú katalógy), inak späť do Nastavení.
//! - **Prúdy:** OK na karte → zoznam prúdov (film: identifikátor položky; iné typy: `Meta::id_prudov` – seriál
//!   bez predvoleného dielu zatiaľ nie, obrazovku detailu a výberu dielu C ešte nemá). Prehrateľný prúd HTTP(S)
//!   hrá prehrávač S3 s úlohou bez servera (ako VOD IPTV). Prúd, ktorý žiada vlastné **hlavičky požiadavky**, sa
//!   ukáže sivo – úloha prehrávača S3 hlavičky nemá (D).
//! - **H34 – vstup z Domova** (Aplikácie → Filmy a seriály) aj z Nastavení; Späť/Domov vráti tam, odkiaľ sa prišlo.
//! - **H34 – pozreté** (ako VOD IPTV, `pozrete::nahlas`): titul **len z identifikátora videa doplnku** – `tt…`
//!   (IMDb), `tmdb:…`; film bez dielu, diel seriálu `:<séria>:<diel>` ([`ciel_doplnku`]); dĺžka z `runtime`
//!   podrobností ([`dlzka_z_textu`] – pri filme sa podrobnosti vypýtajú až po prúdoch). Štart pri spustení, koniec
//!   s percentami z poslednej polohy prehrávača ([`percenta_po_filme`]). Bez identifikátora alebo dĺžky nič.
//! - **Súkromie:** adresy doplnkov (tokeny v ceste), prúdov a plagátov nikdy do záznamu ani `Debug` – do záznamu
//!   ide len druh chyby (DNS, spojenie, TLS, HTTP kód, zlá odpoveď) a počty.
//! - **Chladne:** vlákno pracuje len na príkaz; katalógy a plagáty len pre viditeľné riadky (pýta si ich
//!   obrazovka C, každé raz); klient (overenie servera) sa používa znova najviac 10 min.
//! - **H42:** plagáty prehľadu v procese TV sťahuje spoločná služba plagátov ([`crate::plagaty`]) – len verejné
//!   adresy (aj po presmerovaní), nikdy z `https://` na `http://`.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

use lyra_doplnky::{
    AdresaDoplnku, Chyba, DefiniciaKatalogu, Klient, Nepodporovane, Podpora, Prenos, Prud, UlozenieDoplnkov,
    Zbierka, ZiadostKatalogu,
};
use lyra_pozrete::{Ciel, Identifikatory};
use orchidea_siet::http::Url;
use orchidea_tv::Kluc;
use orchidea_tv::doplnky::{
    ChybaDoplnku, DoplnokZoznamu, DovodPrudu, KartaDoplnku, PrehladDoplnkov, PrikazDoplnkov, PrikazPrehladu,
    PrikazPrudov, PrudZoznamu, RiadokKatalogu, SpravaDoplnkov, UdalostDoplnkov, UdalostPrehladu,
    UdalostPrudov, ZiadostRiadku, ZoznamPrudov,
};
use orchidea_tv::s3::Plagat;
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::miery::StupnicaTv;

/// Klient (overenie servera s časom zo siete) sa používa znova najviac takto dlho.
const ZIVOT_KLIENTA: Duration = Duration::from_secs(10 * 60);
/// Najväčší plagát (bajty).
const NAJVIAC_BAJTOV_PLAGATU: usize = 2 << 20;
/// Šírka plagátu v bodoch 1920 × 1080 (karta C 150–300 bodov; zmenší sa ešte pri kreslení).
pub const SIRKA_PLAGATU: usize = 200;
/// Najviac presmerovaní pri plagáte.
const PRESMEROVANI_PLAGATU: usize = 3;

/// Text v jazyku obrazovky – pre pár viet hostiteľa, ktoré obrazovky C nemajú.
fn po_jazyku(j: Jazyk, sk: &'static str, cs: &'static str, en: &'static str) -> &'static str {
    match j {
        Jazyk::Cs => cs,
        Jazyk::En => en,
        _ => sk,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Chyby – druh pre záznam a pre obrazovku
// ---------------------------------------------------------------------------------------------------------------

/// Druh chyby do záznamu – nikdy text chyby ani adresa: DNS, spojenie, TLS (`s3::druh_siete`, H29), HTTP kód,
/// zlá odpoveď.
pub fn druh_chyby(e: &Chyba) -> String {
    match e {
        Chyba::Adresa(_) => "neplatná adresa".into(),
        Chyba::Siet { chyba, .. } => crate::s3::druh_siete(chyba).into(),
        Chyba::Stav(s) => format!("HTTP {s}"),
        Chyba::Odpoved(_) => "zlá odpoveď (nie podľa protokolu)".into(),
        Chyba::Manifest(_) => "neplatný manifest".into(),
        Chyba::Nepodporovane(_) => "doplnok to nepodporuje".into(),
        Chyba::Zbierka(_) => "zbierka".into(),
        Chyba::Ulozenie(_) => "karta".into(),
    }
}

/// Chyba klienta → hlásenie obrazovky správy (C).
pub fn chyba_obrazovky(e: &Chyba) -> ChybaDoplnku {
    match e {
        Chyba::Adresa(_) => ChybaDoplnku::Adresa,
        // 4xx (okrem 429) = na adrese doplnok nie je; 429, 5xx = doplnok teraz neodpovedá
        Chyba::Stav(s) if (400..500).contains(s) && *s != 429 => ChybaDoplnku::Adresa,
        Chyba::Siet { .. } | Chyba::Stav(_) => ChybaDoplnku::Siet,
        Chyba::Odpoved(_) | Chyba::Manifest(_) => ChybaDoplnku::Odpoved,
        Chyba::Nepodporovane(_) => ChybaDoplnku::Nepodporovany,
        Chyba::Zbierka(t) if t.contains("najviac") => ChybaDoplnku::Vela,
        Chyba::Zbierka(t) if t.contains("už je") => ChybaDoplnku::Uz,
        Chyba::Zbierka(_) | Chyba::Ulozenie(_) => ChybaDoplnku::Ulozenie,
    }
}

/// Dôvod nepodporovaného prúdu pre obrazovku C.
fn dovod(n: Nepodporovane) -> DovodPrudu {
    match n {
        Nepodporovane::Torrent => DovodPrudu::Torrent,
        Nepodporovane::YouTube => DovodPrudu::YouTube,
        Nepodporovane::Usenet => DovodPrudu::Usenet,
        Nepodporovane::Archiv => DovodPrudu::Archiv,
        Nepodporovane::OtvoritInde => DovodPrudu::OtvoritInde,
        Nepodporovane::InyProtokol => DovodPrudu::InyProtokol,
        Nepodporovane::MiestnaAdresa => DovodPrudu::MiestnaAdresa,
        Nepodporovane::NeplatnaAdresa => DovodPrudu::NeplatnaAdresa,
        Nepodporovane::Neznamy => DovodPrudu::Neznamy,
    }
}

/// Prúd sa dá poslať prehrávaču S3: prehrateľný a bez vlastných hlavičiek požiadavky (úloha S3 ich nemá – D).
fn do_prehravaca(p: &Prud) -> bool {
    p.prehratelny() && p.napovedy.hlavicky.is_empty()
}

/// Riadok zoznamu prúdov (bez adresy a hlavičiek). Prúd s hlavičkami: sivo, dôvod v popise.
fn prud_zoznamu(p: &Prud, doplnok: &str, j: Jazyk) -> PrudZoznamu {
    let mut popis = p.popis.clone();
    let nepodporovany = match p.podpora {
        Podpora::Nepodporovany(n) => Some(dovod(n)),
        Podpora::Prehratelny if !p.napovedy.hlavicky.is_empty() => {
            let t = po_jazyku(
                j,
                "žiada vlastné hlavičky požiadavky – prehrávač ich zatiaľ nevie",
                "vyžaduje vlastní hlavičky požadavku – přehrávač je zatím neumí",
                "needs custom request headers – the player cannot send them yet",
            );
            popis = Some(match popis {
                Some(d) if !d.trim().is_empty() => format!("{t} · {d}"),
                _ => t.to_string(),
            });
            Some(DovodPrudu::Neznamy)
        }
        Podpora::Prehratelny => None,
    };
    PrudZoznamu {
        nazov: p.nazov.clone(),
        popis,
        doplnok: doplnok.to_string(),
        titulkov: p.titulky.len(),
        nepodporovany,
    }
}

/// Doplnok v zozname správy (adresa len ako označenie hostiteľ #odtlačok).
fn doplnok_zoznamu(d: &lyra_doplnky::Doplnok) -> DoplnokZoznamu {
    DoplnokZoznamu {
        meno: d.manifest.nazov.clone(),
        verzia: d.manifest.verzia.clone(),
        oznacenie: d.adresa().oznacenie(),
        zapnuty: d.zapnuty,
        p2p: d.manifest.napovedy.p2p,
        dospely: d.manifest.napovedy.dospely,
        zabezpeceny: d.adresa().zabezpecena(),
    }
}

/// Riadok prehľadu: „Katalóg · Doplnok“.
fn riadok_katalogu(meno_doplnku: &str, k: &DefiniciaKatalogu) -> RiadokKatalogu {
    RiadokKatalogu {
        nazov: format!("{} · {}", k.nazov, meno_doplnku),
        tvar: Default::default(),
        zanre: k.zanre().to_vec(),
        strankovany: k.strankovany(),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// H34: pozreté z prehrávania z doplnkov (ako VOD IPTV – `pozrete::nahlas`)
// ---------------------------------------------------------------------------------------------------------------

/// Identifikátor IMDb `tt` + 5 až 10 číslic.
fn je_imdb(t: &str) -> bool {
    t.strip_prefix("tt").is_some_and(|c| (5..=10).contains(&c.len()) && c.bytes().all(|b| b.is_ascii_digit()))
}

/// Číslo série alebo dielu (najviac 4 číslice).
fn cislo_dielu(t: &str) -> Option<u32> {
    (!t.is_empty() && t.len() <= 4 && t.bytes().all(|b| b.is_ascii_digit())).then(|| t.parse().ok()).flatten()
}

/// H34: cieľ pozretého z identifikátora videa doplnku (ten, podľa ktorého sa pýtali prúdy). Len známe tvary:
/// `tt…` (IMDb) a `tmdb:…` (TMDb); typ `movie` bez dielu = film, typ `series` s `:<séria>:<diel>` = diel seriálu.
/// Iné (vlastné identifikátory doplnkov, živé vysielanie, kanály, seriál bez dielu) → `None` – nehlási sa.
pub fn ciel_doplnku(typ: &str, id_videa: &str) -> Option<Ciel> {
    let casti: Vec<&str> = id_videa.trim().split(':').collect();
    let (ident, diel) = match casti.as_slice() {
        ["tmdb", n, diel @ ..] => (Identifikatory::tmdb_z_textu(n)?, diel),
        [t, diel @ ..] if je_imdb(t) => (Identifikatory::imdb(t), diel),
        _ => return None,
    };
    match (typ, diel) {
        ("movie", []) => Some(Ciel::Film(ident)),
        ("series", [s, d]) => {
            let (sezona, cislo) = (cislo_dielu(s)?, cislo_dielu(d)?);
            (cislo > 0).then_some(Ciel::Diel { serial: ident, sezona, cislo })
        }
        _ => None,
    }
}

/// H34: dĺžka v ms z poľa `runtime` podrobností – text pre človeka (`120m`, `136 min`, `2h 16min`, `1 h 30 m`,
/// `PT2H16M`); číslo bez jednotky = minúty, jednotka podľa prvého písmena (h, m, s). Iný text alebo dĺžka mimo
/// 1 min – 10 h → `None`.
pub fn dlzka_z_textu(t: &str) -> Option<u64> {
    let t = t.trim().to_lowercase();
    let t = t.strip_prefix("pt").unwrap_or(&t);
    let mut znaky = t.chars().peekable();
    let mut minuty = 0.0f64;
    let mut cisel = 0;
    while let Some(&c) = znaky.peek() {
        if c.is_whitespace() {
            znaky.next();
            continue;
        }
        if !c.is_ascii_digit() {
            return None;
        }
        let mut n = String::new();
        while let Some(&d) = znaky.peek().filter(|d| d.is_ascii_digit() || **d == '.' || **d == ',') {
            n.push(if d == ',' { '.' } else { d });
            znaky.next();
        }
        while znaky.peek().is_some_and(|c| c.is_whitespace()) {
            znaky.next();
        }
        let mut jednotka = String::new();
        while let Some(&d) = znaky.peek().filter(|d| d.is_alphabetic()) {
            jednotka.push(d);
            znaky.next();
        }
        let nasobok = match jednotka.chars().next() {
            None | Some('m') => 1.0,
            Some('h') => 60.0,
            Some('s') => 1.0 / 60.0,
            Some(_) => return None,
        };
        minuty += n.parse::<f64>().ok()? * nasobok;
        cisel += 1;
    }
    (cisel > 0 && (1.0..=600.0).contains(&minuty)).then(|| (minuty * 60_000.0).round() as u64)
}

/// H34: percentá pozretého z poslednej polohy prehrávača (`S3_PRIEBEH … poloha_ms=…`) a dĺžky (0–100);
/// bez polohy alebo bez dĺžky `None` – koniec sa nehlási.
pub fn percenta_po_filme<'a>(riadky: impl IntoIterator<Item = &'a str>, dlzka_ms: u64) -> Option<f64> {
    if dlzka_ms == 0 {
        return None;
    }
    let ms = riadky
        .into_iter()
        .filter_map(|r| {
            r.strip_prefix("S3_PRIEBEH ")?
                .split_whitespace()
                .find_map(|x| x.strip_prefix("poloha_ms="))?
                .parse::<u64>()
                .ok()
        })
        .last()?;
    Some((ms as f64 * 100.0 / dlzka_ms as f64).clamp(0.0, 100.0))
}

/// H34: čo hlásiť po prehrávaní z doplnku – titul (len z identifikátora doplnku, nikdy z názvu) a dĺžka na
/// percentá. `Debug` titul neukáže (tituly nejdú do záznamu).
#[derive(Clone, PartialEq)]
pub struct PozreteDoplnku {
    pub titul: crate::pozrete::Titul,
    pub dlzka_ms: u64,
}

impl std::fmt::Debug for PozreteDoplnku {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PozreteDoplnku(‹titul›, {} min)", self.dlzka_ms / 60_000)
    }
}

impl PozreteDoplnku {
    /// Z typu, identifikátora videa a podrobností titulu (`runtime`); bez cieľa alebo bez dĺžky `None`.
    pub fn nove(typ: &str, id_videa: &str, meta: Option<&lyra_doplnky::Meta>) -> Option<PozreteDoplnku> {
        let ciel = ciel_doplnku(typ, id_videa)?;
        let dlzka_ms = meta.and_then(|m| m.dlzka.as_deref()).and_then(dlzka_z_textu)?;
        Some(PozreteDoplnku { titul: crate::pozrete::Titul::Ciel(ciel), dlzka_ms })
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Vlákno doplnkov
// ---------------------------------------------------------------------------------------------------------------

/// Príkaz pre vlákno doplnkov. `Debug` adresu doplnku nevypíše.
#[derive(Clone, PartialEq)]
pub enum PrikazVlakna {
    /// načítať zbierku z karty → `Zoznam` (alebo `Poskodeny`, `Chyba`)
    Nacitaj,
    /// pridať doplnok podľa adresy (manifest zo siete, potom uloženie)
    Pridaj(String),
    Zapni(usize, bool),
    Presun(usize, usize),
    /// nový manifest zo siete
    Obnov(usize),
    Odober(usize),
    /// poškodený zápis: uložiť prázdnu zbierku
    ZacatOdznova,
    /// strana katalógu (riadok prehľadu verzie `verzia`)
    Katalog {
        verzia: u64,
        ziadost: ZiadostRiadku,
    },
    /// hľadanie vo všetkých katalógoch s hľadaním
    Hladaj {
        verzia: u64,
        text: String,
    },
    /// plagáty kariet (výsledky?, riadok, id), šírka v bodoch
    Plagaty {
        verzia: u64,
        karty: Vec<(bool, usize, String)>,
        sirka: usize,
    },
    /// prúdy titulu (karta prehľadu); `poradie` odlíši staršie odpovede; jazyk pre vety hostiteľa v popise
    Prudy {
        poradie: u64,
        verzia: u64,
        vysledky: bool,
        riadok: usize,
        id: String,
        jazyk: Jazyk,
    },
    /// úloha prehrávača pre prúd `index` zoznamu `poradie`
    Prehraj {
        poradie: u64,
        index: usize,
    },
}

impl std::fmt::Debug for PrikazVlakna {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PrikazVlakna::Nacitaj => write!(f, "Nacitaj"),
            PrikazVlakna::Pridaj(_) => write!(f, "Pridaj(‹adresa›)"),
            PrikazVlakna::Zapni(i, z) => write!(f, "Zapni({i}, {z})"),
            PrikazVlakna::Presun(a, b) => write!(f, "Presun({a}, {b})"),
            PrikazVlakna::Obnov(i) => write!(f, "Obnov({i})"),
            PrikazVlakna::Odober(i) => write!(f, "Odober({i})"),
            PrikazVlakna::ZacatOdznova => write!(f, "ZacatOdznova"),
            PrikazVlakna::Katalog { verzia, ziadost } => write!(f, "Katalog({verzia}, {ziadost:?})"),
            PrikazVlakna::Hladaj { verzia, text } => {
                write!(f, "Hladaj({verzia}, {} znakov)", text.chars().count())
            }
            PrikazVlakna::Plagaty { verzia, karty, sirka } => {
                write!(f, "Plagaty({verzia}, {} kariet, {sirka})", karty.len())
            }
            PrikazVlakna::Prudy { poradie, verzia, vysledky, riadok, .. } => {
                write!(f, "Prudy({poradie}, {verzia}, {vysledky}, {riadok})")
            }
            PrikazVlakna::Prehraj { poradie, index } => write!(f, "Prehraj({poradie}, {index})"),
        }
    }
}

/// Správa z vlákna doplnkov pre hostiteľa (bez adries).
#[derive(Debug)]
pub enum SpravaVlakna {
    /// stav zbierky: doplnky pre správu, riadky prehľadu; `obrazovke` = poslať ho obrazovke správy (po pridaní,
    /// obnovení, načítaní – nie po zapnutí, presune a odobratí, ktoré si obrazovka urobila sama)
    Zoznam {
        verzia: u64,
        doplnky: Vec<DoplnokZoznamu>,
        katalogy: Vec<RiadokKatalogu>,
        obrazovke: bool,
    },
    /// uložená zbierka je poškodená
    Poskodeny,
    /// chyba príkazu správy
    Chyba(ChybaDoplnku),
    /// strana katalógu
    Polozky {
        verzia: u64,
        ziadost: ZiadostRiadku,
        polozky: Vec<KartaDoplnku>,
        koniec: bool,
    },
    ChybaRiadku {
        verzia: u64,
        ziadost: ZiadostRiadku,
    },
    /// výsledky hľadania
    Vysledky {
        verzia: u64,
        riadky: Vec<(RiadokKatalogu, Vec<KartaDoplnku>)>,
    },
    Plagat {
        verzia: u64,
        vysledky: bool,
        riadok: usize,
        id: String,
        plagat: Plagat,
    },
    /// prúdy od ďalšieho doplnku
    Prudy {
        poradie: u64,
        prudy: Vec<PrudZoznamu>,
    },
    /// všetky doplnky odpovedali
    PrudyHotovo {
        poradie: u64,
    },
    /// titul má diely a žiadny predvolený – výber dielu zatiaľ nie je (C)
    BezDielu {
        poradie: u64,
    },
    /// úloha prehrávača S3 bez servera (adresa skrytá v `Debug`); H34: pozreté, ak je titul rozpoznaný
    Uloha {
        poradie: u64,
        uloha: Box<lyra_prud::UlohaS3>,
        pozrete: Option<PozreteDoplnku>,
    },
    /// riadok do záznamu (bez adries)
    Zaznam(String),
}

/// Prenos pre jednu prácu: `true` = treba `https://` (overenie servera s časom zo siete). Chyba = bez času.
pub type VytvorPrenos = Box<dyn FnMut(bool) -> Result<Box<dyn Prenos + Send>, &'static str> + Send>;

/// Prenos cez sieť KLÍČA (R435) – pri `https` čaká na čas zo siete najviac 30 s (vo vlákne doplnkov).
pub fn prenos_siete(https: bool) -> Result<Box<dyn Prenos + Send>, &'static str> {
    crate::doplnky::prenos_siete(https).map(|p| Box::new(p) as Box<dyn Prenos + Send>)
}

/// Spustí vlákno doplnkov; správy idú cez `posli` (hostiteľ ich vloží do svojho jediného kanála).
pub fn spusti_vlakno(
    u: Box<dyn UlozenieDoplnkov + Send>,
    vytvor: VytvorPrenos,
    posli: Box<dyn Fn(SpravaVlakna) + Send>,
) -> std::io::Result<Sender<PrikazVlakna>> {
    let (tx, rx) = std::sync::mpsc::channel();
    // H42: plagáty doručuje služba plagátov z vlastných vlákien – posielanie je spoločné
    let posli = std::sync::Arc::new(std::sync::Mutex::new(posli));
    let posli_plagatov = std::sync::Arc::clone(&posli);
    let dorucenie: crate::plagaty::Dorucenie = std::sync::Arc::new(move |kluc: &str, plagat| {
        if let Some((verzia, vysledky, riadok, id)) = z_kluca_plagatu(kluc) {
            let posli = posli_plagatov.lock().unwrap_or_else(|e| e.into_inner());
            posli(SpravaVlakna::Plagat { verzia, vysledky, riadok, id, plagat });
        }
    });
    let posli: Box<dyn Fn(SpravaVlakna) + Send> =
        Box::new(move |s| (posli.lock().unwrap_or_else(|e| e.into_inner()))(s));
    std::thread::Builder::new().name("doplnky".into()).spawn(move || {
        let mut v = VlaknoDoplnkov::nove(u, vytvor, posli);
        v.dorucenie = Some(dorucenie);
        v.slucka(&rx);
    })?;
    Ok(tx)
}

/// Náhľad karty v pamäti vlákna – typ (na prúdy), názov (na OSD) a adresa plagátu.
struct Nahlad {
    typ: String,
    nazov: String,
    plagat: Option<String>,
}

/// Prenos alebo klient s časom vytvorenia a tým, či vie `https://`.
struct Pouzity<T> {
    https: bool,
    od: Instant,
    t: T,
}

struct VlaknoDoplnkov {
    u: Box<dyn UlozenieDoplnkov + Send>,
    vytvor: VytvorPrenos,
    posli: Box<dyn Fn(SpravaVlakna) + Send>,
    z: Zbierka,
    /// zbierka sa načítala z karty (inak sa nič nezapíše – neprepísať zápis, ktorý sa len nedal prečítať)
    nacitana: bool,
    /// verzia riadkov prehľadu (rastie pri každej zmene zbierky)
    verzia: u64,
    /// riadok prehľadu → (doplnok, typ a id katalógu)
    riadky: Vec<(usize, String, String)>,
    /// riadok výsledkov hľadania → doplnok
    vysledky: Vec<usize>,
    /// (výsledky?, riadok, id) → náhľad
    nahlady: HashMap<(bool, usize, String), Nahlad>,
    /// otvorený zoznam prúdov: poradie, prúdy (doplnok, prúd), názov titulu
    prudy: (u64, Vec<Prud>, String),
    /// H34: pozreté pre otvorený zoznam prúdov (titul z identifikátora doplnku a dĺžka) – `None` = nehlási sa
    pozrete: Option<PozreteDoplnku>,
    klient: Option<Pouzity<Klient>>,
    prenos: Option<Pouzity<Box<dyn Prenos + Send>>>,
    /// H42: doručenie plagátov zo služby plagátov (`None` = skúšky – sťahuje vlákno po jednom)
    dorucenie: Option<crate::plagaty::Dorucenie>,
}

/// H42: kľúč plagátu pre službu plagátov – verzia, výsledky, riadok a id karty (id posledné, môže mať čokoľvek).
fn kluc_plagatu(verzia: u64, vysledky: bool, riadok: usize, id: &str) -> String {
    format!("{verzia}|{}|{riadok}|{id}", u8::from(vysledky))
}

fn z_kluca_plagatu(k: &str) -> Option<(u64, bool, usize, String)> {
    let mut c = k.splitn(4, '|');
    let verzia = c.next()?.parse().ok()?;
    let vysledky = c.next()? == "1";
    let riadok = c.next()?.parse().ok()?;
    Some((verzia, vysledky, riadok, c.next()?.to_string()))
}

/// H42: plagát doplnku len z verejnej adresy (nie miestna sieť ani toto zariadenie – aj po presmerovaní).
fn verejna_adresa(a: &str) -> bool {
    Url::rozober(a).is_ok_and(|u| !lyra_doplnky::adresa::je_miestna(&u))
}

impl VlaknoDoplnkov {
    fn nove(
        u: Box<dyn UlozenieDoplnkov + Send>,
        vytvor: VytvorPrenos,
        posli: Box<dyn Fn(SpravaVlakna) + Send>,
    ) -> VlaknoDoplnkov {
        VlaknoDoplnkov {
            u,
            vytvor,
            posli,
            z: Zbierka::nova(),
            nacitana: false,
            verzia: 0,
            riadky: Vec::new(),
            vysledky: Vec::new(),
            nahlady: HashMap::new(),
            prudy: (0, Vec::new(), String::new()),
            pozrete: None,
            klient: None,
            prenos: None,
            dorucenie: None,
        }
    }

    fn slucka(&mut self, rx: &Receiver<PrikazVlakna>) {
        while let Ok(p) = rx.recv() {
            self.prikaz(p);
        }
    }

    fn zaznam(&self, t: String) {
        (self.posli)(SpravaVlakna::Zaznam(t));
    }

    /// Klient doplnkov (znova použitý najviac [`ZIVOT_KLIENTA`]); `https` = treba overenie servera.
    fn klient(&mut self, https: bool) -> Result<&mut Klient, &'static str> {
        let platny =
            self.klient.as_ref().is_some_and(|k| (k.https || !https) && k.od.elapsed() < ZIVOT_KLIENTA);
        if !platny {
            let p = (self.vytvor)(https)?;
            self.klient = Some(Pouzity { https, od: Instant::now(), t: Klient::novy(p) });
        }
        Ok(&mut self.klient.as_mut().expect("klient").t)
    }

    /// Prenos pre plagáty (znova použitý ako klient).
    fn prenos(&mut self, https: bool) -> Result<&mut Box<dyn Prenos + Send>, &'static str> {
        let platny =
            self.prenos.as_ref().is_some_and(|k| (k.https || !https) && k.od.elapsed() < ZIVOT_KLIENTA);
        if !platny {
            let p = (self.vytvor)(https)?;
            self.prenos = Some(Pouzity { https, od: Instant::now(), t: p });
        }
        Ok(&mut self.prenos.as_mut().expect("prenos").t)
    }

    /// Nová verzia riadkov prehľadu zo zbierky a správa `Zoznam`.
    fn posli_zoznam(&mut self, obrazovke: bool) {
        self.verzia += 1;
        self.nahlady.clear();
        self.vysledky.clear();
        let mut katalogy = Vec::new();
        self.riadky = self
            .z
            .katalogy_prehladu(None)
            .into_iter()
            .map(|(i, k)| {
                katalogy.push(riadok_katalogu(&self.z.doplnky()[i].manifest.nazov, k));
                (i, k.typ.clone(), k.id.clone())
            })
            .collect();
        let doplnky = self.z.doplnky().iter().map(doplnok_zoznamu).collect();
        (self.posli)(SpravaVlakna::Zoznam { verzia: self.verzia, doplnky, katalogy, obrazovke });
    }

    /// Uloží zbierku na kartu; chyba → hlásenie a zbierka znova z karty (obrazovka dostane uložený stav).
    fn uloz(&mut self, co: &str) -> bool {
        match self.z.uloz(&mut *self.u) {
            Ok(()) => {
                self.zaznam(format!("doplnky: {co} – uložené ({})", self.z.suhrn()));
                true
            }
            Err(e) => {
                self.zaznam(format!("doplnky: {co} – zbierka sa neuložila ({})", druh_chyby(&e)));
                if let Ok(z) = Zbierka::nacitaj(&mut *self.u) {
                    self.z = z;
                }
                self.posli_zoznam(true);
                (self.posli)(SpravaVlakna::Chyba(ChybaDoplnku::Ulozenie));
                false
            }
        }
    }

    /// Zmena zbierky len po úspešnom načítaní z karty.
    fn smie_menit(&self) -> bool {
        if !self.nacitana {
            self.zaznam("doplnky: zbierka sa z karty nenačítala – zmena sa nezapíše".into());
            (self.posli)(SpravaVlakna::Chyba(ChybaDoplnku::Ulozenie));
        }
        self.nacitana
    }

    fn prikaz(&mut self, p: PrikazVlakna) {
        match p {
            PrikazVlakna::Nacitaj => self.nacitaj(),
            PrikazVlakna::Pridaj(adresa) => self.pridaj(&adresa),
            PrikazVlakna::Zapni(i, ano) => {
                if self.smie_menit()
                    && self.z.zapni(i, ano)
                    && self.uloz(if ano { "zapnutý" } else { "vypnutý" })
                {
                    self.posli_zoznam(false);
                }
            }
            PrikazVlakna::Presun(a, b) => {
                if self.smie_menit() && self.z.presun(a, b) && self.uloz("presunutý") {
                    self.posli_zoznam(false);
                }
            }
            PrikazVlakna::Odober(i) => {
                if self.smie_menit() && self.z.odober(i).is_some() && self.uloz("odobraný") {
                    self.posli_zoznam(false);
                }
            }
            PrikazVlakna::ZacatOdznova => {
                self.z = Zbierka::nova();
                self.nacitana = true;
                if self.uloz("začať odznova") {
                    self.posli_zoznam(false);
                }
            }
            PrikazVlakna::Obnov(i) => self.obnov(i),
            PrikazVlakna::Katalog { verzia, ziadost } if verzia == self.verzia => self.katalog(ziadost),
            PrikazVlakna::Hladaj { verzia, text } if verzia == self.verzia => self.hladaj(&text),
            PrikazVlakna::Plagaty { verzia, karty, sirka } if verzia == self.verzia => {
                self.plagaty(&karty, sirka)
            }
            PrikazVlakna::Prudy { poradie, verzia, vysledky, riadok, id, jazyk } if verzia == self.verzia => {
                self.prudy_titulu(poradie, vysledky, riadok, &id, jazyk)
            }
            // staršia verzia prehľadu – zoznam prúdov aj tak prázdny a hotový (obrazovka nečaká naveky)
            PrikazVlakna::Prudy { poradie, .. } => (self.posli)(SpravaVlakna::PrudyHotovo { poradie }),
            PrikazVlakna::Prehraj { poradie, index } => self.prehraj(poradie, index),
            // staršia verzia prehľadu – odpoveď by patrila inému riadku
            PrikazVlakna::Katalog { .. } | PrikazVlakna::Hladaj { .. } | PrikazVlakna::Plagaty { .. } => {}
        }
    }

    fn nacitaj(&mut self) {
        match Zbierka::nacitaj(&mut *self.u) {
            Ok(z) => {
                self.z = z;
                self.nacitana = true;
                self.zaznam(format!("doplnky: zbierka z karty – {}", self.z.suhrn()));
                self.posli_zoznam(true);
            }
            Err(e) => {
                let poskodena = match &e {
                    Chyba::Zbierka(_) => true,
                    Chyba::Ulozenie(io) => io.kind() == std::io::ErrorKind::InvalidData,
                    _ => false,
                };
                self.zaznam(format!("doplnky: zbierka sa z karty nenačítala ({})", druh_chyby(&e)));
                self.z = Zbierka::nova();
                // poškodený zápis smie obrazovka nahradiť prázdnym (Začať odznova); iná chyba karty nie
                self.nacitana = false;
                self.posli_zoznam(true);
                (self.posli)(if poskodena {
                    SpravaVlakna::Poskodeny
                } else {
                    SpravaVlakna::Chyba(ChybaDoplnku::Ulozenie)
                });
            }
        }
    }

    fn pridaj(&mut self, adresa: &str) {
        if !self.smie_menit() {
            return;
        }
        let a = match AdresaDoplnku::rozober(adresa) {
            Ok(a) => a,
            Err(e) => {
                self.zaznam(format!("doplnky: pridanie – {}", druh_chyby(&e)));
                (self.posli)(SpravaVlakna::Chyba(ChybaDoplnku::Adresa));
                return;
            }
        };
        if self.z.najdi(&a).is_some() {
            (self.posli)(SpravaVlakna::Chyba(ChybaDoplnku::Uz));
            return;
        }
        let mut z = std::mem::replace(&mut self.z, Zbierka::nova());
        let v = self
            .klient(a.zabezpecena())
            .map_err(|_| None)
            .and_then(|k| k.pridaj(&mut z, adresa).map_err(Some));
        self.z = z;
        match v {
            Ok(i) => {
                self.zaznam(format!("doplnky: pridaný {}", self.z.doplnky()[i].adresa().oznacenie()));
                if self.uloz("pridanie") {
                    self.posli_zoznam(true);
                }
            }
            Err(e) => {
                let (druh, ch) = match &e {
                    Some(e) => (druh_chyby(e), chyba_obrazovky(e)),
                    None => (crate::doplnky::BEZ_CASU.to_string(), ChybaDoplnku::Siet),
                };
                self.zaznam(format!("doplnky: pridanie {} – chyba ({druh})", a.oznacenie()));
                (self.posli)(SpravaVlakna::Chyba(ch));
            }
        }
    }

    fn obnov(&mut self, i: usize) {
        if !self.smie_menit() {
            return;
        }
        let Some(d) = self.z.doplnok(i) else { return };
        let (https, oznacenie) = (d.adresa().zabezpecena(), d.adresa().oznacenie());
        let mut z = std::mem::replace(&mut self.z, Zbierka::nova());
        let v = self.klient(https).map_err(|_| None).and_then(|k| k.obnov(&mut z, i).map_err(Some));
        self.z = z;
        match v {
            Ok(()) => {
                self.zaznam(format!("doplnky: obnovený {oznacenie}"));
                if self.uloz("obnovenie") {
                    self.posli_zoznam(true);
                }
            }
            Err(e) => {
                let (druh, ch) = match &e {
                    Some(e) => (druh_chyby(e), chyba_obrazovky(e)),
                    None => (crate::doplnky::BEZ_CASU.to_string(), ChybaDoplnku::Siet),
                };
                self.zaznam(format!("doplnky: obnovenie {oznacenie} – chyba ({druh})"));
                (self.posli)(SpravaVlakna::Chyba(ch));
            }
        }
    }

    /// Strana katalógu riadku prehľadu (prvá, žáner, ďalšia strana).
    fn katalog(&mut self, ziadost: ZiadostRiadku) {
        let verzia = self.verzia;
        let chyba =
            |s: &Self, ziadost: ZiadostRiadku| (s.posli)(SpravaVlakna::ChybaRiadku { verzia, ziadost });
        let Some((i, typ, id)) = self.riadky.get(ziadost.riadok).cloned() else {
            return chyba(self, ziadost);
        };
        let z = std::mem::replace(&mut self.z, Zbierka::nova());
        let d = &z.doplnky()[i];
        let Some(k) = d.manifest.katalog(&typ, &id) else {
            self.z = z;
            return chyba(self, ziadost);
        };
        let mut zk = ZiadostKatalogu::prehlad(k);
        zk.zanre = ziadost.zaner.iter().cloned().collect();
        zk.preskoc = (ziadost.od > 0).then_some(ziadost.od as u64);
        let https = d.adresa().zabezpecena();
        let v = self.klient(https).map_err(|_| None).and_then(|kl| kl.katalog(d, &zk).map_err(Some));
        let koniec = v.as_ref().map_or(true, |s| zk.dalsia(k, s).is_none());
        let meno = d.manifest.nazov.clone();
        self.z = z;
        match v {
            Ok(s) => {
                let polozky = s
                    .polozky
                    .into_iter()
                    .map(|n| {
                        let karta = KartaDoplnku {
                            id: n.id.clone(),
                            nazov: n.nazov.clone(),
                            rok: n.roky.clone(),
                            plagat: n.plagat.is_some(),
                        };
                        self.nahlady.insert(
                            (false, ziadost.riadok, n.id),
                            Nahlad { typ: n.typ, nazov: n.nazov, plagat: n.plagat },
                        );
                        karta
                    })
                    .collect();
                (self.posli)(SpravaVlakna::Polozky { verzia, ziadost, polozky, koniec });
            }
            Err(e) => {
                let druh = e.as_ref().map_or_else(|| crate::doplnky::BEZ_CASU.to_string(), druh_chyby);
                self.zaznam(format!(
                    "doplnky: katalóg ({}) – chyba ({druh})",
                    meno.chars().take(40).collect::<String>()
                ));
                chyba(self, ziadost);
            }
        }
    }

    fn hladaj(&mut self, text: &str) {
        let verzia = self.verzia;
        self.nahlady.retain(|k, _| !k.0);
        self.vysledky.clear();
        let https = crate::doplnky::potrebuje_https(&self.z);
        let z = std::mem::replace(&mut self.z, Zbierka::nova());
        let v = self.klient(https).map(|k| k.hladaj(&z, text, None));
        self.z = z;
        let mut riadky = Vec::new();
        match v {
            Ok(v) => {
                for (i, e) in &v.chyby {
                    self.zaznam(format!("doplnky: hľadanie – doplnok {} chyba ({})", i + 1, druh_chyby(e)));
                }
                for (i, n) in v.polozky {
                    if n.strana.polozky.is_empty() {
                        continue;
                    }
                    let d = &self.z.doplnky()[i];
                    let nazov_kat = d
                        .manifest
                        .katalog(&n.typ_katalogu, &n.id_katalogu)
                        .map_or(n.id_katalogu.clone(), |k| k.nazov.clone());
                    let riadok = RiadokKatalogu {
                        nazov: format!("{nazov_kat} · {}", d.manifest.nazov),
                        ..Default::default()
                    };
                    let r = self.vysledky.len();
                    self.vysledky.push(i);
                    let mut karty = Vec::new();
                    for p in n.strana.polozky {
                        karty.push(KartaDoplnku {
                            id: p.id.clone(),
                            nazov: p.nazov.clone(),
                            rok: p.roky.clone(),
                            plagat: p.plagat.is_some(),
                        });
                        self.nahlady
                            .insert((true, r, p.id), Nahlad { typ: p.typ, nazov: p.nazov, plagat: p.plagat });
                    }
                    riadky.push((riadok, karty));
                }
                self.zaznam(format!("doplnky: hľadanie – riadkov {}, chýb {}", riadky.len(), v.chyby.len()));
            }
            Err(e) => self.zaznam(format!("doplnky: hľadanie – {e}")),
        }
        (self.posli)(SpravaVlakna::Vysledky { verzia, riadky });
    }

    /// Plagát zo siete (presmerovania najviac 3, nie z `https://` na `http://`, nie na toto zariadenie).
    fn obrazok(&mut self, adresa: &str, sirka: usize) -> Option<Plagat> {
        let mut url = Url::rozober(adresa).ok()?;
        for _ in 0..=PRESMEROVANI_PLAGATU {
            if lyra_doplnky::adresa::je_miestna(&url) {
                return None;
            }
            let p = self.prenos(url.zabezpecene).ok()?;
            let mut o = p.posli(&url, &[("Accept", "image/*")]).ok()?;
            match o.stav() {
                200..=299 => {
                    let b = o.cele(NAJVIAC_BAJTOV_PLAGATU).ok()?;
                    return orchidea_tv::s3::plagat_z_bajtov(&b, sirka);
                }
                301 | 302 | 303 | 307 | 308 => url = url.spoj(o.hlavicka.pole("location")?).ok()?,
                _ => return None,
            }
        }
        None
    }

    fn plagaty(&mut self, karty: &[(bool, usize, String)], sirka: usize) {
        let verzia = self.verzia;
        // H42: celý zoznam obrazovky službe plagátov (priorita, súbežne, pamäť; nepotrebné zruší)
        if let (Some(sl), Some(d)) = (crate::plagaty::sluzba(), &self.dorucenie) {
            let z = karty
                .iter()
                .filter_map(|(vysledky, riadok, id)| {
                    let a =
                        self.nahlady.get(&(*vysledky, *riadok, id.clone())).and_then(|n| n.plagat.clone())?;
                    Some(crate::plagaty::Ziadost {
                        kluc: kluc_plagatu(verzia, *vysledky, *riadok, id),
                        adresy: vec![a],
                        sirka,
                        povolena: Some(verejna_adresa),
                    })
                })
                .collect();
            return sl.nastav("doplnky", std::sync::Arc::clone(d), z);
        }
        let mut chyb = 0;
        for (vysledky, riadok, id) in karty {
            let Some(adresa) =
                self.nahlady.get(&(*vysledky, *riadok, id.clone())).and_then(|n| n.plagat.clone())
            else {
                continue;
            };
            match self.obrazok(&adresa, sirka) {
                Some(plagat) => (self.posli)(SpravaVlakna::Plagat {
                    verzia,
                    vysledky: *vysledky,
                    riadok: *riadok,
                    id: id.clone(),
                    plagat,
                }),
                None => chyb += 1,
            }
        }
        if chyb > 0 {
            self.zaznam(format!("doplnky: plagáty – nenačítané {chyb} z {}", karty.len()));
        }
    }

    /// Prúdy titulu: film podľa identifikátora položky, iné typy podľa `Meta::id_prudov` (seriál bez
    /// predvoleného dielu → `BezDielu`). Prúdy idú po doplnkoch, ako odpovedajú.
    fn prudy_titulu(&mut self, poradie: u64, vysledky: bool, riadok: usize, id: &str, jazyk: Jazyk) {
        let hotovo = |s: &Self| (s.posli)(SpravaVlakna::PrudyHotovo { poradie });
        let typ_riadku = if vysledky { None } else { self.riadky.get(riadok).map(|r| r.1.clone()) };
        let (typ, nazov) = match self.nahlady.get(&(vysledky, riadok, id.to_string())) {
            Some(n) => (n.typ.clone(), n.nazov.clone()),
            None => match typ_riadku {
                Some(t) => (t, String::new()),
                None => return hotovo(self),
            },
        };
        self.prudy = (poradie, Vec::new(), nazov);
        self.pozrete = None;
        let https = crate::doplnky::potrebuje_https(&self.z);
        let z = std::mem::replace(&mut self.z, Zbierka::nova());
        let mut zaznam = Vec::new();
        let mut spravy = Vec::new();
        let mut najdene = Vec::new();
        let mut pozrete = None;
        let mut hotovo_poslane = false;
        // klient von zo štruktúry – prúdy idú obrazovke po doplnkoch (`posli`) počas práce klienta
        if let Err(e) = self.klient(https) {
            zaznam.push(format!("doplnky: prúdy – {e}"));
        }
        let mut pouzity = self.klient.take();
        match pouzity.as_mut().map(|p| &mut p.t) {
            None => {}
            Some(k) => {
                // H34: podrobnosti titulu (seriál – diel; aj dĺžka na percentá pozretého)
                let mut meta = None;
                let id_videa = if typ == "movie" {
                    Some(id.to_string())
                } else {
                    let m = k.meta_zo_zbierky(&z, &typ, id);
                    for (i, e) in &m.chyby {
                        zaznam.push(format!(
                            "doplnky: podrobnosti – doplnok {} chyba ({})",
                            i + 1,
                            druh_chyby(e)
                        ));
                    }
                    meta = m.polozky.into_iter().next().map(|(_, m)| m);
                    match &meta {
                        Some(meta) => meta.id_prudov().map(str::to_string),
                        // podrobnosti nikto nemá – prúdy podľa identifikátora položky
                        None => Some(id.to_string()),
                    }
                };
                match id_videa {
                    None => {
                        zaznam.push("doplnky: prúdy – titul má diely, výber dielu zatiaľ nie je".into());
                        spravy.push(SpravaVlakna::BezDielu { poradie });
                    }
                    Some(id_videa) => {
                        let mut chyb = 0;
                        for i in z.pre_ziadost(lyra_doplnky::DruhZdroja::Prudy, &typ, &id_videa) {
                            let d = &z.doplnky()[i];
                            match k.prudy(d, &typ, &id_videa) {
                                Ok(p) if p.polozky.is_empty() => {}
                                Ok(p) => {
                                    let riadky = p
                                        .polozky
                                        .iter()
                                        .map(|x| prud_zoznamu(x, &d.manifest.nazov, jazyk))
                                        .collect();
                                    najdene.extend(p.polozky);
                                    // po doplnkoch – obrazovka ich ukáže hneď, ako prídu
                                    (self.posli)(SpravaVlakna::Prudy { poradie, prudy: riadky });
                                }
                                Err(e) => {
                                    chyb += 1;
                                    zaznam.push(format!(
                                        "doplnky: prúdy – doplnok {} chyba ({})",
                                        i + 1,
                                        druh_chyby(&e)
                                    ));
                                }
                            }
                        }
                        let prehratelnych = najdene.iter().filter(|p| do_prehravaca(p)).count();
                        zaznam.push(format!(
                            "doplnky: prúdy – {} (do prehrávača {prehratelnych}), chýb {chyb}",
                            najdene.len()
                        ));
                        // zoznam prúdov je hotový hneď (záznam pred ním ako doteraz) – podrobnosti filmu až potom
                        for t in zaznam.drain(..) {
                            (self.posli)(SpravaVlakna::Zaznam(t));
                        }
                        (self.posli)(SpravaVlakna::PrudyHotovo { poradie });
                        hotovo_poslane = true;
                        // H34: pozreté len pre titul so známym identifikátorom (IMDb, TMDb); film má dĺžku len
                        // v podrobnostiach – vypýtajú sa, len keď je titul rozpoznaný a nejaký doplnok ich má
                        if meta.is_none() && prehratelnych > 0 && ciel_doplnku(&typ, &id_videa).is_some() {
                            meta = k.meta_zo_zbierky(&z, &typ, id).polozky.into_iter().next().map(|(_, m)| m);
                        }
                        pozrete = PozreteDoplnku::nove(&typ, &id_videa, meta.as_ref());
                        zaznam.push(format!(
                            "doplnky: pozreté – {}",
                            match &pozrete {
                                Some(_) => "titul rozpoznaný",
                                None if ciel_doplnku(&typ, &id_videa).is_some() => "bez dĺžky – nehlási sa",
                                None => "titul bez známeho identifikátora – nehlási sa",
                            }
                        ));
                    }
                }
            }
        }
        self.klient = pouzity;
        self.z = z;
        self.prudy.1 = najdene;
        self.pozrete = pozrete;
        for t in zaznam {
            self.zaznam(t);
        }
        if spravy.is_empty() && !hotovo_poslane {
            spravy.push(SpravaVlakna::PrudyHotovo { poradie });
        }
        for s in spravy {
            (self.posli)(s);
        }
    }

    /// Úloha prehrávača S3 bez servera (D b978ca5): priama adresa, názov titulu a prúdu na OSD.
    fn prehraj(&mut self, poradie: u64, index: usize) {
        let (p, prudy, nazov) = &self.prudy;
        if *p != poradie {
            return;
        }
        let Some(prud) = prudy.get(index) else { return };
        let Some(url) = prud.adresa().filter(|_| do_prehravaca(prud)) else {
            self.zaznam("doplnky: prúd sa do prehrávača nedá poslať".into());
            return;
        };
        let adresa = url.to_string();
        let hls =
            url.cesta.split(['?', '#']).next().unwrap_or_default().to_ascii_lowercase().ends_with(".m3u8");
        let u = lyra_prud::UlohaS3 {
            adresa,
            hls,
            // bez dĺžky ju prehrávač vezme z kontajnera (D b978ca5)
            dlzka_ms: None,
            pokracovat_ms: None,
            posun_prudu_ms: None,
            useky: Vec::new(),
            dalsi_diel: false,
            popis: lyra_prud::PopisUlohy {
                nazov: (!nazov.is_empty()).then(|| nazov.clone()),
                podnazov: prud.nazov.clone(),
                ..Default::default()
            },
            velkost_titulkov: 1,
        };
        self.zaznam(format!("doplnky: prúd {} ({})", index + 1, if hls { "HLS" } else { "priamo" }));
        let pozrete = self.pozrete.clone();
        (self.posli)(SpravaVlakna::Uloha { poradie, uloha: Box::new(u), pozrete });
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Relácia obrazoviek doplnkov (C) v procese `klic --tv`
// ---------------------------------------------------------------------------------------------------------------

/// Obrazovka doplnkov.
pub enum ObrazovkaDoplnkov {
    /// čaká na vlákno (zbierka z karty)
    Ziadna,
    Sprava(Box<SpravaDoplnkov>),
    Prehlad(Box<PrehladDoplnkov>),
    Prudy(Box<ZoznamPrudov>),
}

/// Čo má hostiteľ urobiť po kroku relácie.
#[derive(Debug)]
pub enum KrokDoplnkov {
    Nic,
    Kresli,
    /// prúd v prehrávači S3 (`klic --prehraj --s3`) s úlohou bez servera; H34: pozreté (štart a koniec s percentami)
    Prehraj(Box<lyra_prud::UlohaS3>, Option<PozreteDoplnku>),
    /// späť (do Nastavení alebo na Domov – odkiaľ sa doplnky otvorili)
    Zavriet,
}

/// Výsledok kroku relácie: príkazy pre vlákno, riadky do záznamu a krok hostiteľa.
#[derive(Debug)]
pub struct VysledokDoplnkov {
    pub krok: KrokDoplnkov,
    pub prikazy: Vec<PrikazVlakna>,
    pub zaznam: Vec<String>,
}

impl VysledokDoplnkov {
    fn nic() -> VysledokDoplnkov {
        VysledokDoplnkov { krok: KrokDoplnkov::Nic, prikazy: Vec::new(), zaznam: Vec::new() }
    }

    fn kresli(&mut self) {
        if matches!(self.krok, KrokDoplnkov::Nic) {
            self.krok = KrokDoplnkov::Kresli;
        }
    }
}

/// Relácia doplnkov: obrazovky C, posledný stav zbierky od vlákna, prehľad pod zoznamom prúdov.
pub struct RelaciaDoplnkov {
    pub obrazovka: ObrazovkaDoplnkov,
    stupnica: StupnicaTv,
    mierka: f32,
    jazyk: Jazyk,
    /// verzia riadkov prehľadu od vlákna (odpovede staršej verzie sa zahodia)
    verzia: u64,
    doplnky: Vec<DoplnokZoznamu>,
    katalogy: Vec<RiadokKatalogu>,
    /// prehľad pod zoznamom prúdov (Späť sa vráti)
    pod: Option<Box<PrehladDoplnkov>>,
    /// mená kariet (výsledky?, riadok, id) – nadpis zoznamu prúdov
    mena: HashMap<(bool, usize, String), String>,
    /// poradie otvoreného zoznamu prúdov
    poradie: u64,
    /// nadpis otvoreného zoznamu prúdov
    nadpis: String,
    /// H42: plagáty poslané vláknu, ktoré ešte neprišli (nový zoznam sa pošle len pri zmene)
    poslane_plagaty: (u64, Vec<(bool, usize, String)>),
}

impl RelaciaDoplnkov {
    /// Nová relácia – vlákno načíta zbierku z karty.
    pub fn nova(st: StupnicaTv, mierka: f32, jazyk: Jazyk) -> (RelaciaDoplnkov, Vec<PrikazVlakna>) {
        let r = RelaciaDoplnkov {
            obrazovka: ObrazovkaDoplnkov::Ziadna,
            stupnica: st,
            mierka,
            jazyk,
            verzia: 0,
            doplnky: Vec::new(),
            katalogy: Vec::new(),
            pod: None,
            mena: HashMap::new(),
            poradie: 0,
            nadpis: String::new(),
            poslane_plagaty: (0, Vec::new()),
        };
        (r, vec![PrikazVlakna::Nacitaj])
    }

    /// Obraz obrazovky (`None` = čaká sa na vlákno – ostávajú Nastavenia).
    pub fn kresli(&self, v: &orchidea_tv::kreslenie::Vzhlad) -> Option<orchidea_vzhlad::kreslic::Kreslic> {
        match &self.obrazovka {
            ObrazovkaDoplnkov::Ziadna => None,
            ObrazovkaDoplnkov::Sprava(s) => Some(s.kresli(v, self.mierka)),
            ObrazovkaDoplnkov::Prehlad(p) => Some(p.kresli(v, self.mierka)),
            ObrazovkaDoplnkov::Prudy(p) => Some(p.kresli(v, self.mierka)),
        }
    }

    /// Píše sa text (adresa doplnku, hľadanie) – kláves je znak, číslica ako v SMS.
    pub fn pise_text(&self) -> bool {
        match &self.obrazovka {
            ObrazovkaDoplnkov::Sprava(s) => s.zadanie().is_some(),
            ObrazovkaDoplnkov::Prehlad(p) => p.hladanie().is_some(),
            ObrazovkaDoplnkov::Ziadna | ObrazovkaDoplnkov::Prudy(_) => false,
        }
    }

    /// Otvorí prehľad (zo stavu zbierky) a vypýta prvé riadky a plagáty.
    fn otvor_prehlad(&mut self, v: &mut VysledokDoplnkov) {
        self.mena.clear();
        self.pod = None;
        self.obrazovka =
            ObrazovkaDoplnkov::Prehlad(Box::new(PrehladDoplnkov::novy(self.stupnica, self.katalogy.clone())));
        v.zaznam.push(format!("Doplnky: prehľad ({} katalógov)", self.katalogy.len()));
        self.ziadosti(v);
        v.kresli();
    }

    fn otvor_spravu(&mut self, v: &mut VysledokDoplnkov) {
        self.pod = None;
        self.obrazovka =
            ObrazovkaDoplnkov::Sprava(Box::new(SpravaDoplnkov::nova(self.stupnica, self.doplnky.clone())));
        v.zaznam.push(format!("Doplnky: správa ({} doplnkov)", self.doplnky.len()));
        v.kresli();
    }

    /// Riadky a plagáty, ktoré si prehľad pýta (viditeľné, každé raz).
    fn ziadosti(&mut self, v: &mut VysledokDoplnkov) {
        let ObrazovkaDoplnkov::Prehlad(p) = &mut self.obrazovka else { return };
        let verzia = self.verzia;
        for ziadost in p.potrebne_riadky() {
            v.prikazy.push(PrikazVlakna::Katalog { verzia, ziadost });
        }
        // H42: celý zoznam chýbajúcich plagátov v poradí obrazovky (služba plagátov nahradí predošlý); len pri zmene
        p.zabudni_ziadosti();
        let karty = p.potrebne_plagaty();
        if (verzia, &karty) != (self.poslane_plagaty.0, &self.poslane_plagaty.1) {
            self.poslane_plagaty = (verzia, karty.clone());
            v.prikazy.push(PrikazVlakna::Plagaty { verzia, karty, sirka: SIRKA_PLAGATU });
        }
    }

    /// Kláves ovládača alebo klávesnice.
    pub fn kluc(&mut self, k: Kluc) -> VysledokDoplnkov {
        let mut v = VysledokDoplnkov::nic();
        match &mut self.obrazovka {
            // čaká sa na vlákno – Späť a Domov odídu
            ObrazovkaDoplnkov::Ziadna => {
                if matches!(k, Kluc::Spat | Kluc::Domov) {
                    v.krok = KrokDoplnkov::Zavriet;
                }
            }
            _ if k == Kluc::Domov => v.krok = KrokDoplnkov::Zavriet,
            ObrazovkaDoplnkov::Sprava(s) => {
                let o = s.udalost(UdalostDoplnkov::Kluc(k));
                if o.prekresli.is_some() {
                    v.kresli();
                }
                match o.prikaz {
                    None => {}
                    Some(PrikazDoplnkov::Pridaj(a)) => v.prikazy.push(PrikazVlakna::Pridaj(a)),
                    Some(PrikazDoplnkov::Zapni(i, z)) => v.prikazy.push(PrikazVlakna::Zapni(i, z)),
                    Some(PrikazDoplnkov::Presun(a, b)) => v.prikazy.push(PrikazVlakna::Presun(a, b)),
                    Some(PrikazDoplnkov::Obnov(i)) => v.prikazy.push(PrikazVlakna::Obnov(i)),
                    Some(PrikazDoplnkov::Odober(i)) => v.prikazy.push(PrikazVlakna::Odober(i)),
                    Some(PrikazDoplnkov::ZacatOdznova) => v.prikazy.push(PrikazVlakna::ZacatOdznova),
                    // Späť zo správy: prehľad, ak sú katalógy, inak koniec
                    Some(PrikazDoplnkov::Zavriet) => {
                        if self.katalogy.is_empty() {
                            v.krok = KrokDoplnkov::Zavriet;
                        } else {
                            self.otvor_prehlad(&mut v);
                        }
                    }
                }
            }
            ObrazovkaDoplnkov::Prehlad(p) => {
                let o = p.udalost(UdalostPrehladu::Kluc(k));
                if o.prekresli.is_some() {
                    v.kresli();
                }
                match o.prikaz {
                    None => {}
                    Some(PrikazPrehladu::Otvor { vysledky, riadok, id }) => {
                        self.otvor_prudy(vysledky, riadok, id, &mut v);
                        return v;
                    }
                    Some(PrikazPrehladu::Hladaj(text)) => {
                        self.mena.retain(|k, _| !k.0);
                        v.prikazy.push(PrikazVlakna::Hladaj { verzia: self.verzia, text });
                    }
                    Some(PrikazPrehladu::Sprava) => {
                        self.otvor_spravu(&mut v);
                        return v;
                    }
                    Some(PrikazPrehladu::Zavriet) => {
                        v.krok = KrokDoplnkov::Zavriet;
                        return v;
                    }
                }
                self.ziadosti(&mut v);
            }
            ObrazovkaDoplnkov::Prudy(p) => {
                let o = p.udalost(UdalostPrudov::Kluc(k));
                if o.prekresli.is_some() {
                    v.kresli();
                }
                match o.prikaz {
                    None => {}
                    Some(PrikazPrudov::Prehraj(index)) => {
                        v.prikazy.push(PrikazVlakna::Prehraj { poradie: self.poradie, index })
                    }
                    Some(PrikazPrudov::Zavriet) => {
                        self.poradie += 1;
                        match self.pod.take() {
                            Some(p) => {
                                self.obrazovka = ObrazovkaDoplnkov::Prehlad(p);
                                self.ziadosti(&mut v);
                                v.kresli();
                            }
                            None => v.krok = KrokDoplnkov::Zavriet,
                        }
                    }
                }
            }
        }
        v
    }

    /// Zoznam prúdov titulu (prehľad ostane pod ním).
    fn otvor_prudy(&mut self, vysledky: bool, riadok: usize, id: String, v: &mut VysledokDoplnkov) {
        let nadpis = self.mena.get(&(vysledky, riadok, id.clone())).cloned().unwrap_or_default();
        self.poradie += 1;
        self.nadpis = nadpis.clone();
        let stary = std::mem::replace(
            &mut self.obrazovka,
            ObrazovkaDoplnkov::Prudy(Box::new(ZoznamPrudov::novy(self.stupnica, &nadpis))),
        );
        if let ObrazovkaDoplnkov::Prehlad(p) = stary {
            self.pod = Some(p);
        }
        v.prikazy.push(PrikazVlakna::Prudy {
            poradie: self.poradie,
            verzia: self.verzia,
            vysledky,
            riadok,
            id,
            jazyk: self.jazyk,
        });
        v.zaznam.push("Doplnky: prúdy titulu".into());
        v.kresli();
    }

    /// Prehľad (navrchu alebo pod zoznamom prúdov).
    fn prehlad_mut(&mut self) -> Option<(&mut PrehladDoplnkov, bool)> {
        match &mut self.obrazovka {
            ObrazovkaDoplnkov::Prehlad(p) => Some((p, true)),
            _ => self.pod.as_deref_mut().map(|p| (p, false)),
        }
    }

    /// Udalosť pre prehľad; prekreslí sa, len keď je navrchu.
    fn do_prehladu(&mut self, u: UdalostPrehladu, v: &mut VysledokDoplnkov) {
        let Some((p, navrchu)) = self.prehlad_mut() else { return };
        let o = p.udalost(u);
        if navrchu {
            if o.prekresli.is_some() {
                v.kresli();
            }
            self.ziadosti(v);
        }
    }

    /// Správa vlákna doplnkov.
    pub fn sprava(&mut self, s: SpravaVlakna) -> VysledokDoplnkov {
        let mut v = VysledokDoplnkov::nic();
        match s {
            SpravaVlakna::Zaznam(t) => v.zaznam.push(t),
            SpravaVlakna::Zoznam { verzia, doplnky, katalogy, obrazovke } => {
                self.verzia = verzia;
                self.doplnky = doplnky;
                self.katalogy = katalogy;
                match &mut self.obrazovka {
                    ObrazovkaDoplnkov::Ziadna if self.katalogy.is_empty() => self.otvor_spravu(&mut v),
                    ObrazovkaDoplnkov::Ziadna => self.otvor_prehlad(&mut v),
                    ObrazovkaDoplnkov::Sprava(sp) if obrazovke => {
                        sp.udalost(UdalostDoplnkov::Zoznam(self.doplnky.clone()));
                        v.kresli();
                    }
                    _ => {}
                }
            }
            SpravaVlakna::Poskodeny | SpravaVlakna::Chyba(_) => {
                if matches!(self.obrazovka, ObrazovkaDoplnkov::Ziadna) {
                    self.otvor_spravu(&mut v);
                }
                if let ObrazovkaDoplnkov::Sprava(sp) = &mut self.obrazovka {
                    sp.udalost(match s {
                        SpravaVlakna::Chyba(ch) => UdalostDoplnkov::Chyba(ch),
                        _ => UdalostDoplnkov::Poskodeny,
                    });
                    v.kresli();
                }
            }
            SpravaVlakna::Polozky { verzia, ziadost, polozky, koniec } if verzia == self.verzia => {
                for k in &polozky {
                    self.mena.insert((false, ziadost.riadok, k.id.clone()), k.nazov.clone());
                }
                self.do_prehladu(UdalostPrehladu::Polozky { ziadost, polozky, koniec }, &mut v);
            }
            SpravaVlakna::ChybaRiadku { verzia, ziadost } if verzia == self.verzia => {
                self.do_prehladu(UdalostPrehladu::Chyba(ziadost), &mut v);
            }
            SpravaVlakna::Vysledky { verzia, riadky } if verzia == self.verzia => {
                self.mena.retain(|k, _| !k.0);
                for (r, (_, karty)) in riadky.iter().enumerate() {
                    for k in karty {
                        self.mena.insert((true, r, k.id.clone()), k.nazov.clone());
                    }
                }
                self.do_prehladu(UdalostPrehladu::Vysledky(riadky), &mut v);
            }
            SpravaVlakna::Plagat { verzia, vysledky, riadok, id, plagat } if verzia == self.verzia => {
                self.poslane_plagaty.1.retain(|(v, r, i)| (*v, *r, i) != (vysledky, riadok, &id));
                self.do_prehladu(UdalostPrehladu::Plagat { vysledky, riadok, id, plagat }, &mut v);
            }
            SpravaVlakna::Prudy { poradie, prudy } if poradie == self.poradie => {
                if let ObrazovkaDoplnkov::Prudy(p) = &mut self.obrazovka {
                    p.udalost(UdalostPrudov::Dalsie(prudy));
                    v.kresli();
                }
            }
            SpravaVlakna::PrudyHotovo { poradie } if poradie == self.poradie => {
                if let ObrazovkaDoplnkov::Prudy(p) = &mut self.obrazovka {
                    p.udalost(UdalostPrudov::Hotovo);
                    v.kresli();
                }
            }
            SpravaVlakna::BezDielu { poradie } if poradie == self.poradie => {
                if matches!(self.obrazovka, ObrazovkaDoplnkov::Prudy(_)) {
                    let t = po_jazyku(
                        self.jazyk,
                        "výber dielu zatiaľ nie je",
                        "výběr dílu zatím není",
                        "episode selection is not available yet",
                    );
                    let nadpis = if self.nadpis.is_empty() {
                        t.to_string()
                    } else {
                        format!("{} – {t}", self.nadpis)
                    };
                    let mut p = ZoznamPrudov::novy(self.stupnica, &nadpis);
                    p.udalost(UdalostPrudov::Hotovo);
                    self.obrazovka = ObrazovkaDoplnkov::Prudy(Box::new(p));
                    v.kresli();
                }
            }
            SpravaVlakna::Uloha { poradie, uloha, pozrete } if poradie == self.poradie => {
                if matches!(self.obrazovka, ObrazovkaDoplnkov::Prudy(_)) {
                    v.krok = KrokDoplnkov::Prehraj(uloha, pozrete);
                }
            }
            // odpoveď staršej verzie prehľadu alebo zatvoreného zoznamu prúdov
            SpravaVlakna::Polozky { .. }
            | SpravaVlakna::ChybaRiadku { .. }
            | SpravaVlakna::Vysledky { .. }
            | SpravaVlakna::Plagat { .. }
            | SpravaVlakna::Prudy { .. }
            | SpravaVlakna::PrudyHotovo { .. }
            | SpravaVlakna::BezDielu { .. }
            | SpravaVlakna::Uloha { .. } => {}
        }
        v
    }
}

#[cfg(test)]
mod skusky {
    use std::io::Cursor;
    use std::sync::{Arc, Mutex};

    use lyra_doplnky::Odpoved;
    use orchidea_siet::http::{self, Hlavicka};

    use super::*;

    const TAJNE: &str = "tajny-token-123";
    const MANIFEST_URL: &str = "https://doplnok.test/tajny-token-123/manifest.json";
    const ZAKLAD: &str = "https://doplnok.test/tajny-token-123";
    const MANIFEST: &str = r#"{"id":"a.filmy","version":"1.2.0","name":"Filmy","description":"d",
        "types":["movie","series"],"idPrefixes":["tt"],"resources":["catalog","meta","stream"],
        "catalogs":[{"type":"movie","id":"top","name":"Top","extra":[{"name":"search"},{"name":"skip"},
                     {"name":"genre","options":["Dráma","Komédia"]}]},
                    {"type":"series","id":"nove","name":"Nové"}]}"#;

    /// Pevné odpovede (adresa, stav, telo, hlavička location); zlyhania siete; zaznamenané požiadavky.
    #[derive(Default)]
    struct Server {
        pevne: Vec<(String, u16, Vec<u8>, Option<String>)>,
        zlyhania: Vec<String>,
        ziadosti: Vec<String>,
    }

    /// Skúšobný server v pamäti (prenos doplnkov) – nikdy skutočná sieť.
    #[derive(Clone, Default)]
    struct Pamat(Arc<Mutex<Server>>);

    impl Pamat {
        fn odpovedz(&self, url: &str, stav: u16, telo: impl AsRef<[u8]>) {
            self.0.lock().unwrap().pevne.push((url.into(), stav, telo.as_ref().to_vec(), None));
        }

        fn presmeruj(&self, url: &str, kam: &str) {
            self.0.lock().unwrap().pevne.push((url.into(), 302, Vec::new(), Some(kam.into())));
        }

        fn zlyhaj(&self, url: &str) {
            self.0.lock().unwrap().zlyhania.push(url.into());
        }

        fn ziadosti(&self) -> Vec<String> {
            self.0.lock().unwrap().ziadosti.clone()
        }
    }

    impl Prenos for Pamat {
        fn posli(&mut self, url: &Url, _polia: &[(&str, &str)]) -> Result<Odpoved, Chyba> {
            let u = url.to_string();
            let mut s = self.0.lock().unwrap();
            s.ziadosti.push(u.clone());
            if s.zlyhania.contains(&u) {
                let e = std::io::Error::new(std::io::ErrorKind::ConnectionRefused, u);
                return Err(Chyba::Siet { chyba: http::Chyba::Spojenie(e), odoslane: false });
            }
            let (stav, telo, kam) = s
                .pevne
                .iter()
                .find(|(a, ..)| *a == u)
                .map_or((404, Vec::new(), None), |(_, s, t, k)| (*s, t.clone(), k.clone()));
            let polia = kam.map(|k| vec![("location".to_string(), k)]).unwrap_or_default();
            Ok(Odpoved {
                hlavicka: Hlavicka { stav, dovod: String::new(), polia },
                telo: Box::new(Cursor::new(telo)),
            })
        }
    }

    fn server() -> Pamat {
        let p = Pamat::default();
        let png = orchidea_pismo::Platno::nove(20, 30, 0x30_20_10).png();
        p.odpovedz(MANIFEST_URL, 200, MANIFEST.as_bytes());
        p.odpovedz(
            &format!("{ZAKLAD}/catalog/movie/top.json"),
            200,
            r#"{"metas":[{"id":"tt1","type":"movie","name":"Prvý","poster":"https://obr.test/p1.png","releaseInfo":"2001"},
                          {"id":"tt2","type":"movie","name":"Druhý"}]}"#,
        );
        p.odpovedz(
            &format!("{ZAKLAD}/catalog/movie/top/genre=Dr%C3%A1ma.json"),
            200,
            r#"{"metas":[{"id":"tt5","type":"movie","name":"Dráma"}]}"#,
        );
        p.odpovedz(&format!("{ZAKLAD}/catalog/series/nove.json"), 500, b"");
        p.odpovedz(
            &format!("{ZAKLAD}/catalog/movie/top/search=matrix.json"),
            200,
            r#"{"metas":[{"id":"tt3","type":"movie","name":"Matrix"}]}"#,
        );
        p.presmeruj("https://obr.test/p1.png", "https://cdn.obr.test/p1.png");
        p.odpovedz("https://cdn.obr.test/p1.png", 200, &png);
        p.odpovedz(
            &format!("{ZAKLAD}/stream/movie/tt1.json"),
            200,
            r#"{"streams":[{"name":"1080p","description":"film","url":"https://cdn.test/tajny-token-123/f.mkv"},
                            {"name":"torrent","infoHash":"0123456789abcdef0123456789abcdef01234567"},
                            {"name":"s hlavickami","url":"https://cdn.test/h.m3u8",
                             "behaviorHints":{"proxyHeaders":{"request":{"Referer":"https://tajny-token-123.test/"}}}},
                            {"name":"HLS","url":"https://cdn.test/z/index.m3u8?t=tajny-token-123"}]}"#,
        );
        p.odpovedz(
            &format!("{ZAKLAD}/meta/series/tt9.json"),
            200,
            r#"{"meta":{"id":"tt9","type":"series","name":"Seriál","videos":[{"id":"tt9:1:1","title":"D1","season":1,"episode":1}]}}"#,
        );
        p.odpovedz("https://zly.test/tajny-token-123/manifest.json", 200, b"<html>nie JSON</html>");
        p.odpovedz("https://chyba5.test/tajny-token-123/manifest.json", 503, b"");
        p.zlyhaj("https://siet.test/tajny-token-123/manifest.json");
        p
    }

    fn priecinok(meno: &str) -> crate::s3::Priecinok {
        let d = std::env::temp_dir().join(format!("doplnky-tv-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        crate::s3::Priecinok(d)
    }

    /// Vlákno so skúšobným serverom a zbierkou v priečinku; správy do kanála.
    fn vlakno(
        p: &crate::s3::Priecinok,
        s: &Pamat,
        bez_casu: bool,
    ) -> (Sender<PrikazVlakna>, Receiver<SpravaVlakna>) {
        let (tx, rx) = std::sync::mpsc::channel();
        let s = s.clone();
        let t = spusti_vlakno(
            Box::new(crate::doplnky::SuborDoplnkov::nove(p.clone())),
            Box::new(move |https| {
                if https && bez_casu {
                    return Err(crate::doplnky::BEZ_CASU);
                }
                Ok(Box::new(s.clone()) as Box<dyn Prenos + Send>)
            }),
            Box::new(move |m| {
                let _ = tx.send(m);
            }),
        )
        .unwrap();
        (t, rx)
    }

    /// Správy vlákna po príkaz (vrátane) – záznam zvlášť; žiadna správa ani riadok nenesie token.
    fn po(
        rx: &Receiver<SpravaVlakna>,
        kym: impl Fn(&SpravaVlakna) -> bool,
    ) -> (Vec<SpravaVlakna>, Vec<String>) {
        let mut v = Vec::new();
        let mut z = Vec::new();
        loop {
            let m = rx.recv_timeout(Duration::from_secs(10)).expect("správa vlákna");
            assert!(!format!("{m:?}").contains(TAJNE), "{m:?}");
            let koniec = kym(&m);
            match m {
                SpravaVlakna::Zaznam(t) => z.push(t),
                m => v.push(m),
            }
            if koniec {
                return (v, z);
            }
        }
    }

    fn je_zoznam(m: &SpravaVlakna) -> bool {
        matches!(m, SpravaVlakna::Zoznam { .. })
    }

    fn je_chyba(m: &SpravaVlakna) -> bool {
        matches!(m, SpravaVlakna::Chyba(_))
    }

    #[test]
    fn chyby_druh_a_obrazovka() {
        let e = Chyba::Siet {
            chyba: http::Chyba::Spojenie(std::io::Error::new(
                std::io::ErrorKind::ConnectionRefused,
                MANIFEST_URL,
            )),
            odoslane: false,
        };
        assert!(druh_chyby(&e).starts_with("spojenie odmietnuté"), "{}", druh_chyby(&e));
        assert_eq!(chyba_obrazovky(&e), ChybaDoplnku::Siet);
        assert_eq!(druh_chyby(&Chyba::Stav(404)), "HTTP 404");
        assert_eq!(chyba_obrazovky(&Chyba::Stav(404)), ChybaDoplnku::Adresa);
        assert_eq!(chyba_obrazovky(&Chyba::Stav(503)), ChybaDoplnku::Siet);
        assert_eq!(chyba_obrazovky(&Chyba::Stav(429)), ChybaDoplnku::Siet);
        assert_eq!(chyba_obrazovky(&Chyba::Odpoved("x".into())), ChybaDoplnku::Odpoved);
        assert_eq!(chyba_obrazovky(&Chyba::Zbierka("najviac 64 doplnkov".into())), ChybaDoplnku::Vela);
        for t in [druh_chyby(&e), druh_chyby(&Chyba::Odpoved(MANIFEST_URL.into()))] {
            assert!(!t.contains(TAJNE), "{t}");
        }
        assert!(!format!("{:?}", PrikazVlakna::Pridaj(MANIFEST_URL.into())).contains(TAJNE));
    }

    #[test]
    fn vlakno_sprava_zbierky_a_ulozenie() {
        let p = priecinok("sprava");
        let s = server();
        let (tx, rx) = vlakno(&p, &s, false);
        // prázdna karta = prázdna zbierka
        tx.send(PrikazVlakna::Nacitaj).unwrap();
        let (v, _) = po(&rx, je_zoznam);
        assert!(matches!(&v[0], SpravaVlakna::Zoznam { doplnky, katalogy, obrazovke: true, .. }
            if doplnky.is_empty() && katalogy.is_empty()));
        // chyby pridania: adresa, zlá odpoveď, 503, sieť – len druh, nič sa neuloží
        for (adresa, ch) in [
            ("https://doplnok.test/bez-manifestu", ChybaDoplnku::Adresa),
            ("https://zly.test/tajny-token-123/manifest.json", ChybaDoplnku::Odpoved),
            ("https://chyba5.test/tajny-token-123/manifest.json", ChybaDoplnku::Siet),
            ("https://siet.test/tajny-token-123/manifest.json", ChybaDoplnku::Siet),
            ("https://nic.test/tajny-token-123/manifest.json", ChybaDoplnku::Adresa),
        ] {
            tx.send(PrikazVlakna::Pridaj(adresa.into())).unwrap();
            let (v, z) = po(&rx, je_chyba);
            assert!(matches!(v.last(), Some(SpravaVlakna::Chyba(c)) if *c == ch), "{adresa}: {v:?}");
            assert!(z.iter().all(|t| !t.contains(TAJNE)), "{z:?}");
        }
        let (_, z) = {
            tx.send(PrikazVlakna::Pridaj("https://siet.test/tajny-token-123/manifest.json".into())).unwrap();
            po(&rx, je_chyba)
        };
        assert!(z.iter().any(|t| t.contains("spojenie odmietnuté")), "{z:?}");
        assert!(!p.0.join("zbierka-1").exists(), "chyba nič nezapísala");
        // pridanie: manifest zo siete, uloženie do slotu, zoznam s katalógmi
        tx.send(PrikazVlakna::Pridaj(MANIFEST_URL.into())).unwrap();
        let (v, z) = po(&rx, je_zoznam);
        let SpravaVlakna::Zoznam { verzia, doplnky, katalogy, obrazovke: true } = &v[0] else {
            panic!("{v:?}")
        };
        assert_eq!(doplnky.len(), 1);
        assert_eq!((doplnky[0].meno.as_str(), doplnky[0].verzia.as_str()), ("Filmy", "1.2.0"));
        assert!(doplnky[0].zabezpeceny && doplnky[0].zapnuty);
        assert_eq!(katalogy.len(), 2);
        assert_eq!(katalogy[0].nazov, "Top · Filmy");
        assert_eq!(katalogy[0].zanre, ["Dráma", "Komédia"]);
        assert!(*verzia >= 2);
        assert!(z.iter().any(|t| t.contains("uložené")), "{z:?}");
        assert!(p.0.join("zbierka-1").exists());
        // rovnaká adresa druhýkrát → „už je“ bez siete
        let pred = s.ziadosti().len();
        tx.send(PrikazVlakna::Pridaj(MANIFEST_URL.into())).unwrap();
        let (v, _) = po(&rx, je_chyba);
        assert!(matches!(v[0], SpravaVlakna::Chyba(ChybaDoplnku::Uz)));
        assert_eq!(s.ziadosti().len(), pred);
        // vypnutie: uložené, zoznam nie pre obrazovku, katalógy preč
        tx.send(PrikazVlakna::Zapni(0, false)).unwrap();
        let (v, _) = po(&rx, je_zoznam);
        assert!(
            matches!(&v[0], SpravaVlakna::Zoznam { katalogy, obrazovke: false, .. } if katalogy.is_empty())
        );
        tx.send(PrikazVlakna::Zapni(0, true)).unwrap();
        po(&rx, je_zoznam);
        // obnovenie zo siete
        tx.send(PrikazVlakna::Obnov(0)).unwrap();
        let (v, _) = po(&rx, je_zoznam);
        assert!(matches!(&v[0], SpravaVlakna::Zoznam { obrazovke: true, .. }));
        // nové vlákno načíta zbierku z karty (sloty)
        drop(tx);
        let (tx, rx) = vlakno(&p, &s, false);
        tx.send(PrikazVlakna::Nacitaj).unwrap();
        let (v, _) = po(&rx, je_zoznam);
        assert!(
            matches!(&v[0], SpravaVlakna::Zoznam { doplnky, .. } if doplnky.len() == 1 && doplnky[0].zapnuty)
        );
        // poškodené oba sloty → Poskodeny; zmena sa nezapíše, kým nie je Začať odznova
        for i in [1, 2] {
            let c = p.0.join(format!("zbierka-{i}"));
            if c.exists() {
                let mut b = std::fs::read(&c).unwrap();
                let n = b.len();
                b[n / 2] ^= 0x55;
                std::fs::write(&c, b).unwrap();
            }
        }
        tx.send(PrikazVlakna::Nacitaj).unwrap();
        let (v, _) = po(&rx, |m| matches!(m, SpravaVlakna::Poskodeny));
        assert!(matches!(&v[0], SpravaVlakna::Zoznam { doplnky, .. } if doplnky.is_empty()));
        tx.send(PrikazVlakna::Pridaj(MANIFEST_URL.into())).unwrap();
        let (v, _) = po(&rx, je_chyba);
        assert!(matches!(v[0], SpravaVlakna::Chyba(ChybaDoplnku::Ulozenie)));
        tx.send(PrikazVlakna::ZacatOdznova).unwrap();
        po(&rx, je_zoznam);
        tx.send(PrikazVlakna::Pridaj(MANIFEST_URL.into())).unwrap();
        let (v, _) = po(&rx, je_zoznam);
        assert!(matches!(&v[0], SpravaVlakna::Zoznam { doplnky, .. } if doplnky.len() == 1));
        // odobratie
        tx.send(PrikazVlakna::Odober(0)).unwrap();
        let (v, _) = po(&rx, je_zoznam);
        assert!(
            matches!(&v[0], SpravaVlakna::Zoznam { doplnky, obrazovke: false, .. } if doplnky.is_empty())
        );
        // obsah súborov na karte nemá adresu v čitateľnom texte mimo slotu – a nikdy v správach (overené v `po`)
        let _ = std::fs::remove_dir_all(&p.0);
    }

    #[test]
    fn vlakno_bez_casu_zo_siete() {
        let p = priecinok("bez-casu");
        let s = server();
        let (tx, rx) = vlakno(&p, &s, true);
        tx.send(PrikazVlakna::Nacitaj).unwrap();
        po(&rx, je_zoznam);
        tx.send(PrikazVlakna::Pridaj(MANIFEST_URL.into())).unwrap();
        let (v, z) = po(&rx, je_chyba);
        assert!(matches!(v[0], SpravaVlakna::Chyba(ChybaDoplnku::Siet)));
        assert!(z.iter().any(|t| t.contains(crate::doplnky::BEZ_CASU)), "{z:?}");
        assert!(s.ziadosti().is_empty(), "bez času nič neodišlo");
        let _ = std::fs::remove_dir_all(&p.0);
    }

    #[test]
    fn vlakno_katalogy_plagaty_prudy_uloha() {
        let p = priecinok("katalogy");
        let s = server();
        let (tx, rx) = vlakno(&p, &s, false);
        tx.send(PrikazVlakna::Nacitaj).unwrap();
        po(&rx, je_zoznam);
        tx.send(PrikazVlakna::Pridaj(MANIFEST_URL.into())).unwrap();
        let (v, _) = po(&rx, je_zoznam);
        let SpravaVlakna::Zoznam { verzia, .. } = v[0] else { panic!() };
        // prvá strana riadku 0
        let z0 = ZiadostRiadku { riadok: 0, zaner: None, od: 0 };
        tx.send(PrikazVlakna::Katalog { verzia, ziadost: z0.clone() }).unwrap();
        let (v, _) = po(&rx, |m| matches!(m, SpravaVlakna::Polozky { .. }));
        let SpravaVlakna::Polozky { ziadost, polozky, koniec, .. } = &v[0] else { panic!() };
        assert_eq!(*ziadost, z0);
        assert_eq!(polozky.len(), 2);
        assert_eq!(
            (polozky[0].nazov.as_str(), polozky[0].rok.as_deref(), polozky[0].plagat),
            ("Prvý", Some("2001"), true)
        );
        assert!(!polozky[1].plagat);
        assert!(*koniec, "krátka strana je posledná");
        // žáner
        let zz = ZiadostRiadku { riadok: 0, zaner: Some("Dráma".into()), od: 0 };
        tx.send(PrikazVlakna::Katalog { verzia, ziadost: zz }).unwrap();
        let (v, _) = po(&rx, |m| matches!(m, SpravaVlakna::Polozky { .. }));
        assert!(matches!(&v[0], SpravaVlakna::Polozky { polozky, .. } if polozky[0].id == "tt5"));
        // chyba riadku 1 (HTTP 500) – druh do záznamu
        let z1 = ZiadostRiadku { riadok: 1, zaner: None, od: 0 };
        tx.send(PrikazVlakna::Katalog { verzia, ziadost: z1.clone() }).unwrap();
        let (v, z) = po(&rx, |m| matches!(m, SpravaVlakna::ChybaRiadku { .. }));
        assert!(matches!(&v[0], SpravaVlakna::ChybaRiadku { ziadost, .. } if *ziadost == z1));
        assert!(z.iter().any(|t| t.contains("HTTP 500")), "{z:?}");
        // stará verzia sa ignoruje
        tx.send(PrikazVlakna::Katalog { verzia: verzia - 1, ziadost: z0.clone() }).unwrap();
        // plagát cez presmerovanie
        let pred = s.ziadosti().len();
        tx.send(PrikazVlakna::Plagaty { verzia, karty: vec![(false, 0, "tt1".into())], sirka: 10 }).unwrap();
        let (v, _) = po(&rx, |m| matches!(m, SpravaVlakna::Plagat { .. }));
        assert!(matches!(&v[0], SpravaVlakna::Plagat { id, plagat, .. } if id == "tt1" && plagat.w == 10));
        assert_eq!(s.ziadosti().len(), pred + 2, "stará verzia nič nepýtala; plagát 2 požiadavky");
        // hľadanie
        tx.send(PrikazVlakna::Hladaj { verzia, text: "matrix".into() }).unwrap();
        let (v, _) = po(&rx, |m| matches!(m, SpravaVlakna::Vysledky { .. }));
        let SpravaVlakna::Vysledky { riadky, .. } = &v[0] else { panic!() };
        assert_eq!(riadky.len(), 1);
        assert_eq!(riadky[0].0.nazov, "Top · Filmy");
        assert_eq!(riadky[0].1[0].nazov, "Matrix");
        // prúdy filmu tt1 (riadok 0): prehrateľný, torrent, s hlavičkami (sivo), HLS
        tx.send(PrikazVlakna::Prudy {
            poradie: 7,
            verzia,
            vysledky: false,
            riadok: 0,
            id: "tt1".into(),
            jazyk: Jazyk::Sk,
        })
        .unwrap();
        let (v, z) = po(&rx, |m| matches!(m, SpravaVlakna::PrudyHotovo { .. }));
        let SpravaVlakna::Prudy { poradie: 7, prudy } = &v[0] else { panic!("{v:?}") };
        assert_eq!(prudy.len(), 4);
        assert_eq!(prudy[0].nepodporovany, None);
        assert_eq!(prudy[0].doplnok, "Filmy");
        assert_eq!(prudy[1].nepodporovany, Some(DovodPrudu::Torrent));
        assert_eq!(prudy[2].nepodporovany, Some(DovodPrudu::Neznamy));
        assert!(prudy[2].popis.as_deref().unwrap().contains("hlavičky"));
        assert_eq!(prudy[3].nepodporovany, None);
        assert!(z.iter().any(|t| t.contains("prúdy – 4 (do prehrávača 2)")), "{z:?}");
        // úloha prehrávača: priama adresa, názov titulu, kvalita
        tx.send(PrikazVlakna::Prehraj { poradie: 7, index: 0 }).unwrap();
        let (v, _) = po(&rx, |m| matches!(m, SpravaVlakna::Uloha { .. }));
        let SpravaVlakna::Uloha { poradie: 7, uloha, pozrete } = &v[0] else { panic!() };
        // H34: „tt1“ nie je identifikátor IMDb – pozreté sa nehlási a podrobnosti filmu sa nepýtali
        assert!(pozrete.is_none());
        assert!(!s.ziadosti().iter().any(|u| u.contains("/meta/movie/")), "{:?}", s.ziadosti());
        assert_eq!(uloha.adresa, "https://cdn.test/tajny-token-123/f.mkv");
        assert!(!uloha.hls);
        assert_eq!(uloha.popis.nazov.as_deref(), Some("Prvý"));
        assert_eq!(uloha.popis.podnazov.as_deref(), Some("1080p"));
        tx.send(PrikazVlakna::Prehraj { poradie: 7, index: 3 }).unwrap();
        let (v, _) = po(&rx, |m| matches!(m, SpravaVlakna::Uloha { .. }));
        assert!(matches!(&v[0], SpravaVlakna::Uloha { uloha, .. } if uloha.hls));
        // prúd s hlavičkami ani torrent sa neprehrá; staré poradie nič
        tx.send(PrikazVlakna::Prehraj { poradie: 7, index: 2 }).unwrap();
        let (_, z) = po(&rx, |m| matches!(m, SpravaVlakna::Zaznam(_)));
        assert!(z[0].contains("nedá poslať"));
        tx.send(PrikazVlakna::Prehraj { poradie: 6, index: 0 }).unwrap();
        // seriál bez predvoleného dielu (výsledok hľadania nemá seriál – karta mimo prehľadu → hotovo bez prúdov)
        tx.send(PrikazVlakna::Prudy {
            poradie: 8,
            verzia,
            vysledky: true,
            riadok: 5,
            id: "x".into(),
            jazyk: Jazyk::Sk,
        })
        .unwrap();
        let (v, _) = po(&rx, |m| matches!(m, SpravaVlakna::PrudyHotovo { .. }));
        assert!(matches!(v[..], [SpravaVlakna::PrudyHotovo { poradie: 8 }]), "{v:?}");
        let _ = std::fs::remove_dir_all(&p.0);
    }

    #[test]
    fn vlakno_serial_bez_dielu() {
        let p = priecinok("serial");
        let s = server();
        s.odpovedz(
            &format!("{ZAKLAD}/catalog/series/nove.json"),
            200,
            r#"{"metas":[{"id":"tt9","type":"series","name":"Seriál"}]}"#,
        );
        // pevné odpovede: prvá zhoda vyhráva – nová odpoveď pre „nove“ musí byť pred chybou 500
        {
            let mut g = s.0.lock().unwrap();
            let posledna = g.pevne.pop().unwrap();
            g.pevne.insert(0, posledna);
        }
        let (tx, rx) = vlakno(&p, &s, false);
        tx.send(PrikazVlakna::Nacitaj).unwrap();
        po(&rx, je_zoznam);
        tx.send(PrikazVlakna::Pridaj(MANIFEST_URL.into())).unwrap();
        let (v, _) = po(&rx, je_zoznam);
        let SpravaVlakna::Zoznam { verzia, .. } = v[0] else { panic!() };
        tx.send(PrikazVlakna::Katalog { verzia, ziadost: ZiadostRiadku { riadok: 1, zaner: None, od: 0 } })
            .unwrap();
        po(&rx, |m| matches!(m, SpravaVlakna::Polozky { .. }));
        tx.send(PrikazVlakna::Prudy {
            poradie: 1,
            verzia,
            vysledky: false,
            riadok: 1,
            id: "tt9".into(),
            jazyk: Jazyk::Sk,
        })
        .unwrap();
        let (v, z) = po(&rx, |m| matches!(m, SpravaVlakna::BezDielu { .. }));
        assert!(matches!(v[..], [SpravaVlakna::BezDielu { poradie: 1 }]), "{v:?}");
        assert!(z.iter().any(|t| t.contains("výber dielu")), "{z:?}");
        let _ = std::fs::remove_dir_all(&p.0);
    }

    // ------------------------------------------------------------------------------------- relácia

    fn stupnica() -> StupnicaTv {
        StupnicaTv::pre(&orchidea_vzhlad::miery::MeraniaObrazovky::z_edid(
            110,
            62,
            orchidea_vzhlad::miery::VelkostPisma::Bezne,
        ))
    }

    fn zoznam(verzia: u64, doplnkov: usize, katalogov: usize, obrazovke: bool) -> SpravaVlakna {
        SpravaVlakna::Zoznam {
            verzia,
            doplnky: (0..doplnkov)
                .map(|i| DoplnokZoznamu { meno: format!("D{i}"), zapnuty: true, ..Default::default() })
                .collect(),
            katalogy: (0..katalogov)
                .map(|i| RiadokKatalogu { nazov: format!("K{i}"), ..Default::default() })
                .collect(),
            obrazovke,
        }
    }

    fn karty(n: usize) -> Vec<KartaDoplnku> {
        (0..n)
            .map(|i| KartaDoplnku { id: format!("tt{i}"), nazov: format!("Film {i}"), ..Default::default() })
            .collect()
    }

    #[test]
    fn relacia_prazdna_zbierka_sprava_a_pridanie() {
        let (mut r, p) = RelaciaDoplnkov::nova(stupnica(), 1.0, Jazyk::Sk);
        assert_eq!(p, vec![PrikazVlakna::Nacitaj]);
        assert!(r.kresli(&vzhlad()).is_none(), "čaká na vlákno");
        let v = r.sprava(zoznam(1, 0, 0, true));
        assert!(matches!(v.krok, KrokDoplnkov::Kresli));
        assert!(matches!(r.obrazovka, ObrazovkaDoplnkov::Sprava(_)));
        assert!(r.kresli(&vzhlad()).is_some());
        // OK na „Pridať doplnok“ → písanie adresy (znak po znaku)
        r.kluc(Kluc::Ok);
        assert!(r.pise_text());
        for z in "https://a.test/manifest.json".chars() {
            r.kluc(Kluc::Znak(z));
        }
        let v = r.kluc(Kluc::Ok);
        assert_eq!(v.prikazy, vec![PrikazVlakna::Pridaj("https://a.test/manifest.json".into())]);
        assert!(!r.pise_text());
        // chyba siete → späť do poľa adresy
        let v = r.sprava(SpravaVlakna::Chyba(ChybaDoplnku::Siet));
        assert!(matches!(v.krok, KrokDoplnkov::Kresli));
        assert!(r.pise_text());
        let v = r.kluc(Kluc::Spat);
        assert!(v.prikazy.is_empty() && !r.pise_text());
        // pridané – zoznam s katalógom; Späť → prehľad (riadky sa vypýtajú)
        r.sprava(zoznam(2, 1, 1, true));
        let ObrazovkaDoplnkov::Sprava(s) = &r.obrazovka else { panic!() };
        assert_eq!(s.doplnky().len(), 1);
        let v = r.kluc(Kluc::Spat);
        assert!(matches!(r.obrazovka, ObrazovkaDoplnkov::Prehlad(_)));
        assert!(
            v.prikazy.iter().any(|p| matches!(p, PrikazVlakna::Katalog { verzia: 2, .. })),
            "{:?}",
            v.prikazy
        );
        // Späť z prehľadu → koniec
        let v = r.kluc(Kluc::Spat);
        assert!(matches!(v.krok, KrokDoplnkov::Zavriet));
    }

    #[test]
    fn relacia_sprava_prikazy_a_poskodeny() {
        let (mut r, _) = RelaciaDoplnkov::nova(stupnica(), 1.0, Jazyk::Sk);
        r.sprava(zoznam(1, 0, 0, true));
        r.sprava(SpravaVlakna::Poskodeny);
        let v = r.kluc(Kluc::Ok);
        assert_eq!(v.prikazy, vec![PrikazVlakna::ZacatOdznova]);
        r.sprava(zoznam(2, 2, 0, true));
        // druhý doplnok: Ponuka → akcie → Zapnúť/Vypnúť
        r.kluc(Kluc::Dole);
        let v = r.kluc(Kluc::Ponuka);
        assert!(v.prikazy.is_empty());
        let v = r.kluc(Kluc::Ok);
        assert_eq!(v.prikazy, vec![PrikazVlakna::Zapni(0, false)]);
        // Zoznam nie pre obrazovku (po zapnutí) obrazovku nemení
        let v = r.sprava(zoznam(3, 2, 0, false));
        assert!(matches!(v.krok, KrokDoplnkov::Nic));
        // Domov kdekoľvek → koniec
        assert!(matches!(r.kluc(Kluc::Domov).krok, KrokDoplnkov::Zavriet));
        // bez katalógov Späť zo správy → koniec
        let v = r.kluc(Kluc::Spat);
        assert!(matches!(v.krok, KrokDoplnkov::Zavriet));
    }

    #[test]
    fn relacia_prehlad_prudy_prehratie() {
        let (mut r, _) = RelaciaDoplnkov::nova(stupnica(), 1.0, Jazyk::Sk);
        let v = r.sprava(zoznam(4, 1, 2, true));
        assert!(matches!(r.obrazovka, ObrazovkaDoplnkov::Prehlad(_)), "s katalógmi najprv prehľad");
        let ziadosti: Vec<ZiadostRiadku> = v
            .prikazy
            .iter()
            .filter_map(|p| match p {
                PrikazVlakna::Katalog { verzia: 4, ziadost } => Some(ziadost.clone()),
                _ => None,
            })
            .collect();
        assert!(!ziadosti.is_empty());
        // položky starej verzie sa zahodia, aktuálnej idú do prehľadu (a pýtajú sa plagáty)
        let z0 = ZiadostRiadku { riadok: 0, zaner: None, od: 0 };
        let v = r.sprava(SpravaVlakna::Polozky {
            verzia: 3,
            ziadost: z0.clone(),
            polozky: karty(3),
            koniec: true,
        });
        assert!(matches!(v.krok, KrokDoplnkov::Nic));
        let mut k = karty(3);
        k[0].plagat = true;
        let v = r.sprava(SpravaVlakna::Polozky { verzia: 4, ziadost: z0, polozky: k, koniec: true });
        assert!(matches!(v.krok, KrokDoplnkov::Kresli));
        assert!(
            v.prikazy.iter().any(|p| matches!(p, PrikazVlakna::Plagaty { karty, .. } if karty.len() == 1))
        );
        // OK na prvej karte → zoznam prúdov s menom titulu
        let v = r.kluc(Kluc::Ok);
        assert!(
            matches!(&v.prikazy[..], [PrikazVlakna::Prudy { verzia: 4, vysledky: false, riadok: 0, id, .. }] if id == "tt0")
        );
        let poradie = match &v.prikazy[0] {
            PrikazVlakna::Prudy { poradie, .. } => *poradie,
            _ => unreachable!(),
        };
        assert!(matches!(r.obrazovka, ObrazovkaDoplnkov::Prudy(_)));
        assert_eq!(r.nadpis, "Film 0");
        // plagát počas prúdov ide do prehľadu pod nimi (bez kreslenia)
        let v = r.sprava(SpravaVlakna::Plagat {
            verzia: 4,
            vysledky: false,
            riadok: 0,
            id: "tt0".into(),
            plagat: Plagat { body: vec![0; 4], w: 2, h: 2 },
        });
        assert!(matches!(v.krok, KrokDoplnkov::Nic));
        assert_eq!(r.pod.as_ref().unwrap().pocet_plagatov(), 1);
        // prúdy staršieho poradia sa zahodia
        r.sprava(SpravaVlakna::Prudy { poradie: poradie - 1, prudy: vec![PrudZoznamu::default()] });
        let ObrazovkaDoplnkov::Prudy(z) = &r.obrazovka else { panic!() };
        assert!(z.prudy().is_empty());
        let prud = |n: Option<DovodPrudu>| PrudZoznamu {
            nazov: Some("1080p".into()),
            nepodporovany: n,
            ..Default::default()
        };
        r.sprava(SpravaVlakna::Prudy { poradie, prudy: vec![prud(Some(DovodPrudu::Torrent)), prud(None)] });
        r.sprava(SpravaVlakna::PrudyHotovo { poradie });
        let ObrazovkaDoplnkov::Prudy(z) = &r.obrazovka else { panic!() };
        assert_eq!(z.zamerany(), Some(1), "torrent sa nedá zamerať");
        let v = r.kluc(Kluc::Ok);
        assert_eq!(v.prikazy, vec![PrikazVlakna::Prehraj { poradie, index: 1 }]);
        let u = lyra_prud::UlohaS3 {
            adresa: "https://x.test/f.mkv".into(),
            hls: false,
            dlzka_ms: None,
            pokracovat_ms: None,
            posun_prudu_ms: None,
            useky: Vec::new(),
            dalsi_diel: false,
            popis: Default::default(),
            velkost_titulkov: 1,
        };
        let v = r.sprava(SpravaVlakna::Uloha { poradie, uloha: Box::new(u.clone()), pozrete: None });
        assert!(matches!(v.krok, KrokDoplnkov::Prehraj(_, None)));
        // Späť → prehľad späť (zameranie ostalo), neskorá úloha sa zahodí
        let v = r.kluc(Kluc::Spat);
        assert!(matches!(v.krok, KrokDoplnkov::Kresli));
        assert!(matches!(r.obrazovka, ObrazovkaDoplnkov::Prehlad(_)));
        let v = r.sprava(SpravaVlakna::Uloha { poradie, uloha: Box::new(u), pozrete: None });
        assert!(matches!(v.krok, KrokDoplnkov::Nic));
        // seriál bez dielu: nadpis s vysvetlením
        r.kluc(Kluc::Ok);
        let poradie = r.poradie;
        r.sprava(SpravaVlakna::BezDielu { poradie });
        let ObrazovkaDoplnkov::Prudy(_) = &r.obrazovka else { panic!() };
        assert!(r.kresli(&vzhlad()).is_some());
        // Spravovať doplnky z hlavičky prehľadu → správa; Späť → prehľad
        r.kluc(Kluc::Spat);
        r.kluc(Kluc::Hore);
        r.kluc(Kluc::Vpravo);
        r.kluc(Kluc::Ok);
        assert!(matches!(r.obrazovka, ObrazovkaDoplnkov::Sprava(_)));
        r.kluc(Kluc::Spat);
        assert!(matches!(r.obrazovka, ObrazovkaDoplnkov::Prehlad(_)));
    }

    #[test]
    fn relacia_hladanie() {
        let (mut r, _) = RelaciaDoplnkov::nova(stupnica(), 1.0, Jazyk::Sk);
        r.sprava(zoznam(1, 1, 1, true));
        r.kluc(Kluc::Hore);
        r.kluc(Kluc::Ok);
        assert!(r.pise_text());
        for z in "mat".chars() {
            r.kluc(Kluc::Znak(z));
        }
        let v = r.kluc(Kluc::Ok);
        assert_eq!(v.prikazy, vec![PrikazVlakna::Hladaj { verzia: 1, text: "mat".into() }]);
        let riadok = RiadokKatalogu { nazov: "Top · D".into(), ..Default::default() };
        r.sprava(SpravaVlakna::Vysledky { verzia: 1, riadky: vec![(riadok, karty(2))] });
        let v = r.kluc(Kluc::Ok);
        assert!(
            matches!(&v.prikazy[..], [PrikazVlakna::Prudy { vysledky: true, riadok: 0, .. }]),
            "{:?}",
            v.prikazy
        );
        assert_eq!(r.nadpis, "Film 0");
    }

    // ------------------------------------------------------------------------------------- H34: pozreté

    #[test]
    fn pozrete_ciel_z_identifikatora_doplnku() {
        let imdb = |t: &str| Identifikatory::imdb(t);
        assert_eq!(ciel_doplnku("movie", "tt0133093"), Some(Ciel::Film(imdb("tt0133093"))));
        assert_eq!(
            ciel_doplnku("series", "tt0944947:1:2"),
            Some(Ciel::Diel { serial: imdb("tt0944947"), sezona: 1, cislo: 2 })
        );
        assert_eq!(ciel_doplnku("movie", "tmdb:603"), Some(Ciel::Film(Identifikatory::tmdb(603))));
        assert_eq!(
            ciel_doplnku("series", "tmdb:1399:0:3"),
            Some(Ciel::Diel { serial: Identifikatory::tmdb(1399), sezona: 0, cislo: 3 })
        );
        // neznáme tvary, živé vysielanie, seriál bez dielu, film s dielom, diel 0 → nič
        for (typ, id) in [
            ("movie", "tt1"),
            ("movie", "kitsu:123"),
            ("movie", "tt0133093x"),
            ("movie", "tmdb:abc"),
            ("movie", "tmdb:0"),
            ("tv", "tt0133093"),
            ("channel", "tt0133093"),
            ("series", "tt0944947"),
            ("series", "tt0944947:1"),
            ("series", "tt0944947:1:0"),
            ("series", "tt0944947:x:1"),
            ("movie", "tt0944947:1:2"),
            ("movie", ""),
        ] {
            assert_eq!(ciel_doplnku(typ, id), None, "{typ} {id}");
        }
    }

    #[test]
    fn pozrete_dlzka_z_textu() {
        let min = |m: u64| Some(m * 60_000);
        assert_eq!(dlzka_z_textu("120m"), min(120));
        assert_eq!(dlzka_z_textu("136 min"), min(136));
        assert_eq!(dlzka_z_textu("2h 16min"), min(136));
        assert_eq!(dlzka_z_textu("1 h 30 m"), min(90));
        assert_eq!(dlzka_z_textu("PT2H16M"), min(136));
        assert_eq!(dlzka_z_textu("45"), min(45));
        assert_eq!(dlzka_z_textu("1,5 hod"), min(90));
        assert_eq!(dlzka_z_textu(" 55 minút "), min(55));
        for t in ["", "N/A", "dlhý", "0 min", "12 h", "2h abc", "–", "120 km"] {
            assert_eq!(dlzka_z_textu(t), None, "{t:?}");
        }
    }

    #[test]
    fn pozrete_percenta_z_riadkov_prehravaca() {
        let riadky = [
            "S3_PRIEBEH udalost=start poloha_ms=0",
            "FILM obraz 1920x1080",
            "S3_PRIEBEH udalost=progress poloha_ms=1800000",
            "S3_ZMENA poloha_ms=1900000 zvuk=1",
            "S3_PRIEBEH udalost=stop poloha_ms=5400000",
        ];
        // posledná poloha z riadkov priebehu (nie zo S3_ZMENA)
        assert_eq!(percenta_po_filme(riadky, 6_000_000), Some(90.0));
        assert_eq!(percenta_po_filme(riadky[..3].iter().copied(), 6_000_000), Some(30.0));
        // za koncom dĺžky z podrobností najviac 100 %
        assert_eq!(percenta_po_filme(riadky, 3_000_000), Some(100.0));
        assert_eq!(percenta_po_filme(["FILM_CHYBA x"], 6_000_000), None);
        assert_eq!(percenta_po_filme(riadky, 0), None);
    }

    #[test]
    fn pozrete_doplnku_z_podrobnosti_a_debug_bez_titulu() {
        let meta = |dlzka: Option<&str>| lyra_doplnky::Meta {
            id: "tt0133093".into(),
            typ: "movie".into(),
            nazov: "Tajný titul".into(),
            plagat: None,
            tvar_plagatu: lyra_doplnky::TvarPlagatu::default(),
            pozadie: None,
            logo: None,
            popis: None,
            roky: None,
            vydane: None,
            zanre: Vec::new(),
            reziseri: Vec::new(),
            obsadenie: Vec::new(),
            hodnotenie: None,
            dlzka: dlzka.map(str::to_string),
            jazyk: None,
            krajina: None,
            videa: Vec::new(),
            predvolene_video: None,
            zive: false,
            program: false,
        };
        let p = PozreteDoplnku::nove("movie", "tt0133093", Some(&meta(Some("136 min")))).unwrap();
        assert_eq!(p.dlzka_ms, 136 * 60_000);
        assert_eq!(p.titul, crate::pozrete::Titul::Ciel(Ciel::Film(Identifikatory::imdb("tt0133093"))));
        let d = format!("{p:?}");
        assert!(!d.contains("tt0133093") && !d.contains("Tajný"), "{d}");
        // bez dĺžky, bez podrobností alebo bez známeho identifikátora → nič
        assert_eq!(PozreteDoplnku::nove("movie", "tt0133093", Some(&meta(None))), None);
        assert_eq!(PozreteDoplnku::nove("movie", "tt0133093", None), None);
        assert_eq!(PozreteDoplnku::nove("movie", "kitsu:1", Some(&meta(Some("136 min")))), None);
    }

    /// Vlákno s doplnkom (manifest) – vráti verziu riadkov prehľadu.
    fn vlakno_s_doplnkom(
        p: &crate::s3::Priecinok,
        s: &Pamat,
    ) -> (Sender<PrikazVlakna>, Receiver<SpravaVlakna>, u64) {
        let (tx, rx) = vlakno(p, s, false);
        tx.send(PrikazVlakna::Nacitaj).unwrap();
        po(&rx, je_zoznam);
        tx.send(PrikazVlakna::Pridaj(MANIFEST_URL.into())).unwrap();
        let (v, _) = po(&rx, je_zoznam);
        let SpravaVlakna::Zoznam { verzia, .. } = v[0] else { panic!() };
        (tx, rx, verzia)
    }

    /// Prúdy titulu `id` z riadku prehľadu, potom úloha prvého prúdu – vráti pozreté z úlohy a záznam.
    fn uloha_s_pozretym(
        tx: &Sender<PrikazVlakna>,
        rx: &Receiver<SpravaVlakna>,
        verzia: u64,
        poradie: u64,
        riadok: usize,
        id: &str,
    ) -> (Option<PozreteDoplnku>, Vec<String>) {
        tx.send(PrikazVlakna::Prudy {
            poradie,
            verzia,
            vysledky: false,
            riadok,
            id: id.into(),
            jazyk: Jazyk::Sk,
        })
        .unwrap();
        let (_, mut z) = po(rx, |m| matches!(m, SpravaVlakna::PrudyHotovo { .. }));
        tx.send(PrikazVlakna::Prehraj { poradie, index: 0 }).unwrap();
        let (v, z2) = po(rx, |m| matches!(m, SpravaVlakna::Uloha { .. }));
        z.extend(z2);
        let Some(SpravaVlakna::Uloha { pozrete, .. }) = v.into_iter().last() else { panic!() };
        (pozrete, z)
    }

    #[test]
    fn vlakno_pozrete_film_a_diel() {
        let p = priecinok("pozrete");
        let s = server();
        let prud = r#"{"streams":[{"name":"1080p","url":"https://cdn.test/tajny-token-123/f.mkv"}]}"#;
        s.odpovedz(&format!("{ZAKLAD}/stream/movie/tt0133093.json"), 200, prud);
        s.odpovedz(
            &format!("{ZAKLAD}/meta/movie/tt0133093.json"),
            200,
            r#"{"meta":{"id":"tt0133093","type":"movie","name":"Film","runtime":"2h 16min"}}"#,
        );
        // film bez dĺžky v podrobnostiach (podrobnosti nikto nemá – 404)
        s.odpovedz(&format!("{ZAKLAD}/stream/movie/tt0000002.json"), 200, prud);
        // seriál s predvoleným dielom a dĺžkou dielu v podrobnostiach
        s.odpovedz(
            &format!("{ZAKLAD}/meta/series/tt0944947.json"),
            200,
            r#"{"meta":{"id":"tt0944947","type":"series","name":"Seriál","runtime":"55 min",
                "videos":[{"id":"tt0944947:1:1","season":1,"episode":1},{"id":"tt0944947:1:2","season":1,"episode":2}],
                "behaviorHints":{"defaultVideoId":"tt0944947:1:2"}}}"#,
        );
        s.odpovedz(&format!("{ZAKLAD}/stream/series/tt0944947:1:2.json"), 200, prud);
        let (tx, rx, verzia) = vlakno_s_doplnkom(&p, &s);
        // film: IMDb z identifikátora, dĺžka z podrobností (vypýtané až po prúdoch)
        let (pz, z) = uloha_s_pozretym(&tx, &rx, verzia, 1, 0, "tt0133093");
        let pz = pz.expect("pozreté filmu");
        assert_eq!(pz.titul, crate::pozrete::Titul::Ciel(Ciel::Film(Identifikatory::imdb("tt0133093"))));
        assert_eq!(pz.dlzka_ms, 136 * 60_000);
        assert!(z.iter().any(|t| t == "doplnky: pozreté – titul rozpoznaný"), "{z:?}");
        let ziadosti = s.ziadosti();
        let i_prudy = ziadosti.iter().position(|u| u.ends_with("/stream/movie/tt0133093.json")).unwrap();
        let i_meta = ziadosti.iter().position(|u| u.ends_with("/meta/movie/tt0133093.json")).unwrap();
        assert!(i_prudy < i_meta, "podrobnosti až po prúdoch");
        // film bez dĺžky → nehlási sa
        let (pz, z) = uloha_s_pozretym(&tx, &rx, verzia, 2, 0, "tt0000002");
        assert!(pz.is_none());
        assert!(z.iter().any(|t| t.contains("bez dĺžky")), "{z:?}");
        // diel seriálu (riadok 1 = series): predvolený diel, podrobnosti len raz
        let pred = s.ziadosti().iter().filter(|u| u.contains("/meta/series/tt0944947")).count();
        let (pz, _) = uloha_s_pozretym(&tx, &rx, verzia, 3, 1, "tt0944947");
        let pz = pz.expect("pozreté dielu");
        assert_eq!(
            pz.titul,
            crate::pozrete::Titul::Ciel(Ciel::Diel {
                serial: Identifikatory::imdb("tt0944947"),
                sezona: 1,
                cislo: 2
            })
        );
        assert_eq!(pz.dlzka_ms, 55 * 60_000);
        assert_eq!(s.ziadosti().iter().filter(|u| u.contains("/meta/series/tt0944947")).count(), pred + 1);
        // nový zoznam prúdov (iné poradie) bez prehrateľného prúdu – staré pozreté neostane
        tx.send(PrikazVlakna::Prudy {
            poradie: 4,
            verzia,
            vysledky: false,
            riadok: 0,
            id: "tt1".into(),
            jazyk: Jazyk::Sk,
        })
        .unwrap();
        po(&rx, |m| matches!(m, SpravaVlakna::PrudyHotovo { .. }));
        tx.send(PrikazVlakna::Prehraj { poradie: 4, index: 0 }).unwrap();
        let (v, _) = po(&rx, |m| matches!(m, SpravaVlakna::Uloha { .. }));
        assert!(matches!(v.last(), Some(SpravaVlakna::Uloha { pozrete: None, .. })), "{v:?}");
        let _ = std::fs::remove_dir_all(&p.0);
    }

    #[test]
    fn relacia_prehraj_s_pozretym() {
        let (mut r, _) = RelaciaDoplnkov::nova(stupnica(), 1.0, Jazyk::Sk);
        r.sprava(zoznam(1, 1, 1, true));
        r.sprava(SpravaVlakna::Polozky {
            verzia: 1,
            ziadost: ZiadostRiadku { riadok: 0, zaner: None, od: 0 },
            polozky: karty(1),
            koniec: true,
        });
        r.kluc(Kluc::Ok);
        let poradie = r.poradie;
        let u = lyra_prud::UlohaS3 {
            adresa: "https://x.test/f.mkv".into(),
            hls: false,
            dlzka_ms: None,
            pokracovat_ms: None,
            posun_prudu_ms: None,
            useky: Vec::new(),
            dalsi_diel: false,
            popis: Default::default(),
            velkost_titulkov: 1,
        };
        let pz = PozreteDoplnku {
            titul: crate::pozrete::Titul::Ciel(Ciel::Film(Identifikatory::imdb("tt0133093"))),
            dlzka_ms: 6_000_000,
        };
        let v =
            r.sprava(SpravaVlakna::Uloha { poradie, uloha: Box::new(u.clone()), pozrete: Some(pz.clone()) });
        let KrokDoplnkov::Prehraj(_, Some(p)) = v.krok else { panic!("{:?}", v.krok) };
        assert_eq!(p, pz);
        // krok ani správa v `Debug` titul neukážu
        let d = format!("{:?}", KrokDoplnkov::Prehraj(Box::new(u), Some(pz)));
        assert!(!d.contains("tt0133093"), "{d}");
    }

    fn vzhlad() -> orchidea_tv::kreslenie::Vzhlad<'static> {
        orchidea_tv::kreslenie::Vzhlad {
            tema: orchidea_vzhlad::tema::TEMY[0],
            pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
            jazyk: Jazyk::default(),
        }
    }
}
