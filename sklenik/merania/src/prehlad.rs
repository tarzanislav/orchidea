//! Prehľad meraní pre okno zberača (Windows) – čistá logika bez Windows, vyskúšaná na Linuxe.
//!
//! Okno (modul `okno`) len ukazuje, čo pripraví tento modul: zapísané karty zo Zapisovača (`zapisane.txt`),
//! udalosti aktualizácií z denníkov zberača a servera, stav meraní z priečinkov krabičiek, ukazovatele zo záznamu
//! merania, hlásenia krabičiek (skúška filmu A6, Domov A8), štatistiky a súbor spotreby limitu. Všetko sa len
//! číta; jediný zápis je riadok spotreby limitu ([`uloz_spotrebu`]).
//!
//! Čas sa počíta ako v zberači: stredoeurópsky (SEČ, letný SELČ) zo sekúnd od 1970.

use crate::cas::Cas;
use crate::zoznam::Zariadenie;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Deň (rok, mesiac, deň).
pub type Den = (i32, u32, u32);

/// Súbor zapísaných kariet ORCHIDEA Zapisovača v priečinku nastavenia (`%APPDATA%\ORCHIDEA`).
pub const ZAPISANE: &str = "zapisane.txt";
/// Denník servera zberača na PC (synchronizáciou zo servera).
pub const DENNIK_SERVERA: &str = "_dennik-servera.txt";
/// Prehľad servera zberača na PC (synchronizáciou zo servera).
pub const PREHLAD_SERVERA: &str = "_prehlad-servera.txt";
/// Meranie bez zmeny dlhšie ako toto (a bez HOTOVÉ) je „bez správy“.
pub const TICHO_MIN: u64 = 15;

// ---------------------------------------------------------------- čas a čísla

/// Sekundy od 1970 teraz.
pub fn teraz_s() -> u64 {
    crate::cas::unix_s()
}

/// Miestny čas (SEČ/SELČ ako zberač) zo sekúnd od 1970.
pub fn miestny(s: u64) -> Cas {
    crate::cas::z_unix(s + crate::cas::stredoeuropsky_posun_s(s))
}

pub fn den(c: Cas) -> Den {
    (c.0, c.1, c.2)
}

/// Sekundy od 1970 „ako keby“ miestny čas bol UTC – len na porovnanie a zoradenie dvoch miestnych časov.
pub fn poradie(c: Cas) -> i64 {
    crate::cas::dni_od_1970(c.0, c.1, c.2) * 86_400
        + i64::from(c.3) * 3600
        + i64::from(c.4) * 60
        + i64::from(c.5)
}

/// „13:05“ dnes, inak „28. 11. 13:05“ (iný rok aj s rokom).
pub fn kedy(c: Cas, dnes: Den) -> String {
    if den(c) == dnes {
        format!("{:02}:{:02}", c.3, c.4)
    } else if c.0 == dnes.0 {
        format!("{}. {}. {:02}:{:02}", c.2, c.1, c.3, c.4)
    } else {
        format!("{}. {}. {} {:02}:{:02}", c.2, c.1, c.0, c.3, c.4)
    }
}

/// „29. 11. 2026 13:05“.
pub fn datum_a_cas(c: Cas) -> String {
    format!("{}. {}. {} {:02}:{:02}", c.2, c.1, c.0, c.3, c.4)
}

/// „práve teraz“, „pred 3 min“, „pred 2 h 5 min“, „pred 3 d“.
pub fn pred(minut: u64) -> String {
    match minut {
        0 => "práve teraz".into(),
        m if m < 60 => format!("pred {m} min"),
        m if m < 1440 => format!("pred {} h {} min", m / 60, m % 60),
        m => format!("pred {} d", m / 1440),
    }
}

/// Veľkosť pre ľudí: „830 B“, „46 kB“, „2,4 MB“.
pub fn velkost(b: u64) -> String {
    if b < 1024 {
        format!("{b} B")
    } else if b < 1 << 20 {
        format!("{} kB", b.div_ceil(1024))
    } else {
        format!("{:.1} MB", b as f64 / f64::from(1u32 << 20)).replace('.', ",")
    }
}

/// Desatinná bodka → čiarka (slovenský zápis čísel v okne).
fn ciarka(t: &str) -> String {
    let b: Vec<char> = t.chars().collect();
    b.iter()
        .enumerate()
        .map(|(i, &c)| {
            let cislice = |j: Option<usize>| j.and_then(|j| b.get(j)).is_some_and(char::is_ascii_digit);
            if c == '.' && cislice(i.checked_sub(1)) && cislice(Some(i + 1)) { ',' } else { c }
        })
        .collect()
}

/// Čas z textu `RRRR-MM-DD HH:MM[:SS]`.
pub fn cas_z_textu(t: &str) -> Option<Cas> {
    let b = t.as_bytes();
    if b.len() < 16 || b[4] != b'-' || b[7] != b'-' || b[10] != b' ' || b[13] != b':' {
        return None;
    }
    let c = |od: usize, po: usize| t.get(od..po)?.parse::<u32>().ok();
    let s = if b.len() >= 19 && b[16] == b':' { c(17, 19)? } else { 0 };
    let cas = (t.get(0..4)?.parse().ok()?, c(5, 7)?, c(8, 10)?, c(11, 13)?, c(14, 16)?, s);
    ((1..=12).contains(&cas.1) && (1..=31).contains(&cas.2) && cas.3 < 24 && cas.4 < 60).then_some(cas)
}

/// Riadok denníka `RRRR-MM-DD HH:MM:SS  text` → (čas, text).
pub fn riadok_dennika(r: &str) -> Option<(Cas, &str)> {
    let r = r.trim_end_matches(['\r', '\n']);
    let cas = cas_z_textu(r.get(..19)?)?;
    Some((cas, r.get(19..)?.trim_start()))
}

/// Platný čas (hodiny krabičky alebo servera už nastavené zo siete).
fn platny(c: Cas) -> bool {
    c.0 >= 2000
}

/// Čas posledného riadku denníka s platným časom (a s textom `obsahuje`, ak je zadaný).
pub fn posledny_cas(dennik: &str, obsahuje: Option<&str>) -> Option<Cas> {
    dennik
        .lines()
        .rev()
        .filter_map(riadok_dennika)
        .find_map(|(c, t)| (platny(c) && obsahuje.is_none_or(|o| t.contains(o))).then_some(c))
}

/// Verzia (odtlačok zostavenia) z posledného riadku „zberač spustený · verzia 0.1.0 · 1c0d2d9 · …“ a čas.
pub fn posledne_spustenie(dennik: &str) -> Option<(Option<Cas>, String)> {
    dennik.lines().rev().filter_map(riadok_dennika).find_map(|(c, t)| {
        let v = verzia_spustenia(t)?;
        Some((platny(c).then_some(c), v))
    })
}

/// Verzia z riadku „zberač spustený · verzia 0.1.0 · 1c0d2d9 · …“.
pub fn verzia_spustenia(t: &str) -> Option<String> {
    let r = t.strip_prefix("zberač spustený · verzia ")?;
    let mut casti = r.split(" · ");
    let cislo = casti.next()?;
    Some(
        casti
            .next()
            .filter(|x| x.len() >= 7 && x.chars().all(|c| c.is_ascii_hexdigit()))
            .unwrap_or(cislo)
            .into(),
    )
}

// ---------------------------------------------------------------- súbory

/// Koniec textového súboru: najviac `najviac_b` bajtov, od začiatku riadku.
pub fn citaj_koniec(cesta: &Path, najviac_b: u64) -> io::Result<String> {
    let mut f = fs::File::open(cesta)?;
    let dlzka = f.metadata()?.len();
    let od = dlzka.saturating_sub(najviac_b);
    f.seek(SeekFrom::Start(od))?;
    let mut d = Vec::new();
    f.take(najviac_b).read_to_end(&mut d)?;
    let mut t = String::from_utf8_lossy(&d).into_owned();
    if od > 0 {
        let i = t.find('\n').map_or(t.len(), |i| i + 1);
        t.drain(..i);
    }
    Ok(t)
}

/// Sledovaný súbor: prečíta sa znova len pri zmene veľkosti alebo času zmeny.
#[derive(Debug, Default)]
pub struct Sledovany {
    znamka: Option<(u64, SystemTime)>,
    pub text: String,
}

impl Sledovany {
    /// Obnoví text (koniec súboru, najviac `najviac_b`); vráti `true`, ak sa zmenil.
    pub fn obnov(&mut self, cesta: &Path, najviac_b: u64) -> bool {
        let znamka =
            fs::metadata(cesta).ok().map(|m| (m.len(), m.modified().unwrap_or(SystemTime::UNIX_EPOCH)));
        if znamka == self.znamka {
            return false;
        }
        self.znamka = znamka;
        self.text =
            if znamka.is_some() { citaj_koniec(cesta, najviac_b).unwrap_or_default() } else { String::new() };
        true
    }
}

/// Čas zmeny v sekundách od 1970.
fn cas_zmeny(m: &fs::Metadata) -> u64 {
    m.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
}

// ---------------------------------------------------------------- karta 1: zapísané karty

/// Jedna zapísaná karta zo súboru `zapisane.txt` (riadok ORCHIDEA Zapisovača).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ZapisanaKarta {
    pub cas_unix: u64,
    /// „3 (model, zbernica, veľkosť)“ – ako ho zapísal Zapisovač.
    pub disk: String,
    pub obraz: String,
    pub meno: String,
    pub zberac: bool,
    pub odtlacok: String,
    /// Koniec riadku od R274 (Zapisovač 29. 11.): „ORCHIDEA 59.5 GB“ alebo „nie – …“; starší riadok – prázdne.
    pub druhy_oddiel: String,
}

/// Riadky `cas_unix=<s> · disk <číslo> (<model>, <zbernica>, <veľkosť>) · obraz <súbor> · meno <meno> · zberac áno|nie
/// · odtlacok <hex>[ · druhý oddiel …]` – najnovšie prvé; chybné riadky sa preskočia.
pub fn citaj_zapisane(text: &str) -> Vec<ZapisanaKarta> {
    let mut v: Vec<ZapisanaKarta> = text
        .lines()
        .filter_map(|r| {
            let mut k = ZapisanaKarta::default();
            let mut cas = None;
            for c in r.trim().split(" · ") {
                if let Some(x) = c.strip_prefix("cas_unix=") {
                    cas = x.trim().parse().ok();
                } else if let Some(x) = c.strip_prefix("disk ") {
                    k.disk = x.trim().into();
                } else if let Some(x) = c.strip_prefix("obraz ") {
                    k.obraz = x.trim().into();
                } else if let Some(x) = c.strip_prefix("meno ") {
                    k.meno = x.trim().into();
                } else if let Some(x) = c.strip_prefix("zberac ") {
                    k.zberac = x.trim() == "áno";
                } else if let Some(x) = c.strip_prefix("odtlacok ") {
                    k.odtlacok = x.trim().into();
                } else if let Some(x) = c.strip_prefix("druhý oddiel ") {
                    k.druhy_oddiel = x.trim().into();
                } else if ["hybridný obraz", "HYBRIDNÝ OBRAZ", "na druhý oddiel", "súbory na druhý oddiel"]
                    .iter()
                    .any(|z| c.trim().starts_with(z))
                {
                    // R278: výsledok kopírovania hybridného obrazu (Zapisovač 9e174b5 a od 40f95c2) – k druhému oddielu
                    k.druhy_oddiel = format!("{} · {}", k.druhy_oddiel, c.trim());
                }
            }
            k.cas_unix = cas?;
            Some(k)
        })
        .collect();
    v.sort_by_key(|k| std::cmp::Reverse(k.cas_unix));
    v
}

/// Disk zapísanej karty pre ľudí (pripomienka vlastníka 29. 11.): „3 (Generic STORAGE DEVICE, USB, 62.3 GB)“ →
/// „SD karta v čítačke kariet · 62,3 GB“; iný disk „Skúšobný disk · USB · 32,0 GB“. Pôvodný opis ostáva v tipe.
pub fn popis_disku(disk: &str) -> String {
    let vnutri = disk.split_once('(').and_then(|(_, x)| x.rsplit_once(')')).map(|(x, _)| x);
    let Some(mut casti) = vnutri.map(|v| v.rsplitn(3, ", ")) else { return disk.trim().into() };
    let (Some(velkost), Some(zbernica), Some(model)) = (casti.next(), casti.next(), casti.next()) else {
        return disk.trim().into();
    };
    let (velkost, zbernica, model) = (ciarka(velkost.trim()), zbernica.trim(), model.trim());
    let m = model.to_lowercase();
    let slova: Vec<&str> = m.split(|c: char| !c.is_alphanumeric()).collect();
    let citacka = ["storage device", "card reader", "card-reader", "cardreader", "reader"]
        .iter()
        .any(|x| m.contains(x))
        || slova.iter().any(|s| matches!(*s, "sd" | "sdhc" | "sdxc" | "microsd" | "mmc"));
    if citacka {
        format!("SD karta v čítačke kariet · {velkost}")
    } else if matches!(zbernica, "SD karta" | "MMC") {
        format!("SD karta · {velkost}")
    } else {
        format!("{model} · {zbernica} · {velkost}")
    }
}

/// Stĺpec „Druhý oddiel“: „ORCHIDEA 59.5 GB“ → „ORCHIDEA · 59,5 GB“, „nie – …“ ostane, starší riadok „–“.
pub fn popis_druheho_oddielu(t: &str) -> String {
    let t = t.trim();
    if t.is_empty() {
        return "–".into();
    }
    // R278: „ORCHIDEA 62.0 GB · hybridný obraz: 2 súbory …“ – veľkosť s čiarkou, výsledok hybridu ostane, ako je
    let (oddiel, hybrid) = t.split_once(" · ").map_or((t, None), |(a, b)| (a, Some(b)));
    let oddiel = match oddiel.strip_prefix("ORCHIDEA ") {
        Some(v) => format!("ORCHIDEA · {}", ciarka(v.trim())),
        None => ciarka(oddiel),
    };
    match hybrid {
        Some(h) => format!("{oddiel} · {h}"),
        None => oddiel,
    }
}

// R275: verzie zo súboru `_verzie.txt` (server ho zapisuje do priečinka meraní, synchronizuje sa na PC) –
// odtlačok a čas zostavenia (s od 1970). Okno ich načíta pri zmene súboru ([`nastav_verzie`]).
thread_local! {
    static VERZIE: std::cell::RefCell<Vec<(String, u64)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Riadky `odtlačok | čas zostavenia | druh` (komentáre `#` a chybné riadky sa preskočia).
pub fn rozober_verzie(text: &str) -> Vec<(String, u64)> {
    text.lines()
        .filter(|r| !r.trim_start().starts_with('#'))
        .filter_map(riadok_verzie)
        .map(|(odtlacok, cas, _)| (odtlacok, cas))
        .collect()
}

/// Riadok `_verzie.txt` → (odtlačok, čas zostavenia, druh balíka); chybný `None`.
pub fn riadok_verzie(r: &str) -> Option<(String, u64, &str)> {
    let mut c = r.split('|').map(str::trim);
    let odtlacok = c.next().filter(|o| o.len() >= 7 && o.chars().all(|z| z.is_ascii_hexdigit()))?;
    let cas = c.next()?.parse::<u64>().ok().filter(|&s| s > 0)?;
    Some((odtlacok.to_ascii_lowercase(), cas, c.next().unwrap_or("")))
}

/// Nastaví verzie okna z textu `_verzie.txt`; `vlastna` – odtlačok a čas zostavenia tohto zberača (ak je známy).
pub fn nastav_verzie(text: &str, vlastna: Option<(&str, u64)>) {
    let mut v = rozober_verzie(text);
    if let Some((o, c)) = vlastna.filter(|x| x.1 > 0 && x.0.len() >= 7) {
        v.push((o.to_ascii_lowercase(), c));
    }
    VERZIE.with(|x| *x.borrow_mut() = v);
}

/// Čas zostavenia verzie podľa odtlačku (zhoda prvých 7 znakov – krátky aj dlhý odtlačok).
fn cas_verzie(odtlacok: &str) -> Option<u64> {
    let o = odtlacok.trim().to_ascii_lowercase();
    if o.len() < 7 {
        return None;
    }
    VERZIE.with(|v| {
        v.borrow().iter().find(|(k, _)| k.starts_with(&o) || o.starts_with(k.as_str())).map(|x| x.1)
    })
}

/// „29. 11. 16:42“ (miestny čas SEČ/SELČ), iný rok aj s rokom.
fn datum_verzie(s: u64) -> String {
    let c = miestny(s);
    if c.0 == miestny(teraz_s()).0 {
        format!("{}. {}. {:02}:{:02}", c.2, c.1, c.3, c.4)
    } else {
        format!("{}. {}. {} {:02}:{:02}", c.2, c.1, c.0, c.3, c.4)
    }
}

/// Verzia pre človeka (R275, vlastník 29. 11. 17:29) – **jediné miesto**, kadiaľ idú všetky zobrazenia verzie
/// v okne: dátum a čas zostavenia „29. 11. 16:42“; neznámy odtlačok ostane odtlačkom.
pub fn popis_verzie(odtlacok: &str) -> String {
    cas_verzie(odtlacok).map_or_else(|| odtlacok.trim().to_string(), datum_verzie)
}

/// Verzia tohto zberača pre nadpis okna (vlastník 29. 11. 20:26 – „0.1.0 · 1927798“ nič nehovorí): čas zostavenia
/// je v programe (z CI), netreba `_verzie.txt` – „29. 11. 2026 19:30 (1927798)“; bez času len odtlačok.
pub fn vlastna_verzia_pre_cloveka(odtlacok: &str, cas_s: u64) -> String {
    if cas_s == 0 {
        return odtlacok.trim().to_string();
    }
    let c = miestny(cas_s);
    format!("{}. {}. {} {:02}:{:02} ({})", c.2, c.1, c.0, c.3, c.4, odtlacok.trim())
}

/// Verzia s odtlačkom v zátvorke, kde je miesto (karta aktualizácií): „29. 11. 16:42 (2bd901c)“.
pub fn popis_verzie_s_odtlackom(odtlacok: &str) -> String {
    match cas_verzie(odtlacok) {
        Some(s) => format!("{} ({})", datum_verzie(s), odtlacok.trim()),
        None => odtlacok.trim().to_string(),
    }
}

/// Číslo zariadenia zo začiatku mena „03 RPi 3 B+ kovový chladič“ (farba zariadenia v okne).
pub fn cislo_zariadenia(meno: &str) -> Option<u32> {
    let (c, zvysok) = meno.trim_start().split_once(' ')?;
    (c.len() >= 2 && c.len() <= 3 && c.chars().all(|z| z.is_ascii_digit()) && !zvysok.trim().is_empty())
        .then(|| c.parse().ok())
        .flatten()
}

// ---------------------------------------------------------------- nastavenie zberača (zberac.txt)

/// Riadok nastavenia zberača `kluc=hodnota` (súbor `%APPDATA%\ORCHIDEA\zberac.txt`).
pub fn hodnota_nastavenia<'a>(text: &'a str, kluc: &str) -> Option<&'a str> {
    text.lines().find_map(|r| r.trim().strip_prefix(kluc)?.strip_prefix('=')).map(str::trim)
}

/// Text nastavenia s riadkom `kluc=hodnota` – starý riadok toho kľúča sa nahradí, ostatné riadky (napr.
/// `priecinok=`) ostanú bez zmeny.
pub fn s_nastavenim(text: &str, kluc: &str, hodnota: &str) -> String {
    let mut v: Vec<String> = text
        .lines()
        .filter(|r| r.trim().strip_prefix(kluc).is_none_or(|x| !x.starts_with('=')))
        .map(String::from)
        .collect();
    while v.last().is_some_and(|r| r.trim().is_empty()) {
        v.pop();
    }
    v.push(format!("{kluc}={hodnota}"));
    v.join("\n") + "\n"
}

/// Skrátený odtlačok (prvých 12 znakov).
pub fn skrat(t: &str, n: usize) -> String {
    if t.chars().count() <= n { t.into() } else { t.chars().take(n).collect::<String>() + "…" }
}

// ---------------------------------------------------------------- karta 1: aktualizácie po sieti

/// Stav aktualizácie krabičky (alebo zberača) podľa riadku denníka.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StavAktualizacie {
    Stiahnuta,
    Ponuknuta,
    Stahuje,
    Pripravena,
    Instaluje,
    Potvrdena,
    Zlyhala,
}

impl StavAktualizacie {
    pub fn text(self) -> &'static str {
        match self {
            StavAktualizacie::Stiahnuta => "stiahnutá z GitHubu",
            StavAktualizacie::Ponuknuta => "ponúknutá",
            StavAktualizacie::Stahuje => "sťahuje",
            StavAktualizacie::Pripravena => "pripravená",
            StavAktualizacie::Instaluje => "inštaluje sa",
            StavAktualizacie::Potvrdena => "potvrdená",
            StavAktualizacie::Zlyhala => "zlyhala",
        }
    }
}

/// Udalosť aktualizácie z denníka.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aktualizacia {
    pub cas: Cas,
    /// Riadok mal čas 1970 (hodiny servera pred nastavením) – čas je z predchádzajúceho riadku.
    pub odhad_casu: bool,
    pub krabicka: String,
    pub z_verzie: String,
    pub na_verziu: String,
    pub stav: StavAktualizacie,
    pub poznamka: String,
}

/// Zberač na tomto PC (riadky jeho vlastnej aktualizácie v denníku zberača).
pub const ZBERAC_NA_PC: &str = "zberač na tomto PC";

/// Meno krabičky z denníka („02 X96 Max Plus (46-00-00-00-00-02)“) podľa zoznamu zariadení: „02 X96 Max Plus“.
/// Krabička, ktorú zoznam nepozná, ostane s menom z denníka (bez adresy v zátvorke).
pub fn meno_krabicky(kto: &str, zoznam: &[Zariadenie]) -> String {
    let kto = kto.trim();
    let Some((pred, vnutri)) = kto.strip_suffix(')').and_then(|k| k.rsplit_once(" (")) else {
        return kto.into();
    };
    let z = crate::zoznam::mac(vnutri).and_then(|m| zoznam.iter().find(|z| z.mac == m)).or_else(|| {
        crate::zoznam::seriove(vnutri).and_then(|s| zoznam.iter().find(|z| z.seriove.as_deref() == Some(&*s)))
    });
    match z {
        Some(z) => format!("{:02} {}", z.cislo, z.nazov),
        None => pred.trim().into(),
    }
}

fn prve_slovo(t: &str) -> Option<&str> {
    t.split_whitespace().next()
}

/// Udalosť aktualizácie z textu riadku denníka (bez času).
pub fn udalost(t: &str, zoznam: &[Zariadenie]) -> Option<Aktualizacia> {
    use StavAktualizacie as S;
    let nova = |kto: &str, z: &str, na: &str, stav, poznamka: &str| Aktualizacia {
        cas: (1970, 1, 1, 0, 0, 0),
        odhad_casu: false,
        krabicka: if kto == ZBERAC_NA_PC || kto == "GitHub" {
            kto.into()
        } else {
            meno_krabicky(kto, zoznam)
        },
        z_verzie: z.trim().into(),
        na_verziu: na.trim().into(),
        stav,
        poznamka: poznamka.trim().into(),
    };
    // server: „GitHub: nové vydanie aktualizacia-klic → 1c0d2d9 stiahnuté a overené – ponúkam krabičkám“
    if let Some(r) = t.strip_prefix("GitHub: nové vydanie ") {
        let (vydanie, zvysok) = r.split_once(" → ")?;
        return Some(nova("GitHub", "", prve_slovo(zvysok)?, S::Stiahnuta, vydanie));
    }
    // server: „aktualizacia-klic: GitHub – …/init: No space left on device (os error 28)“
    if let Some((vydanie, chyba)) = t.split_once(": GitHub – ")
        && vydanie.starts_with("aktualizacia")
    {
        let kratko = chyba.rsplit(": ").next().unwrap_or(chyba);
        return Some(nova("GitHub", "", "", S::Zlyhala, &format!("{vydanie}: {kratko}")));
    }
    // R272: zberač na PC sám
    if let Some(r) = t.strip_prefix("nová verzia zberača ")
        && r.contains("prevzatá zo servera")
    {
        return Some(nova(ZBERAC_NA_PC, "", prve_slovo(r)?, S::Pripravena, "prevzatá zo servera a overená"));
    }
    if let Some(r) = t.strip_prefix("zberač sa aktualizuje: ") {
        let (z, zvysok) = r.split_once(" → ")?;
        return Some(nova(ZBERAC_NA_PC, z, prve_slovo(zvysok)?, S::Instaluje, ""));
    }
    // H25: „zberač sa aktualizuje automaticky: abc0001 → beef123 (nečinnosť 12 min) – zavrie sa …“
    if let Some(r) = t.strip_prefix("zberač sa aktualizuje automaticky: ") {
        let (z, zvysok) = r.split_once(" → ")?;
        let dovod = zvysok.split_once(" (").and_then(|(_, d)| d.split_once(')')).map_or("", |(d, _)| d);
        let poznamka = if dovod.is_empty() { "automaticky".into() } else { format!("automaticky ({dovod})") };
        return Some(nova(ZBERAC_NA_PC, z, prve_slovo(zvysok)?, S::Instaluje, &poznamka));
    }
    if let Some(r) = t.strip_prefix("aktualizácia zberača: nová verzia ") {
        return Some(nova(ZBERAC_NA_PC, "", prve_slovo(r)?, S::Pripravena, ""));
    }
    if let Some((kto, r)) = t.split_once(": ponúkam aktualizáciu ") {
        // „a77f37f → 1c0d2d9 (10.4 MB, R264)“
        let (z, zvysok) = r.split_once(" → ")?;
        let objem = zvysok.split_once('(').map_or("", |(_, x)| x.split([',', ')']).next().unwrap_or(""));
        return Some(nova(kto, z, prve_slovo(zvysok)?, S::Ponuknuta, &ciarka(objem)));
    }
    if let Some((kto, r)) = t.split_once(": sťahuje aktualizáciu ") {
        return Some(nova(kto, "", prve_slovo(r)?, S::Stahuje, ""));
    }
    let (kto, r) = t.split_once(": aktualizácia ")?;
    let (na, zvysok) = r.split_once(' ')?;
    if zvysok.starts_with("pripravená") {
        let kedy = zvysok.split_once(" – ").map_or("", |(_, k)| k);
        Some(nova(kto, "", na, S::Pripravena, kedy))
    } else if zvysok.starts_with("potvrdená") {
        Some(nova(kto, "", na, S::Potvrdena, ""))
    } else {
        zvysok.strip_prefix("zlyhala: ").map(|e| nova(kto, "", na, S::Zlyhala, e))
    }
}

/// Udalosti aktualizácií z denníkov (server aj PC), **najnovšie prvé**. Riadky s časom 1970 (hodiny servera ešte
/// nenastavené) dostanú čas predchádzajúceho riadku. „Z verzie“ sa doplní z ponuky tej istej verzie tej istej
/// krabičke. Zberač na PC: „zberač spustený · verzia … X“ po inštalácii X = potvrdená. H90: to isté vydanie
/// stiahnuté z GitHubu znova (server do H90 sťahoval balík krabičiek a zavádzacie súbory každé ~2 min) sa ukáže raz –
/// prvé stiahnutie.
pub fn aktualizacie(denniky: &[(&str, bool)], zoznam: &[Zariadenie]) -> Vec<Aktualizacia> {
    let mut v = Vec::new();
    for &(text, je_pc) in denniky {
        let mut posledny: Option<Cas> = None;
        for (cas, t) in text.lines().filter_map(riadok_dennika) {
            let (cas, odhad) = match (platny(cas), posledny) {
                (true, _) => {
                    posledny = Some(cas);
                    (cas, false)
                }
                (false, Some(p)) => (p, true),
                (false, None) => (cas, true),
            };
            let a = match (je_pc, verzia_spustenia(t)) {
                // spustenie zberača na PC – zatiaľ len značka, potvrdí inštaláciu nižšie
                (true, Some(verzia)) => Some(Aktualizacia {
                    cas,
                    odhad_casu: odhad,
                    krabicka: ZBERAC_NA_PC.into(),
                    z_verzie: String::new(),
                    na_verziu: verzia,
                    stav: StavAktualizacie::Potvrdena,
                    poznamka: "\u{0}spustenie".into(),
                }),
                _ => udalost(t, zoznam).map(|a| Aktualizacia { cas, odhad_casu: odhad, ..a }),
            };
            v.extend(a);
        }
    }
    v.sort_by_key(|a| poradie(a.cas));
    let mut ponuky: HashMap<(String, String), String> = HashMap::new();
    let mut instalovane: HashSet<String> = HashSet::new();
    let mut stiahnute: HashSet<(String, String)> = HashSet::new();
    v.retain_mut(|a| {
        if a.stav == StavAktualizacie::Stiahnuta
            && !stiahnute.insert((a.poznamka.clone(), a.na_verziu.clone()))
        {
            return false;
        }
        let kluc = (a.krabicka.clone(), a.na_verziu.clone());
        if a.poznamka == "\u{0}spustenie" {
            // spustenie bez predošlej inštalácie tej verzie sa neukazuje
            if !instalovane.remove(&a.na_verziu) {
                return false;
            }
            a.poznamka = "beží nová verzia".into();
        }
        match a.stav {
            StavAktualizacie::Ponuknuta | StavAktualizacie::Instaluje if !a.z_verzie.is_empty() => {
                ponuky.insert(kluc, a.z_verzie.clone());
            }
            _ if a.z_verzie.is_empty() => {
                if let Some(z) = ponuky.get(&kluc) {
                    a.z_verzie = z.clone();
                }
            }
            _ => {}
        }
        if a.stav == StavAktualizacie::Instaluje {
            instalovane.insert(a.na_verziu.clone());
        }
        true
    });
    v.reverse();
    v
}

// ---------------------------------------------------------------- karta 2: merania

/// Jedno meranie (priečinok `RRRR-MM-DD HH-MM verzia[ – poznámka][ (n)]` v priečinku krabičky).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meranie {
    pub priecinok: PathBuf,
    pub zaciatok: Cas,
    pub verzia: String,
    /// Meranie dobehlo (HOTOVE.txt) – čas z neho.
    pub hotove: Option<Cas>,
    /// Všetky súbory merania (bez skrytých `.beh`, `.prijate`).
    pub velkost: u64,
    /// Posledná zmena záznamu (s od 1970), 0 = žiadny záznam.
    pub zmena: u64,
    /// Hlavný súbor záznamu (najväčší `.txt` okrem HOTOVE.txt).
    pub zaznam: Option<PathBuf>,
}

/// Meno priečinka merania → (začiatok, odtlačok verzie). Za časom je verzia, ako ju poslala krabička (staršia
/// „1c0d2d9“, od R275 „29. 11. 2026 17_12 · 7a74fa5“), potom môže byť „ – poznámka“ a „ (2)“; odtlačok je
/// posledné slovo verzie.
pub fn rozober_meno_merania(meno: &str) -> Option<(Cas, String)> {
    let b = meno.as_bytes();
    if b.len() < 16 || b[4] != b'-' || b[7] != b'-' || b[10] != b' ' || b[13] != b'-' {
        return None;
    }
    let c = |od: usize, po: usize| meno.get(od..po)?.parse::<u32>().ok();
    let cas = (meno.get(0..4)?.parse().ok()?, c(5, 7)?, c(8, 10)?, c(11, 13)?, c(14, 16)?, 0);
    let mut zvysok = meno.get(16..).unwrap_or("").trim();
    if let Some((pred, n)) = zvysok.rsplit_once(" (")
        && n.strip_suffix(')').is_some_and(|n| !n.is_empty() && n.chars().all(|z| z.is_ascii_digit()))
    {
        zvysok = pred;
    }
    let verzia = zvysok.split(" – ").next().unwrap_or("").split_whitespace().last().unwrap_or("?");
    Some((cas, verzia.into()))
}

/// Priečinky meraní zariadenia (najstaršie prvé).
pub fn merania_zariadenia(koren: &Path, z: &Zariadenie) -> Vec<PathBuf> {
    let mut v: Vec<(String, PathBuf)> = fs::read_dir(koren.join(z.priecinok()))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| {
            let meno = e.file_name().to_string_lossy().into_owned();
            rozober_meno_merania(&meno).map(|_| (meno, e.path()))
        })
        .collect();
    v.sort();
    v.into_iter().map(|(_, p)| p).collect()
}

/// Prečíta priečinok merania (veľkosti, čas zmeny, HOTOVÉ).
pub fn nacitaj_meranie(p: &Path) -> Option<Meranie> {
    let (zaciatok, verzia) = rozober_meno_merania(&p.file_name()?.to_string_lossy())?;
    let mut m = Meranie {
        priecinok: p.to_path_buf(),
        zaciatok,
        verzia,
        hotove: None,
        velkost: 0,
        zmena: 0,
        zaznam: None,
    };
    let mut najvacsi = 0;
    for e in fs::read_dir(p).into_iter().flatten().flatten() {
        let meno = e.file_name().to_string_lossy().into_owned();
        let Ok(md) = e.metadata() else { continue };
        if !md.is_file() || meno.starts_with('.') {
            continue;
        }
        m.velkost += md.len();
        if meno == "HOTOVE.txt" {
            let t = fs::read_to_string(e.path()).unwrap_or_default();
            let cas = t.trim_end().get(t.trim_end().len().saturating_sub(16)..).and_then(cas_z_textu);
            m.hotove = Some(cas.unwrap_or_else(|| miestny(cas_zmeny(&md))));
        } else if meno.ends_with(".txt") {
            m.zmena = m.zmena.max(cas_zmeny(&md));
            if md.len() >= najvacsi {
                najvacsi = md.len();
                m.zaznam = Some(e.path());
            }
        }
    }
    Some(m)
}

/// Stav merania pre ľudí: „hotové 13:05“, „meria – 46 kB, posledný záznam pred 2 min“, „bez správy od 12:40“.
pub fn stav_merania(m: &Meranie, teraz: u64) -> String {
    let dnes = den(miestny(teraz));
    if let Some(h) = m.hotove {
        return format!("hotové {}", kedy(h, dnes));
    }
    if m.zmena == 0 {
        return "začaté, zatiaľ bez záznamu".into();
    }
    let min = teraz.saturating_sub(m.zmena) / 60;
    if min > TICHO_MIN {
        format!("bez správy od {} (HOTOVÉ neprišlo)", kedy(miestny(m.zmena), dnes))
    } else {
        format!("meria – {}, posledný záznam {}", velkost(m.velkost), pred(min))
    }
}

// ---------------------------------------------------------------- karta 3: výsledky meraní

/// Ukazovatele výsledkov (riadky tabuľky karty 3), v tomto poradí vracia [`ukazovatele`].
pub const UKAZOVATELE: [&str; 12] = [
    "Záznamov (posledný)",
    "Teplota začiatok → koniec",
    "Teplota najvyššia",
    "Teplota ustálená",
    "Takt (strop) a výkon",
    "Vyťaženie procesora",
    "HEVC 1080p, 4 vlákna",
    "HEVC 720p, 4 vlákna",
    "H.264 (hardvérový dekodér)",
    "Zvuk HDMI",
    "Obraz HDMI (EDID)",
    "Chyby jadra",
];

/// Text za predponou `pred` po najbližšiu medzeru.
fn slovo_za<'a>(r: &'a str, pred: &str) -> Option<&'a str> {
    r.split_once(pred).and_then(|(_, x)| prve_slovo(x))
}

/// Výsledok HEVC z riadku `film1080 1920×1080: bitová zhoda ✓ (…) · 1 vlákno … · 4 vlákna 29,7 obr./s · …`.
fn hevc(r: &str) -> String {
    let zhoda = if r.contains("bitová zhoda ✓") { "zhoda ✓" } else { "zhoda ✗" };
    let rychlost = slovo_za(r, "4 vlákna ").or_else(|| {
        // menej jadier: posledná rýchlosť v riadku
        r.split(" · ")
            .filter(|c| c.ends_with(" obr./s"))
            .last()
            .and_then(|c| c.split_whitespace().rev().nth(1))
    });
    match rychlost {
        Some(x) => format!("{} obr./s · {zhoda}", ciarka(x)),
        None => zhoda.into(),
    }
}

/// Ukazovatele zo záznamu merania (text súboru `NN-….txt`) – rovnaké poradie ako [`UKAZOVATELE`]; čo v zázname
/// nie je, je „–“. Hľadá sa podľa začiatku riadku a kľúčových slov (nie podľa čísla riadku); pri opakovaní
/// v ďalších záznamoch platí posledný výskyt.
pub fn ukazovatele(zaznam: &str) -> Vec<String> {
    let riadky: Vec<&str> = zaznam.lines().map(str::trim).collect();
    let posledny = |f: &dyn Fn(&str) -> bool| riadky.iter().rev().copied().find(|r| f(r));
    let mut v = vec!["–".to_string(); UKAZOVATELE.len()];
    // 0 záznamy
    let hlavicky: Vec<&&str> = riadky.iter().filter(|r| r.starts_with("ORCHIDEA OS – samomeranie")).collect();
    if let Some(h) = hlavicky.last() {
        v[0] = match h.split_once("· záznam ") {
            Some((_, kt)) => format!("{} (posledný {})", hlavicky.len(), kt.trim()),
            None => hlavicky.len().to_string(),
        };
    }
    // 1 teplota začiatok → koniec: „teplota: 0. min 37.0 · 3. min 40.8 °C“
    if let Some(r) = posledny(&|r| r.starts_with("teplota: ")) {
        let slova: Vec<&str> = r.split_whitespace().collect();
        let hodnoty: Vec<&str> = slova
            .windows(2)
            .filter(|w| w[0] == "min")
            .map(|w| w[1])
            .filter(|x| x.parse::<f64>().is_ok())
            .collect();
        v[1] = match (hodnoty.first(), hodnoty.last()) {
            (Some(a), Some(b)) if hodnoty.len() > 1 => ciarka(&format!("{a} → {b} °C")),
            (Some(a), _) => ciarka(&format!("{a} °C")),
            _ => r.trim_start_matches("teplota: ").into(),
        };
    }
    // 2 najvyššia: „najvyššia 40.8 °C (v 2:01) · najnižšia 36.5 °C“
    if let Some(r) = posledny(&|r| r.starts_with("najvyššia ")) {
        v[2] = ciarka(r.trim_start_matches("najvyššia ").split(" · ").next().unwrap_or(""));
    }
    // 3 ustálená: „ustálená od 2:30 (±0,5 °C okolo 54.6 °C)“ / „ešte sa neustálila – …“
    if let Some(r) = posledny(&|r| r.starts_with("ustálená od ") || r.starts_with("ešte sa neustálila")) {
        v[3] = match (slovo_za(r, "ustálená od "), r.split_once("okolo ")) {
            (Some(od), Some((_, okolo))) => {
                ciarka(&format!("{} od {od}", okolo.trim_end_matches(')').trim()))
            }
            _ => "neustálila sa".into(),
        };
    }
    // 4 takt a výkon: „teplota 53.3 °C · … · strop taktu 1404 MHz · výkon 18 %“ + „výkon: … najviac na 13 % (v 1:00)“
    let strop = posledny(&|r| r.starts_with("teplota ") && r.contains("strop taktu "))
        .and_then(|r| slovo_za(r, "strop taktu "));
    let vykon = posledny(&|r| r.starts_with("výkon: ") && r.contains("najviac na "))
        .and_then(|r| slovo_za(r, "najviac na "));
    v[4] = match (strop, vykon) {
        (Some(s), Some(k)) => format!("strop {s} MHz · výkon najmenej {k} %"),
        (Some(s), None) => format!("strop {s} MHz"),
        (None, Some(k)) => format!("výkon najmenej {k} %"),
        _ => "–".into(),
    };
    // 5 vyťaženie: „vyťaženie procesora: priemer 46 %, najviac 100 %“
    if let Some(r) = posledny(&|r| r.starts_with("vyťaženie procesora: ")) {
        v[5] = r.trim_start_matches("vyťaženie procesora: ").into();
    }
    // 6, 7 HEVC
    for (i, predpona) in [(6, "film1080 "), (7, "film720 ")] {
        if let Some(r) = posledny(&|r| r.starts_with(predpona) && r.contains("bitová zhoda")) {
            v[i] = hevc(r);
        }
    }
    // 8 H.264: „H.264 320×240: 8/8 snímok presne, 42 ms, 320×240“ – posledný výsledok každej skúšky
    let mut h264: Vec<(&str, bool)> = Vec::new();
    for r in riadky.iter().filter(|r| r.starts_with("H.264 ") && r.contains(" snímok presne")) {
        let Some((nazov, vysledok)) = r.split_once(": ") else { continue };
        let presne = prve_slovo(vysledok).and_then(|x| x.split_once('/')).is_some_and(|(a, b)| a == b);
        match h264.iter_mut().find(|(n, _)| *n == nazov) {
            Some(x) => x.1 = presne,
            None => h264.push((nazov, presne)),
        }
    }
    if !h264.is_empty() {
        v[8] = format!("{} z {} skúšok presne", h264.iter().filter(|x| x.1).count(), h264.len());
    } else if riadky.iter().any(|r| r.contains("hardvérový dekodér nenájdený")) {
        v[8] = "dekodér nenájdený".into();
    }
    // 9 zvuk HDMI: „… podtečení 0 · nameraný takt 48000 Hz (…)“
    if let Some(r) = posledny(&|r| r.contains("podtečení ")) {
        let pod = slovo_za(r, "podtečení ").unwrap_or("?");
        v[9] = match slovo_za(r, "nameraný takt ") {
            Some(t) => format!("podtečení {pod} · takt {t} Hz"),
            None => format!("podtečení {pod}"),
        };
    }
    // 10 obraz HDMI: „monitor card0-HDMI-A-1: … · jadro nastavilo 3840x2160 · EDID 256 B · FALOŠNÝ MONITOR (…)“
    if let Some(r) = posledny(&|r| r.starts_with("monitor ") && r.contains("EDID")) {
        let mut c = Vec::new();
        if let Some(x) = slovo_za(r, "jadro nastavilo ") {
            c.push(x.to_string());
        }
        if let Some(x) = slovo_za(r, "EDID ") {
            c.push(format!("EDID {x} B"));
        }
        if r.contains("FALOŠNÝ MONITOR") {
            c.push("falošný monitor".into());
        }
        v[10] = c.join(" · ");
    } else if let Some(r) = posledny(&|r| r.starts_with("Obrazovka ")) {
        v[10] = r.trim_start_matches("Obrazovka").trim().into();
    }
    // 11 chyby jadra: „[   0.356 s] chyba: …“
    let chyby = riadky.iter().filter(|r| r.contains("] chyba:")).count();
    if !hlavicky.is_empty() {
        v[11] = if chyby == 0 { "žiadne".into() } else { format!("{chyby} (pozri celý záznam)") };
    }
    v
}

// ---------------------------------------------------------------- karta 3: hodnotenie krabičky

/// Celkové hodnotenie krabičky (vlastník 29. 11. 17:39).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hodnotenie {
    Super,
    Vynikajuce,
    Dobre,
    Zle,
}

impl Hodnotenie {
    pub fn text(self) -> &'static str {
        match self {
            Hodnotenie::Super => "Super",
            Hodnotenie::Vynikajuce => "Vynikajúce",
            Hodnotenie::Dobre => "Dobré",
            Hodnotenie::Zle => "Zlé",
        }
    }
}

/// Snímková frekvencia filmu – výkon dekódovania sa porovnáva s ňou.
pub const FILM_OBR_S: f64 = 24.0;
/// Priemer stupňov pre „Super“ a „Vynikajúce“.
pub const PRIEMER_SUPER: f64 = 2.75;
pub const PRIEMER_VYNIKAJUCE: f64 = 2.4;
/// Podiel zobrazených snímok filmu A6 pre stupeň 3 a 2.
pub const FILM_PLYNULY: f64 = 0.95;
pub const FILM_TAKMER: f64 = 0.8;

/// Posudok krabičky: celkové hodnotenie, veta „Prečo“ a jednotlivé kritériá (stupeň 3 výborné, 2 dobré,
/// 1 slabšie, 0 zlé; text pre človeka).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Posudok {
    /// `None` – nie je čo hodnotiť (bez dokončeného merania)
    pub hodnotenie: Option<Hodnotenie>,
    pub preco: String,
    pub kriteria: Vec<(u8, String)>,
}

/// Desatinné číslo s čiarkou na jedno miesto („1,9“).
fn jedno_miesto(v: f64) -> String {
    format!("{v:.1}").replace('.', ",")
}

/// Kritérium výkonu HEVC (obr./s a zhoda) voči filmu 24 obr./s.
fn kriterium_hevc(nazov: &str, bunka: &str) -> Option<(u8, String)> {
    if bunka.contains('✗') {
        return Some((0, format!("chybné dekódovanie {nazov}")));
    }
    let v = bunka.split_whitespace().next().and_then(cislo)?;
    let pomer = jedno_miesto(v / FILM_OBR_S);
    Some(if v >= 2.0 * FILM_OBR_S {
        (3, format!("{nazov} {pomer}× rýchlejšie než film (2× rezerva)"))
    } else if v >= FILM_OBR_S {
        (2, format!("{nazov} {pomer}× rýchlejšie než film – stačí"))
    } else {
        (1, format!("{nazov} na plynulý film nestačí ({pomer}× filmu)"))
    })
}

/// Hodnotenie krabičky podľa pravidiel z ukazovateľov posledného dokončeného merania ([`ukazovatele`]) a
/// posledného výsledku filmu A6 (`FILM_VYSLEDOK …` z prehľadu). Chýbajúci údaj sa nepočíta.
pub fn posudok(u: &[String], film: Option<&str>) -> Posudok {
    let bunka = |i: usize| u.get(i).map(String::as_str).filter(|x| !x.trim().is_empty() && *x != "–");
    let mut k: Vec<(u8, String)> = Vec::new();
    let mut poznamky: Vec<String> = Vec::new();
    // teplota najvyššia
    if let Some(c) = bunka(2).and_then(|b| b.split_whitespace().next()).and_then(cislo) {
        let c0 = format!("{c:.0}");
        k.push(if c < 50.0 {
            (3, format!("chladná (najviac {c0} °C)"))
        } else if c < 60.0 {
            (2, format!("mierne teplá (najviac {c0} °C)"))
        } else if c < 70.0 {
            (1, format!("teplá (najviac {c0} °C)"))
        } else {
            (0, format!("prehrieva sa – nad stropom 70 °C ({c0} °C)"))
        });
    }
    // HEVC
    k.extend(bunka(6).and_then(|b| kriterium_hevc("HEVC 1080p", b)));
    k.extend(bunka(7).and_then(|b| kriterium_hevc("HEVC 720p", b)));
    // H.264 hardvér: „n z m skúšok presne“
    match bunka(8) {
        Some("dekodér nenájdený") => poznamky.push("hardvérový H.264 zatiaľ nie".into()),
        Some(b) => {
            let mut s = b.split_whitespace();
            if let (Some(n), Some(m)) =
                (s.next().and_then(|x| x.parse::<u32>().ok()), s.nth(1).and_then(|x| x.parse::<u32>().ok()))
                && m > 0
            {
                k.push(if n == m {
                    (3, format!("hardvérový H.264 všetkých {m} skúšok presne"))
                } else if 2 * n >= m {
                    (2, format!("hardvérový H.264 {n} z {m} skúšok presne"))
                } else {
                    (1, format!("hardvérový H.264 len {n} z {m} skúšok presne"))
                });
            }
        }
        None => {}
    }
    // zvuk HDMI: „podtečení 0 · takt …“
    if let Some(n) = bunka(9).and_then(|b| slovo_za(b, "podtečení ")).and_then(|x| x.parse::<u32>().ok()) {
        k.push(if n == 0 {
            (3, "zvuk bez výpadkov".into())
        } else {
            (0, format!("výpadky zvuku ({n}×)"))
        });
    }
    // chyby jadra: „žiadne“ / „2 (pozri celý záznam)“
    match bunka(11) {
        Some("žiadne") => k.push((3, "jadro bez chýb".into())),
        Some(b) => {
            if let Some(n) = b.split_whitespace().next().and_then(|x| x.parse::<u32>().ok()) {
                k.push(if n <= 3 {
                    (2, format!("pár hlásení jadra ({n})"))
                } else {
                    (1, format!("veľa hlásení jadra ({n})"))
                });
            }
        }
        None => {}
    }
    // film A6
    if let Some(f) = film.and_then(|f| f.find("FILM_VYSLEDOK").map(|i| &f[i..])) {
        let pole = |kl: &str| {
            f.split_whitespace().find_map(|x| x.split_once('=').filter(|(a, _)| *a == kl).map(|(_, b)| b))
        };
        let cele = |kl: &str| pole(kl).and_then(|x| x.parse::<f64>().ok());
        let zobrazenych = cele("zobrazenych");
        let z_koľkých = cele("dekodovanych").or_else(|| cele("paketov")).filter(|&x| x > 0.0);
        match (pole("stav"), zobrazenych.zip(z_koľkých)) {
            (Some("ok"), Some((z, d))) => {
                let podiel = z / d;
                let pct = format!("{:.0}", podiel * 100.0);
                k.push(if podiel >= FILM_PLYNULY {
                    (3, format!("film A6 plynulý ({pct} % snímok)"))
                } else if podiel >= FILM_TAKMER {
                    (2, format!("film A6 takmer plynulý ({pct} % snímok)"))
                } else {
                    (1, format!("prehrávanie trhá – {pct} % snímok"))
                });
            }
            (Some("ok"), None) => {}
            (Some(_), _) => k.push((0, "film A6 zlyhal".into())),
            (None, _) => {}
        }
    }
    if k.is_empty() {
        return Posudok { hodnotenie: None, preco: poznamky.join(", "), kriteria: k };
    }
    let priemer = k.iter().map(|x| f64::from(x.0)).sum::<f64>() / k.len() as f64;
    let najhorsi = k.iter().map(|x| x.0).min().unwrap_or(3);
    let hodnotenie = if najhorsi == 0 {
        Hodnotenie::Zle
    } else if najhorsi == 1 {
        Hodnotenie::Dobre
    } else if priemer >= PRIEMER_SUPER {
        Hodnotenie::Super
    } else if priemer >= PRIEMER_VYNIKAJUCE {
        Hodnotenie::Vynikajuce
    } else {
        Hodnotenie::Dobre
    };
    let mut silne: Vec<&str> = k.iter().filter(|x| x.0 == 3).map(|x| x.1.as_str()).collect();
    silne.extend(k.iter().filter(|x| x.0 == 2).map(|x| x.1.as_str()));
    silne.extend(poznamky.iter().map(String::as_str));
    let slabe: Vec<&str> = k.iter().filter(|x| x.0 <= 1).map(|x| x.1.as_str()).collect();
    let mut preco = silne.join(", ");
    if !slabe.is_empty() {
        if !preco.is_empty() {
            preco += "; ";
        }
        preco += &format!("slabšie: {}", slabe.join(", "));
    }
    Posudok { hodnotenie: Some(hodnotenie), preco, kriteria: k }
}

// ---------------------------------------------------------------- karta Grafy: rozbor záznamu

/// Číslo zo záznamu (bodka aj čiarka): „41.0“, „32,9“.
fn cislo(t: &str) -> Option<f64> {
    let t = t.trim().replace(',', ".");
    let v: f64 = t.parse().ok()?;
    v.is_finite().then_some(v)
}

/// Čas krivky `m:ss` alebo `h:mm:ss` (ako `samomeranie::cas`) → sekundy.
fn sekundy_krivky(t: &str) -> Option<u32> {
    let c: Vec<u32> = t.split(':').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    match c[..] {
        [m, s] if s < 60 => Some(m * 60 + s),
        [h, m, s] if m < 60 && s < 60 => Some(h * 3600 + m * 60 + s),
        _ => None,
    }
}

/// Krivka teploty záznamu (sekundy od začiatku merania, °C) z tabuľky „KRIVKA TEPLOTY“ samomerania
/// (`samomeranie::tabulka` – riadok `    0:32    37.0 °C   100 %   1400 /   600 MHz …`, platí posledná tabuľka).
/// Záznam bez tabuľky: body z riadku súhrnu „teplota: 0. min 41.0 · 3. min 44.5 °C“. Bod bez snímača („–“) chýba.
pub fn krivka_teploty(zaznam: &str) -> Vec<(u32, f64)> {
    let riadky: Vec<&str> = zaznam.lines().map(str::trim).collect();
    if let Some(i) = riadky.iter().rposition(|r| r.contains("KRIVKA TEPLOTY")) {
        let mut v = Vec::new();
        for r in riadky[i + 1..].iter().skip_while(|r| r.starts_with("čas")) {
            let mut slova = r.split_whitespace();
            let Some(s) = slova.next().and_then(sekundy_krivky) else { break };
            if let Some(c) = slova.next().and_then(cislo) {
                v.push((s, c));
            }
        }
        if !v.is_empty() {
            return v;
        }
    }
    let Some(r) = riadky.iter().rev().find(|r| r.starts_with("teplota: ")) else { return Vec::new() };
    let slova: Vec<&str> = r.split_whitespace().collect();
    slova
        .windows(3)
        .filter(|w| w[1] == "min")
        .filter_map(|w| Some((w[0].strip_suffix('.')?.parse::<u32>().ok()? * 60, cislo(w[2])?)))
        .collect()
}

/// Čo potrebujú grafy z jedného záznamu merania.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RozborZaznamu {
    pub krivka: Vec<(u32, f64)>,
    /// Najvyššia teplota merania (súhrn „najvyššia 57.0 °C“, inak najvyšší bod krivky).
    pub najvyssia: Option<f64>,
    /// HEVC 1080p, 4 vlákna (obr./s) – pri menej jadrách posledná rýchlosť v riadku.
    pub hevc_1080: Option<f64>,
}

/// Rozbor záznamu pre karty Výsledky a Grafy.
pub fn rozbor_zaznamu(zaznam: &str) -> RozborZaznamu {
    let krivka = krivka_teploty(zaznam);
    let riadky: Vec<&str> = zaznam.lines().map(str::trim).collect();
    let najvyssia = riadky
        .iter()
        .rev()
        .find_map(|r| r.strip_prefix("najvyššia ").and_then(|x| prve_slovo(x)).and_then(cislo))
        .or_else(|| krivka.iter().map(|b| b.1).reduce(f64::max));
    let hevc_1080 = riadky
        .iter()
        .rev()
        .find(|r| r.starts_with("film1080 ") && r.contains("bitová zhoda"))
        .and_then(|r| {
            slovo_za(r, "4 vlákna ").or_else(|| {
                r.split(" · ")
                    .filter(|c| c.ends_with(" obr./s"))
                    .last()
                    .and_then(|c| c.split_whitespace().rev().nth(1))
            })
        })
        .and_then(cislo);
    RozborZaznamu { krivka, najvyssia, hevc_1080 }
}

// ---------------------------------------------------------------- karta 4: denník pre ľudí

/// Čas riadku denníka: „12:57:11“ dnes, inak „28. 11. 12:57:11“; neplatný čas (hodiny ešte nenastavené) „–“.
pub fn cas_dennika(c: Cas, dnes: Den) -> String {
    if !platny(c) {
        "–".into()
    } else if den(c) == dnes {
        format!("{:02}:{:02}:{:02}", c.3, c.4, c.5)
    } else {
        format!("{}. {}. {:02}:{:02}:{:02}", c.2, c.1, c.3, c.4, c.5)
    }
}

/// Text riadku denníka s menom krabičky ako „NN Názov“ (zo zoznamu zariadení) namiesto „01 Amediatech X96 Max
/// Plus (02-00-00-00-00-01)“ – okno nikde neukazuje model z jadra ani MAC adresu. Riadok bez krabičky ostane.
pub fn ludsky_riadok(t: &str, zoznam: &[Zariadenie]) -> String {
    for oddelovac in ["): ", ") · "] {
        if let Some((kto, zvysok)) = t.split_once(oddelovac) {
            let kto = format!("{kto})");
            let vnutri = kto.rsplit_once(" (").map(|(_, x)| x.trim_end_matches(')')).unwrap_or("");
            if crate::zoznam::mac(vnutri).is_some() || crate::zoznam::seriove(vnutri).is_some() {
                let sep = &oddelovac[1..];
                return format!("{}{sep}{zvysok}", meno_krabicky(&kto, zoznam));
            }
        }
    }
    t.into()
}

// ---------------------------------------------------------------- karta 3: hlásenia krabičiek

/// Hlásenie krabičky z prehľadu (`_prehlad.txt`, `_prehlad-servera.txt`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hlasenie {
    pub cas: Cas,
    pub krabicka: String,
    pub text: String,
}

/// Riadok prehľadu `RRRR-MM-DD HH:MM · kto · text` → (čas, kto, text).
fn riadok_prehladu(r: &str) -> Option<(Cas, &str, &str)> {
    let cas = cas_z_textu(r.get(..16)?)?;
    let (kto, text) = r.get(16..)?.strip_prefix(" · ")?.split_once(" · ")?;
    Some((cas, kto, text.trim_end()))
}

/// Výsledok filmu pre ľudí z `FILM_VYSLEDOK cas_s=… zobrazenych=… stav=ok` – dvojice kľúč=hodnota v ľubovoľnom
/// poradí; nové polia (od 29. 11. `zahodenych`, `obnoveni`, `bez_snimky`) sa ukážu, ak sú v riadku.
pub fn popis_filmu(t: &str) -> String {
    let Some(i) = t.find("FILM_VYSLEDOK") else { return t.into() };
    let pole = |k: &str| {
        t[i..].split_whitespace().find_map(|x| x.split_once('=').filter(|(a, _)| *a == k).map(|(_, b)| b))
    };
    let p = |k: &str| pole(k).unwrap_or("?");
    let z = match pole("dekodovanych") {
        Some(d) => format!("zobrazených {} z {d} dekódovaných", p("zobrazenych")),
        None => format!("zobrazených {} z {}", p("zobrazenych"), p("paketov")),
    };
    let mut c = vec![format!("prehrávanie {} s", ciarka(p("cas_s"))), z];
    for (k, nazov) in [
        ("vynechanych", "vynechaných"),
        ("chybnych", "chybných"),
        ("zahodenych", "zahodených"),
        ("obnoveni", "obnovení"),
        ("bez_snimky", "bez snímky"),
    ] {
        if let Some(v) = pole(k) {
            c.push(format!("{nazov} {v}"));
        }
    }
    c.push(format!("teplota {} °C", ciarka(p("teplota")).replace('-', " – ")));
    c.push(format!("stav {}", p("stav")));
    format!("{}{}", &t[..i], c.join(" · "))
}

/// Posledné hlásenia krabičiek o skúške filmu (A6) a Domove (A8): pre každú krabičku posledný riadok filmu, posledný
/// výsledok filmu (ak posledný riadok výsledkom nie je) a posledný riadok Domova. Zoradené podľa krabičky a času.
pub fn hlasenia_krabiciek(prehlady: &[&str], zoznam: &[Zariadenie]) -> Vec<Hlasenie> {
    // (krabička, druh) → hlásenie; druh 0 film, 1 výsledok filmu, 2 Domov
    let mut m: HashMap<(String, u8), Hlasenie> = HashMap::new();
    for text in prehlady {
        for (cas, kto, t) in text.lines().filter_map(riadok_prehladu) {
            let druh = if t.starts_with("film (A6)") {
                0
            } else if t.starts_with("TV (A8)") {
                2
            } else {
                continue;
            };
            let h = Hlasenie { cas, krabicka: meno_krabicky(kto, zoznam), text: t.into() };
            let vysledok = t.contains("FILM_VYSLEDOK");
            for d in [Some(druh), (druh == 0 && vysledok).then_some(1)].into_iter().flatten() {
                let k = (h.krabicka.clone(), d);
                if m.get(&k).is_none_or(|x| poradie(x.cas) <= poradie(cas)) {
                    m.insert(k, h.clone());
                }
            }
        }
    }
    // výsledok rovnaký ako posledný riadok filmu sa neopakuje
    let mut v: Vec<((String, u8), Hlasenie)> = m.clone().into_iter().collect();
    v.retain(|((k, d), h)| *d != 1 || m.get(&(k.clone(), 0)).is_none_or(|p| p != h));
    v.sort_by(|a, b| {
        (a.0.0.as_str(), poradie(a.1.cas), a.0.1).cmp(&(b.0.0.as_str(), poradie(b.1.cas), b.0.1))
    });
    v.into_iter().map(|(_, h)| h).collect()
}

// ---------------------------------------------------------------- karta 4: denník, štatistiky, spotreba

/// Malé písmená bez diakritiky (hľadanie „potvrdena“ nájde „potvrdená“).
pub fn bez_diakritiky(t: &str) -> String {
    t.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'ä' => 'a',
            'č' => 'c',
            'ď' => 'd',
            'é' | 'ě' => 'e',
            'í' => 'i',
            'ĺ' | 'ľ' => 'l',
            'ň' => 'n',
            'ó' | 'ô' | 'ö' => 'o',
            'ŕ' | 'ř' => 'r',
            'š' => 's',
            'ť' => 't',
            'ú' | 'ů' | 'ü' => 'u',
            'ý' => 'y',
            'ž' => 'z',
            c => c,
        })
        .collect()
}

/// Posledných `n` riadkov, ktoré obsahujú `hladaj` (bez ohľadu na veľké písmená a diakritiku); najnovšie dole.
pub fn filtruj<'a>(riadky: impl DoubleEndedIterator<Item = &'a str>, hladaj: &str, n: usize) -> Vec<&'a str> {
    let h = bez_diakritiky(hladaj.trim());
    let mut v: Vec<&str> = riadky
        .rev()
        .filter(|r| !r.trim().is_empty() && (h.is_empty() || bez_diakritiky(r).contains(&h)))
        .take(n)
        .collect();
    v.reverse();
    v
}

/// Štatistika meraní jednej krabičky.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Statistika {
    pub spolu: usize,
    pub dnes: usize,
    pub hotovych: usize,
    pub objem: u64,
}

/// Štatistika z priečinkov meraní krabičky.
pub fn statistika(merania: &[PathBuf], dnes: Den) -> Statistika {
    let mut s = Statistika::default();
    for m in merania.iter().filter_map(|p| nacitaj_meranie(p)) {
        s.spolu += 1;
        s.dnes += usize::from(den(m.zaciatok) == dnes);
        s.hotovych += usize::from(m.hotove.is_some());
        s.objem += m.velkost;
    }
    s
}

/// Slová, podľa ktorých je riadok denníka chybou (malé písmená).
pub const ZNAKY_CHYBY: [&str; 7] = ["zlyhal", "chyba", "no space", "nedá", "nepodarilo", "nesedí", "error"];

/// Dnešok v denníkoch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dnes {
    /// Potvrdené aktualizácie (krabička a verzia – každá raz).
    pub potvrdenych: usize,
    /// Riadky s chybou.
    pub chyb: usize,
}

/// Dnešné potvrdené aktualizácie a riadky s chybou v denníkoch (zberač aj server).
pub fn dnes_v_dennikoch(denniky: &[&str], dnes: Den, zoznam: &[Zariadenie]) -> Dnes {
    let mut potvrdene = HashSet::new();
    let mut d = Dnes::default();
    for (_, t) in
        denniky.iter().flat_map(|x| x.lines()).filter_map(riadok_dennika).filter(|(c, _)| den(*c) == dnes)
    {
        if let Some(a) = udalost(t, zoznam).filter(|a| a.stav == StavAktualizacie::Potvrdena) {
            potvrdene.insert((a.krabicka, a.na_verziu));
        }
        let t = t.to_lowercase();
        d.chyb += usize::from(ZNAKY_CHYBY.iter().any(|z| t.contains(z)));
    }
    d.potvrdenych = potvrdene.len();
    d
}

/// Týždenná spotreba limitu z poľa okna: celé číslo 0–100 (môže mať „%“).
pub fn precitaj_spotrebu(t: &str) -> Result<u8, String> {
    match t.trim().trim_end_matches('%').trim().parse::<u32>() {
        Ok(n) if n <= 100 => Ok(n as u8),
        _ => Err("Zadajte celé číslo od 0 do 100 (percentá týždennej spotreby).".into()),
    }
}

/// Riadok súboru spotreby: `RRRR-MM-DD HH:MM  týždeň N %`.
pub fn riadok_spotreby(c: Cas, n: u8) -> String {
    format!("{:04}-{:02}-{:02} {:02}:{:02}  týždeň {n} %\r\n", c.0, c.1, c.2, c.3, c.4)
}

/// Pripíše riadok spotreby do `_spotreba-limitu.txt` v koreni priečinka MERANIA (súbor sa nikam neprenáša).
pub fn uloz_spotrebu(koren: &Path, c: Cas, n: u8) -> io::Result<()> {
    let mut f =
        fs::OpenOptions::new().create(true).append(true).open(koren.join(crate::subory::SPOTREBA_LIMITU))?;
    f.write_all(riadok_spotreby(c, n).as_bytes())
}

/// Posledných `n` uložených riadkov spotreby (najnovší dole).
pub fn posledne_spotreby(koren: &Path, n: usize) -> Vec<String> {
    let t = citaj_koniec(&koren.join(crate::subory::SPOTREBA_LIMITU), 64 << 10).unwrap_or_default();
    filtruj(t.lines(), "", n).into_iter().map(String::from).collect()
}

// ---------------------------------------------------------------- ikona

/// Je bod (x, y) v tvare vrstvy ikony?
type Tvar = dyn Fn(f64, f64) -> bool;

/// Ikona zberača `n`×`n` (body 0xAARRGGBB, riadky zhora): tmavozelený zaoblený štvorec s piatimi lupeňmi kvetu
/// (orchidea) a svetlým stredom – vlastná kresba, vyhladená 4×4 vzorkami na bod.
pub fn ikona(n: usize) -> Vec<u32> {
    let n_f = n as f64;
    let stred = n_f / 2.0;
    let mut body = vec![0u32; n * n];
    // (farba, je bod tvaru v tejto vrstve?) – neskoršia vrstva prekryje skoršiu
    let pozadie = move |x: f64, y: f64| {
        let r = n_f * 0.22;
        let (dx, dy) = ((x - stred).abs() - (stred - r), (y - stred).abs() - (stred - r));
        dx.max(0.0).hypot(dy.max(0.0)) <= r && dx.max(dy) <= r
    };
    let lupen = move |x: f64, y: f64| {
        (0..5).any(|i| {
            let uhol = -std::f64::consts::FRAC_PI_2 + f64::from(i) * std::f64::consts::TAU / 5.0;
            let (cx, cy) = (stred + uhol.cos() * n_f * 0.2, stred + uhol.sin() * n_f * 0.2);
            let (px, py) = (x - cx, y - cy);
            let (u, v) = (px * uhol.cos() + py * uhol.sin(), -px * uhol.sin() + py * uhol.cos());
            (u / (n_f * 0.19)).powi(2) + (v / (n_f * 0.12)).powi(2) <= 1.0
        })
    };
    let jadro = move |x: f64, y: f64| (x - stred).hypot(y - stred) <= n_f * 0.1;
    let vrstvy: [(u32, &Tvar); 3] = [(0x0F_1C_15, &pozadie), (0x6F_D0_8C, &lupen), (0xF4_F0_D8, &jadro)];
    for y in 0..n {
        for x in 0..n {
            let (mut r, mut g, mut b, mut a) = (0.0, 0.0, 0.0, 0.0);
            for sy in 0..4 {
                for sx in 0..4 {
                    let (fx, fy) =
                        (x as f64 + (f64::from(sx) + 0.5) / 4.0, y as f64 + (f64::from(sy) + 0.5) / 4.0);
                    if let Some((f, _)) = vrstvy.iter().rev().find(|(_, t)| t(fx, fy)) {
                        r += f64::from(f >> 16 & 0xFF);
                        g += f64::from(f >> 8 & 0xFF);
                        b += f64::from(f & 0xFF);
                        a += 1.0;
                    }
                }
            }
            if a > 0.0 {
                let k = |c: f64| (c / a).round() as u32;
                body[y * n + x] = (((a / 16.0 * 255.0).round() as u32) << 24) | k(r) << 16 | k(g) << 8 | k(b);
            }
        }
    }
    body
}

#[cfg(test)]
mod skusky {
    #[test]
    fn vlastna_verzia_v_nadpise() {
        // 1795977029 s = 29. 11. 2026 18:30:29 UTC = 19:30 SEČ
        assert_eq!(
            super::vlastna_verzia_pre_cloveka("1927798", 1_795_977_029),
            "29. 11. 2026 19:30 (1927798)"
        );
        assert_eq!(super::vlastna_verzia_pre_cloveka("vyvojova", 0), "vyvojova");
    }

    use super::*;

    fn docasny(meno: &str) -> PathBuf {
        let zaklad = if cfg!(target_family = "wasm") { PathBuf::from(".") } else { std::env::temp_dir() };
        let n = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let d = zaklad.join(format!("orchidea-prehlad-{meno}-{n}"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn zoznam() -> Vec<Zariadenie> {
        crate::zoznam::citaj(
            "1 | 02:00:00:00:00:01 | ODROID C4\n2 | 02:00:00:00:00:02 | X96 Max Plus\n\
             3 | 02:00:00:00:00:03 | RPi 3 B+ | 0000000000000003\n",
        )
    }

    #[test]
    fn cas_a_cisla() {
        assert_eq!(cas_z_textu("2026-11-29 13:05:07"), Some((2026, 11, 29, 13, 5, 7)));
        assert_eq!(cas_z_textu("2026-11-29 13:05"), Some((2026, 11, 29, 13, 5, 0)));
        assert_eq!(cas_z_textu("2026-13-29 13:05"), None);
        assert_eq!(cas_z_textu("cas_unix=1"), None);
        assert_eq!(riadok_dennika("2026-11-29 13:05:07  ahoj\r"), Some(((2026, 11, 29, 13, 5, 7), "ahoj")));
        assert_eq!(riadok_dennika("krátky"), None);
        assert_eq!(kedy((2026, 11, 29, 9, 5, 0), (2026, 11, 29)), "09:05");
        assert_eq!(kedy((2026, 11, 28, 9, 5, 0), (2026, 11, 29)), "28. 11. 09:05");
        assert_eq!(kedy((2025, 1, 2, 9, 5, 0), (2026, 11, 29)), "2. 1. 2025 09:05");
        assert_eq!(pred(0), "práve teraz");
        assert_eq!(pred(125), "pred 2 h 5 min");
        assert_eq!(
            (velkost(830), velkost(47_000), velkost(2_500_000)),
            ("830 B".into(), "46 kB".into(), "2,4 MB".into())
        );
        assert_eq!(ciarka("37.0 → 40.8 °C (v 2:01), R264 1.2."), "37,0 → 40,8 °C (v 2:01), R264 1,2.");
        // 28. 11. 2026 21:22:22 UTC = 22:22:22 SEČ
        assert_eq!(miestny(1_795_900_942), (2026, 11, 28, 22, 22, 22));
        assert!(poradie((2026, 11, 29, 0, 0, 1)) > poradie((2026, 11, 28, 23, 59, 59)));
    }

    #[test]
    fn zapisane_karty() {
        let t = "cas_unix=1795900942 · disk 3 (Generic STORAGE DEVICE, USB, 31,9 GB) · obraz sklenik-rpi.img · meno \
                 dielna · zberac áno · odtlacok 0123456789abcdef0123\r\n\
                 nezmysel\r\n\
                 cas_unix=1795990000 · disk 4 (SD karta, SD, 64,0 GB) · obraz sklenik.zip · meno – · zberac nie · \
                 odtlacok ff\r\n";
        let v = citaj_zapisane(t);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].cas_unix, 1_795_990_000, "najnovšia hore");
        assert_eq!(v[1].disk, "3 (Generic STORAGE DEVICE, USB, 31,9 GB)");
        assert_eq!(
            (v[1].obraz.as_str(), v[1].meno.as_str(), v[1].zberac),
            ("sklenik-rpi.img", "dielna", true)
        );
        assert!(!v[0].zberac);
        assert_eq!(v[1].druhy_oddiel, "", "starší riadok bez druhého oddielu");
        assert_eq!(skrat(&v[1].odtlacok, 12), "0123456789ab…");
        // R274: koniec riadku „ · druhý oddiel …“
        let r = "cas_unix=5 · disk 3 (Generic STORAGE DEVICE, USB, 62.3 GB) · obraz o.img · meno – · zberac áno · \
                 odtlacok ab · druhý oddiel ORCHIDEA 59.5 GB\r\n\
                 cas_unix=4 · disk 3 (X, USB, 8.0 GB) · obraz o.img · meno – · zberac áno · odtlacok ab · druhý oddiel \
                 nie – sektor 4096 B\r\n";
        let v = citaj_zapisane(r);
        assert_eq!(
            (v[0].druhy_oddiel.as_str(), v[1].druhy_oddiel.as_str()),
            ("ORCHIDEA 59.5 GB", "nie – sektor 4096 B")
        );
        assert_eq!(popis_druheho_oddielu(&v[0].druhy_oddiel), "ORCHIDEA · 59,5 GB");
        assert_eq!(popis_druheho_oddielu(&v[1].druhy_oddiel), "nie – sektor 4096 B");
        assert_eq!(popis_druheho_oddielu(""), "–");
        // R278: výsledok hybridného obrazu za druhým oddielom
        let r = "cas_unix=6 · disk 3 (X, USB, 62.3 GB) · obraz k.zip · meno – · zberac áno · odtlacok ab · druhý oddiel \
                 ORCHIDEA 62.0 GB · hybridný obraz: 2 súbory na druhom oddiele, 224 MB, skontrolované čítaním\r\n\
                 cas_unix=5 · disk 3 (X, USB, 62.3 GB) · obraz k.zip · meno – · zberac áno · odtlacok ab · druhý oddiel \
                 ORCHIDEA 62.0 GB · súbory na druhý oddiel nie – HYBRID/a.sqfs: Access is denied. (os error 5)\r\n";
        let v = citaj_zapisane(r);
        assert_eq!(
            popis_druheho_oddielu(&v[0].druhy_oddiel),
            "ORCHIDEA · 62,0 GB · hybridný obraz: 2 súbory na druhom oddiele, 224 MB, skontrolované čítaním"
        );
        assert!(popis_druheho_oddielu(&v[1].druhy_oddiel).ends_with("(os error 5)"));
        assert_eq!(v[0].odtlacok, "ab");
        assert_eq!(skrat("ff", 12), "ff");
    }

    #[test]
    fn aktualizacie_z_dennikov() {
        let server = "\
2026-11-29 12:57:11  GitHub: nové vydanie aktualizacia-klic → 1c0d2d9 stiahnuté a overené – ponúkam krabičkám
2026-11-29 12:57:22  01 ODROID C4 (02-00-00-00-00-01): ponúkam aktualizáciu a77f37f → 1c0d2d9 (10.4 MB, R264)
2026-11-29 12:59:30  GitHub: nové vydanie aktualizacia-klic → 1c0d2d9 stiahnuté a overené – ponúkam krabičkám
2026-11-29 12:57:22  01 ODROID C4 (02-00-00-00-00-01): sťahuje aktualizáciu 1c0d2d9
2026-11-29 12:57:32  01 ODROID C4 (02-00-00-00-00-01): aktualizácia 1c0d2d9 pripravená na karte – reštart hneď
1970-01-01 00:00:04  zberač spustený · verzia 0.1.0 · 1c0d2d9 · priečinok /x · zariadení v zozname 3 · kľúč domácnosti ✓
1970-01-01 00:00:11  01 Amediatech X96 Max Plus (02-00-00-00-00-01): aktualizácia 1c0d2d9 potvrdená (beží, zberač odpovedá)
2026-11-29 13:00:01  09 Neznáma (02-00-00-00-00-09): ponúkam aktualizáciu a77f37f → 1c0d2d9 (10.4 MB, R264)
2026-11-29 13:00:12  09 Neznáma (02-00-00-00-00-09): aktualizácia 1c0d2d9 zlyhala: spojenie: Network unreachable (os error 101) (skúsi sa znova o 5 min)
2026-11-29 13:01:37  aktualizacia-klic: GitHub – /run/x/.nove-klic-aarch64/init: No space left on device (os error 28)
2026-11-29 13:02:00  03 RPi 3 B+ (02-00-00-00-00-03) · 1a2b · 17 kB do 20-RPi.txt
";
        let pc = "\
2026-11-29 13:10:00  nová verzia zberača beef123 prevzatá zo servera a overená – nainštaluje sa kliknutím v okne alebo pri ďalšom spustení
2026-11-29 13:11:00  zberač sa aktualizuje: abc0001 → beef123 – zavrie sa a o pár sekúnd sa spustí nová verzia
2026-11-29 13:11:09  zberač spustený · verzia 0.1.0 · beef123 · priečinok X · zariadení v zozname 3 · kľúč domácnosti ✓
2026-11-29 14:00:00  zberač spustený · verzia 0.1.0 · beef123 · priečinok X · zariadení v zozname 3 · kľúč domácnosti ✓
";
        let v = aktualizacie(&[(server, false), (pc, true)], &zoznam());
        let stavy: Vec<(&str, &str, &str, &str)> = v
            .iter()
            .map(|a| (a.krabicka.as_str(), a.z_verzie.as_str(), a.na_verziu.as_str(), a.stav.text()))
            .collect();
        assert_eq!(
            stavy,
            vec![
                (ZBERAC_NA_PC, "abc0001", "beef123", "potvrdená"),
                (ZBERAC_NA_PC, "abc0001", "beef123", "inštaluje sa"),
                (ZBERAC_NA_PC, "", "beef123", "pripravená"),
                ("GitHub", "", "", "zlyhala"),
                ("09 Neznáma", "a77f37f", "1c0d2d9", "zlyhala"),
                ("09 Neznáma", "a77f37f", "1c0d2d9", "ponúknutá"),
                ("01 ODROID C4", "a77f37f", "1c0d2d9", "potvrdená"),
                ("01 ODROID C4", "a77f37f", "1c0d2d9", "pripravená"),
                ("01 ODROID C4", "a77f37f", "1c0d2d9", "sťahuje"),
                ("01 ODROID C4", "a77f37f", "1c0d2d9", "ponúknutá"),
                ("GitHub", "", "1c0d2d9", "stiahnutá z GitHubu"),
            ]
        );
        // čas 1970 → čas predchádzajúceho riadku, odhad
        let potvrdena = &v[6];
        assert_eq!((potvrdena.cas, potvrdena.odhad_casu), ((2026, 11, 29, 12, 57, 32), true));
        assert_eq!(v[9].poznamka, "10,4 MB");
        assert_eq!(v[3].poznamka, "aktualizacia-klic: No space left on device (os error 28)");
        assert!(v[4].poznamka.starts_with("spojenie: Network unreachable"));
        assert_eq!(v[0].poznamka, "beží nová verzia", "druhé spustenie bez inštalácie sa neukazuje");
        assert_eq!(v.iter().filter(|a| a.krabicka == ZBERAC_NA_PC).count(), 3);
        // spustenie servera v jeho denníku nie je aktualizácia
        assert!(v.iter().all(|a| !a.poznamka.contains('\u{0}')));
        assert_eq!(meno_krabicky("07 Raspberry Pi (b8-27-eb-00-00-07)", &zoznam()), "07 Raspberry Pi");
        assert_eq!(meno_krabicky("x (0000000000000003)", &zoznam()), "03 RPi 3 B+");
    }

    /// H90: denník servera 7.–8. 12. – to isté vydanie „stiahnuté“ každé ~2 min dvakrát (balík krabičiek a zavádzacie
    /// súbory) → v prehľade raz, prvé stiahnutie; zavádzacie súbory (od H90 s vlastným menom) zvlášť.
    #[test]
    fn h90_opakovane_stiahnutie_raz() {
        let server = "\
2026-12-08 09:00:05  GitHub: nové vydanie aktualizacia-klic → a627bee stiahnuté a overené – ponúkam krabičkám
2026-12-08 09:00:18  GitHub: nové vydanie aktualizacia-klic → a627bee stiahnuté a overené – ponúkam krabičkám
2026-12-08 09:02:25  GitHub: nové vydanie aktualizacia-klic → a627bee stiahnuté a overené – ponúkam krabičkám
2026-12-08 09:02:38  GitHub: nové vydanie aktualizacia-klic → a627bee stiahnuté a overené – ponúkam krabičkám
2026-12-08 10:19:40  GitHub: nové vydanie aktualizacia-klic → c8e6510 stiahnuté a overené – ponúkam krabičkám
2026-12-08 10:19:53  GitHub: nové vydanie aktualizacia-klic (zavádzacie súbory RPi) → c8e6510 stiahnuté a overené – ponúkam krabičkám
";
        let v = aktualizacie(&[(server, false)], &zoznam());
        let s: Vec<(&str, &str)> = v.iter().map(|a| (a.na_verziu.as_str(), a.poznamka.as_str())).collect();
        assert_eq!(
            s,
            [
                ("c8e6510", "aktualizacia-klic (zavádzacie súbory RPi)"),
                ("c8e6510", "aktualizacia-klic"),
                ("a627bee", "aktualizacia-klic")
            ]
        );
        assert_eq!(v[2].cas, (2026, 12, 8, 9, 0, 5));
    }

    /// H25: automatická inštalácia zberača v denníku PC – „inštaluje sa“ s dôvodom, po spustení potvrdená.
    #[test]
    fn automaticka_aktualizacia_zberaca_z_dennika() {
        let pc = "\
2026-12-05 15:00:00  nová verzia zberača beef123 prevzatá zo servera a overená – nainštaluje sa sama, keď nebudete pracovať s počítačom (najneskôr o 6 h), alebo kliknutím v okne
2026-12-05 15:31:05  zberač sa aktualizuje automaticky: abc0001 → beef123 (nečinnosť 12 min) – zavrie sa a o pár sekúnd sa spustí nová verzia
2026-12-05 15:31:12  zberač spustený · verzia 0.1.0 · beef123 · priečinok X · zariadení v zozname 3 · kľúč domácnosti ✓
";
        let v = aktualizacie(&[(pc, true)], &zoznam());
        let stavy: Vec<(&str, &str, &str)> =
            v.iter().map(|a| (a.z_verzie.as_str(), a.na_verziu.as_str(), a.stav.text())).collect();
        assert_eq!(
            stavy,
            vec![
                ("abc0001", "beef123", "potvrdená"),
                ("abc0001", "beef123", "inštaluje sa"),
                ("", "beef123", "pripravená")
            ]
        );
        assert_eq!(v[1].poznamka, "automaticky (nečinnosť 12 min)");
    }

    #[test]
    fn denniky_servera_posledny_cas_a_verzia() {
        let d = "1970-01-01 00:00:02  zberač spustený · verzia 0.1.0 · 95141f8 · priečinok /x\n\
                 2026-11-29 12:58:41  zberač spustený · verzia 0.1.0 · 1c0d2d9 · priečinok /y\n\
                 2026-11-29 13:00:01  synchronizácia so serverom: stiahnuté 2 kB, nahraté 0 kB, súborov 2\n\
                 1970-01-01 00:00:09  niečo po reštarte\n";
        assert_eq!(posledny_cas(d, None), Some((2026, 11, 29, 13, 0, 1)));
        assert_eq!(posledny_cas(d, Some("synchronizácia so serverom")), Some((2026, 11, 29, 13, 0, 1)));
        assert_eq!(posledny_cas(d, Some("nič")), None);
        assert_eq!(posledne_spustenie(d), Some((Some((2026, 11, 29, 12, 58, 41)), "1c0d2d9".into())));
        assert_eq!(
            posledne_spustenie("1970-01-01 00:00:02  zberač spustený · verzia 0.1.0 · priečinok /x"),
            Some((None, "0.1.0".into()))
        );
    }

    #[test]
    fn merania_v_priecinkoch() {
        let d = docasny("merania");
        let z = &zoznam()[1];
        let k = d.join(z.priecinok());
        let stare = k.join("2026-11-29 12-24 a77f37f");
        let nove = k.join("2026-11-29 13-00 1c0d2d9 – ventilátor");
        fs::create_dir_all(&stare).unwrap();
        fs::create_dir_all(&nove).unwrap();
        fs::create_dir_all(k.join("iný priečinok")).unwrap();
        fs::write(stare.join("16-X96.txt"), vec![b'z'; 3000]).unwrap();
        let hotove = "meranie dobehlo (HOTOVÉ) 2026-11-29 12:32\r\n";
        fs::write(stare.join("HOTOVE.txt"), hotove).unwrap();
        fs::write(stare.join(".prijate"), "0\n1\n").unwrap();
        fs::write(nove.join("17-X96.txt"), vec![b'z'; 47_000]).unwrap();
        let m = merania_zariadenia(&d, z);
        assert_eq!(m, vec![stare.clone(), nove.clone()]);
        let a = nacitaj_meranie(&stare).unwrap();
        assert_eq!((a.zaciatok, a.verzia.as_str()), ((2026, 11, 29, 12, 24, 0), "a77f37f"));
        assert_eq!(a.hotove, Some((2026, 11, 29, 12, 32, 0)));
        assert_eq!(a.velkost, 3000 + hotove.len() as u64, "bez skrytých súborov");
        assert_eq!(a.zaznam.as_deref(), Some(stare.join("16-X96.txt").as_path()));
        assert!(stav_merania(&a, teraz_s()).starts_with("hotové "));
        let mut b = nacitaj_meranie(&nove).unwrap();
        assert_eq!(b.verzia, "1c0d2d9");
        assert_eq!(b.hotove, None);
        b.zmena = 1_795_990_000;
        assert_eq!(stav_merania(&b, 1_795_990_000 + 120), "meria – 46 kB, posledný záznam pred 2 min");
        let ticho = stav_merania(&b, 1_795_990_000 + 16 * 60);
        assert!(ticho.starts_with("bez správy od ") && ticho.contains("HOTOVÉ neprišlo"), "{ticho}");
        b.zmena = 0;
        assert_eq!(stav_merania(&b, 1), "začaté, zatiaľ bez záznamu");
        // štatistika
        let s = statistika(&m, (2026, 11, 29));
        assert_eq!(
            s,
            Statistika { spolu: 2, dnes: 2, hotovych: 1, objem: 3000 + hotove.len() as u64 + 47_000 }
        );
        assert_eq!(statistika(&m, (2026, 11, 30)).dnes, 0);
        assert!(merania_zariadenia(&d, &zoznam()[0]).is_empty(), "krabička bez priečinka");
        assert_eq!(
            rozober_meno_merania("2026-11-29 13-00 1c0d2d9 (2)"),
            Some(((2026, 11, 29, 13, 0, 0), "1c0d2d9".into()))
        );
        assert_eq!(rozober_meno_merania("2026-11-29"), None);
        let _ = fs::remove_dir_all(&d);
    }

    /// Vymyslený záznam v tvare záznamov krabičiek (hlavičky, súhrn, HEVC, H.264, zvuk, monitor, chyby jadra).
    const ZAZNAM: &str = "\
══════════
ORCHIDEA OS – samomeranie č. 5 · záznam 0. minúty
── TEPELNÝ REGULÁTOR (STRÁŽCA) ──
  teplota 51.7 °C · cieľ 55 °C, strop 65 °C · úroveň 9/22 · jadrá 4 · strop taktu 1908 MHz · výkon 63 % · vyťaženie 12 %
  monitor card0-HDMI-A-1: výrobca XYZ · kód 0001 · rok 2020 · najlepšie 3840×2160 · jadro nastavilo 3840x2160 · EDID 256 B · FALOŠNÝ MONITOR (HDMI dummy plug)
── VAROVANIA A CHYBY JADRA OD ŠTARTU ──
  [   0.000 s] chyba: niečo v jadre
  [   0.356 s] chyba: iné
  [   1.000 s] varovanie: len varovanie
══════════
ORCHIDEA OS – samomeranie č. 5 · záznam 3. minúty
  teplota 53.3 °C · cieľ 55 °C, strop 65 °C · úroveň 3/22 · jadrá 1 · strop taktu 1404 MHz · výkon 18 % · vyťaženie 13 %
  H.264 bez filtra 320×240: skúška – 8 snímok (bloky PCM)
  H.264 bez filtra 320×240: 0/8 snímok presne, 78 ms, 320×240 – prvá chyba: snímka 1
  H.264 320×240: 8/8 snímok presne, 42 ms, 320×240
  H.264 bez PCM 720×576: 7/8 snímok presne, 126 ms, 720×576
  film1080 1920×1080: bitová zhoda ✓ (MD5 v SEI 96/96) · 1 vlákno 11,6 obr./s · 2 vlákna 22,0 obr./s · 4 vlákna 32,9 obr./s · štart 48,9 °C
  film1080 rozpis času, 1 vlákno 9,0 obr./s: inter 20 %
  film1080_tazky 1920×1080: bitová zhoda ✓ (MD5 v SEI 96/96) · 1 vlákno 7,6 obr./s · 4 vlákna 7,4 obr./s
  film720 1280×720: bitová zhoda ✗ (MD5 v SEI 90/96) · 1 vlákno 18,1 obr./s · 2 vlákna 17,7 obr./s
  pcmC0D0p (X): tón 1 kHz −20 dBFS 1,5 s: 16 bitov · 48000 Hz · podtečení 0 · nameraný takt 48000 Hz (1410 bodov)
── NOVÉ VAROVANIA A CHYBY JADRA ──
  žiadne
── SÚHRN MERANIA ──
  teplota: 0. min 51.7 · 3. min 54.6 °C
  najvyššia 57.0 °C (v 2:00) · najnižšia 50.4 °C
  ustálená od 2:30 (±0,5 °C okolo 54.6 °C)
  výkon: tepelný regulátor znížil výkon najviac na 13 % (v 1:00)
  vyťaženie procesora: priemer 46 %, najviac 100 %
";

    #[test]
    fn ukazovatele_zo_zaznamu() {
        let u = ukazovatele(ZAZNAM);
        assert_eq!(u.len(), UKAZOVATELE.len());
        assert_eq!(
            u,
            vec![
                "2 (posledný 3. minúty)",
                "51,7 → 54,6 °C",
                "57,0 °C (v 2:00)",
                "54,6 °C od 2:30",
                "strop 1404 MHz · výkon najmenej 13 %",
                "priemer 46 %, najviac 100 %",
                "32,9 obr./s · zhoda ✓",
                "17,7 obr./s · zhoda ✗",
                "1 z 3 skúšok presne",
                "podtečení 0 · takt 48000 Hz",
                "3840x2160 · EDID 256 B · falošný monitor",
                "2 (pozri celý záznam)",
            ]
        );
        // RPi bez hardvérového dekodéra, neustálená teplota, bez monitora; prázdny záznam – všade „–“
        let rpi = "ORCHIDEA OS – samomeranie č. 1 · záznam 0. minúty\n  hardvérový dekodér nenájdený\n  \
                   ešte sa neustálila – na konci sa stále menila\n    Obrazovka   1920×1080\n";
        let u = ukazovatele(rpi);
        assert_eq!(
            (u[3].as_str(), u[8].as_str(), u[10].as_str(), u[11].as_str()),
            ("neustálila sa", "dekodér nenájdený", "1920×1080", "žiadne")
        );
        assert!(ukazovatele("").iter().all(|x| x == "–"));
    }

    #[test]
    fn hlasenia_filmu_a_domova() {
        let pc = "\
2026-11-29 13:40 · 02 X96 Max Plus (02-00-00-00-00-02) · film (A6): skúška prehrávania 20 s – obrazovku preberá prehrávač
2026-11-29 13:41 · 02 X96 Max Plus (02-00-00-00-00-02) · film (A6): FILM_VYSLEDOK cas_s=20.0 prvy_obraz_ms=180 paketov=480 dekodovanych=480 zobrazenych=479 vynechanych=1 chybnych=0 teplota=45.1-48.0 stav=ok
2026-11-29 13:41 · 02 X96 Max Plus (02-00-00-00-00-02) · TV (A8): domovská obrazovka – obrazovku preberá Domov
2026-11-29 13:42 · 02 X96 Max Plus (02-00-00-00-00-02) · aktualizácia x potvrdená
";
        let server = "\
2026-11-29 14:10 · 01 Amediatech (02-00-00-00-00-01) · film (A6): FILM_VYSLEDOK cas_s=19.5 paketov=480 zobrazenych=470 vynechanych=10 chybnych=2 teplota=50.0-51.5 stav=chyba
2026-11-29 14:20 · 01 Amediatech (02-00-00-00-00-01) · film (A6): skúška prehrávania 20 s – obrazovku preberá prehrávač
";
        let h = hlasenia_krabiciek(&[pc, server], &zoznam());
        let t: Vec<(&str, String)> =
            h.iter().map(|x| (x.krabicka.as_str(), x.text.chars().take(20).collect())).collect();
        assert_eq!(
            t,
            vec![
                ("01 ODROID C4", "film (A6): FILM_VYSL".to_string()),
                ("01 ODROID C4", "film (A6): skúška pr".to_string()),
                ("02 X96 Max Plus", "film (A6): FILM_VYSL".to_string()),
                ("02 X96 Max Plus", "TV (A8): domovská ob".to_string()),
            ]
        );
        assert_eq!(
            popis_filmu(&h[2].text),
            "film (A6): prehrávanie 20,0 s · zobrazených 479 z 480 dekódovaných · vynechaných 1 · chybných 0 · teplota \
             45,1 – 48,0 °C · stav ok"
        );
        assert_eq!(popis_filmu("TV (A8): x"), "TV (A8): x");
        // od 29. 11. tri nové polia pred „stav=“; poradie polí nevadí, starý riadok bez „dekodovanych“ tiež nie
        let novy = "film (A6): FILM_VYSLEDOK stav=ok cas_s=20.0 paketov=480 dekodovanych=478 zobrazenych=470 \
                    vynechanych=8 chybnych=0 teplota=41.2-43.0 zahodenych=2 obnoveni=1190 bez_snimky=3";
        assert_eq!(
            popis_filmu(novy),
            "film (A6): prehrávanie 20,0 s · zobrazených 470 z 478 dekódovaných · vynechaných 8 · chybných 0 · \
             zahodených 2 · obnovení 1190 · bez snímky 3 · teplota 41,2 – 43,0 °C · stav ok"
        );
        assert!(
            popis_filmu("FILM_VYSLEDOK paketov=10 zobrazenych=9 stav=chyba").contains("zobrazených 9 z 10 ·")
        );
    }

    #[test]
    fn dennik_filter_a_dnesok() {
        let d = "2026-11-29 10:00:00  01 ODROID C4 (02-00-00-00-00-01): aktualizácia 1c0d2d9 potvrdená (beží, zberač odpovedá)\n\
                 2026-11-29 10:00:05  01 Amediatech (02-00-00-00-00-01): aktualizácia 1c0d2d9 potvrdená (beží, zberač odpovedá)\n\
                 2026-11-29 10:01:00  aktualizacia-klic: GitHub – x: No space left on device (os error 28)\n\
                 2026-11-29 10:02:00  synchronizácia so serverom zlyhala: časový limit\n\
                 2026-11-28 23:00:00  02 X96 (02-00-00-00-00-02): aktualizácia a potvrdená (beží)\n\
                 \n";
        assert_eq!(dnes_v_dennikoch(&[d], (2026, 11, 29), &zoznam()), Dnes { potvrdenych: 1, chyb: 2 });
        assert_eq!(filtruj(d.lines(), "POTVRDENA", 10).len(), 3);
        assert_eq!(filtruj(d.lines(), "", 2), vec![d.lines().nth(3).unwrap(), d.lines().nth(4).unwrap()]);
        assert_eq!(bez_diakritiky("Ťažké ÚLOHY ľahko"), "tazke ulohy lahko");
    }

    #[test]
    fn spotreba_limitu() {
        let d = docasny("spotreba");
        assert_eq!(precitaj_spotrebu(" 37 "), Ok(37));
        assert_eq!(precitaj_spotrebu("100 %"), Ok(100));
        assert!(
            precitaj_spotrebu("101").is_err()
                && precitaj_spotrebu("-1").is_err()
                && precitaj_spotrebu("3,5").is_err()
        );
        assert!(precitaj_spotrebu("").is_err());
        assert_eq!(riadok_spotreby((2026, 11, 29, 9, 5, 0), 37), "2026-11-29 09:05  týždeň 37 %\r\n");
        for n in 0..12 {
            uloz_spotrebu(&d, (2026, 11, 29, 10, n, 0), n as u8).unwrap();
        }
        let p = posledne_spotreby(&d, 10);
        assert_eq!(p.len(), 10);
        assert_eq!(p[9], "2026-11-29 10:11  týždeň 11 %");
        assert_eq!(p[0], "2026-11-29 10:02  týždeň 2 %");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn sledovany_subor_a_koniec() {
        let d = docasny("sledovany");
        let c = d.join("a.txt");
        let mut s = Sledovany::default();
        assert!(!s.obnov(&c, 100), "chýba – nič sa nezmenilo");
        fs::write(&c, "prvý riadok\ndruhý riadok\ntretí\n").unwrap();
        assert!(s.obnov(&c, 100));
        assert!(!s.obnov(&c, 100), "bez zmeny sa nečíta");
        assert_eq!(s.text.lines().count(), 3);
        assert_eq!(citaj_koniec(&c, 15).unwrap(), "tretí\n", "len celé riadky");
        fs::remove_file(&c).unwrap();
        assert!(s.obnov(&c, 100) && s.text.is_empty());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn hodnotenie_krabicky() {
        let u = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        // všetko výborné – Super
        let super_ = u(&[
            "Meranie",
            "2 (posledný 3. minúty)",
            "40,0 → 43,0 °C",
            "43,0 °C (v 2:00)",
            "–",
            "–",
            "–",
            "50,0 obr./s · zhoda ✓",
            "60,0 obr./s · zhoda ✓",
            "3 z 3 skúšok presne",
            "podtečení 0 · takt 48000 Hz",
            "–",
            "žiadne",
        ]);
        let p =
            posudok(&super_[1..], Some("film (A6): FILM_VYSLEDOK dekodovanych=480 zobrazenych=479 stav=ok"));
        assert_eq!(p.hodnotenie, Some(Hodnotenie::Super));
        assert!(
            p.preco.starts_with("chladná (najviac 43 °C), HEVC 1080p 2,1× rýchlejšie než film (2× rezerva)"),
            "{}",
            p.preco
        );
        assert!(
            p.preco.contains("film A6 plynulý (100 % snímok)") && !p.preco.contains("slabšie"),
            "{}",
            p.preco
        );
        // príklad vlastníka: HEVC 1,9×, H.264 len 8 zo 14 – najviac Dobré
        let mut v = super_[1..].to_vec();
        v[6] = "45,6 obr./s · zhoda ✓".into();
        v[8] = "8 z 14 skúšok presne".into();
        let p = posudok(&v, None);
        assert_eq!(p.hodnotenie, Some(Hodnotenie::Vynikajuce), "{p:?}");
        assert!(p.preco.contains("HEVC 1080p 1,9× rýchlejšie než film – stačí"), "{}", p.preco);
        assert!(p.preco.contains("hardvérový H.264 8 z 14 skúšok presne"), "{}", p.preco);
        v[8] = "6 z 14 skúšok presne".into();
        let p = posudok(&v, None);
        assert_eq!(p.hodnotenie, Some(Hodnotenie::Dobre), "stupeň 1 – najviac Dobré");
        assert!(p.preco.ends_with("; slabšie: hardvérový H.264 len 6 z 14 skúšok presne"), "{}", p.preco);
        // prehrievanie, chybné dekódovanie, výpadky zvuku, zlyhaný film – Zlé
        for (i, t) in
            [(2, "71,0 °C (v 2:00)"), (6, "30,0 obr./s · zhoda ✗"), (9, "podtečení 3 · takt 48000 Hz")]
        {
            let mut v = super_[1..].to_vec();
            v[i] = t.into();
            assert_eq!(posudok(&v, None).hodnotenie, Some(Hodnotenie::Zle), "{t}");
        }
        let p = posudok(&super_[1..], Some("FILM_VYSLEDOK zobrazenych=10 paketov=480 stav=chyba"));
        assert_eq!(p.hodnotenie, Some(Hodnotenie::Zle));
        assert!(p.preco.contains("slabšie: film A6 zlyhal"));
        let p = posudok(&super_[1..], Some("FILM_VYSLEDOK paketov=480 zobrazenych=300 stav=ok"));
        assert!(p.preco.contains("prehrávanie trhá – 62 % snímok"), "{}", p.preco);
        // RPi bez hardvérového dekodéra: nehodnotí sa, len poznámka; chyby jadra 2 → 2
        let mut v = super_[1..].to_vec();
        v[8] = "dekodér nenájdený".into();
        v[11] = "2 (pozri celý záznam)".into();
        let p = posudok(&v, None);
        assert!(p.kriteria.iter().all(|k| !k.1.contains("H.264")));
        assert!(
            p.preco.contains("pár hlásení jadra (2)") && p.preco.contains("hardvérový H.264 zatiaľ nie"),
            "{}",
            p.preco
        );
        // bez merania – nič
        let prazdne = vec!["–".to_string(); UKAZOVATELE.len()];
        assert_eq!(posudok(&prazdne, None), Posudok::default());
        assert_eq!(Hodnotenie::Vynikajuce.text(), "Vynikajúce");
    }

    #[test]
    fn verzie_pre_cloveka() {
        // R275: `_verzie.txt` zo servera; 1795962671 = 29. 11. 2026 14:31:11 UTC = 15:31 SEČ
        let t = "# ORCHIDEA – verzie (R275): odtlačok | čas zostavenia (s od 1970, UTC) | druh balíka\r\n\
                 2bd901c | 1795962671 | klic\r\nzlý riadok\r\n7a74fa5 | 0 | zberac\r\n";
        assert_eq!(rozober_verzie(t), vec![("2bd901c".into(), 1_795_962_671)]);
        nastav_verzie(t, Some(("abcdef1234567890", 1_795_966_000)));
        let rok = miestny(teraz_s()).0;
        let datum =
            |d: &str| if rok == 2026 { d.to_string() } else { d.replacen(". 11. ", ". 11. 2026 ", 1) };
        assert_eq!(popis_verzie("2bd901c"), datum("29. 11. 15:31"));
        assert_eq!(popis_verzie("2BD901C0123"), datum("29. 11. 15:31"), "dlhý odtlačok");
        assert_eq!(popis_verzie_s_odtlackom("2bd901c"), datum("29. 11. 15:31") + " (2bd901c)");
        assert_eq!(popis_verzie("abcdef1"), datum("29. 11. 16:26"), "vlastná verzia zberača");
        assert_eq!(popis_verzie(" 1c0d2d9 "), "1c0d2d9", "neznámy odtlačok ostane");
        assert_eq!(popis_verzie_s_odtlackom("1c0d2d9"), "1c0d2d9");
        assert_eq!(popis_verzie("7a74fa5"), "7a74fa5", "čas 0 sa neberie");
        assert_eq!(popis_verzie("vyvojova"), "vyvojova");
        nastav_verzie("", None);
        assert_eq!(popis_verzie("2bd901c"), "2bd901c");
        // priečinok merania novej verzie KLÍČA (R275) – odtlačok je posledné slovo verzie
        assert_eq!(
            rozober_meno_merania("2026-11-29 17-30 29. 11. 2026 17_12 · 7a74fa5 – ventilátor (2)"),
            Some(((2026, 11, 29, 17, 30, 0), "7a74fa5".into()))
        );
        assert_eq!(rozober_meno_merania("2026-11-29 17-30 29. 11. 2026 · 7a74fa5").unwrap().1, "7a74fa5");
        assert_eq!(rozober_meno_merania("2026-11-29 13-00 1c0d2d9 – ventilátor").unwrap().1, "1c0d2d9");
        assert_eq!(rozober_meno_merania("2026-11-29 13-00").unwrap().1, "?");
    }

    #[test]
    fn disk_verzia_a_cislo_zariadenia() {
        assert_eq!(
            popis_disku("3 (Generic STORAGE DEVICE, USB, 62.3 GB)"),
            "SD karta v čítačke kariet · 62,3 GB"
        );
        assert_eq!(
            popis_disku("5 (Mass Storage Card Reader, USB, 31.9 GB)"),
            "SD karta v čítačke kariet · 31,9 GB"
        );
        assert_eq!(popis_disku("2 (Generic- SD/MMC, USB, 15.9 GB)"), "SD karta v čítačke kariet · 15,9 GB");
        assert_eq!(popis_disku("4 (Ľubovoľná karta, SD karta, 64.0 GB)"), "SD karta · 64,0 GB");
        // „SSD“ nie je SD karta
        assert_eq!(popis_disku("6 (Samsung SSD 970, USB, 500.1 GB)"), "Samsung SSD 970 · USB · 500,1 GB");
        assert_eq!(popis_disku("3 (Skúšobný disk, USB, 32,0 GB)"), "Skúšobný disk · USB · 32,0 GB");
        assert_eq!(popis_disku("3 (model, s čiarkou, USB, 8.0 GB)"), "model, s čiarkou · USB · 8,0 GB");
        assert_eq!(popis_disku("nezmysel"), "nezmysel");
        assert_eq!(cislo_zariadenia("03 RPi 3 B+ kovový chladič"), Some(3));
        assert_eq!(cislo_zariadenia("12 Nová"), Some(12));
        assert_eq!(cislo_zariadenia("zberač na tomto PC"), None);
        assert_eq!(cislo_zariadenia("GitHub"), None);
        assert_eq!(cislo_zariadenia("2026 hodín"), None);
        assert_eq!(cislo_zariadenia("01"), None);
    }

    #[test]
    fn nastavenie_temy_nepokazi_priecinok() {
        let t = "# ORCHIDEA – zberač meraní (R247)\npriecinok=C:\\x\\MERANIA\n";
        assert_eq!(hodnota_nastavenia(t, "tema"), None);
        let t2 = s_nastavenim(t, "tema", "svetla");
        assert_eq!(t2, "# ORCHIDEA – zberač meraní (R247)\npriecinok=C:\\x\\MERANIA\ntema=svetla\n");
        assert_eq!(hodnota_nastavenia(&t2, "tema"), Some("svetla"));
        assert_eq!(hodnota_nastavenia(&t2, "priecinok"), Some("C:\\x\\MERANIA"));
        let t3 = s_nastavenim(&t2, "tema", "tmava");
        assert_eq!(t3.matches("tema=").count(), 1);
        assert_eq!(hodnota_nastavenia(&t3, "tema"), Some("tmava"));
        assert!(t3.contains("priecinok=C:"));
        // kľúč, ktorý je len začiatkom iného kľúča, sa nemení
        let t4 = s_nastavenim("temata=x\r\n", "tema", "tmava");
        assert_eq!(t4, "temata=x\ntema=tmava\n");
        assert_eq!(s_nastavenim("", "tema", "tmava"), "tema=tmava\n");
    }

    #[test]
    fn krivka_teploty_zo_zaznamu() {
        // tvar `samomeranie::tabulka` – vymyslené hodnoty; súhrn za tabuľkou krivku neukončí
        let z = "teplota: 0. min 30.0 · 3. min 31.0 °C\n\
                 ── KRIVKA TEPLOTY (každých 30 s) ──────\n\
                 \x20   čas     teplota   výkon  takt (strop/skutočný)  vyťaženie   okolie\n\
                 \x20   0:00    36.5 °C    59 %   1100 /   600 MHz       4 %          –\n\
                 \x20   0:32    37.0 °C   100 %   1400 /   600 MHz       0 %          –\n\
                 \x20   1:00       –      100 %   1400 /   600 MHz       1 %          –\n\
                 \x20   2:01    40.8 °C   100 %   1400 /  1400 MHz      85 %          –\n\
                 \x20 1:02:05   41,5 °C   100 %   1400 /  1400 MHz      85 %    31.0 °C\n\
                 ── SÚHRN MERANIA ──────\n\
                 \x20 teplota: 0. min 36.5 · 3. min 40.8 °C\n\
                 \x20 najvyššia 41.5 °C (v 1:02:05) · najnižšia 36.5 °C\n";
        assert_eq!(krivka_teploty(z), vec![(0, 36.5), (32, 37.0), (121, 40.8), (3725, 41.5)]);
        // bez tabuľky – míľniky zo súhrnu (posledný riadok „teplota:“)
        assert_eq!(krivka_teploty("  teplota: 0. min 41.0 · 3. min 44.5 °C\n"), vec![(0, 41.0), (180, 44.5)]);
        assert!(krivka_teploty("nič").is_empty());
        let r = rozbor_zaznamu(z);
        assert_eq!(r.najvyssia, Some(41.5));
        assert_eq!(r.hevc_1080, None);
        let r = rozbor_zaznamu(ZAZNAM);
        assert_eq!((r.najvyssia, r.hevc_1080), (Some(57.0), Some(32.9)));
        assert_eq!(r.krivka, vec![(0, 51.7), (180, 54.6)]);
        // bez súhrnu: najvyššia z krivky; HEVC na 2 jadrách – posledná rýchlosť
        let r = rozbor_zaznamu(
            "── KRIVKA TEPLOTY\n 0:00 40.0 °C\n 0:30 42.5 °C\n 1:00 41.0 °C\n\
             \x20 film1080 1920×1080: bitová zhoda ✓ · 1 vlákno 11,0 obr./s · 2 vlákna 20,4 obr./s · štart 36,5 °C\n",
        );
        assert_eq!((r.najvyssia, r.hevc_1080), (Some(42.5), Some(20.4)));
    }

    #[test]
    fn dennik_pre_ludi() {
        let z = zoznam();
        assert_eq!(
            ludsky_riadok(
                "01 Amediatech X96 Max Plus (02-00-00-00-00-01): aktualizácia 1c0d2d9 potvrdená",
                &z
            ),
            "01 ODROID C4: aktualizácia 1c0d2d9 potvrdená"
        );
        assert_eq!(
            ludsky_riadok("03 RPi 3 B+ (0000000000000003) · 1a2b · 17 kB do 20-RPi.txt", &z),
            "03 RPi 3 B+ · 1a2b · 17 kB do 20-RPi.txt"
        );
        assert_eq!(ludsky_riadok("09 Neznáma (02-00-00-00-00-09): ponúkam", &z), "09 Neznáma: ponúkam");
        let t = "synchronizácia so serverom zlyhala: časový limit (R247): x";
        assert_eq!(ludsky_riadok(t, &z), t);
        assert!(!ludsky_riadok("02 X (02-00-00-00-00-02): a", &z).contains("02-00"), "MAC sa nikde neukáže");
        assert_eq!(cas_dennika((2026, 11, 29, 9, 5, 7), (2026, 11, 29)), "09:05:07");
        assert_eq!(cas_dennika((2026, 11, 28, 9, 5, 7), (2026, 11, 29)), "28. 11. 09:05:07");
        assert_eq!(cas_dennika((1970, 1, 1, 0, 0, 4), (2026, 11, 29)), "–");
    }

    #[test]
    fn ikona_zberaca() {
        for n in [16, 32] {
            let b = ikona(n);
            assert_eq!(b.len(), n * n);
            assert_eq!(b[0] >> 24, 0, "roh priehľadný");
            assert_eq!(b[n / 2 * n + n / 2] >> 24, 0xFF, "stred plný");
            assert_eq!(b[n / 2 * n + n / 2] & 0xFF_FFFF, 0xF4_F0_D8, "svetlý stred");
            assert!(b.iter().any(|&x| x & 0xFF_FFFF == 0x6F_D0_8C), "lupene");
        }
    }
}
