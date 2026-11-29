//! Prehľad meraní pre okno zberača (Windows) – čistá logika bez Windows, vyskúšaná na Linuxe.
//!
//! Okno (modul `okno`) len ukazuje, čo pripraví tento modul: zapísané karty zo Zapisovača (`zapisane.txt`),
//! udalosti aktualizácií z denníkov zberača a servera, stav meraní z priečinkov krabičiek, ukazovatele zo záznamu
//! merania, hlásenia krabičiek (skúška filmu A6, Domov A8), štatistiky a súbor spotreby limitu. Všetko sa len
//! číta; jediný zápis je riadok spotreby limitu ([`uloz_spotrebu`]).
//!
//! Čas sa počíta ako v zberači: stredoeurópsky (SEČ, letný SELČ) zo sekúnd od 1970.

#![cfg_attr(not(windows), allow(dead_code))]

use crate::sklad::Cas;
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
    crate::unix_s()
}

/// Miestny čas (SEČ/SELČ ako zberač) zo sekúnd od 1970.
pub fn miestny(s: u64) -> Cas {
    crate::z_unix(s + crate::stredoeuropsky_posun_s(s))
}

pub fn den(c: Cas) -> Den {
    (c.0, c.1, c.2)
}

/// Sekundy od 1970 „ako keby“ miestny čas bol UTC – len na porovnanie a zoradenie dvoch miestnych časov.
pub fn poradie(c: Cas) -> i64 {
    crate::dni_od_1970(c.0, c.1, c.2) * 86_400 + i64::from(c.3) * 3600 + i64::from(c.4) * 60 + i64::from(c.5)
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

fn verzia_spustenia(t: &str) -> Option<String> {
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
}

/// Riadky `cas_unix=<s> · disk <číslo> (<model>, <zbernica>, <veľkosť>) · obraz <súbor> · meno <meno> · zberac áno|nie
/// · odtlacok <hex>` – najnovšie prvé; chybné riadky sa preskočia.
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
                }
            }
            k.cas_unix = cas?;
            Some(k)
        })
        .collect();
    v.sort_by_key(|k| std::cmp::Reverse(k.cas_unix));
    v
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

/// Udalosť z textu riadku denníka (bez času).
fn udalost(t: &str, zoznam: &[Zariadenie]) -> Option<Aktualizacia> {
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
/// krabičke. Zberač na PC: „zberač spustený · verzia … X“ po inštalácii X = potvrdená.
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
    v.retain_mut(|a| {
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

/// Meno priečinka merania → (začiatok, verzia).
pub fn rozober_meno_merania(meno: &str) -> Option<(Cas, String)> {
    let b = meno.as_bytes();
    if b.len() < 16 || b[4] != b'-' || b[7] != b'-' || b[10] != b' ' || b[13] != b'-' {
        return None;
    }
    let c = |od: usize, po: usize| meno.get(od..po)?.parse::<u32>().ok();
    let cas = (meno.get(0..4)?.parse().ok()?, c(5, 7)?, c(8, 10)?, c(11, 13)?, c(14, 16)?, 0);
    let verzia = meno.get(16..).and_then(prve_slovo).unwrap_or("?");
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

/// Výsledok filmu pre ľudí z `FILM_VYSLEDOK cas_s=… zobrazenych=… stav=ok`.
pub fn popis_filmu(t: &str) -> String {
    let Some(i) = t.find("FILM_VYSLEDOK") else { return t.into() };
    let pole = |k: &str| {
        t[i..].split_whitespace().find_map(|x| x.split_once('=').filter(|(a, _)| *a == k).map(|(_, b)| b))
    };
    let p = |k: &str| pole(k).unwrap_or("?");
    format!(
        "{}prehrávanie {} s · zobrazených {} z {} · vynechaných {} · chybných {} · teplota {} °C · stav {}",
        &t[..i],
        ciarka(p("cas_s")),
        p("zobrazenych"),
        p("paketov"),
        p("vynechanych"),
        p("chybnych"),
        ciarka(p("teplota")).replace('-', " – "),
        p("stav"),
    )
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
        fs::OpenOptions::new().create(true).append(true).open(koren.join(crate::sklad::SPOTREBA_LIMITU))?;
    f.write_all(riadok_spotreby(c, n).as_bytes())
}

/// Posledných `n` uložených riadkov spotreby (najnovší dole).
pub fn posledne_spotreby(koren: &Path, n: usize) -> Vec<String> {
    let t = citaj_koniec(&koren.join(crate::sklad::SPOTREBA_LIMITU), 64 << 10).unwrap_or_default();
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
        assert_eq!(skrat(&v[1].odtlacok, 12), "0123456789ab…");
        assert_eq!(skrat("ff", 12), "ff");
    }

    #[test]
    fn aktualizacie_z_dennikov() {
        let server = "\
2026-11-29 12:57:11  GitHub: nové vydanie aktualizacia-klic → 1c0d2d9 stiahnuté a overené – ponúkam krabičkám
2026-11-29 12:57:22  01 ODROID C4 (02-00-00-00-00-01): ponúkam aktualizáciu a77f37f → 1c0d2d9 (10.4 MB, R264)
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
            "film (A6): prehrávanie 20,0 s · zobrazených 479 z 480 · vynechaných 1 · chybných 0 · teplota 45,1 – 48,0 °C · \
             stav ok"
        );
        assert_eq!(popis_filmu("TV (A8): x"), "TV (A8): x");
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
