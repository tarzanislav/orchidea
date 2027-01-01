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
//! - **H53 – ľavé menu Doplnkov** (vlastník 6. 12.: „ľavé menu je zvyk“; C `menu_doplnkov`, 1fa560f): pri prehľade
//!   a zozname správy **Domov · Hľadať | Filmy · Seriály | Spravovať doplnky** a prepínač ikony / ikony s názvami
//!   (jedna voľba pre všetky aplikácie – `DOMOV/MENU`, zápis vo vlákne doplnkov). ◀ na ľavom okraji obsahu = menu;
//!   v menu ▲ ▼, OK otvorí časť, ▶ alebo Späť späť do obsahu. **Filmy / Seriály** = prehľad len s katalógmi typu
//!   `movie` / `series` (filter v KLÍČi – riadky prehľadu sa prečíslujú na riadky vlákna); **Domov** = všetky
//!   katalógy, na nich Domov KLÍČA. Načítané strany katalógov sa pamätajú – prepnutie časti bez siete. Pohyb v menu
//!   prekreslí len pás menu na uloženom obsahu ([`RelaciaDoplnkov::kresli_menu`]); zoznam prúdov je bez menu (ako
//!   detail S3).
//! - **H59 – trvalé spojenia:** prenos doplnkov ide cez bazén spojení procesu (`orchidea_siet::bazen`) – strany
//!   katalógov, hľadanie, podrobnosti a prúdy z toho istého doplnku bez nového TCP a výmeny TLS. Keď vláknu
//!   dôjdu príkazy, jeden riadok „doplnky: prehľad – strany katalógov N, chýb M, spojenia nové X, znova Y“;
//!   riadky hľadania a prúdov končia tiež „spojenia nové X, znova Y“ (len čísla).

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

use crate::pas_menu::PasMenu;
use lyra_doplnky::{
    AdresaDoplnku, Chyba, DefiniciaKatalogu, Klient, Nepodporovane, Podpora, Prenos, Prud, UlozenieDoplnkov,
    Zbierka, ZiadostKatalogu,
};
use lyra_pozrete::{Ciel, Identifikatory};
use orchidea_pismo::Platno;
use orchidea_siet::http::Url;
use orchidea_tv::Kluc;
use orchidea_tv::doplnky::{
    CastDoplnkov, ChybaDoplnku, DoplnokZoznamu, DovodPrudu, KartaDoplnku, OdozvaDoplnkov, OdozvaPrehladu,
    PrehladDoplnkov, PrikazDoplnkov, PrikazPrehladu, PrikazPrudov, PrudZoznamu, RiadokKatalogu,
    SpravaDoplnkov, StavDoplnkov, UdalostDoplnkov, UdalostPrehladu, UdalostPrudov, ZameraniePrehladu,
    ZiadostRiadku, ZoznamPrudov, menu_doplnkov,
};
use orchidea_tv::lave_menu::{LaveMenu, PrikazMenu, UdalostMenu};
use orchidea_tv::s3::Plagat;
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kreslic::Kreslic;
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
    /// H53: uložiť voľbu ľavého menu (`true` = ikony s názvami) – jedna pre všetky aplikácie (`DOMOV/MENU`)
    LaveMenu(bool),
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
            PrikazVlakna::LaveMenu(b) => write!(f, "LaveMenu({b})"),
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
        /// H53: typ katalógu každého riadku (`movie`, `series` …) – Filmy a Seriály v ľavom menu
        typy: Vec<String>,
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

/// H53: zápis voľby ľavého menu na kartu (`true` = ikony s názvami) – v skúškach náhrada bez karty.
pub type UlozenieMenu = Box<dyn FnMut(bool) -> std::io::Result<()> + Send>;

/// Spustí vlákno doplnkov; správy idú cez `posli` (hostiteľ ich vloží do svojho jediného kanála). Voľbu ľavého
/// menu ukladá spoločne s S3 a IPTV ([`crate::s3::uloz_lave_menu`]).
pub fn spusti_vlakno(
    u: Box<dyn UlozenieDoplnkov + Send>,
    vytvor: VytvorPrenos,
    posli: Box<dyn Fn(SpravaVlakna) + Send>,
) -> std::io::Result<Sender<PrikazVlakna>> {
    spusti_vlakno_s_menu(u, vytvor, posli, Box::new(crate::s3::uloz_lave_menu))
}

/// Ako [`spusti_vlakno`], s vlastným zápisom voľby ľavého menu (H53 – skúšky bez karty).
pub fn spusti_vlakno_s_menu(
    u: Box<dyn UlozenieDoplnkov + Send>,
    vytvor: VytvorPrenos,
    posli: Box<dyn Fn(SpravaVlakna) + Send>,
    uloz_menu: UlozenieMenu,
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
        v.uloz_menu = Some(uloz_menu);
        v.slucka(&rx);
    })?;
    Ok(tx)
}

/// Náhľad karty v pamäti vlákna – typ (na prúdy), názov (na OSD) a adresa plagátu.
struct Nahlad {
    typ: String,
    nazov: String,
    plagat: Option<String>,
    /// H60: tvar plagátu je plagát (nie na šírku, štvorec) – smie mať spoločný kľúč titulu
    tvar_plagatu: bool,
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
    /// H53: zápis voľby ľavého menu na kartu (`None` = nezapisuje sa)
    uloz_menu: Option<UlozenieMenu>,
    /// H59: strany katalógov od poslednej prázdnej fronty príkazov – strán, chýb, spojenia (nové, znova)
    davka: (usize, usize, (usize, usize)),
}

/// H60: spoločný kľúč titulu plagátu doplnku (film, seriál): `tmdb:603` → TMDB, `tt…` → IMDb (register titulov ho
/// preloží na TMDB, ak ho pozná – ten istý kľúč ako IPTV a Moje zoznamy). Kanály a iné typy nie.
fn kluc_plagatu_titulu(id: &str, typ: &str) -> Option<String> {
    let serial = match typ {
        "movie" => false,
        "series" => true,
        _ => return None,
    };
    if let Some(x) = id.strip_prefix("tmdb:") {
        return crate::plagaty::titul_tmdb(serial, x);
    }
    crate::plagaty::titul_imdb(id).and_then(|_| crate::register_titulov::kluc_plagatu_imdb(id))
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
            uloz_menu: None,
            davka: (0, 0, (0, 0)),
        }
    }

    fn slucka(&mut self, rx: &Receiver<PrikazVlakna>) {
        while let Ok(p) = rx.recv() {
            self.prikaz(p);
            // H59: čo už čaká, hneď; pri prázdnej fronte jeden súhrnný riadok strán katalógov (spojenia)
            while let Ok(p) = rx.try_recv() {
                self.prikaz(p);
            }
            self.suhrn_davky();
        }
    }

    /// H59: odpovede na (novom, znovu použitom) spojení klienta od posledného volania.
    fn spojenia(&mut self) -> (usize, usize) {
        self.klient.as_mut().map_or((0, 0), |k| k.t.spojenia())
    }

    /// H59: súhrn strán katalógov dávky (prehľad, žánre, ďalšie strany) – len čísla; prenos bez počítadiel
    /// (skúšky) riadok nemá.
    fn suhrn_davky(&mut self) {
        let (stran, chyb, spojenia) = std::mem::take(&mut self.davka);
        if stran > 0 && spojenia.0 + spojenia.1 > 0 {
            self.zaznam(format!(
                "doplnky: prehľad – strany katalógov {stran}, chýb {chyb}{}",
                crate::doplnky::text_spojeni(spojenia)
            ));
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
        let typy = self.riadky.iter().map(|r| r.1.clone()).collect();
        let doplnky = self.z.doplnky().iter().map(doplnok_zoznamu).collect();
        (self.posli)(SpravaVlakna::Zoznam { verzia: self.verzia, doplnky, katalogy, typy, obrazovke });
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
            // H53: voľba ľavého menu na kartu (spoločná pre S3, IPTV a doplnky) – tu, nie v slučke obrazovky
            PrikazVlakna::LaveMenu(b) => {
                let ok = self.uloz_menu.as_mut().is_some_and(|u| u(b).is_ok());
                self.zaznam(format!(
                    "doplnky: ľavé menu – {}{}",
                    if b { "ikony s názvami" } else { "len ikony" },
                    if ok { "" } else { " (na kartu sa neuložilo)" }
                ));
            }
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
        let _ = self.spojenia();
        let v = self.klient(https).map_err(|_| None).and_then(|kl| kl.katalog(d, &zk).map_err(Some));
        let spojenia = self.spojenia();
        self.davka.0 += 1;
        self.davka.1 += usize::from(v.is_err());
        self.davka.2 = (self.davka.2.0 + spojenia.0, self.davka.2.1 + spojenia.1);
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
                            Nahlad {
                                typ: n.typ,
                                nazov: n.nazov,
                                plagat: n.plagat,
                                tvar_plagatu: n.tvar_plagatu == lyra_doplnky::TvarPlagatu::Plagat,
                            },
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
        let _ = self.spojenia();
        let v = self.klient(https).map(|k| k.hladaj(&z, text, None));
        let spojenia = self.spojenia();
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
                        let tvar_plagatu = p.tvar_plagatu == lyra_doplnky::TvarPlagatu::Plagat;
                        self.nahlady.insert(
                            (true, r, p.id),
                            Nahlad { typ: p.typ, nazov: p.nazov, plagat: p.plagat, tvar_plagatu },
                        );
                    }
                    riadky.push((riadok, karty));
                }
                self.zaznam(format!(
                    "doplnky: hľadanie – riadkov {}, chýb {}{}",
                    riadky.len(),
                    v.chyby.len(),
                    crate::doplnky::text_spojeni(spojenia)
                ));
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
            let mut o = p.posli(&url, &[("Accept", "image/jpeg, image/png;q=0.9, image/webp;q=0.8")]).ok()?;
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
                    let n = self.nahlady.get(&(*vysledky, *riadok, id.clone()))?;
                    let a = n.plagat.clone()?;
                    // H60: spoločný kľúč titulu (IMDb – register ho preloží na TMDB, ak ho pozná) len pre plagát
                    let titul = n.tvar_plagatu.then(|| kluc_plagatu_titulu(id, &n.typ)).flatten();
                    Some(crate::plagaty::Ziadost {
                        kluc: kluc_plagatu(verzia, *vysledky, *riadok, id),
                        adresy: vec![a],
                        sirka,
                        povolena: Some(verejna_adresa),
                        titul,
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
                // H59: počty spojení len za podrobnosti a prúdy titulu
                let _ = k.spojenia();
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
                            "doplnky: prúdy – {} (do prehrávača {prehratelnych}), chýb {chyb}{}",
                            najdene.len(),
                            crate::doplnky::text_spojeni(k.spojenia())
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
            inteligentne_titulky: true,
            dalsi_automaticky: true,
            pozeras_este: false,
            predosly_diel: false,
            adresa_suboru: None,
            // H406: bez servera S3 – nevydarený posun HLS sa skúsi znova v prúde (nový plán nikto nedá)
            bez_servera: true,
            // H408: zvuk a variant HLS vyberá prehrávač sám – jazyky zvuku krabičky a voľba „Kvalita filmov“
            vyber: crate::nastavenia_krabicky::vyber_bez_servera_domova(),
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
    /// H53: zmenilo sa len ľavé menu (pohyb, zameranie) – [`RelaciaDoplnkov::kresli_menu`], obsah ostáva
    KresliMenu,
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
        if matches!(self.krok, KrokDoplnkov::Nic | KrokDoplnkov::KresliMenu) {
            self.krok = KrokDoplnkov::Kresli;
        }
    }

    /// H53: prekresliť len ľavé menu (ak už nie je iný krok).
    fn kresli_menu(&mut self) {
        if matches!(self.krok, KrokDoplnkov::Nic) {
            self.krok = KrokDoplnkov::KresliMenu;
        }
    }
}

/// H53: typ katalógov časti ľavého menu – Filmy `movie`, Seriály `series` (typy protokolu doplnkov); Domov = všetky.
fn typ_casti(c: CastDoplnkov) -> Option<&'static str> {
    match c {
        CastDoplnkov::Filmy => Some("movie"),
        CastDoplnkov::Serialy => Some("series"),
        _ => None,
    }
}

/// H53: Hľadať z ľavého menu = doterajšie hľadanie prehľadu (tlačidlo Hľadať v hlavičke). Obrazovka C na to volanie
/// nemá – zameranie sa presunie klávesmi (▲ z riadkov, ◀ v hlavičke, Späť z okna žánrov) na Hľadať a OK. Vráti, či
/// sa pole hľadania otvorilo.
fn otvor_hladanie(p: &mut PrehladDoplnkov) -> bool {
    // každý krok zameranie posunie (riadok vyššie, hlavička, zavretie okna) – najviac toľko krokov ako riadkov + 2
    for _ in 0..10_000 {
        let k = match p.zameranie() {
            ZameraniePrehladu::Hlavicka(0) => {
                p.udalost(UdalostPrehladu::Kluc(Kluc::Ok));
                return p.hladanie().is_some();
            }
            ZameraniePrehladu::Hlavicka(_) => Kluc::Vlavo,
            ZameraniePrehladu::Zanre(..) => Kluc::Spat,
            ZameraniePrehladu::Karta(..) => Kluc::Hore,
        };
        if p.udalost(UdalostPrehladu::Kluc(k)) == OdozvaPrehladu::default() {
            return false;
        }
    }
    false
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
    /// mená kariet (výsledky?, riadok vlákna, id) – nadpis zoznamu prúdov
    mena: HashMap<(bool, usize, String), String>,
    /// poradie otvoreného zoznamu prúdov
    poradie: u64,
    /// nadpis otvoreného zoznamu prúdov
    nadpis: String,
    /// H42: plagáty poslané vláknu (riadky vlákna), ktoré ešte neprišli (nový zoznam sa pošle len pri zmene)
    poslane_plagaty: (u64, Vec<(bool, usize, String)>),
    /// H53: ľavé menu Doplnkov (C 1fa560f) – pri prehľade a zozname správy
    menu: LaveMenu<CastDoplnkov>,
    /// H53: časť prehľadu z menu – Domov (všetky katalógy), Filmy alebo Seriály
    cast: CastDoplnkov,
    /// H53: typ katalógu riadku vlákna (`movie`, `series` …)
    typy: Vec<String>,
    /// H53: riadok prehľadu → riadok vlákna (pri Filmoch a Seriáloch len katalógy toho typu)
    mapa: Vec<usize>,
    /// H53: načítané strany riadkov vlákna bez žánru (karty, koniec) – prepnutie časti bez siete
    strany: HashMap<usize, (Vec<KartaDoplnku>, bool)>,
    /// H53: obsah pod pásom menu (podklad) a plátno pásu – len kým je menu zamerané; H57: aj podložky menu
    /// (`crate::pas_menu`, spoločné s S3)
    podklad: Option<PasMenu>,
    /// H96: Domov (všetky katalógy) ukázal náhľad menu a zameranie je ešte v menu – OK naň ide do obsahu, nie na
    /// Domov KLÍČA
    nahlad_domova: bool,
}

impl RelaciaDoplnkov {
    /// Nová relácia – vlákno načíta zbierku z karty. `menu_rozbalene` = uložená voľba ľavého menu (ikony s názvami,
    /// [`crate::s3::lave_menu_rozbalene`]).
    pub fn nova(
        st: StupnicaTv,
        mierka: f32,
        jazyk: Jazyk,
        menu_rozbalene: bool,
    ) -> (RelaciaDoplnkov, Vec<PrikazVlakna>) {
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
            menu: menu_doplnkov(st, CastDoplnkov::Domov, menu_rozbalene),
            cast: CastDoplnkov::Domov,
            typy: Vec::new(),
            mapa: Vec::new(),
            strany: HashMap::new(),
            podklad: None,
            nahlad_domova: false,
        };
        (r, vec![PrikazVlakna::Nacitaj])
    }

    /// Obraz obrazovky (`None` = čaká sa na vlákno – ostávajú Nastavenia). H53: pri prehľade a zozname správy
    /// s ľavým menu; keď je menu zamerané, obsah pod pásom menu sa uloží pre [`RelaciaDoplnkov::kresli_menu`]
    /// (inak nie – pohyb v obsahu nič nekopíruje).
    pub fn kresli(&mut self, v: &orchidea_tv::kreslenie::Vzhlad) -> Option<Kreslic> {
        // H497: iná obrazovka doplnkov – OK a Späť stlačené pred ňou sa na nej nevykonajú
        let druh = std::mem::discriminant(&self.obrazovka);
        crate::ovladanie::brana::obrazovka(crate::ovladanie::brana::stopa(("doplnky", druh)));
        let mut k = match &self.obrazovka {
            ObrazovkaDoplnkov::Ziadna => return None,
            ObrazovkaDoplnkov::Sprava(s) => s.kresli(v, self.mierka),
            ObrazovkaDoplnkov::Prehlad(p) => p.kresli(v, self.mierka),
            ObrazovkaDoplnkov::Prudy(p) => p.kresli(v, self.mierka),
        };
        let s_menu = self.s_menu();
        self.podklad = if s_menu && self.menu.v_menu() {
            PasMenu::z_obrazovky(&k, self.menu.oblast(), self.podklad.take())
        } else {
            None
        };
        if s_menu {
            self.menu.kresli_na(&mut k, v);
        }
        Some(k)
    }

    /// H53: po pohybe v zameranom ľavom menu (obsah sa nezmenil) – menu na uloženom obsahu, len v páse menu
    /// (`LaveMenu::oblast`; pri málo miesta a názvoch celá obrazovka). Vráti obraz pásu a jeho ľavý horný bod
    /// v bodoch plátna – bod po bode rovnaký ako ten istý kus z [`RelaciaDoplnkov::kresli`]. `None` = treba celé
    /// kreslenie (prvé zameranie menu – obsah pod pásom sa vtedy uloží; iná šírka menu).
    pub fn kresli_menu(&mut self, v: &orchidea_tv::kreslenie::Vzhlad) -> Option<(&Platno, usize, usize)> {
        if !self.s_menu() {
            return None;
        }
        // H57: podložky s tieňom z pamäte, kreslia sa len položky (`crate::pas_menu`)
        self.podklad.as_mut()?.kresli(&self.menu, v)
    }

    /// H53: obrazovka s ľavým menu – prehľad (nie pri písaní hľadaného textu) a zoznam správy (nie okno ani písanie
    /// adresy – okno v strede by menu prekrylo); zoznam prúdov bez menu (ako detail S3).
    fn s_menu(&self) -> bool {
        match &self.obrazovka {
            ObrazovkaDoplnkov::Prehlad(p) => p.hladanie().is_none(),
            ObrazovkaDoplnkov::Sprava(s) => matches!(s.stav(), StavDoplnkov::Zoznam(_)),
            ObrazovkaDoplnkov::Ziadna | ObrazovkaDoplnkov::Prudy(_) => false,
        }
    }

    /// H53: časť menu otvorenej obrazovky.
    fn aktivna_cast(&self) -> Option<CastDoplnkov> {
        match &self.obrazovka {
            ObrazovkaDoplnkov::Sprava(_) => Some(CastDoplnkov::Spravovat),
            ObrazovkaDoplnkov::Prehlad(p) if p.hladanie().is_some() || p.vysledky() => {
                Some(CastDoplnkov::Hladat)
            }
            ObrazovkaDoplnkov::Prehlad(_) => Some(self.cast),
            ObrazovkaDoplnkov::Ziadna | ObrazovkaDoplnkov::Prudy(_) => None,
        }
    }

    /// H53: menu po kroku – aktívna časť podľa obrazovky; obrazovka bez menu ho nemá zamerané.
    fn obnov_menu(&mut self) {
        if let Some(c) = self.aktivna_cast() {
            self.menu.nastav_aktivnu(c);
        }
        if !self.s_menu() {
            self.menu.zameraj(false);
        }
    }

    /// H53: ľavý okraj obsahu za menu (po otvorení obrazovky a po prepnutí ikony / názvy).
    fn okraj(&mut self) {
        let x = self.menu.sirka();
        match &mut self.obrazovka {
            ObrazovkaDoplnkov::Prehlad(p) => p.nastav_lavy_okraj(x),
            ObrazovkaDoplnkov::Sprava(s) => s.nastav_lavy_okraj(x),
            ObrazovkaDoplnkov::Ziadna | ObrazovkaDoplnkov::Prudy(_) => {}
        }
        if let Some(p) = self.pod.as_deref_mut() {
            p.nastav_lavy_okraj(x);
        }
    }

    /// H53: riadok prehľadu → riadok vlákna.
    fn riadok_vlakna(&self, riadok: usize) -> usize {
        self.mapa.get(riadok).copied().unwrap_or(riadok)
    }

    /// H53: riadok vlákna → riadok prehľadu (pri Filmoch a Seriáloch katalóg iného typu v prehľade nie je).
    fn riadok_prehladu(&self, riadok: usize) -> Option<usize> {
        self.mapa.iter().position(|&i| i == riadok)
    }

    /// Píše sa text (adresa doplnku, hľadanie) – kláves je znak, číslica ide do poľa (H437 – písanie ako na telefóne robí pole).
    pub fn pise_text(&self) -> bool {
        match &self.obrazovka {
            ObrazovkaDoplnkov::Sprava(s) => s.zadanie().is_some(),
            ObrazovkaDoplnkov::Prehlad(p) => p.hladanie().is_some(),
            ObrazovkaDoplnkov::Ziadna | ObrazovkaDoplnkov::Prudy(_) => false,
        }
    }

    /// Otvorí prehľad (zo stavu zbierky) a vypýta prvé riadky a plagáty. H53: časť z menu – Domov všetky katalógy,
    /// Filmy a Seriály len katalógy toho typu; už načítané strany hneď z pamäte (bez siete).
    fn otvor_prehlad(&mut self, v: &mut VysledokDoplnkov) {
        // mená kariet ostanú len pre riadky so stranami v pamäti (ich karty sa ukážu hneď)
        let strany = &self.strany;
        self.mena.retain(|(vysledky, riadok, _), _| !*vysledky && strany.contains_key(riadok));
        self.pod = None;
        let typ = typ_casti(self.cast);
        self.mapa = (0..self.katalogy.len())
            .filter(|&i| typ.is_none_or(|t| self.typy.get(i).is_some_and(|x| x == t)))
            .collect();
        let riadky = self.mapa.iter().map(|&i| self.katalogy[i].clone()).collect();
        let mut p = PrehladDoplnkov::novy(self.stupnica, riadky);
        p.nastav_lavy_okraj(self.menu.sirka());
        let mut z_pamate = 0;
        for (riadok, i) in self.mapa.iter().enumerate() {
            if let Some((polozky, koniec)) = self.strany.get(i) {
                let ziadost = ZiadostRiadku { riadok, zaner: None, od: 0 };
                p.udalost(UdalostPrehladu::Polozky { ziadost, polozky: polozky.clone(), koniec: *koniec });
                z_pamate += 1;
            }
        }
        self.obrazovka = ObrazovkaDoplnkov::Prehlad(Box::new(p));
        let pamat = if z_pamate > 0 { format!(", z pamäte {z_pamate}") } else { String::new() };
        v.zaznam.push(match self.cast {
            CastDoplnkov::Filmy | CastDoplnkov::Serialy => format!(
                "Doplnky: prehľad – {} ({} z {} katalógov{pamat})",
                if self.cast == CastDoplnkov::Filmy { "Filmy" } else { "Seriály" },
                self.mapa.len(),
                self.katalogy.len()
            ),
            _ => format!("Doplnky: prehľad ({} katalógov{pamat})", self.katalogy.len()),
        });
        self.ziadosti(v);
        v.kresli();
    }

    fn otvor_spravu(&mut self, v: &mut VysledokDoplnkov) {
        self.pod = None;
        let mut s = SpravaDoplnkov::nova(self.stupnica, self.doplnky.clone());
        s.nastav_lavy_okraj(self.menu.sirka());
        self.obrazovka = ObrazovkaDoplnkov::Sprava(Box::new(s));
        v.zaznam.push(format!("Doplnky: správa ({} doplnkov)", self.doplnky.len()));
        v.kresli();
    }

    /// Riadky a plagáty, ktoré si prehľad pýta (viditeľné, každé raz). H53: riadky prehľadu → riadky vlákna.
    fn ziadosti(&mut self, v: &mut VysledokDoplnkov) {
        let ObrazovkaDoplnkov::Prehlad(p) = &mut self.obrazovka else { return };
        let (verzia, mapa) = (self.verzia, &self.mapa);
        let do_vlakna = |riadok: usize| mapa.get(riadok).copied().unwrap_or(riadok);
        for mut ziadost in p.potrebne_riadky() {
            ziadost.riadok = do_vlakna(ziadost.riadok);
            v.prikazy.push(PrikazVlakna::Katalog { verzia, ziadost });
        }
        // H42: celý zoznam chýbajúcich plagátov v poradí obrazovky (služba plagátov nahradí predošlý); len pri zmene
        p.zabudni_ziadosti();
        let karty: Vec<(bool, usize, String)> = p
            .potrebne_plagaty()
            .into_iter()
            .map(|(vysledky, riadok, id)| (vysledky, if vysledky { riadok } else { do_vlakna(riadok) }, id))
            .collect();
        if (verzia, &karty) != (self.poslane_plagaty.0, &self.poslane_plagaty.1) {
            self.poslane_plagaty = (verzia, karty.clone());
            v.prikazy.push(PrikazVlakna::Plagaty { verzia, karty, sirka: SIRKA_PLAGATU });
        }
    }

    /// Kláves ovládača alebo klávesnice.
    pub fn kluc(&mut self, k: Kluc) -> VysledokDoplnkov {
        let mut v = VysledokDoplnkov::nic();
        self.kluc_do(k, &mut v);
        self.obnov_menu();
        v
    }

    fn kluc_do(&mut self, k: Kluc, v: &mut VysledokDoplnkov) {
        // H53: zamerané ľavé menu – klávesy patria jemu (Domov na ovládači ako doteraz)
        if k != Kluc::Domov && self.s_menu() && self.menu.v_menu() {
            return self.kluc_menu(k, v);
        }
        let s_menu = self.s_menu();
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
                // H53: ◀ na ľavom okraji zoznamu (obrazovka sa nepohla) = ľavé menu
                if s_menu && k == Kluc::Vlavo && o == OdozvaDoplnkov::default() {
                    return self.do_menu(v);
                }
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
                            self.otvor_prehlad(v);
                        }
                    }
                }
            }
            ObrazovkaDoplnkov::Prehlad(p) => {
                let pred = p.zameranie();
                let pise = p.hladanie().is_some();
                let o = p.udalost(UdalostPrehladu::Kluc(k));
                // H70 (vlastník 7. 12. 21:01 na 02: „aby sa dalo šípkou doľava presunúť späť do ľavého menu“): ◀ na
                // ľavom okraji klávesnice hľadania (pole sa nepohlo) zavrie hľadanie (ako Späť) a zameria ľavé menu
                // na Hľadať
                if pise && k == Kluc::Vlavo && o == OdozvaPrehladu::default() {
                    let _ = p.udalost(UdalostPrehladu::Kluc(Kluc::Spat));
                    v.kresli();
                    self.menu.nastav_aktivnu(CastDoplnkov::Hladat);
                    if self.menu.zameraj(true).is_some() {
                        v.zaznam.push("Doplnky: ľavé menu (◀ z hľadania)".into());
                    }
                    return;
                }
                // H53: ◀ na ľavom okraji prehľadu (prvá karta, Hľadať; nie v okne žánrov) = ľavé menu
                if s_menu
                    && k == Kluc::Vlavo
                    && o == OdozvaPrehladu::default()
                    && !matches!(pred, ZameraniePrehladu::Zanre(..))
                {
                    return self.do_menu(v);
                }
                if o.prekresli.is_some() {
                    v.kresli();
                }
                match o.prikaz {
                    None => {}
                    Some(PrikazPrehladu::Otvor { vysledky, riadok, id }) => {
                        let riadok = if vysledky { riadok } else { self.riadok_vlakna(riadok) };
                        return self.otvor_prudy(vysledky, riadok, id, v);
                    }
                    Some(PrikazPrehladu::Hladaj(text)) => {
                        self.mena.retain(|k, _| !k.0);
                        v.prikazy.push(PrikazVlakna::Hladaj { verzia: self.verzia, text });
                    }
                    Some(PrikazPrehladu::Sprava) => return self.otvor_spravu(v),
                    // H53: Späť z Filmov alebo Seriálov – všetky katalógy; z nich koniec
                    Some(PrikazPrehladu::Zavriet) if self.cast != CastDoplnkov::Domov => {
                        self.cast = CastDoplnkov::Domov;
                        return self.otvor_prehlad(v);
                    }
                    Some(PrikazPrehladu::Zavriet) => {
                        v.krok = KrokDoplnkov::Zavriet;
                        return;
                    }
                }
                self.ziadosti(v);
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
                                self.ziadosti(v);
                                v.kresli();
                            }
                            None => v.krok = KrokDoplnkov::Zavriet,
                        }
                    }
                }
            }
        }
    }

    /// H53: zameranie do ľavého menu (◀ na ľavom okraji obsahu) – na otvorenú časť. Krok `KresliMenu`: hostiteľ
    /// skúsi pás menu, pri prvom zameraní ešte nie je obsah pod pásom v pamäti – kreslí celé a obsah sa uloží.
    fn do_menu(&mut self, v: &mut VysledokDoplnkov) {
        if let Some(c) = self.aktivna_cast() {
            self.menu.nastav_aktivnu(c);
        }
        if self.menu.zameraj(true).is_some() {
            v.zaznam.push("Doplnky: ľavé menu".into());
            v.kresli_menu();
        }
    }

    /// H53: kláves v zameranom ľavom menu – ▲ ▼ (skok na písmeno, strana) len menu; OK otvorí časť; ▶ a Späť
    /// späť do obsahu; prepínač ikony / názvy posunie obsah a voľbu uloží vlákno.
    fn kluc_menu(&mut self, k: Kluc, v: &mut VysledokDoplnkov) {
        // H96 (menu bez OK): ▶ pred uplynutím pokoja – najprv náhľad zameranej časti, potom do jej obsahu
        if k == Kluc::Vpravo && self.potrebny_pokoj().is_some() {
            self.pokoj_do(v);
            if !(self.s_menu() && self.menu.v_menu()) {
                return;
            }
        }
        let o = self.menu.udalost(UdalostMenu::Kluc(k));
        match o.prikaz {
            None if o.prekresli.is_some() => v.kresli_menu(),
            None => {}
            Some(PrikazMenu::DoObsahu) => v.kresli_menu(),
            Some(PrikazMenu::Spat) => {
                self.menu.zameraj(false);
                v.kresli_menu();
            }
            Some(PrikazMenu::Rozbalene(b)) => {
                self.okraj();
                v.prikazy.push(PrikazVlakna::LaveMenu(b));
                // iný ľavý okraj = iný počet kariet v riadku – iné plagáty
                self.ziadosti(v);
                v.kresli();
            }
            // H96: Domov ukázaný náhľadom – OK ide do jeho obsahu (inak by OK hneď po náhľade zavrel Doplnky)
            Some(PrikazMenu::Otvor(CastDoplnkov::Domov))
                if self.nahlad_domova && self.cast == CastDoplnkov::Domov =>
            {
                self.menu.zameraj(false);
                v.kresli_menu();
            }
            Some(PrikazMenu::Otvor(c)) => {
                self.menu.zameraj(false);
                self.otvor_cast(c, v);
            }
            // menu bez OK: náhľad časti len po pokoji – `RelaciaDoplnkov::pokoj` (H96), kláves ho nedá
            Some(PrikazMenu::Nahlad(_)) => {}
        }
        if !self.menu.v_menu() {
            self.nahlad_domova = false;
        }
    }

    /// **H96 – menu bez OK** (vlastník 7. 12. 21:01, C 745fcec): `Some(ms)` – hostiteľ po `ms` bez ďalšieho klávesu
    /// zavolá [`RelaciaDoplnkov::pokoj`] (C `LaveMenu::potrebny_pokoj`; Spravovať doplnky v dolnej skupine nie).
    /// Hľadať len cez OK alebo ▶ – pole hľadania by vzalo zameranie z menu.
    pub fn potrebny_pokoj(&self) -> Option<u32> {
        if !(self.s_menu() && self.menu.v_menu()) || self.menu.zamerana() == Some(CastDoplnkov::Hladat) {
            return None;
        }
        self.menu.potrebny_pokoj()
    }

    /// **H96 – menu bez OK:** pokoj po pohybe v ľavom menu – prehľad zameranej časti (Domov = všetky katalógy, Filmy,
    /// Seriály; načítané strany z pamäte, ostatné riadky od vlákna), zameranie ostáva v menu (do obsahu ▶ alebo OK).
    pub fn pokoj(&mut self) -> VysledokDoplnkov {
        let mut v = VysledokDoplnkov::nic();
        self.pokoj_do(&mut v);
        self.obnov_menu();
        v
    }

    fn pokoj_do(&mut self, v: &mut VysledokDoplnkov) {
        if self.potrebny_pokoj().is_none() {
            return;
        }
        let o = self.menu.udalost(UdalostMenu::Pokoj);
        let Some(PrikazMenu::Nahlad(c)) = o.prikaz else { return };
        v.zaznam.push(format!("Doplnky: náhľad menu – {c:?}"));
        let prehlad = matches!(&self.obrazovka, ObrazovkaDoplnkov::Prehlad(p) if !p.vysledky());
        match c {
            CastDoplnkov::Domov | CastDoplnkov::Filmy | CastDoplnkov::Serialy => {
                if !(prehlad && self.cast == c) {
                    self.cast = c;
                    self.otvor_prehlad(v);
                }
                self.nahlad_domova = c == CastDoplnkov::Domov;
                v.kresli();
            }
            // (potrebny_pokoj ich nedá) – menu späť na otvorenú časť
            CastDoplnkov::Hladat | CastDoplnkov::Spravovat => {
                if let Some(a) = self.aktivna_cast() {
                    self.menu.nastav_aktivnu(a);
                }
                v.kresli_menu();
            }
        }
    }

    /// H53: časť z ľavého menu. Domov: všetky katalógy (na nich Domov KLÍČA – ako kláves Domov); Filmy, Seriály:
    /// prehľad len s katalógmi toho typu; Hľadať: doterajšie hľadanie prehľadu; Spravovať doplnky: správa.
    fn otvor_cast(&mut self, c: CastDoplnkov, v: &mut VysledokDoplnkov) {
        v.kresli();
        let prehlad = matches!(&self.obrazovka, ObrazovkaDoplnkov::Prehlad(p) if !p.vysledky());
        match c {
            CastDoplnkov::Domov if prehlad && self.cast == CastDoplnkov::Domov => {
                v.zaznam.push("Doplnky: ľavé menu – Domov".into());
                v.krok = KrokDoplnkov::Zavriet;
            }
            CastDoplnkov::Domov | CastDoplnkov::Filmy | CastDoplnkov::Serialy => {
                if !(prehlad && self.cast == c) {
                    self.cast = c;
                    self.otvor_prehlad(v);
                }
            }
            CastDoplnkov::Hladat => {
                if !matches!(self.obrazovka, ObrazovkaDoplnkov::Prehlad(_)) {
                    self.otvor_prehlad(v);
                }
                if let ObrazovkaDoplnkov::Prehlad(p) = &mut self.obrazovka
                    && !otvor_hladanie(p)
                {
                    v.zaznam.push("Doplnky: ľavé menu – hľadanie sa neotvorilo".into());
                }
            }
            CastDoplnkov::Spravovat => {
                if !matches!(self.obrazovka, ObrazovkaDoplnkov::Sprava(_)) {
                    self.otvor_spravu(v);
                }
            }
        }
    }

    /// Zoznam prúdov titulu (prehľad ostane pod ním); `riadok` = riadok vlákna (výsledky: riadok výsledkov).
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
        // H57: obsah sa mohol zmeniť (plagát, riadky) – pás menu z pamäte by mal starý obsah
        self.podklad = None;
        match s {
            SpravaVlakna::Zaznam(t) => v.zaznam.push(t),
            SpravaVlakna::Zoznam { verzia, doplnky, katalogy, typy, obrazovke } => {
                // H53: strany v pamäti patria riadkom staršej verzie
                if verzia != self.verzia {
                    self.strany.clear();
                }
                self.verzia = verzia;
                self.doplnky = doplnky;
                self.katalogy = katalogy;
                self.typy = typy;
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
                // H53: strany bez žánru do pamäte (za sebou) – iná časť menu ich ukáže bez siete
                if ziadost.zaner.is_none() {
                    let s = self.strany.entry(ziadost.riadok).or_default();
                    if ziadost.od == 0 {
                        *s = (polozky.clone(), koniec);
                    } else if ziadost.od == s.0.len() {
                        s.0.extend(polozky.iter().cloned());
                        s.1 = koniec;
                    }
                }
                if let Some(riadok) = self.riadok_prehladu(ziadost.riadok) {
                    let ziadost = ZiadostRiadku { riadok, ..ziadost };
                    self.do_prehladu(UdalostPrehladu::Polozky { ziadost, polozky, koniec }, &mut v);
                }
            }
            SpravaVlakna::ChybaRiadku { verzia, ziadost } if verzia == self.verzia => {
                if let Some(riadok) = self.riadok_prehladu(ziadost.riadok) {
                    self.do_prehladu(UdalostPrehladu::Chyba(ZiadostRiadku { riadok, ..ziadost }), &mut v);
                }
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
                let riadok = if vysledky { Some(riadok) } else { self.riadok_prehladu(riadok) };
                if let Some(riadok) = riadok {
                    self.do_prehladu(UdalostPrehladu::Plagat { vysledky, riadok, id, plagat }, &mut v);
                }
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
        // H53: okno alebo písanie adresy v správe (chyba, pridávanie) – menu nezamerané, aktívna časť podľa obrazovky
        self.obnov_menu();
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
        let SpravaVlakna::Zoznam { verzia, doplnky, katalogy, typy, obrazovke: true } = &v[0] else {
            panic!("{v:?}")
        };
        assert_eq!(doplnky.len(), 1);
        assert_eq!((doplnky[0].meno.as_str(), doplnky[0].verzia.as_str()), ("Filmy", "1.2.0"));
        assert!(doplnky[0].zabezpeceny && doplnky[0].zapnuty);
        assert_eq!(katalogy.len(), 2);
        assert_eq!(katalogy[0].nazov, "Top · Filmy");
        assert_eq!(katalogy[0].zanre, ["Dráma", "Komédia"]);
        // H53: typ katalógu každého riadku (Filmy a Seriály v ľavom menu)
        assert_eq!(typy, &["movie", "series"]);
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

    /// H59: prenos s počítadlom spojení ako bazén – prvá odpoveď na novom spojení, ďalšie na znovu použitom.
    struct SBazenom(Pamat, usize, (usize, usize));

    impl Prenos for SBazenom {
        fn posli(&mut self, url: &Url, polia: &[(&str, &str)]) -> Result<Odpoved, Chyba> {
            let o = self.0.posli(url, polia)?;
            if self.1 == 0 {
                self.2.0 += 1;
            } else {
                self.2.1 += 1;
            }
            self.1 += 1;
            Ok(o)
        }

        fn spojenia(&mut self) -> (usize, usize) {
            std::mem::take(&mut self.2)
        }
    }

    #[test]
    fn suhrn_stran_katalogov_a_hladania_so_spojeniami() {
        // H59: strany katalógov dávky v jednom riadku (keď vláknu dôjdu príkazy); hľadanie s počtami spojení
        let p = priecinok("h59");
        let s = server();
        let spravy = Arc::new(Mutex::new(Vec::new()));
        let sp = spravy.clone();
        let mut v = VlaknoDoplnkov::nove(
            Box::new(crate::doplnky::SuborDoplnkov::nove(p.clone())),
            Box::new(move |_| Ok(Box::new(SBazenom(s.clone(), 0, (0, 0))) as Box<dyn Prenos + Send>)),
            Box::new(move |m| sp.lock().unwrap().push(m)),
        );
        let zaznam = || -> Vec<String> {
            let mut z = Vec::new();
            for m in spravy.lock().unwrap().drain(..) {
                assert!(!format!("{m:?}").contains(TAJNE), "{m:?}");
                if let SpravaVlakna::Zaznam(t) = m {
                    z.push(t);
                }
            }
            z
        };
        v.prikaz(PrikazVlakna::Nacitaj);
        v.prikaz(PrikazVlakna::Pridaj(MANIFEST_URL.into()));
        v.suhrn_davky();
        assert!(
            !zaznam().iter().any(|t| t.contains("strany katalógov")),
            "bez strán katalógov riadok nie je"
        );
        let verzia = v.verzia;
        let riadok =
            |r| PrikazVlakna::Katalog { verzia, ziadost: ZiadostRiadku { riadok: r, zaner: None, od: 0 } };
        v.prikaz(riadok(0));
        v.prikaz(riadok(0));
        v.prikaz(riadok(1));
        v.suhrn_davky();
        let z = zaznam();
        assert!(
            z.iter().any(|t| t == "doplnky: prehľad – strany katalógov 3, chýb 1, spojenia nové 0, znova 3"),
            "{z:?}"
        );
        v.suhrn_davky();
        assert!(zaznam().is_empty(), "súhrn raz za dávku");
        v.prikaz(PrikazVlakna::Hladaj { verzia, text: "matrix".into() });
        let z = zaznam();
        assert!(
            z.iter().any(|t| t == "doplnky: hľadanie – riadkov 1, chýb 0, spojenia nové 0, znova 1"),
            "{z:?}"
        );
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
            // H53: párne riadky filmy, nepárne seriály
            typy: (0..katalogov).map(|i| if i % 2 == 0 { "movie" } else { "series" }.to_string()).collect(),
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
        let (mut r, p) = RelaciaDoplnkov::nova(stupnica(), 1.0, Jazyk::Sk, true);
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
        let (mut r, _) = RelaciaDoplnkov::nova(stupnica(), 1.0, Jazyk::Sk, true);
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
        let (mut r, _) = RelaciaDoplnkov::nova(stupnica(), 1.0, Jazyk::Sk, true);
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
            inteligentne_titulky: true,
            dalsi_automaticky: true,
            pozeras_este: false,
            predosly_diel: false,
            adresa_suboru: None,
            bez_servera: false,
            vyber: lyra_prud::VyberBezServera::default(),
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
        let (mut r, _) = RelaciaDoplnkov::nova(stupnica(), 1.0, Jazyk::Sk, true);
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
        let (mut r, _) = RelaciaDoplnkov::nova(stupnica(), 1.0, Jazyk::Sk, true);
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
            inteligentne_titulky: true,
            dalsi_automaticky: true,
            pozeras_este: false,
            predosly_diel: false,
            adresa_suboru: None,
            bez_servera: false,
            vyber: lyra_prud::VyberBezServera::default(),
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

    // ------------------------------------------------------------------------------------- H53: ľavé menu

    /// Karty riadku vlákna `r` (id a meno podľa riadku).
    fn karty_riadku(r: usize, n: usize) -> Vec<KartaDoplnku> {
        (0..n)
            .map(|i| KartaDoplnku {
                id: format!("r{r}-{i}"),
                nazov: format!("Titul {r}.{i}"),
                ..Default::default()
            })
            .collect()
    }

    /// Relácia s prehľadom troch katalógov (riadky vlákna 0 a 2 filmy, 1 seriály), všetky riadky načítané.
    fn relacia_s_menu(st: StupnicaTv, mierka: f32, rozbalene: bool) -> RelaciaDoplnkov {
        let (mut r, _) = RelaciaDoplnkov::nova(st, mierka, Jazyk::Sk, rozbalene);
        r.sprava(zoznam(1, 1, 3, true));
        for riadok in 0..3 {
            let ziadost = ZiadostRiadku { riadok, zaner: None, od: 0 };
            r.sprava(SpravaVlakna::Polozky {
                verzia: 1,
                ziadost,
                polozky: karty_riadku(riadok, 12),
                koniec: true,
            });
        }
        r
    }

    /// Texty nakreslené pri celom kreslení relácie (meranie kontrastu zapnuté len na toto kreslenie).
    fn texty_obrazu(r: &mut RelaciaDoplnkov) -> Vec<orchidea_vzhlad::kreslic::Meranie> {
        orchidea_vzhlad::kreslic::merat_kontrast(true);
        let m = r.kresli(&vzhlad()).and_then(|k| k.merania).unwrap_or_default();
        orchidea_vzhlad::kreslic::merat_kontrast(false);
        m.into_iter().filter(|m| !m.ikona && !m.co.trim().is_empty()).collect()
    }

    fn katalogy_v_prikazoch(v: &VysledokDoplnkov) -> Vec<usize> {
        v.prikazy
            .iter()
            .filter_map(|p| match p {
                PrikazVlakna::Katalog { ziadost, .. } => Some(ziadost.riadok),
                _ => None,
            })
            .collect()
    }

    /// H96 (vlastník 7. 12. 21:01, C 745fcec): ľavé menu Doplnkov bez OK – po pokoji (hostiteľ: `potrebny_pokoj` →
    /// `pokoj`) prehľad zameranej časti (strany z pamäte, bez siete), zameranie ostáva v menu; ▶ pred pokojom najprv
    /// náhľad; OK na Domove ukázanom náhľadom ide do obsahu (nie Domov KLÍČA); Hľadať a Spravovať bez náhľadu.
    #[test]
    fn h96_menu_bez_ok_nahlad_po_pokoji() {
        use orchidea_tv::lave_menu::POKOJ_MENU_MS;
        let mut r = relacia_s_menu(stupnica(), 1.0, true);
        assert_eq!(r.potrebny_pokoj(), None, "zameraný obsah");
        r.kluc(Kluc::Vlavo);
        assert!(r.menu.v_menu());
        assert_eq!(r.potrebny_pokoj(), None, "zameraná otvorená časť");
        // menu: Domov, Hľadať, Filmy, Seriály, Spravovať doplnky, prepínač
        r.kluc(Kluc::Dole);
        assert_eq!(r.potrebny_pokoj(), None, "Hľadať len cez OK");
        r.kluc(Kluc::Dole);
        assert_eq!(r.potrebny_pokoj(), Some(POKOJ_MENU_MS));
        let v = r.pokoj();
        assert!(matches!(v.krok, KrokDoplnkov::Kresli), "{:?}", v.krok);
        assert_eq!(r.mapa, [0, 2], "len filmy");
        assert!(katalogy_v_prikazoch(&v).is_empty(), "strany z pamäte – bez siete: {:?}", v.prikazy);
        assert!(v.zaznam.iter().any(|z| z == "Doplnky: náhľad menu – Filmy"), "{:?}", v.zaznam);
        assert!(r.menu.v_menu(), "zameranie ostáva v menu");
        assert_eq!((r.menu.aktivna(), r.menu.zamerana()), (CastDoplnkov::Filmy, Some(CastDoplnkov::Filmy)));
        assert_eq!(r.potrebny_pokoj(), None, "raz po pohybe");
        assert!(matches!(r.pokoj().krok, KrokDoplnkov::Nic));
        // rýchly pohyb Seriály → Spravovať → Seriály: obsah sa bez pokoja nemení; Spravovať (dolná skupina) bez náhľadu
        assert!(matches!(r.kluc(Kluc::Dole).krok, KrokDoplnkov::KresliMenu));
        r.kluc(Kluc::Dole);
        assert_eq!(r.menu.zamerana(), Some(CastDoplnkov::Spravovat));
        assert_eq!(r.potrebny_pokoj(), None);
        r.kluc(Kluc::Hore);
        assert_eq!(r.mapa, [0, 2], "pohyb bez pokoja obsah nemení");
        r.pokoj();
        assert_eq!(r.mapa, [1], "len seriály");
        assert!(r.menu.v_menu() && matches!(r.obrazovka, ObrazovkaDoplnkov::Prehlad(_)));
        // ▶ pred uplynutím pokoja: najprv Filmy, potom do obsahu
        r.kluc(Kluc::Hore);
        let v = r.kluc(Kluc::Vpravo);
        assert!(matches!(v.krok, KrokDoplnkov::Kresli) && !r.menu.v_menu());
        assert_eq!((r.mapa.as_slice(), r.menu.aktivna()), (&[0, 2][..], CastDoplnkov::Filmy));
        // Domov náhľadom (všetky katalógy) a OK naň – do obsahu, Doplnky ostanú otvorené
        r.kluc(Kluc::Vlavo);
        while r.menu.zamerana() != Some(CastDoplnkov::Domov) {
            r.kluc(Kluc::Hore);
        }
        r.pokoj();
        assert_eq!(r.mapa, [0, 1, 2]);
        let v = r.kluc(Kluc::Ok);
        assert!(!matches!(v.krok, KrokDoplnkov::Zavriet) && !r.menu.v_menu(), "{:?}", v.krok);
        // OK na Domove (otvorený z obsahu, bez náhľadu) – Domov KLÍČA ako doteraz
        r.kluc(Kluc::Vlavo);
        assert!(r.menu.v_menu() && r.menu.zamerana() == Some(CastDoplnkov::Domov));
        assert!(matches!(r.kluc(Kluc::Ok).krok, KrokDoplnkov::Zavriet));
    }

    /// H70 (vlastník 7. 12. 21:01): v poli Hľadať ◀ v klávesnici najprv pohyb, na ľavom okraji zavrie hľadanie
    /// a zameria ľavé menu na Hľadať (celé kreslenie – pole zmizne); Domov z písania aj z menu zavrie Doplnky.
    #[test]
    fn h70_hladanie_vlavo_do_menu_a_domov() {
        let mut r = relacia_s_menu(stupnica(), 1.0, true);
        // menu → Hľadať → OK = pole hľadania
        r.kluc(Kluc::Zaciatok);
        r.kluc(Kluc::Vlavo);
        assert!(r.menu.v_menu());
        while r.menu.zamerana() != Some(CastDoplnkov::Hladat) {
            r.kluc(Kluc::Dole);
        }
        r.kluc(Kluc::Ok);
        assert!(r.pise_text() && !r.menu.v_menu());
        // písmeno, ▶ v klávesnici a ◀ späť = pohyb v klávesnici (pole ostáva)
        r.kluc(Kluc::Znak('m'));
        r.kluc(Kluc::Hore);
        r.kluc(Kluc::Vpravo);
        let v = r.kluc(Kluc::Vlavo);
        assert!(r.pise_text() && !r.menu.v_menu(), "{:?}", v.krok);
        // ◀ na ľavom okraji = menu na Hľadať, hľadanie zavreté
        for _ in 0..12 {
            if !r.pise_text() {
                break;
            }
            r.kluc(Kluc::Vlavo);
        }
        assert!(!r.pise_text() && r.menu.v_menu());
        assert_eq!(r.menu.zamerana(), Some(CastDoplnkov::Hladat));
        // OK v menu = znova hľadanie; Domov z písania aj z menu zavrie Doplnky
        r.kluc(Kluc::Ok);
        assert!(r.pise_text());
        assert!(matches!(r.kluc(Kluc::Domov).krok, KrokDoplnkov::Zavriet));
        let mut r = relacia_s_menu(stupnica(), 1.0, true);
        r.kluc(Kluc::Vlavo);
        assert!(r.menu.v_menu());
        assert!(matches!(r.kluc(Kluc::Domov).krok, KrokDoplnkov::Zavriet));
    }

    /// Menu sa kreslí naľavo (obsah za ním); ◀ na ľavom okraji obsahu ho zameria (len pás menu), ▲ ▼ v ňom, ▶
    /// a Späť späť do obsahu; ◀ inde v obsahu je pohyb obsahu. Zoznam správy rovnako; zoznam prúdov menu nemá.
    #[test]
    fn h53_menu_kresli_a_ovladanie() {
        let mut r = relacia_s_menu(stupnica(), 1.0, true);
        let j = vzhlad().jazyk;
        let texty = texty_obrazu(&mut r);
        let sirka = r.menu.sirka();
        let serialy = orchidea_tv::texty::text(j, "menu.serialy");
        assert!(texty.iter().any(|t| t.co == serialy && t.x + t.w <= sirka), "menu s názvami vľavo");
        let obsah: Vec<_> =
            texty.iter().filter(|t| t.co.starts_with("K") || t.co.starts_with("Titul")).collect();
        assert!(!obsah.is_empty());
        assert!(obsah.iter().all(|t| t.x >= sirka - 0.5), "obsah za menu");
        assert_eq!(r.menu.aktivna(), CastDoplnkov::Domov);
        // ◀ v riadku (nie na okraji) = pohyb obsahu
        r.kluc(Kluc::Vpravo);
        let v = r.kluc(Kluc::Vlavo);
        assert!(matches!(v.krok, KrokDoplnkov::Kresli) && !r.menu.v_menu());
        // ◀ na prvej karte = menu (zameraná aktívna časť), krok „len menu“
        let v = r.kluc(Kluc::Vlavo);
        assert!(matches!(v.krok, KrokDoplnkov::KresliMenu), "{:?}", v.krok);
        assert!(r.menu.v_menu() && r.menu.zamerana() == Some(CastDoplnkov::Domov));
        assert!(v.zaznam.iter().any(|z| z == "Doplnky: ľavé menu"));
        // prvé zameranie: obsah pod pásom ešte nie je v pamäti – hostiteľ kreslí celé (a obsah pod pásom sa uloží)
        assert!(r.kresli_menu(&vzhlad()).is_none());
        r.kresli(&vzhlad());
        let (pas, x0, y0) = r.kresli_menu(&vzhlad()).expect("pás menu");
        assert_eq!((x0, y0, pas.vyska), (0, 0, 1080));
        assert!(
            pas.sirka < 1920 && pas.sirka as f32 >= sirka,
            "len pás menu, nie celá obrazovka ({})",
            pas.sirka
        );
        // ▼ v menu – len menu; ▶ späť do obsahu; znova ◀ a Späť – tiež do obsahu
        let v = r.kluc(Kluc::Dole);
        assert!(
            matches!(v.krok, KrokDoplnkov::KresliMenu) && r.menu.zamerana() == Some(CastDoplnkov::Hladat)
        );
        assert!(v.prikazy.is_empty());
        let v = r.kluc(Kluc::Vpravo);
        assert!(matches!(v.krok, KrokDoplnkov::KresliMenu) && !r.menu.v_menu());
        r.kluc(Kluc::Vlavo);
        assert!(r.menu.v_menu());
        let v = r.kluc(Kluc::Spat);
        assert!(matches!(v.krok, KrokDoplnkov::KresliMenu) && !r.menu.v_menu());
        // Hľadať v hlavičke je tiež ľavý okraj
        r.kluc(Kluc::Hore);
        assert!(
            matches!(&r.obrazovka, ObrazovkaDoplnkov::Prehlad(p) if p.zameranie() == ZameraniePrehladu::Hlavicka(0))
        );
        assert!(matches!(r.kluc(Kluc::Vlavo).krok, KrokDoplnkov::KresliMenu) && r.menu.v_menu());
        r.kluc(Kluc::Vpravo);
        // zoznam prúdov: bez menu, ◀ nič nezameria
        r.kluc(Kluc::Dole);
        r.kluc(Kluc::Ok);
        assert!(matches!(r.obrazovka, ObrazovkaDoplnkov::Prudy(_)));
        r.kluc(Kluc::Vlavo);
        assert!(!r.menu.v_menu());
        assert!(r.kresli_menu(&vzhlad()).is_none(), "bez menu celé kreslenie");
        let texty = texty_obrazu(&mut r);
        assert!(!texty.iter().any(|t| t.co == serialy), "zoznam prúdov bez menu");
        // Spravovať doplnky z menu → správa s menu; ◀ v zozname = menu; Späť zo správy → prehľad
        r.kluc(Kluc::Spat);
        r.kluc(Kluc::Hore);
        r.kluc(Kluc::Vlavo);
        r.kluc(Kluc::Koniec);
        r.kluc(Kluc::Hore);
        assert_eq!(r.menu.zamerana(), Some(CastDoplnkov::Spravovat));
        let v = r.kluc(Kluc::Ok);
        assert!(matches!(v.krok, KrokDoplnkov::Kresli));
        assert!(matches!(r.obrazovka, ObrazovkaDoplnkov::Sprava(_)) && !r.menu.v_menu());
        assert_eq!(r.menu.aktivna(), CastDoplnkov::Spravovat);
        let texty = texty_obrazu(&mut r);
        assert!(texty.iter().any(|t| t.co == serialy), "správa s menu");
        let pridat = orchidea_tv::texty::text(j, "doplnky.pridat");
        assert!(texty.iter().any(|t| t.co == pridat && t.x >= r.menu.sirka() - 0.5), "zoznam správy za menu");
        let v = r.kluc(Kluc::Vlavo);
        assert!(matches!(v.krok, KrokDoplnkov::KresliMenu) && r.menu.v_menu());
        r.kluc(Kluc::Spat);
        // okno akcií doplnku v strede – bez menu; ◀ v ňom menu nezameria
        r.kluc(Kluc::Ok);
        assert!(!texty_obrazu(&mut r).iter().any(|t| t.co == serialy), "okno správy bez menu");
        r.kluc(Kluc::Vlavo);
        assert!(!r.menu.v_menu());
        r.kluc(Kluc::Spat);
        r.kluc(Kluc::Spat);
        assert!(matches!(r.obrazovka, ObrazovkaDoplnkov::Prehlad(_)));
        assert_eq!(r.menu.aktivna(), CastDoplnkov::Domov);
        // Domov na ovládači aj v menu – Domov KLÍČA ako doteraz
        r.kluc(Kluc::Vlavo);
        r.kluc(Kluc::Hore);
        assert!(matches!(r.kluc(Kluc::Domov).krok, KrokDoplnkov::Zavriet));
    }

    /// Filmy a Seriály: prehľad len s katalógmi toho typu – riadky prehľadu ↔ riadky vlákna (katalógy, plagáty,
    /// prúdy), strany z pamäte bez siete; Späť a Domov späť na všetky katalógy, z nich Domov KLÍČA. Hľadať z menu.
    #[test]
    fn h53_filmy_serialy_a_hladat() {
        let mut r = relacia_s_menu(stupnica(), 1.0, true);
        // menu: Domov, Hľadať, Filmy, Seriály, Spravovať doplnky, prepínač
        r.kluc(Kluc::Vlavo);
        r.kluc(Kluc::Dole);
        r.kluc(Kluc::Dole);
        assert_eq!(r.menu.zamerana(), Some(CastDoplnkov::Filmy));
        let v = r.kluc(Kluc::Ok);
        assert!(matches!(v.krok, KrokDoplnkov::Kresli) && !r.menu.v_menu());
        assert_eq!(r.menu.aktivna(), CastDoplnkov::Filmy);
        assert_eq!(r.mapa, [0, 2], "len filmy");
        assert!(katalogy_v_prikazoch(&v).is_empty(), "strany z pamäte – bez siete: {:?}", v.prikazy);
        assert!(
            v.zaznam.iter().any(|z| z == "Doplnky: prehľad – Filmy (2 z 3 katalógov, z pamäte 2)"),
            "{:?}",
            v.zaznam
        );
        // druhý riadok prehľadu = riadok vlákna 2: prúdy titulu z neho s menom
        r.kluc(Kluc::Dole);
        let v = r.kluc(Kluc::Ok);
        assert!(
            matches!(&v.prikazy[..], [PrikazVlakna::Prudy { vysledky: false, riadok: 2, id, .. }] if id == "r2-0"),
            "{:?}",
            v.prikazy
        );
        assert_eq!(r.nadpis, "Titul 2.0");
        // plagát riadku vlákna 2 ide do prehľadu (pod prúdmi), riadku 1 (seriály) nie
        let plagat = |riadok: usize, id: &str| SpravaVlakna::Plagat {
            verzia: 1,
            vysledky: false,
            riadok,
            id: id.into(),
            plagat: Plagat { body: vec![0; 4], w: 2, h: 2 },
        };
        r.sprava(plagat(2, "r2-0"));
        r.sprava(plagat(1, "r1-0"));
        assert_eq!(r.pod.as_ref().unwrap().pocet_plagatov(), 1);
        r.kluc(Kluc::Spat);
        // ďalšia strana seriálov (riadok vlákna 1) sa len zapamätá; ďalšia strana filmu ide do prehľadu
        let dalsia = |riadok: usize| SpravaVlakna::Polozky {
            verzia: 1,
            ziadost: ZiadostRiadku { riadok, zaner: None, od: 12 },
            polozky: karty_riadku(riadok + 10, 3),
            koniec: true,
        };
        assert!(matches!(r.sprava(dalsia(1)).krok, KrokDoplnkov::Nic));
        assert_eq!(r.strany[&1].0.len(), 15);
        // Späť z Filmov → všetky katalógy (z pamäte), znova Späť → koniec
        let v = r.kluc(Kluc::Spat);
        assert_eq!(r.mapa, [0, 1, 2]);
        assert_eq!(r.menu.aktivna(), CastDoplnkov::Domov);
        assert!(katalogy_v_prikazoch(&v).is_empty(), "{:?}", v.prikazy);
        // Seriály: riadok prehľadu 0 = riadok vlákna 1 (aj s ďalšou stranou z pamäte)
        r.kluc(Kluc::Vlavo);
        for _ in 0..3 {
            r.kluc(Kluc::Dole);
        }
        assert_eq!(r.menu.zamerana(), Some(CastDoplnkov::Serialy));
        r.kluc(Kluc::Ok);
        assert_eq!(r.mapa, [1]);
        for _ in 0..14 {
            r.kluc(Kluc::Vpravo);
        }
        assert!(matches!(&r.obrazovka, ObrazovkaDoplnkov::Prehlad(p)
            if p.zameranie() == ZameraniePrehladu::Karta(0, Some("r11-2".into()))));
        // chyba riadku filmu sa do prehľadu seriálov nedostane
        let v = r.sprava(SpravaVlakna::ChybaRiadku {
            verzia: 1,
            ziadost: ZiadostRiadku { riadok: 0, zaner: None, od: 0 },
        });
        assert!(matches!(v.krok, KrokDoplnkov::Nic));
        // Hľadať z menu → pole hľadania (aktívne Hľadať), text → príkaz vláknu
        r.kluc(Kluc::Zaciatok);
        r.kluc(Kluc::Vlavo);
        assert!(r.menu.v_menu());
        r.kluc(Kluc::Zaciatok);
        r.kluc(Kluc::Dole);
        assert_eq!(r.menu.zamerana(), Some(CastDoplnkov::Hladat));
        r.kluc(Kluc::Ok);
        assert!(r.pise_text() && !r.menu.v_menu());
        assert_eq!(r.menu.aktivna(), CastDoplnkov::Hladat);
        assert!(r.kresli_menu(&vzhlad()).is_none(), "pri písaní bez menu");
        for z in "mat".chars() {
            r.kluc(Kluc::Znak(z));
        }
        let v = r.kluc(Kluc::Ok);
        assert_eq!(v.prikazy, vec![PrikazVlakna::Hladaj { verzia: 1, text: "mat".into() }]);
        // výsledky: karta výsledkov sa neprečísluje
        let riadok = RiadokKatalogu { nazov: "Top · D".into(), ..Default::default() };
        r.sprava(SpravaVlakna::Vysledky { verzia: 1, riadky: vec![(riadok, karty(2))] });
        let v = r.kluc(Kluc::Ok);
        assert!(
            matches!(&v.prikazy[..], [PrikazVlakna::Prudy { vysledky: true, riadok: 0, .. }]),
            "{:?}",
            v.prikazy
        );
        r.kluc(Kluc::Spat);
        // Domov z menu pri výsledkoch → všetky katalógy; na nich Domov z menu → Domov KLÍČA
        r.kluc(Kluc::Vlavo);
        r.kluc(Kluc::Zaciatok);
        let v = r.kluc(Kluc::Ok);
        assert!(matches!(v.krok, KrokDoplnkov::Kresli));
        assert_eq!((r.mapa.as_slice(), r.menu.aktivna()), (&[0, 1, 2][..], CastDoplnkov::Domov));
        r.kluc(Kluc::Vlavo);
        r.kluc(Kluc::Zaciatok);
        let v = r.kluc(Kluc::Ok);
        assert!(matches!(v.krok, KrokDoplnkov::Zavriet), "{:?}", v.krok);
    }

    /// Nový zoznam od vlákna (iná verzia) zahodí strany v pamäti – prehľad sa pýta riadky znova.
    #[test]
    fn h53_nova_verzia_bez_starych_stran() {
        let mut r = relacia_s_menu(stupnica(), 1.0, true);
        assert_eq!(r.strany.len(), 3);
        r.kluc(Kluc::Vlavo);
        r.kluc(Kluc::Koniec);
        r.kluc(Kluc::Hore);
        r.kluc(Kluc::Ok);
        assert!(matches!(r.obrazovka, ObrazovkaDoplnkov::Sprava(_)));
        r.sprava(zoznam(2, 1, 3, true));
        assert!(r.strany.is_empty());
        let v = r.kluc(Kluc::Spat);
        assert!(!katalogy_v_prikazoch(&v).is_empty(), "{:?}", v.prikazy);
        assert!(v.prikazy.iter().all(|p| !matches!(p, PrikazVlakna::Katalog { verzia: 1, .. })));
    }

    /// Prepínač ikony / názvy (posledná položka menu): menu zmení šírku, obsah sa posunie, celé prekreslenie
    /// a voľba vláknu na uloženie; vlákno ju zapíše oddeleným zápisom (v skúške náhrada bez karty).
    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "dočasný priečinok")]
    fn h53_prepinac_sirka_a_ulozenie() {
        let mut r = relacia_s_menu(stupnica(), 1.0, true);
        let s_nazvami = r.menu.sirka();
        r.kluc(Kluc::Vlavo);
        let v = r.kluc(Kluc::Koniec);
        assert!(matches!(v.krok, KrokDoplnkov::KresliMenu) && r.menu.zamerana().is_none(), "prepínač");
        let v = r.kluc(Kluc::Ok);
        assert_eq!(v.prikazy.first(), Some(&PrikazVlakna::LaveMenu(false)), "{:?}", v.prikazy);
        assert!(matches!(v.krok, KrokDoplnkov::Kresli));
        assert!(r.menu.v_menu() && !r.menu.rozbalene());
        let ikony = r.menu.sirka();
        assert!(ikony + 40.0 < s_nazvami, "{ikony} < {s_nazvami}");
        let texty = texty_obrazu(&mut r);
        let obsah: Vec<_> = texty.iter().filter(|t| t.co.starts_with("Titul")).collect();
        assert!(obsah.iter().all(|t| t.x >= ikony - 0.5));
        assert!(obsah.iter().any(|t| t.x < s_nazvami - 0.5), "obsah sa posunul doľava");
        // pri len ikonách bublina s menom zameranej položky – v páse menu
        let (pas, _, _) = r.kresli_menu(&vzhlad()).unwrap();
        assert!(pas.sirka < 1920 / 2, "{}", pas.sirka);
        let v = r.kluc(Kluc::Ok);
        assert_eq!(v.prikazy.first(), Some(&PrikazVlakna::LaveMenu(true)));
        assert_eq!(r.menu.sirka(), s_nazvami);
        // zápis vo vlákne: náhrada karty dostane voľbu; chyba zápisu do záznamu
        let p = priecinok("menu");
        let zapisane = Arc::new(Mutex::new(Vec::new()));
        let z2 = Arc::clone(&zapisane);
        let (tx, rx) = std::sync::mpsc::channel();
        let t = spusti_vlakno_s_menu(
            Box::new(crate::doplnky::SuborDoplnkov::nove(p.clone())),
            Box::new(|_| Err(crate::doplnky::BEZ_CASU)),
            Box::new(move |m| {
                let _ = tx.send(m);
            }),
            Box::new(move |b| {
                z2.lock().unwrap().push(b);
                if b { Err(std::io::Error::other("karta")) } else { Ok(()) }
            }),
        )
        .unwrap();
        t.send(PrikazVlakna::LaveMenu(false)).unwrap();
        let (_, z) = po(&rx, |m| matches!(m, SpravaVlakna::Zaznam(_)));
        assert_eq!(z, ["doplnky: ľavé menu – len ikony"]);
        t.send(PrikazVlakna::LaveMenu(true)).unwrap();
        let (_, z) = po(&rx, |m| matches!(m, SpravaVlakna::Zaznam(_)));
        assert_eq!(z, ["doplnky: ľavé menu – ikony s názvami (na kartu sa neuložilo)"]);
        assert_eq!(*zapisane.lock().unwrap(), [false, true]);
        assert!(!p.0.exists(), "zbierka sa nezapisovala");
    }

    /// Pás menu z pamäte (podklad) je bod po bode rovnaký ako celé kreslenie – 720p, 1080p, 4K, všetky 4 veľkosti
    /// písma, ikony aj názvy (pri málo miesta menu s názvami nad obsahom – celá obrazovka); prehľad aj správa.
    #[test]
    fn h53_pas_menu_ako_cele_kreslenie() {
        use orchidea_vzhlad::miery::{MeraniaObrazovky, VelkostPisma};
        let v = vzhlad();
        for (rezim, mierka) in [("720p", 2.0 / 3.0), ("1080p", 1.0), ("4K", 2.0)] {
            for vp in VelkostPisma::VSETKY {
                let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
                for rozbalene in [true, false] {
                    let meno = format!("{rezim} {vp:?} názvy {rozbalene}");
                    let mut r = relacia_s_menu(st, mierka, rozbalene);
                    // správa len pri 1080p (prehľad pri všetkých)
                    let obrazovky: &[bool] = if mierka == 1.0 { &[false, true] } else { &[false] };
                    for &sprava in obrazovky {
                        if sprava {
                            r.kluc(Kluc::Vlavo);
                            r.kluc(Kluc::Koniec);
                            r.kluc(Kluc::Hore);
                            r.kluc(Kluc::Ok);
                            assert!(matches!(r.obrazovka, ObrazovkaDoplnkov::Sprava(_)), "{meno}");
                        }
                        let k = r.kresli(&v).unwrap();
                        let (sirka, vyska) = (k.p.sirka, k.p.vyska);
                        let ocakavane =
                            ((1920.0 * mierka).round() as usize, (1080.0 * mierka).round() as usize);
                        assert_eq!((sirka, vyska), ocakavane, "{meno}");
                        // obraz na TV ako v hostiteľovi: pás menu, ak ho relácia dá, inak celá obrazovka
                        let mut tv = k.p.body;
                        let na_tv = |r: &mut RelaciaDoplnkov, tv: &mut Vec<u32>| match (
                            r.menu.oblast().w < 1920.0,
                            r.kresli_menu(&v),
                        ) {
                            (uzky, Some((pas, x0, y0))) => {
                                if uzky {
                                    assert!(pas.sirka < sirka, "{meno}: pás {} z {sirka}", pas.sirka);
                                }
                                for y in 0..pas.vyska {
                                    let z = (y0 + y) * sirka + x0;
                                    tv[z..z + pas.sirka]
                                        .copy_from_slice(&pas.body[y * pas.sirka..(y + 1) * pas.sirka]);
                                }
                                true
                            }
                            (_, None) => {
                                *tv = r.kresli(&v).unwrap().p.body;
                                false
                            }
                        };
                        // do menu, ▼ ▲ (prehľad: Domov ↔ Hľadať, správa: Spravovať ↔ prepínač), späť do obsahu –
                        // po každom kroku porovnanie s celým kreslením
                        let klucy = [Kluc::Vlavo, Kluc::Dole, Kluc::Hore, Kluc::Vpravo];
                        for kl in klucy {
                            let krok = r.kluc(kl).krok;
                            assert!(matches!(krok, KrokDoplnkov::KresliMenu), "{meno} {kl:?}: {krok:?}");
                            let pas = na_tv(&mut r, &mut tv);
                            assert!(
                                pas || kl == Kluc::Vlavo,
                                "{meno} {kl:?}: celé kreslenie len pri zameraní"
                            );
                            let cele = r.kresli(&v).unwrap().p.body;
                            let rozdiel = tv.iter().zip(cele.iter()).filter(|(a, b)| a != b).count();
                            assert_eq!(rozdiel, 0, "{meno} {kl:?}: {rozdiel} bodov iných ako celé kreslenie");
                        }
                        // ten istý pohyb bez celého kreslenia medzi krokmi (ako na TV) – porovnanie na konci
                        tv = r.kresli(&v).unwrap().p.body;
                        for kl in klucy {
                            r.kluc(kl);
                            na_tv(&mut r, &mut tv);
                        }
                        let cele = r.kresli(&v).unwrap().p.body;
                        let rozdiel = tv.iter().zip(cele.iter()).filter(|(a, b)| a != b).count();
                        assert_eq!(rozdiel, 0, "{meno}: bez celého kreslenia {rozdiel} bodov iných");
                    }
                }
            }
        }
    }

    fn vzhlad() -> orchidea_tv::kreslenie::Vzhlad<'static> {
        orchidea_tv::kreslenie::Vzhlad {
            tema: orchidea_vzhlad::tema::TEMY[0],
            pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
            jazyk: Jazyk::default(),
        }
    }
}
