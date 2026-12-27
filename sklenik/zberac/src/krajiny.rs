//! **H217 (11. 12. 2026) – krajina pôvodu titulov: strana zberača** (protokol a pamäť v
//! [`sklenik_korene::krajiny`]). Súhlas vlastníka 11. 12. 09:13 a 09:15: Wikidata áno, TMDB s jeho kľúčom pre tituly,
//! ktoré Wikidata nemá; von smú ísť **len čísla titulov** (IMDb, TMDB) a **len zo servera zberača** (krabička č. 7 –
//! vlastné HTTPS ako pri sťahovaní vydaní, [`crate::stahovanie`]). Zberač na PC (Windows) von nič neposiela.
//!
//! - **Krabička → zberač** (`ziadost=krajiny`, [`odpoved_krabicke`]): zberač, ktorý krabičkám práve odpovedá
//!   (server, alebo PC, keď server nebeží), odpovie z pamäte `MERANIA\_krajiny\KRAJINY.TXT`; čo nevie, dá server do
//!   fronty hľadania a odpovie „?“ (krabička sa opýta neskôr).
//! - **Pamäť len pridávaním riadkov** (`imdb|tmdb-druh|kody|dátum|zdroj`) – píše **len server**; PC ju dostane
//!   synchronizáciou (súbor len rastie) a z nej odpovedá, keď server nebeží. Nič sa nemaže ani neprepisuje.
//! - **Hľadanie** ([`Hladanie::krok`], vlákno [`spusti`] len na serveri): 1. Wikidata podľa IMDb (P345), 2. Wikidata
//!   podľa TMDB (film P4947, seriál P4983), 3. API TMDB v3 (len s tokenom vlastníka). Krajina pôvodu P495 → kód
//!   ISO 3166-1 alpha-2 (P297), pri bývalých štátoch prvé dve písmená ISO 3166-3 (P773 – `CSHH` → `CS`).
//!   Wikidata: najviac [`DAVKA`] čísel v `VALUES`, najviac 1 dotaz za [`TEMPO_WIKIDATA`]; TMDB: 1 titul,
//!   najviac 1 dotaz za [`TEMPO_TMDB`]; jedno spojenie naraz (jedno vlákno, `Connection: close`). Pri 429 a 5xx
//!   počká podľa `Retry-After`. Nenájdené sa zapíše a hľadá znova najskôr o 30 dní.
//! - **Chladný systém:** hľadá len v pokoji – ani jedna krabička neposlala meranie ani riadok prehrávania
//!   (`FILM_…`) za posledné [`POKOJ`] a procesor servera nie je teplý ([`TEPLO_MC`]).
//! - **Nastavenie** ([`Nastavenie`], súbor [`SUBOR_NASTAVENIA`]): vlastník ho napíše na PC do priečinka
//!   nastavenia **`%APPDATA%\ORCHIDEA\`** – mimo priečinka meraní (`tmdb_token=` – API Read Access Token, `krajiny_wikidata=ano|nie`). PC ho pri
//!   synchronizácii pošle serveru šifrovaným kanálom zberača (kľúč domácnosti) – len pri inom odtlačku. Server ho
//!   drží v pamäti a v priečinku nastavenia (`/run/orchidea-zberac/`, v pamäti RAM – nesynchronizuje sa). Bez
//!   `tmdb_token` server skúsi token na čítanie z poľa **Kľúč TMDB** v okne zberača (H64), ak má tvar tokenu.
//! - **Token nikdy do denníka, chýb ani adresy** – ide len v poli `Authorization: Bearer`; `Debug` bez neho.

use std::collections::BTreeMap;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use orchidea_media::json::Json;
use sklenik_korene::krajiny::{self as kk, Druh, Pamat, Titul, Vysledok, Zaznam};
use sklenik_korene::sledovanie::Tajne;

/// Súbor nastavenia krajín (na PC v priečinku nastavenia `%APPDATA%\ORCHIDEA\`, na serveri v priečinku nastavenia).
pub const SUBOR_NASTAVENIA: &str = "KLUCE-ZBERACA.TXT";
/// PC → server: odtlačok nastavenia, ktoré server má (odpoveď `ok odtlacok=<hex>` alebo `ok odtlacok=-`).
pub const ZIADOST_ODTLACOK: &str = "krajiny-nastavenie-odtlacok";
/// PC → server: nové nastavenie (obsah = text [`Nastavenie::do_textu`]).
pub const ZIADOST_NASTAV: &str = "krajiny-nastavenie";
/// Koncový bod Wikidata Query Service (SPARQL, GET, JSON).
pub const WIKIDATA: &str = "https://query.wikidata.org/sparql";
/// API TMDB v3.
pub const TMDB: &str = "https://api.themoviedb.org/3";
/// Najviac čísel v jednom dotaze Wikidata (`VALUES`).
pub const DAVKA: usize = 50;
/// Najviac 1 dotaz do Wikidata za tento čas.
pub const TEMPO_WIKIDATA: Duration = Duration::from_secs(5);
/// Najviac 1 dotaz do TMDB za tento čas.
pub const TEMPO_TMDB: Duration = Duration::from_secs(2);
/// Pokoj: toľko od posledného merania či riadku prehrávania krabičky.
pub const POKOJ: Duration = Duration::from_secs(120);
/// Teplý server: teplota procesora (tisíciny °C) – nad ňou sa nehľadá.
pub const TEPLO_MC: i64 = 70_000;
/// Najviac titulov vo fronte hľadania.
pub const NAJVIAC_VO_FRONTE: usize = 20_000;
/// Najväčšia odpoveď Wikidata či TMDB.
const NAJVIAC_ODPOVED: usize = 2 << 20;
/// Najdlhšie čakanie podľa `Retry-After`.
const NAJDLHSIE_CAKANIE: Duration = Duration::from_secs(3600);

// ------------------------------------------------------------------------------------------------ nastavenie

/// Nastavenie hľadania krajín. `Debug` bez tokenu.
#[derive(Clone, PartialEq, Eq)]
pub struct Nastavenie {
    /// `krajiny_wikidata=ano|nie` (predvolene áno)
    pub wikidata: bool,
    /// `tmdb_token=` – API Read Access Token (v4, ide v poli `Authorization: Bearer`)
    pub tmdb: Option<Tajne>,
    /// **H484:** `pozadia_gb=` – limit priečinka pozadí šetriča `_setric-pozadia` (GB; nič = 10)
    pub pozadia_gb: Option<u32>,
}

impl Default for Nastavenie {
    fn default() -> Self {
        Nastavenie { wikidata: true, tmdb: None, pozadia_gb: None }
    }
}

impl std::fmt::Debug for Nastavenie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.popis())
    }
}

impl Nastavenie {
    /// Text súboru: riadky `kľúč=hodnota`, `#` = poznámka. Neznáme riadky sa vynechajú; token bez tvaru tokenu na
    /// čítanie (v4) sa nepoužije – druhá hodnota je upozornenie (pevný text, bez tokenu).
    pub fn z_textu(t: &str) -> (Nastavenie, Vec<&'static str>) {
        let mut n = Nastavenie::default();
        let mut upozornenia = Vec::new();
        for r in t.lines().map(str::trim).filter(|r| !r.starts_with('#')) {
            let Some((k, v)) = r.split_once('=') else { continue };
            match (k.trim(), v.trim()) {
                ("krajiny_wikidata", "ano" | "áno") => n.wikidata = true,
                ("krajiny_wikidata", "nie") => n.wikidata = false,
                ("krajiny_wikidata", _) => upozornenia.push("krajiny_wikidata má byť ano alebo nie"),
                ("pozadia_gb", v) => match v.parse::<u32>() {
                    Ok(g) if (1..=2000).contains(&g) => n.pozadia_gb = Some(g),
                    _ => upozornenia.push("pozadia_gb má byť celé číslo 1 až 2000 (GB)"),
                },
                ("tmdb_token", "") => n.tmdb = None,
                ("tmdb_token", v) => match token(v) {
                    Some(x) => n.tmdb = Some(x),
                    None => upozornenia.push(
                        "tmdb_token nemá tvar tokenu na čítanie TMDB (API Read Access Token – dlhý text s dvoma bodkami)",
                    ),
                },
                _ => {}
            }
        }
        (n, upozornenia)
    }

    /// Text na prenos a uloženie (rovnaké nastavenie = rovnaký text).
    pub fn do_textu(&self) -> String {
        let mut t = format!(
            "# ORCHIDEA – krajina pôvodu titulov (H217): nastavenie servera zberača\n\
             krajiny_wikidata={}\ntmdb_token={}\n",
            if self.wikidata { "ano" } else { "nie" },
            self.tmdb.as_ref().map_or("", |t| t.odhal())
        );
        // H484: len keď je – staršie nastavenie má ten istý text a odtlačok ako pred H484
        if let Some(g) = self.pozadia_gb {
            t += &format!("pozadia_gb={g}\n");
        }
        t
    }

    /// Odtlačok textu (BLAKE3, šestnástkovo) – PC a server porovnávajú len odtlačky.
    pub fn odtlacok(&self) -> String {
        sklenik_korene::aktualizacia::odtlacok(self.do_textu().as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// Riadok do denníka bez tokenu: „Wikidata áno, TMDB áno“.
    pub fn popis(&self) -> String {
        let a = |b: bool| if b { "áno" } else { "nie" };
        format!("Wikidata {}, TMDB {}", a(self.wikidata), a(self.tmdb.is_some()))
    }
}

/// Token na čítanie TMDB (v4, JWT: dve bodky, písmená, číslice, `-`, `_`) → [`Tajne`]; iný tvar → `None`.
fn token(v: &str) -> Option<Tajne> {
    let v = v.trim();
    (sklenik_korene::sledovanie::je_token_tmdb(v)
        && v.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_')))
    .then(|| sklenik_korene::sledovanie::over_kluc_tmdb(v).ok())
    .flatten()
}

/// Súbor nastavenia na PC: priečinok nastavenia ORCHIDEA (`%APPDATA%\ORCHIDEA\`, vedľa `zberac.txt` a kľúča
/// domácnosti) – **nie vedľa programu**: `orchidea-zberac.exe` leží v koreni priečinka meraní a tokeny tam podľa
/// H182 nepatria (nález H220 N2).
pub fn subor_pc() -> Option<PathBuf> {
    sklenik_korene::zber::priecinok_nastavenia().map(|p| p.join(SUBOR_NASTAVENIA))
}

/// Súbor nastavenia na serveri: priečinok nastavenia (`/run/orchidea-zberac/` – v pamäti RAM).
pub fn subor_servera() -> Option<PathBuf> {
    sklenik_korene::zber::priecinok_nastavenia().map(|p| p.join(SUBOR_NASTAVENIA))
}

/// Nastavenie zo súboru; súbor nie je → `None`. Upozornenia (pevné texty) ako pri [`Nastavenie::z_textu`].
pub fn nacitaj(p: &Path) -> Option<(Nastavenie, Vec<&'static str>)> {
    let mut t = String::new();
    std::fs::File::open(p).ok()?.take(64 << 10).read_to_string(&mut t).ok()?;
    Some(Nastavenie::z_textu(&t))
}

/// Uloží nastavenie na serveri: nový súbor vedľa (Linux 0600), `fsync`, premenovanie.
fn uloz(p: &Path, n: &Nastavenie) -> std::io::Result<()> {
    if let Some(d) = p.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(d)?;
    }
    let novy = p.with_extension("novy");
    let _ = std::fs::remove_file(&novy);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let r = o.open(&novy).and_then(|mut f| {
        f.write_all(n.do_textu().as_bytes())?;
        f.sync_all()
    });
    if let Err(e) = r.and_then(|_| std::fs::rename(&novy, p)) {
        let _ = std::fs::remove_file(&novy);
        return Err(e);
    }
    Ok(())
}

// --------------------------------------------------------------------------------------- pamäť a fronta

/// Fáza hľadania titulu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Faza {
    /// Wikidata podľa IMDb
    Imdb,
    /// Wikidata podľa TMDB
    TmdbWikidata,
    /// API TMDB
    TmdbApi,
}

/// Počty odpovede krabičke (do denníka len čísla).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pocty {
    pub titulov: usize,
    pub s_kodmi: usize,
    pub nenajdenych: usize,
    pub nezistenych: usize,
    /// **H428:** počty jazykov (len pri žiadosti s jazykmi)
    pub jazyky: Option<crate::jazyky::PoctyJazykov>,
}

impl Pocty {
    pub fn popis(&self) -> String {
        let mut t = format!(
            "titulov {}, s krajinou {}, nenájdených {}, zatiaľ nezistených {}",
            self.titulov, self.s_kodmi, self.nenajdenych, self.nezistenych
        );
        if let Some(j) = self.jazyky {
            t += &format!(
                "; jazyk originálu: s jazykom {}, nenájdených {}, zatiaľ nezistených {}",
                j.s_jazykom, j.nenajdenych, j.nezistenych
            );
        }
        t
    }
}

/// Pamäť krajín zberača (súbor v `koren/_krajiny/`) a fronta hľadania.
#[derive(Debug)]
pub struct Krajiny {
    koren: PathBuf,
    pamat: Pamat,
    /// koľko bajtov súboru je v pamäti (súbor len rastie – PC ho dopĺňa synchronizácia)
    precitane: u64,
    fronta: BTreeMap<Titul, Faza>,
}

impl Krajiny {
    pub fn novy(koren: &Path) -> Krajiny {
        let mut k = Krajiny {
            koren: koren.to_path_buf(),
            pamat: Pamat::default(),
            precitane: 0,
            fronta: BTreeMap::new(),
        };
        k.obnov();
        k
    }

    fn subor(&self) -> PathBuf {
        self.koren.join(kk::PRIECINOK).join(kk::SUBOR)
    }

    /// Dočíta riadky pridané do súboru (synchronizácia na PC); kratší súbor (nová karta) → celý znova.
    pub fn obnov(&mut self) {
        let Ok(mut f) = std::fs::File::open(self.subor()) else { return };
        let Ok(dlzka) = f.metadata().map(|m| m.len()) else { return };
        if dlzka < self.precitane {
            self.pamat = Pamat::default();
            self.precitane = 0;
        }
        if dlzka == self.precitane || f.seek(std::io::SeekFrom::Start(self.precitane)).is_err() {
            return;
        }
        let mut d = Vec::new();
        if f.take(dlzka - self.precitane).read_to_end(&mut d).is_err() {
            return;
        }
        // len celé riadky (posledný bez konca riadku sa dočíta nabudúce)
        let Some(koniec) = d.iter().rposition(|&b| b == b'\n') else { return };
        for z in String::from_utf8_lossy(&d[..=koniec]).lines().filter_map(Zaznam::z_riadku) {
            self.pamat.pridaj(z);
        }
        self.precitane += koniec as u64 + 1;
    }

    /// **Odpoveď krabičke:** kódy z pamäte; čo pamäť nevie (alebo nenájdené pred 30 dňami) → pri `hladat` do fronty
    /// a „?“, inak „?“ tiež (server to možno vie – krabička sa opýta znova neskôr).
    pub fn odpovedz(&mut self, tituly: &[Titul], dnes: u32, hladat: bool) -> (Vec<(Titul, Vysledok)>, Pocty) {
        self.obnov();
        let mut p = Pocty { titulov: tituly.len(), ..Pocty::default() };
        let mut v = Vec::with_capacity(tituly.len());
        for t in tituly {
            let r = match self.pamat.vysledok(t, dnes) {
                Some(r) => r,
                None => {
                    if hladat && self.fronta.len() < NAJVIAC_VO_FRONTE {
                        let f = if t.imdb.is_some() { Faza::Imdb } else { Faza::TmdbWikidata };
                        self.fronta.entry(t.clone()).or_insert(f);
                    }
                    Vysledok::Nezistene
                }
            };
            match &r {
                Vysledok::Kody(_) => p.s_kodmi += 1,
                Vysledok::Nenajdene => p.nenajdenych += 1,
                Vysledok::Nezistene => p.nezistenych += 1,
            }
            v.push((t.clone(), r));
        }
        (v, p)
    }

    /// Titulov vo fronte hľadania.
    #[cfg(test)]
    pub fn vo_fronte(&self) -> usize {
        self.fronta.len()
    }

    /// Pridá záznamy na koniec súboru (CRLF, `fsync`) a do pamäte. Nič iné v súbore sa nemení.
    pub fn zapis(&mut self, z: &[Zaznam]) -> std::io::Result<()> {
        if z.is_empty() {
            return Ok(());
        }
        self.obnov();
        let d = self.koren.join(kk::PRIECINOK);
        std::fs::create_dir_all(&d)?;
        let mut t = String::new();
        for x in z {
            t += &x.riadok();
            t += "\r\n";
        }
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(self.subor())?;
        f.write_all(t.as_bytes())?;
        f.sync_all()?;
        let dlzka = f.metadata()?.len();
        for x in z {
            self.pamat.pridaj(x.clone());
        }
        // súbor mal len naše riadky navyše → dočítané
        if dlzka == self.precitane + t.len() as u64 {
            self.precitane = dlzka;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------- hľadanie

/// Odpoveď siete (stav, `Retry-After`, telo pri 200).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OdpovedSiete {
    pub stav: u16,
    pub retry_after: Option<String>,
    pub telo: Vec<u8>,
}

/// Sieť pre hľadanie – vlastné HTTPS ([`Https`]) alebo skúšobná v skúškach (bez siete).
pub trait Siet {
    /// GET `adresa` s poliami `polia`. Chyba = pevný text bez adresy a polí.
    fn ziadaj(&mut self, adresa: &str, polia: &[(&str, &str)]) -> Result<OdpovedSiete, String>;
}

/// Vlastné HTTPS zberača (`orchidea_siet`, overenie servera zoznamom autorít Mozilla – ako sťahovanie vydaní).
#[derive(Default)]
pub struct Https(Option<orchidea_siet::x509::Overenie>);

impl Siet for Https {
    fn ziadaj(&mut self, adresa: &str, polia: &[(&str, &str)]) -> Result<OdpovedSiete, String> {
        use orchidea_siet::http::Chyba;
        let o = self.0.get_or_insert_with(crate::stahovanie::overenie);
        let mut odp = orchidea_siet::http::stiahni_s(
            adresa,
            polia,
            &mut crate::stahovanie::preloz,
            crate::stahovanie::nastavenie(o, 2),
        )
        .map_err(|e| match e {
            Chyba::Tls(_) | Chyba::Zabezpecene(_) => "šifrované spojenie (TLS) zlyhalo".to_string(),
            Chyba::Preklad(_) => "preklad mena servera zlyhal".to_string(),
            Chyba::Spojenie(e) => format!("spojenie ({:?})", e.kind()),
            _ => "odpoveď HTTP sa nedá prečítať".to_string(),
        })?;
        let stav = odp.hlavicka.stav;
        let retry_after = odp.hlavicka.pole("retry-after").map(str::to_string);
        let telo = if stav == 200 {
            odp.telo.cele(NAJVIAC_ODPOVED).map_err(|e| format!("telo odpovede ({:?})", e.kind()))?
        } else {
            Vec::new()
        };
        Ok(OdpovedSiete { stav, retry_after, telo })
    }
}

/// Hlavička `User-Agent` podľa pravidiel Wikimedia (meno, verzia, odkaz na repozitár; bez e-mailu a mien).
pub fn user_agent() -> String {
    format!(
        "ORCHIDEA-zberac/{} (https://github.com/tarzanislav/orchidea)",
        crate::aktualizacia::vlastna_verzia()
    )
}

/// Kódovanie hodnoty do adresy (RFC 3986 2.1 – okrem nevyhradených znakov všetko `%XX`).
pub fn do_adresy(t: &str) -> String {
    let mut s = String::with_capacity(t.len() * 2);
    for b in t.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            s.push(b as char);
        } else {
            s += &format!("%{b:02X}");
        }
    }
    s
}

/// Vlastnosť Wikidata s číslom titulu: IMDb P345, TMDB film P4947, TMDB seriál P4983.
pub fn vlastnost(faza: Faza, druh: Druh) -> &'static str {
    match (faza, druh) {
        (Faza::Imdb, _) => "P345",
        (_, Druh::Film) => "P4947",
        (_, Druh::Serial) => "P4983",
    }
}

/// **Dotaz SPARQL:** tituly s číslom `id` vo vlastnosti `vlastnost` → krajina pôvodu (P495) → kód ISO 3166-1
/// alpha-2 (P297), pri bývalom štáte prvé dve písmená kódu ISO 3166-3 (P773).
pub fn dotaz(vlastnost: &str, cisla: &[String]) -> String {
    let hodnoty: Vec<String> = cisla
        .iter()
        .filter(|c| c.bytes().all(|b| b.is_ascii_alphanumeric()))
        .map(|c| format!("\"{c}\""))
        .collect();
    format!(
        "SELECT ?id ?kod WHERE {{ VALUES ?id {{ {} }} ?titul wdt:{vlastnost} ?id ; wdt:P495 ?krajina . \
         {{ ?krajina wdt:P297 ?kod }} UNION {{ ?krajina wdt:P773 ?k3 . BIND(SUBSTR(?k3, 1, 2) AS ?kod) }} }}",
        hodnoty.join(" ")
    )
}

/// Adresa dotazu Wikidata (GET, výsledok JSON).
pub fn adresa_wikidata(vlastnost: &str, cisla: &[String]) -> String {
    format!("{WIKIDATA}?query={}&format=json", do_adresy(&dotaz(vlastnost, cisla)))
}

/// **Rozbor odpovede SPARQL JSON** (`results.bindings[].id.value`, `…kod.value`) → číslo titulu → kódy (platné,
/// bez opakovania, najviac 12). Telo, ktoré nie je JSON výsledkov SPARQL → chyba.
pub fn rozober_sparql(telo: &[u8]) -> Result<BTreeMap<String, Vec<String>>, String> {
    let j = orchidea_media::json::rozober(telo).map_err(|_| "odpoveď Wikidata nie je JSON".to_string())?;
    let b = j
        .kluc("results")
        .and_then(|r| r.kluc("bindings"))
        .ok_or_else(|| "odpoveď Wikidata bez results.bindings".to_string())?;
    let hodnota = |x: &Json, k: &str| x.kluc(k).and_then(|v| v.kluc("value")).and_then(Json::neprazdny_text);
    let mut v: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for x in b.prvky() {
        let (Some(id), Some(kod)) = (hodnota(x, "id"), hodnota(x, "kod")) else { continue };
        let kod = kod.trim().to_ascii_uppercase();
        if !kk::platny_kod(&kod) {
            continue;
        }
        let e = v.entry(id.trim().to_string()).or_default();
        if !e.contains(&kod) && e.len() < kk::NAJVIAC_KODOV {
            e.push(kod);
        }
    }
    Ok(v)
}

/// Adresa API TMDB v3 pre titul (bez kľúča – token ide v poli `Authorization`).
pub fn adresa_tmdb(druh: Druh, id: u64) -> String {
    match druh {
        Druh::Film => format!("{TMDB}/movie/{id}"),
        Druh::Serial => format!("{TMDB}/tv/{id}"),
    }
}

/// **Rozbor odpovede API TMDB:** `origin_country` (pole kódov); film bez neho → `production_countries[].iso_3166_1`.
pub fn rozober_tmdb(telo: &[u8], druh: Druh) -> Result<Vec<String>, String> {
    let j = orchidea_media::json::rozober(telo).map_err(|_| "odpoveď TMDB nie je JSON".to_string())?;
    fn pridaj(v: &mut Vec<String>, k: String) {
        let k = k.trim().to_ascii_uppercase();
        if kk::platny_kod(&k) && !v.contains(&k) && v.len() < kk::NAJVIAC_KODOV {
            v.push(k);
        }
    }
    let mut v: Vec<String> = Vec::new();
    for k in j.kluc("origin_country").map(Json::prvky).unwrap_or_default() {
        if let Some(t) = k.neprazdny_text() {
            pridaj(&mut v, t);
        }
    }
    if v.is_empty() && druh == Druh::Film {
        for k in j.kluc("production_countries").map(Json::prvky).unwrap_or_default() {
            if let Some(t) = k.kluc("iso_3166_1").and_then(Json::neprazdny_text) {
                pridaj(&mut v, t);
            }
        }
    }
    Ok(v)
}

/// Čakanie podľa `Retry-After` (sekundy; dátum HTTP alebo nič → 60 s), najmenej `najmenej`, najviac 1 h.
pub fn cakanie_po(retry_after: Option<&str>, najmenej: Duration) -> Duration {
    let s = retry_after
        .and_then(|t| t.trim().parse::<u64>().ok())
        .map_or(Duration::from_secs(60), Duration::from_secs);
    s.max(najmenej).min(NAJDLHSIE_CAKANIE)
}

/// Výsledok jedného kroku hľadania.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Krok {
    /// fronta je prázdna
    Nic,
    /// ďalší krok najskôr o
    Cakaj(Duration),
    /// dotaz bol – riadky do denníka (len počty a stav)
    Hotovo(Vec<String>),
}

/// Stav hľadania (tempo, odklad po chybe). Jedno vlákno = jedno spojenie naraz.
#[derive(Debug, Default)]
pub struct Hladanie {
    // H428: polia aj pre hľadanie jazykov (`crate::jazyky`) – spoločné tempo, odklad a odmietnutý token
    pub(crate) wikidata_po: Option<Instant>,
    pub(crate) tmdb_po: Option<Instant>,
    pub(crate) odklad_do: Option<Instant>,
    pub(crate) chyb: u32,
    /// TMDB odmietlo token (401) – do ďalšieho nastavenia sa TMDB nepoužije
    pub(crate) tmdb_odmietnute: bool,
    /// odtlačok tokenu, pri ktorom TMDB odmietlo
    pub(crate) odmietnuty: Option<String>,
}

impl Hladanie {
    /// **Jeden krok:** najviac jeden dotaz (Wikidata dávka, alebo jeden titul TMDB) podľa fáz fronty a tempa.
    /// Výsledky zapíše do pamäte (len pridaním riadkov).
    pub fn krok(
        &mut self,
        k: &mut Krajiny,
        siet: &mut dyn Siet,
        n: &Nastavenie,
        teraz: Instant,
        dnes: u32,
    ) -> Krok {
        if k.fronta.is_empty() {
            return Krok::Nic;
        }
        if let Some(t) = self.odklad_do.filter(|&t| teraz < t) {
            return Krok::Cakaj(t - teraz);
        }
        let odtlacok = n.odtlacok();
        if self.odmietnuty.as_ref().is_some_and(|o| *o != odtlacok) {
            self.tmdb_odmietnute = false;
            self.odmietnuty = None;
        }
        let tmdb = n.tmdb.is_some() && !self.tmdb_odmietnute;
        // bez Wikidata fázy Wikidata preskočiť; bez TMDB tituly vo fáze TMDB = nenájdené vo Wikidata (zapíše sa),
        // titul, ktorý sa nikde nehľadal, len z fronty von (krabička dostáva „?“ a opýta sa neskôr)
        let mut hotove = Vec::new();
        let tituly: Vec<(Titul, Faza)> = k.fronta.iter().map(|(t, f)| (t.clone(), *f)).collect();
        for (t, f) in tituly {
            let nova = match f {
                Faza::Imdb | Faza::TmdbWikidata if !n.wikidata => {
                    Some(dalsia_faza(&t, Faza::TmdbWikidata, tmdb))
                }
                Faza::TmdbApi if !tmdb => Some(None),
                _ => None,
            };
            match nova {
                Some(Some(nf)) => {
                    k.fronta.insert(t, nf);
                }
                Some(None) => {
                    k.fronta.remove(&t);
                    if n.wikidata {
                        hotove.push(nenajdene(&t, dnes, true, false));
                    }
                }
                None => {}
            }
        }
        let mut riadky = Vec::new();
        if !hotove.is_empty() {
            riadky.extend(self.zapis(k, &hotove, "nenájdené bez ďalšieho zdroja"));
        }
        // 1. a 2. Wikidata – dávka jednej fázy a druhu
        let davka = |faza: Faza| -> Vec<Titul> {
            let mut druh = None;
            k.fronta
                .iter()
                .filter(|(_, f)| **f == faza)
                .filter(|(t, _)| faza == Faza::Imdb || *druh.get_or_insert(t.druh) == t.druh)
                .map(|(t, _)| t.clone())
                .take(DAVKA)
                .collect()
        };
        let (imdb, tmdbw) = (davka(Faza::Imdb), davka(Faza::TmdbWikidata));
        if n.wikidata && (!imdb.is_empty() || !tmdbw.is_empty()) {
            if let Some(t) = self.wikidata_po.filter(|&t| teraz < t) {
                return if riadky.is_empty() { Krok::Cakaj(t - teraz) } else { Krok::Hotovo(riadky) };
            }
            self.wikidata_po = Some(teraz + TEMPO_WIKIDATA);
            let (faza, d) = if imdb.is_empty() { (Faza::TmdbWikidata, tmdbw) } else { (Faza::Imdb, imdb) };
            riadky.extend(self.wikidata(k, siet, faza, &d, teraz, dnes, tmdb));
            return Krok::Hotovo(riadky);
        }
        // 3. TMDB – jeden titul
        if let Some(t) = k.fronta.iter().find(|(_, f)| **f == Faza::TmdbApi).map(|(t, _)| t.clone()) {
            if let Some(p) = self.tmdb_po.filter(|&p| teraz < p) {
                return if riadky.is_empty() { Krok::Cakaj(p - teraz) } else { Krok::Hotovo(riadky) };
            }
            self.tmdb_po = Some(teraz + TEMPO_TMDB);
            if let Some(token) = n.tmdb.as_ref() {
                riadky.extend(self.tmdb_titul(k, siet, &t, token, &odtlacok, teraz, dnes, n.wikidata));
            }
            return Krok::Hotovo(riadky);
        }
        if riadky.is_empty() { Krok::Nic } else { Krok::Hotovo(riadky) }
    }

    fn zapis(&mut self, k: &mut Krajiny, z: &[Zaznam], co: &str) -> Option<String> {
        let najdenych = z.iter().filter(|x| !x.kody.is_empty()).count();
        match k.zapis(z) {
            Ok(()) => Some(format!(
                "krajiny: {co} – zapísaných {} (s krajinou {najdenych}, nenájdených {}), vo fronte {}",
                z.len(),
                z.len() - najdenych,
                k.fronta.len()
            )),
            Err(e) => Some(format!("krajiny: pamäť _krajiny sa nedá zapísať ({:?})", e.kind())),
        }
    }

    /// Chyba siete alebo preťaženie – odklad (Retry-After, inak 60 s × 2^chýb, najviac 30 min).
    pub(crate) fn odklad(
        &mut self,
        teraz: Instant,
        retry_after: Option<&str>,
        najmenej: Duration,
    ) -> Duration {
        self.chyb = self.chyb.saturating_add(1);
        let d = match retry_after {
            Some(_) => cakanie_po(retry_after, najmenej),
            None => (Duration::from_secs(60) * 2u32.saturating_pow(self.chyb.min(5) - 1))
                .min(Duration::from_secs(1800))
                .max(najmenej),
        };
        self.odklad_do = Some(teraz + d);
        d
    }

    #[allow(clippy::too_many_arguments)]
    fn wikidata(
        &mut self,
        k: &mut Krajiny,
        siet: &mut dyn Siet,
        faza: Faza,
        d: &[Titul],
        teraz: Instant,
        dnes: u32,
        tmdb: bool,
    ) -> Vec<String> {
        let Some(druh) = d.first().map(|t| t.druh) else { return Vec::new() };
        let cisla: Vec<String> = d
            .iter()
            .filter_map(|t| match faza {
                Faza::Imdb => t.imdb.clone(),
                _ => t.tmdb.map(|x| x.to_string()),
            })
            .collect();
        let v = vlastnost(faza, druh);
        let ua = user_agent();
        let polia = [("User-Agent", ua.as_str()), ("Accept", "application/sparql-results+json")];
        let o = match siet.ziadaj(&adresa_wikidata(v, &cisla), &polia) {
            Ok(o) => o,
            Err(e) => {
                let po = self.odklad(teraz, None, TEMPO_WIKIDATA);
                return vec![format!("krajiny: Wikidata – {e}, ďalší pokus o {} s", po.as_secs())];
            }
        };
        let najdene = match o.stav {
            200 => match rozober_sparql(&o.telo) {
                Ok(m) => m,
                Err(e) => {
                    let po = self.odklad(teraz, None, TEMPO_WIKIDATA);
                    return vec![format!("krajiny: {e}, ďalší pokus o {} s", po.as_secs())];
                }
            },
            429 | 500..=599 => {
                let po = self.odklad(teraz, o.retry_after.as_deref(), TEMPO_WIKIDATA);
                return vec![format!("krajiny: Wikidata odpovedala {}, čakám {} s", o.stav, po.as_secs())];
            }
            // iná odpoveď (napr. 400 – dotaz neprijatý): dávka sa v tejto fáze nenašla (inak by sa opakovala stále)
            s => {
                self.chyb = 0;
                let mut z = Vec::new();
                for t in d {
                    match dalsia_faza(t, faza, tmdb) {
                        Some(nf) => {
                            k.fronta.insert(t.clone(), nf);
                        }
                        None => {
                            k.fronta.remove(t);
                            z.push(nenajdene(t, dnes, true, false));
                        }
                    }
                }
                let mut r =
                    vec![format!("krajiny: Wikidata odpovedala {s} – dávka {} titulov ďalej", d.len())];
                r.extend(self.zapis(k, &z, "Wikidata"));
                return r;
            }
        };
        self.chyb = 0;
        let mut z = Vec::new();
        for t in d {
            let cislo = match faza {
                Faza::Imdb => t.imdb.clone(),
                _ => t.tmdb.map(|x| x.to_string()),
            };
            match cislo.and_then(|c| najdene.get(&c)).filter(|x| !x.is_empty()) {
                Some(kody) => {
                    k.fronta.remove(t);
                    z.push(Zaznam {
                        titul: t.clone(),
                        kody: kody.clone(),
                        den: dnes,
                        zdroj: "wikidata".into(),
                    });
                }
                None => match dalsia_faza(t, faza, tmdb) {
                    Some(nf) => {
                        k.fronta.insert(t.clone(), nf);
                    }
                    None => {
                        k.fronta.remove(t);
                        z.push(nenajdene(t, dnes, true, false));
                    }
                },
            }
        }
        let co = format!(
            "Wikidata podľa {} – dávka {}",
            if faza == Faza::Imdb { "IMDb" } else { "TMDB" },
            d.len()
        );
        if z.is_empty() {
            return vec![format!("krajiny: {co}, nič nové, vo fronte {}", k.fronta.len())];
        }
        self.zapis(k, &z, &co).into_iter().collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn tmdb_titul(
        &mut self,
        k: &mut Krajiny,
        siet: &mut dyn Siet,
        t: &Titul,
        token: &Tajne,
        odtlacok: &str,
        teraz: Instant,
        dnes: u32,
        wikidata: bool,
    ) -> Vec<String> {
        let Some(id) = t.tmdb else {
            k.fronta.remove(t);
            return self.zapis(k, &[nenajdene(t, dnes, wikidata, false)], "TMDB").into_iter().collect();
        };
        let auth = format!("Bearer {}", token.odhal());
        let polia = [("Authorization", auth.as_str()), ("Accept", "application/json")];
        let o = match siet.ziadaj(&adresa_tmdb(t.druh, id), &polia) {
            Ok(o) => o,
            Err(e) => {
                let po = self.odklad(teraz, None, TEMPO_TMDB);
                return vec![format!("krajiny: TMDB – {e}, ďalší pokus o {} s", po.as_secs())];
            }
        };
        let kody = match o.stav {
            200 => match rozober_tmdb(&o.telo, t.druh) {
                Ok(v) => v,
                Err(e) => {
                    let po = self.odklad(teraz, None, TEMPO_TMDB);
                    return vec![format!("krajiny: {e}, ďalší pokus o {} s", po.as_secs())];
                }
            },
            401 => {
                // token neplatný – TMDB sa nepoužije, kým nepríde iné nastavenie (riadok raz)
                self.tmdb_odmietnute = true;
                self.odmietnuty = Some(odtlacok.to_string());
                return vec![
                    "krajiny: TMDB token odmietlo (401) – TMDB sa nepoužije, kým nepríde iný token".into(),
                ];
            }
            404 => Vec::new(),
            429 | 500..=599 => {
                let po = self.odklad(teraz, o.retry_after.as_deref(), TEMPO_TMDB);
                return vec![format!("krajiny: TMDB odpovedalo {}, čakám {} s", o.stav, po.as_secs())];
            }
            _ => Vec::new(),
        };
        self.chyb = 0;
        k.fronta.remove(t);
        let z = if kody.is_empty() {
            nenajdene(t, dnes, wikidata, true)
        } else {
            Zaznam { titul: t.clone(), kody, den: dnes, zdroj: "tmdb".into() }
        };
        self.zapis(k, &[z], "TMDB – 1 titul").into_iter().collect()
    }
}

/// Ďalšia fáza po neúspechu vo fáze `f`: IMDb → Wikidata podľa TMDB (titul má TMDB) → API TMDB (je token).
pub(crate) fn dalsia_faza(t: &Titul, f: Faza, tmdb: bool) -> Option<Faza> {
    match f {
        Faza::Imdb if t.tmdb.is_some() => Some(Faza::TmdbWikidata),
        Faza::Imdb | Faza::TmdbWikidata if t.tmdb.is_some() && tmdb => Some(Faza::TmdbApi),
        _ => None,
    }
}

fn nenajdene(t: &Titul, dnes: u32, wikidata: bool, tmdb: bool) -> Zaznam {
    let zdroj = match (wikidata, tmdb) {
        (true, true) => "wikidata+tmdb",
        (true, false) => "wikidata",
        (false, true) => "tmdb",
        (false, false) => "",
    };
    Zaznam { titul: t.clone(), kody: Vec::new(), den: dnes, zdroj: zdroj.into() }
}

// ------------------------------------------------------------------------------- spoločný stav zberača

/// Pokoj na serveri: čas posledného merania či riadku prehrávania krabičky (s od štartu zberača).
static POSLEDNA_CINNOST: AtomicU64 = AtomicU64::new(0);
static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

/// Krabička poslala meranie alebo riadok prehrávania – hľadanie počká na pokoj ([`POKOJ`]).
pub fn cinnost_krabicky() {
    let s = START.get_or_init(Instant::now).elapsed().as_secs();
    POSLEDNA_CINNOST.store(s.max(1), Ordering::Relaxed);
}

/// Koľko ešte čakať na pokoj (0 = pokoj).
pub(crate) fn do_pokoja() -> Duration {
    let start = *START.get_or_init(Instant::now);
    let posledna = POSLEDNA_CINNOST.load(Ordering::Relaxed);
    if posledna == 0 {
        return Duration::ZERO;
    }
    (start + Duration::from_secs(posledna) + POKOJ).saturating_duration_since(Instant::now())
}

/// Teplota procesora servera (tisíciny °C) – Linux; inde `None`.
pub(crate) fn teplota() -> Option<i64> {
    std::fs::read_to_string("/sys/class/thermal/thermal_zone0/temp").ok()?.trim().parse().ok()
}

/// Spoločný stav: pamäť a fronta, nastavenie servera.
struct Spolocne {
    krajiny: Option<Krajiny>,
    /// H428: pamäť a fronta jazykov
    jazyky: Option<crate::jazyky::Jazyky>,
    nastavenie: Nastavenie,
    /// odtlačok nastavenia od PC (alebo zo súboru servera) – `None` = žiadne
    od_pc: Option<String>,
}

static STAV: Mutex<Spolocne> = Mutex::new(Spolocne {
    krajiny: None,
    jazyky: None,
    nastavenie: Nastavenie { wikidata: true, tmdb: None, pozadia_gb: None },
    od_pc: None,
});
static BUDIK: Condvar = Condvar::new();

fn s_krajinami<T>(
    koren: &Path,
    f: impl FnOnce(&mut Krajiny, &mut crate::jazyky::Jazyky, &Nastavenie) -> T,
) -> T {
    let mut g = STAV.lock().unwrap_or_else(|e| e.into_inner());
    let s = &mut *g;
    if s.krajiny.as_ref().is_none_or(|k| k.koren != koren) {
        s.krajiny = Some(Krajiny::novy(koren));
    }
    if s.jazyky.as_ref().is_none_or(|j| j.koren != koren) {
        s.jazyky = Some(crate::jazyky::Jazyky::novy(koren));
    }
    let (Some(k), Some(j)) = (s.krajiny.as_mut(), s.jazyky.as_mut()) else {
        unreachable!("pamäť krajín a jazykov práve vznikla")
    };
    f(k, j, &s.nastavenie)
}

/// **Odpoveď krabičke** (`ziadost=krajiny`): riadky s kódmi a riadok do okna (len počty). Server s hľadaním
/// (`hladat`) dá neznáme tituly do fronty a zobudí vlákno hľadania. **H428:** `s_jazykmi` (pole
/// [`sklenik_korene::jazyky::POLE_ZIADOSTI`] v žiadosti) – riadky aj s jazykom originálu a anglickým názvom
/// ([`sklenik_korene::jazyky::odpoved_do_bajtov`]); bez neho odpoveď po starom.
pub fn odpoved_krabicke(
    koren: &Path,
    obsah: &[u8],
    server: bool,
    sledovanie: Option<&Path>,
    s_jazykmi: bool,
) -> Result<(Vec<u8>, Pocty), String> {
    let tituly = kk::ziadost_z_bajtov(obsah).map_err(str::to_string)?;
    let (v, mut p, jazyky) = s_krajinami(koren, |k, j, n| {
        let hladat = server && (n.wikidata || s_tokenom_z_okna(n.clone(), sledovanie).tmdb.is_some());
        let dnes = kk::dnes();
        let (v, p) = k.odpovedz(&tituly, dnes, hladat);
        (v, p, s_jazykmi.then(|| j.odpovedz(&tituly, dnes, hladat)))
    });
    let Some((vj, pj)) = jazyky else {
        if server && p.nezistenych > 0 {
            BUDIK.notify_all();
        }
        return Ok((kk::odpoved_do_bajtov(&v), p));
    };
    p.jazyky = Some(pj);
    if server && (p.nezistenych > 0 || pj.nezistenych > 0) {
        BUDIK.notify_all();
    }
    let s: Vec<_> = v.into_iter().zip(vj).map(|((t, k), j)| (t, k, j)).collect();
    Ok((sklenik_korene::jazyky::odpoved_do_bajtov(&s), p))
}

/// Server: odtlačok nastavenia, ktoré má (`-` = žiadne).
pub fn odtlacok_servera() -> String {
    STAV.lock().unwrap_or_else(|e| e.into_inner()).od_pc.clone().unwrap_or_else(|| "-".into())
}

/// Server: nastavenie od PC → pamäť a súbor v priečinku nastavenia (RAM). Vráti odtlačok a popis bez tokenu.
pub fn prijmi_od_pc(obsah: &[u8]) -> Result<(String, String), String> {
    let t = std::str::from_utf8(obsah).map_err(|_| "nastavenie krajín nie je text".to_string())?;
    if t.len() > 16 << 10 {
        return Err("nastavenie krajín je priveľké".into());
    }
    let (n, _) = Nastavenie::z_textu(t);
    let o = n.odtlacok();
    if let Some(p) = subor_servera() {
        // súbor len pre reštart zberača (v RAM) – chyba zápisu nevadí, nastavenie platí v pamäti
        let _ = uloz(&p, &n);
    }
    let popis = n.popis();
    let mut g = STAV.lock().unwrap_or_else(|e| e.into_inner());
    g.nastavenie = n;
    g.od_pc = Some(o.clone());
    drop(g);
    BUDIK.notify_all();
    Ok((o, popis))
}

/// Server pri štarte: nastavenie zo súboru v priečinku nastavenia (od PC pred reštartom zberača).
fn nastavenie_servera() -> Nastavenie {
    subor_servera().and_then(|p| nacitaj(&p)).map(|x| x.0).unwrap_or_default()
}

/// Bez `tmdb_token` v nastavení: token na čítanie z poľa **Kľúč TMDB** okna zberača (H64 – PC ho posiela serveru
/// do priečinka nastavenia), ak má tvar tokenu (kľúč API v3 do poľa `Authorization` nepatrí).
fn s_tokenom_z_okna(mut n: Nastavenie, sledovanie: Option<&Path>) -> Nastavenie {
    if n.tmdb.is_none()
        && let Some(Ok(Some(s))) = sledovanie.map(crate::sledovanie::nacitaj)
    {
        n.tmdb = s.kluc_tmdb().and_then(token);
    }
    n
}

/// **H484 – pre zberač pozadí šetriča:** kľúč TMDB (`tmdb_token` z nastavenia, inak pole **Kľúč TMDB** okna – aj
/// kľúč API v3) a limit priečinka `pozadia_gb`. Kľúč len do otázky na TMDB, nikdy do denníka.
pub(crate) fn pre_pozadia(sledovanie: Option<&Path>) -> (Option<Tajne>, Option<u64>) {
    let n = STAV.lock().unwrap_or_else(|e| e.into_inner()).nastavenie.clone();
    let gb = n.pozadia_gb.map(u64::from);
    if n.tmdb.is_some() {
        return (n.tmdb, gb);
    }
    let okno = match sledovanie.map(crate::sledovanie::nacitaj) {
        Some(Ok(Some(s))) => s.kluc_tmdb().and_then(|k| sklenik_korene::sledovanie::over_kluc_tmdb(k).ok()),
        _ => None,
    };
    (okno, gb)
}

/// **PC → server** pri synchronizácii: súbor v priečinku nastavenia PC; serveru len pri inom odtlačku. `Ok(Some)` =
/// odovzdané (popis bez tokenu); súbor nie je → nič. Starý server → chyba (pevný text).
pub fn posli_serveru<S: crate::synchronizacia::Server>(
    sv: &mut S,
    p: &Path,
) -> Result<Option<String>, String> {
    let Some((n, upozornenia)) = nacitaj(p) else { return Ok(None) };
    let o = n.odtlacok();
    let t = sv.text(&sklenik_korene::zber::Sprava::nova().s("ziadost", ZIADOST_ODTLACOK))?;
    let na_serveri = t
        .strip_prefix("ok odtlacok=")
        .map(str::trim)
        .ok_or_else(|| "server zberača ešte nepozná krajiny pôvodu (staršia verzia)".to_string())?;
    if na_serveri == o {
        return Ok(None);
    }
    let r = sv.text(
        &sklenik_korene::zber::Sprava::nova()
            .s("ziadost", ZIADOST_NASTAV)
            .s_obsahom(n.do_textu().into_bytes()),
    )?;
    match r.strip_prefix("ok odtlacok=").map(str::trim) {
        Some(x) if x == o => {
            Ok(Some(n.popis() + &upozornenia.iter().map(|u| format!(" · {u}")).collect::<String>()))
        }
        _ => Err("server zberača nastavenie krajín neprijal".into()),
    }
}

/// **Vlákno hľadania (len server zberača):** čaká na titul vo fronte, pokoj a chladný procesor; potom kroky
/// [`Hladanie::krok`] s tempom. Riadky do denníka (`hlas`) – len počty a stav.
pub fn spusti(koren: PathBuf, sledovanie: Option<PathBuf>, hlas: std::sync::Arc<dyn Fn(&str) + Send + Sync>) {
    START.get_or_init(Instant::now);
    {
        let mut g = STAV.lock().unwrap_or_else(|e| e.into_inner());
        g.nastavenie = nastavenie_servera();
        if subor_servera().is_some_and(|p| p.exists()) {
            g.od_pc = Some(g.nastavenie.odtlacok());
        }
        let n = s_tokenom_z_okna(g.nastavenie.clone(), sledovanie.as_deref());
        hlas(&format!("krajiny pôvodu (H217): hľadanie na serveri – {}", n.popis()));
    }
    let _ = std::thread::Builder::new().name("krajiny".into()).spawn(move || {
        let mut h = Hladanie::default();
        let mut siet = Https::default();
        let mut v_teple = false;
        loop {
            let g = STAV.lock().unwrap_or_else(|e| e.into_inner());
            let prazdna = g.krajiny.as_ref().is_none_or(|k| k.fronta.is_empty())
                && g.jazyky.as_ref().is_none_or(|j| j.fronta.is_empty());
            if prazdna {
                // bez práce spí (žiadne kolo naprázdno) – zobudí ho žiadosť krabičky
                let _ = BUDIK.wait_timeout(g, Duration::from_secs(3600));
                continue;
            }
            drop(g);
            let pokoj = do_pokoja();
            if !pokoj.is_zero() {
                std::thread::sleep(pokoj.max(Duration::from_secs(5)));
                continue;
            }
            if teplota().is_some_and(|t| t >= TEPLO_MC) {
                if !v_teple {
                    v_teple = true;
                    hlas("krajiny: hľadanie čaká – procesor servera je teplý");
                }
                std::thread::sleep(Duration::from_secs(60));
                continue;
            }
            v_teple = false;
            let krok = {
                let mut g = STAV.lock().unwrap_or_else(|e| e.into_inner());
                let s = &mut *g;
                let n = s_tokenom_z_okna(s.nastavenie.clone(), sledovanie.as_deref());
                let krok = match s.krajiny.as_mut() {
                    Some(k) if k.koren == koren => h.krok(k, &mut siet, &n, Instant::now(), kk::dnes()),
                    _ => Krok::Nic,
                };
                // H428: jazyky až pri prázdnej fronte krajín – to isté tempo a odklad (najviac 1 dotaz naraz)
                match (krok, s.jazyky.as_mut()) {
                    (Krok::Nic, Some(j)) if j.koren == koren => {
                        h.krok_jazykov(j, &mut siet, &n, Instant::now(), kk::dnes())
                    }
                    (k, _) => k,
                }
            };
            match krok {
                Krok::Nic => {}
                Krok::Cakaj(d) => std::thread::sleep(d.max(Duration::from_millis(200))),
                Krok::Hotovo(r) => {
                    for t in r {
                        hlas(&t);
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::collections::VecDeque;

    const TOKEN: &str =
        "eyJhbGciOiJIUzI1NiJ9.vymysleny-skusobny-token-ktory-nie-je-skutocny-xxxxxxxxxxxx.podpis_x";

    fn docasny(meno: &str) -> PathBuf {
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = std::env::temp_dir().join(format!("orchidea-zberac-krajiny-{meno}-{n}"));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn t(d: Druh, i: Option<&str>, n: Option<u64>) -> Titul {
        Titul::novy(d, i, n).unwrap()
    }

    /// Vymyslená odpoveď SPARQL so známymi verejnými filmami (Sám doma tt0099785 → US, Matrix tt0133093 → US,
    /// Pelíšky tt0167331 → CZ, Obchod na korze tt0059527 → CS cez ISO 3166-3).
    fn sparql(riadky: &[(&str, &str)]) -> Vec<u8> {
        let b: Vec<String> = riadky
            .iter()
            .map(|(id, kod)| {
                format!(
                    r#"{{"id":{{"type":"literal","value":"{id}"}},"kod":{{"type":"literal","value":"{kod}"}}}}"#
                )
            })
            .collect();
        format!(r#"{{"head":{{"vars":["id","kod"]}},"results":{{"bindings":[{}]}}}}"#, b.join(","))
            .into_bytes()
    }

    /// Skúšobná sieť: odpovede v poradí, zapamätá adresy a polia (bez skutočnej siete).
    #[derive(Default)]
    struct Skusobna {
        odpovede: VecDeque<Result<OdpovedSiete, String>>,
        ziadosti: Vec<(String, Vec<(String, String)>)>,
    }

    impl Siet for Skusobna {
        fn ziadaj(&mut self, adresa: &str, polia: &[(&str, &str)]) -> Result<OdpovedSiete, String> {
            self.ziadosti
                .push((adresa.into(), polia.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()));
            self.odpovede.pop_front().expect("skúška nečakala ďalšiu žiadosť")
        }
    }

    fn ok(telo: Vec<u8>) -> Result<OdpovedSiete, String> {
        Ok(OdpovedSiete { stav: 200, retry_after: None, telo })
    }

    #[test]
    fn h217_rozbor_sparql_json() {
        let m = rozober_sparql(&sparql(&[
            ("tt0099785", "US"),
            ("tt0167331", "cz"),
            ("tt0059527", "CS"),
            ("tt0059527", "CS"),
            ("tt0133093", "USA"),
            ("tt0133093", "US"),
        ]))
        .unwrap();
        assert_eq!(m.get("tt0099785").unwrap(), &["US"]);
        assert_eq!(m.get("tt0167331").unwrap(), &["CZ"]);
        assert_eq!(m.get("tt0059527").unwrap(), &["CS"], "bez opakovania");
        assert_eq!(m.get("tt0133093").unwrap(), &["US"], "neplatný kód preč");
        assert!(rozober_sparql(b"<html>").is_err());
        assert!(rozober_sparql(br#"{"head":{}}"#).is_err());
        assert!(rozober_sparql(&sparql(&[])).unwrap().is_empty());
    }

    #[test]
    fn h217_dotaz_a_adresa() {
        let d = dotaz("P345", &["tt0099785".into(), "tt0133093".into(), "x\" } DROP".into()]);
        assert!(d.contains(r#"VALUES ?id { "tt0099785" "tt0133093" }"#), "{d}");
        assert!(
            d.contains("wdt:P345 ?id ; wdt:P495 ?krajina")
                && d.contains("wdt:P297 ?kod")
                && d.contains("P773")
        );
        assert!(!d.contains("DROP"), "len písmená a číslice");
        let a = adresa_wikidata("P4947", &["771".into()]);
        assert!(
            a.starts_with("https://query.wikidata.org/sparql?query=SELECT%20%3Fid")
                && a.ends_with("&format=json")
        );
        assert!(!a.contains(' ') && !a.contains('"') && !a.contains('{'));
        assert_eq!(do_adresy("a b/č"), "a%20b%2F%C4%8D");
        assert_eq!(vlastnost(Faza::Imdb, Druh::Serial), "P345");
        assert_eq!(vlastnost(Faza::TmdbWikidata, Druh::Film), "P4947");
        assert_eq!(vlastnost(Faza::TmdbWikidata, Druh::Serial), "P4983");
        assert_eq!(adresa_tmdb(Druh::Film, 771), "https://api.themoviedb.org/3/movie/771");
        assert_eq!(adresa_tmdb(Druh::Serial, 1399), "https://api.themoviedb.org/3/tv/1399");
        let ua = user_agent();
        assert!(
            ua.starts_with("ORCHIDEA-zberac/") && ua.ends_with("(https://github.com/tarzanislav/orchidea)")
        );
        assert!(!ua.contains('@'));
    }

    #[test]
    fn h217_rozbor_tmdb() {
        assert_eq!(
            rozober_tmdb(br#"{"origin_country":["US"],"production_countries":[]}"#, Druh::Film).unwrap(),
            ["US"]
        );
        let f =
            br#"{"production_countries":[{"iso_3166_1":"GB","name":"United Kingdom"},{"iso_3166_1":"us"}]}"#;
        assert_eq!(rozober_tmdb(f, Druh::Film).unwrap(), ["GB", "US"]);
        assert!(rozober_tmdb(f, Druh::Serial).unwrap().is_empty(), "seriál len origin_country");
        assert_eq!(rozober_tmdb(br#"{"origin_country":["CZ","SK"]}"#, Druh::Serial).unwrap(), ["CZ", "SK"]);
        assert!(rozober_tmdb(b"nie", Druh::Film).is_err());
        assert_eq!(cakanie_po(Some("120"), TEMPO_WIKIDATA), Duration::from_secs(120));
        assert_eq!(cakanie_po(Some("1"), TEMPO_WIKIDATA), TEMPO_WIKIDATA);
        assert_eq!(
            cakanie_po(Some("Wed, 21 Oct 2026 07:28:00 GMT"), TEMPO_WIKIDATA),
            Duration::from_secs(60)
        );
        assert_eq!(cakanie_po(Some("999999"), TEMPO_WIKIDATA), NAJDLHSIE_CAKANIE);
    }

    #[test]
    fn h217_nastavenie_bez_tokenu_v_texte() {
        let (n, u) = Nastavenie::z_textu(&format!("# poznámka\nkrajiny_wikidata=nie\ntmdb_token={TOKEN}\n"));
        assert!(!n.wikidata && n.tmdb.is_some() && u.is_empty());
        assert_eq!(n.popis(), "Wikidata nie, TMDB áno");
        assert!(!format!("{n:?}").contains("eyJ"));
        assert_eq!(Nastavenie::z_textu(&n.do_textu()).0, n);
        assert_eq!(n.odtlacok().len(), 64);
        assert_ne!(n.odtlacok(), Nastavenie::default().odtlacok());
        let (n, u) =
            Nastavenie::z_textu("tmdb_token=0123456789abcdef0123456789abcdef\nkrajiny_wikidata=mozno\n");
        assert!(n.wikidata && n.tmdb.is_none() && u.len() == 2, "kľúč API v3 do poľa Authorization nepatrí");
        assert!(!u.iter().any(|x| x.contains("0123")));
    }

    /// Dávkovanie (najviac 50 v VALUES), tempo 1 dotaz za 5 s, poradie IMDb → Wikidata TMDB → API TMDB, pamäť len
    /// pridávaním, token len v poli Authorization.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI v CI nemá dočasný priečinok (temp_dir)")]
    fn h217_davky_tempo_poradie_a_pamat_len_pridavanim() {
        let k0 = docasny("davky");
        let d = kk::den_z_datumu("2026-12-11").unwrap();
        let mut k = Krajiny::novy(&k0);
        // 60 filmov s IMDb (2 dávky), Pelíšky aj s TMDB, seriál len s TMDB
        let mut tituly: Vec<Titul> =
            (0..60).map(|i| t(Druh::Film, Some(&format!("tt{:07}", 1_000_000 + i)), None)).collect();
        tituly.push(t(Druh::Film, Some("tt0167331"), Some(12_345)));
        tituly.push(t(Druh::Serial, None, Some(1399)));
        let (o, p) = k.odpovedz(&tituly, d, true);
        assert_eq!(p, Pocty { titulov: 62, s_kodmi: 0, nenajdenych: 0, nezistenych: 62, jazyky: None });
        assert!(o.iter().all(|(_, r)| *r == Vysledok::Nezistene));
        assert_eq!(k.vo_fronte(), 62);
        let n = Nastavenie {
            wikidata: true,
            tmdb: Nastavenie::z_textu(&format!("tmdb_token={TOKEN}")).0.tmdb,
            pozadia_gb: None,
        };
        let mut h = Hladanie::default();
        let mut s = Skusobna::default();
        let t0 = Instant::now();
        // 1. dávka IMDb: 50 čísel; z nich tt1000000 → DE
        s.odpovede.push_back(ok(sparql(&[("tt1000000", "DE")])));
        assert!(matches!(h.krok(&mut k, &mut s, &n, t0, d), Krok::Hotovo(_)));
        let (a, polia) = &s.ziadosti[0];
        assert!(a.contains("P345") && a.matches("%22tt").count() == DAVKA, "dávka 50");
        assert!(
            polia.iter().any(|(k, v)| k == "User-Agent" && v.contains("github.com/tarzanislav/orchidea"))
        );
        assert!(!polia.iter().any(|(k, _)| k == "Authorization"), "Wikidata bez tokenu");
        // tempo: hneď ďalší krok čaká
        match h.krok(&mut k, &mut s, &n, t0 + Duration::from_secs(1), d) {
            Krok::Cakaj(c) => assert_eq!(c, Duration::from_secs(4)),
            x => panic!("{x:?}"),
        }
        assert_eq!(s.ziadosti.len(), 1);
        // 2. dávka IMDb: zvyšných 10 + Pelíšky; Pelíšky Wikidata podľa IMDb nemá
        s.odpovede.push_back(ok(sparql(&[])));
        h.krok(&mut k, &mut s, &n, t0 + Duration::from_secs(5), d);
        assert!(s.ziadosti[1].0.matches("%22tt").count() == 11);
        // 3. Wikidata podľa TMDB – filmy (Pelíšky): P4947
        s.odpovede.push_back(ok(sparql(&[])));
        h.krok(&mut k, &mut s, &n, t0 + Duration::from_secs(10), d);
        assert!(s.ziadosti[2].0.contains("P4947") && s.ziadosti[2].0.contains("%2212345%22"));
        // 4. seriál: P4983 → GB, US
        s.odpovede.push_back(ok(sparql(&[("1399", "US"), ("1399", "GB")])));
        h.krok(&mut k, &mut s, &n, t0 + Duration::from_secs(15), d);
        assert!(s.ziadosti[3].0.contains("P4983"));
        // 5. API TMDB – Pelíšky (1 titul, token v Authorization, nie v adrese)
        s.odpovede.push_back(ok(br#"{"origin_country":["CZ"]}"#.to_vec()));
        h.krok(&mut k, &mut s, &n, t0 + Duration::from_secs(16), d);
        let (a, polia) = &s.ziadosti[4];
        assert_eq!(a, "https://api.themoviedb.org/3/movie/12345");
        assert!(!a.contains("eyJ") && !a.contains("api_key"));
        assert!(polia.iter().any(|(k, v)| k == "Authorization" && *v == format!("Bearer {TOKEN}")));
        assert_eq!(h.krok(&mut k, &mut s, &n, t0 + Duration::from_secs(30), d), Krok::Nic);
        // pamäť: súbor len rastie – riadky v poradí zápisu
        let text = std::fs::read_to_string(k0.join("_krajiny/KRAJINY.TXT")).unwrap();
        let r: Vec<&str> = text.lines().collect();
        assert_eq!(r.len(), 62);
        assert_eq!(r[0], "tt1000000|-film|DE|2026-12-11|wikidata");
        assert!(r.contains(&"tt1000001|-film|-|2026-12-11|wikidata"));
        assert!(r.contains(&"-|1399-serial|US,GB|2026-12-11|wikidata"));
        assert_eq!(r[61], "tt0167331|12345-film|CZ|2026-12-11|tmdb");
        assert!(!text.contains("eyJ"), "token nikdy do pamäte");
        // odpoveď krabičke z pamäte (aj nový zberač – PC – z toho istého súboru)
        let mut pc = Krajiny::novy(&k0);
        let (o, p) = pc.odpovedz(&tituly[..1], d, false);
        assert_eq!(o[0].1, Vysledok::Kody(vec!["DE".into()]));
        assert_eq!((p.s_kodmi, pc.vo_fronte()), (1, 0));
        let (o, _) = pc.odpovedz(&[tituly[1].clone()], d + 10, false);
        assert_eq!(o[0].1, Vysledok::Nenajdene);
        // nenájdené po 30 dňoch: znova do fronty, nový riadok sa pridá (starý ostane)
        let (o, _) = k.odpovedz(&[tituly[1].clone()], d + 30, true);
        assert_eq!((o[0].1.clone(), k.vo_fronte()), (Vysledok::Nezistene, 1));
        s.odpovede.push_back(ok(sparql(&[("tt1000001", "FR")])));
        h.krok(&mut k, &mut s, &n, t0 + Duration::from_secs(60), d + 30);
        let text2 = std::fs::read_to_string(k0.join("_krajiny/KRAJINY.TXT")).unwrap();
        assert!(text2.starts_with(&text), "len pridávanie");
        assert!(text2.ends_with("tt1000001|-film|FR|2027-01-10|wikidata\r\n"));
        // PC dočíta pridaný riadok
        let (o, _) = pc.odpovedz(&[tituly[1].clone()], d + 30, false);
        assert_eq!(o[0].1, Vysledok::Kody(vec!["FR".into()]));
        let _ = std::fs::remove_dir_all(&k0);
    }

    /// 429 a 5xx: Retry-After, titul ostáva vo fronte; 401 TMDB: TMDB sa nepoužije, kým nepríde iný token; bez
    /// Wikidata a bez tokenu sa nič nehľadá; chyba siete: odklad.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI v CI nemá dočasný priečinok (temp_dir)")]
    fn h217_retry_after_401_a_vypnute() {
        let k0 = docasny("chyby");
        let d = kk::den_z_datumu("2026-12-11").unwrap();
        let mut k = Krajiny::novy(&k0);
        let a = t(Druh::Film, Some("tt0099785"), Some(771));
        k.odpovedz(std::slice::from_ref(&a), d, true);
        let n = Nastavenie {
            wikidata: true,
            tmdb: Nastavenie::z_textu(&format!("tmdb_token={TOKEN}")).0.tmdb,
            pozadia_gb: None,
        };
        let mut h = Hladanie::default();
        let mut s = Skusobna::default();
        let t0 = Instant::now();
        s.odpovede.push_back(Ok(OdpovedSiete { stav: 429, retry_after: Some("30".into()), telo: vec![] }));
        let r = h.krok(&mut k, &mut s, &n, t0, d);
        assert!(matches!(&r, Krok::Hotovo(x) if x[0].contains("429") && x[0].contains("30 s")), "{r:?}");
        assert_eq!(
            h.krok(&mut k, &mut s, &n, t0 + Duration::from_secs(10), d),
            Krok::Cakaj(Duration::from_secs(20))
        );
        s.odpovede.push_back(Ok(OdpovedSiete { stav: 503, retry_after: None, telo: vec![] }));
        h.krok(&mut k, &mut s, &n, t0 + Duration::from_secs(30), d);
        assert_eq!(k.vo_fronte(), 1);
        s.odpovede.push_back(Err("spojenie (TimedOut)".into()));
        let r = h.krok(&mut k, &mut s, &n, t0 + Duration::from_secs(200), d);
        assert!(matches!(&r, Krok::Hotovo(x) if x[0].contains("ďalší pokus")), "{r:?}");
        // Wikidata nenájde (IMDb aj TMDB), TMDB 401
        s.odpovede.push_back(ok(sparql(&[])));
        h.krok(&mut k, &mut s, &n, t0 + Duration::from_secs(2000), d);
        s.odpovede.push_back(ok(sparql(&[])));
        h.krok(&mut k, &mut s, &n, t0 + Duration::from_secs(2010), d);
        s.odpovede.push_back(Ok(OdpovedSiete { stav: 401, retry_after: None, telo: vec![] }));
        let r = h.krok(&mut k, &mut s, &n, t0 + Duration::from_secs(2020), d);
        assert!(matches!(&r, Krok::Hotovo(x) if x[0].contains("401") && !x[0].contains("eyJ")), "{r:?}");
        // ďalší krok: TMDB odmietnuté → nenájdené (zdroj wikidata), bez ďalšej žiadosti
        let n_ziadosti = s.ziadosti.len();
        h.krok(&mut k, &mut s, &n, t0 + Duration::from_secs(2030), d);
        assert_eq!((s.ziadosti.len(), k.vo_fronte()), (n_ziadosti, 0));
        let text = std::fs::read_to_string(k0.join("_krajiny/KRAJINY.TXT")).unwrap();
        assert_eq!(text, "tt0099785|771-film|-|2026-12-11|wikidata\r\n");
        // vypnuté Wikidata a bez tokenu: zberač nehľadá (odpoveď „?“, fronta prázdna)
        let mut k2 = Krajiny::novy(&docasny("vypnute"));
        let b = t(Druh::Film, Some("tt0133093"), None);
        let (o, _) = k2.odpovedz(std::slice::from_ref(&b), d, false);
        assert_eq!((o[0].1.clone(), k2.vo_fronte()), (Vysledok::Nezistene, 0));
        // Wikidata vypnutá, token je → rovno TMDB (titul s TMDB), titul len s IMDb → nenájdené bez dotazu
        let mut k3 = Krajiny::novy(&docasny("len-tmdb"));
        k3.odpovedz(&[b, t(Druh::Serial, None, Some(1399))], d, true);
        let n3 = Nastavenie { wikidata: false, ..n.clone() };
        let mut s3 = Skusobna::default();
        s3.odpovede.push_back(ok(br#"{"origin_country":["US"]}"#.to_vec()));
        let mut h3 = Hladanie::default();
        h3.krok(&mut k3, &mut s3, &n3, t0, d);
        assert_eq!(s3.ziadosti.len(), 1);
        assert_eq!(s3.ziadosti[0].0, "https://api.themoviedb.org/3/tv/1399");
        let text = std::fs::read_to_string(k3.koren.join("_krajiny/KRAJINY.TXT")).unwrap();
        assert_eq!(
            text, "-|1399-serial|US|2026-12-11|tmdb\r\n",
            "titul len s IMDb sa nehľadal – nezapíše sa"
        );
        assert_eq!(k3.vo_fronte(), 0);
        let _ = std::fs::remove_dir_all(&k0);
    }

    /// PC → server: nastavenie zo súboru len pri inom odtlačku; server ho prijme (bez tokenu v popise).
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI v CI nemá dočasný priečinok (temp_dir)")]
    fn h217_nastavenie_pc_server() {
        struct Server {
            odtlacok: String,
            prijate: Vec<String>,
        }
        impl crate::synchronizacia::Server for Server {
            fn text(&mut self, s: &sklenik_korene::zber::Sprava) -> Result<String, String> {
                self.bajty(s).map(|b| String::from_utf8(b).unwrap())
            }
            fn bajty(&mut self, s: &sklenik_korene::zber::Sprava) -> Result<Vec<u8>, String> {
                match s.pole("ziadost") {
                    Some(ZIADOST_ODTLACOK) => Ok(format!("ok odtlacok={}", self.odtlacok).into_bytes()),
                    Some(ZIADOST_NASTAV) => {
                        let t = String::from_utf8(s.obsah.clone()).unwrap();
                        self.odtlacok = Nastavenie::z_textu(&t).0.odtlacok();
                        self.prijate.push(t);
                        Ok(format!("ok odtlacok={}", self.odtlacok).into_bytes())
                    }
                    _ => Ok(b"chyba".to_vec()),
                }
            }
        }
        let d = docasny("pc");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join(SUBOR_NASTAVENIA);
        let mut sv = Server { odtlacok: "-".into(), prijate: vec![] };
        assert_eq!(posli_serveru(&mut sv, &p), Ok(None), "bez súboru nič");
        std::fs::write(&p, format!("tmdb_token={TOKEN}\r\n")).unwrap();
        let r = posli_serveru(&mut sv, &p).unwrap().unwrap();
        assert_eq!(r, "Wikidata áno, TMDB áno");
        assert_eq!(sv.prijate.len(), 1);
        assert_eq!(posli_serveru(&mut sv, &p), Ok(None), "rovnaký odtlačok – nič");
        std::fs::write(&p, "krajiny_wikidata=nie\n").unwrap();
        assert_eq!(posli_serveru(&mut sv, &p).unwrap().unwrap(), "Wikidata nie, TMDB nie");
        assert_eq!(sv.prijate.len(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }
}
