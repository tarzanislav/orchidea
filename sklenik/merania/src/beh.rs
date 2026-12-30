//! H91: **Ako krabička naozaj beží** – súhrn pre kartu Prehľad okna zberača (Windows), čistá logika bez Windows
//! vyskúšaná na Linuxe.
//!
//! Zo súboru denníka servera (`_dennik-servera.txt`) pre každú krabičku tri časti, jednoducho a po slovensky:
//! - **Prehrávanie** – posledný film alebo stanica: plynulosť (zobrazené z dekódovaných, vynechané), teplota
//!   najnižšia – najvyššia, chladné prehrávanie (strop taktu a jadrá, či strážca menil úroveň – H86), OSD (nápisy na
//!   obraze – najdlhšie kolo hostiteľa, H81), obnovy spojenia živej stanice (`FILM_OBNOVA` – H75) a či stanica
//!   skončila sama;
//! - **Rýchlosť** – otvorenie S3 z pamäte a obnova zo servera (H71), načítanie IPTV a blokovaný vstup (H82), prvý
//!   plagát z karty (H78);
//! - **Stav** – nastavenia aplikácií presunuté na 2. oddiel (H76), meranie dokončené alebo odložené (H67).
//!
//! Riadok denníka servera: `RRRR-MM-DD HH:MM:SS  NN Názov (MAC): hlásenie`. Riadky prehrávača prichádzajú cez Domov
//! (`TV (A8): TV FILM_…`) alebo zo skúšky filmu (`film (A6): FILM_…`), riadky strážcu a merania priamo z KLÍČA
//! (`strážca: chladné prehrávanie – …`, `meranie dokončené …`). Tvary riadkov sú z KLÍČA a prehrávača
//! (`sklenik/klic/src/meranie_filmu.rs`, `prehravac.rs`, `strazca.rs`, `s3.rs`, `tv_obrazovka.rs`, `plagaty.rs`,
//! `nastavenia_oddiel.rs`, `odklad_merania.rs`, `lyra/prud/src/hls.rs`). Neznáme riadky sa preskočia.
//!
//! Každý údaj má značku **dobré / pozor / zlé** ([`Znacka`]); hranice sú v konštantách tohto modulu, teplota podľa
//! teplotného profilu krabičky ([`profil`] – rovnaký ako strážca KLÍČA: TV krabičky cieľ 55 °C, strop 65 °C).

use crate::cas::Cas;
use crate::farby::Ton;
use crate::prehlad::{self, Den};
use crate::zoznam::Zariadenie;
use std::collections::HashMap;

// ---------------------------------------------------------------- hranice značiek

/// Vynechané snímky (nestihli svoj čas) z dekódovaných: nad 1 % pozor, nad 5 % zlé.
pub const VYNECHANE_POZOR: f64 = 0.01;
pub const VYNECHANE_ZLE: f64 = 0.05;
/// OSD a kolo prehrávača: dlhšie ako jedna snímka (pri neznámej frekvencii 40 ms) pozor, nad 100 ms zlé – obraz
/// zamrzne na viac snímok.
pub const SNIMKA_MS: f64 = 40.0;
pub const OSD_ZLE_MS: u64 = 100;
/// Otvorenie S3 (od klávesu po obraz): do 1,5 s dobré, do 4 s pozor, viac zlé (7. 12.: 4393 ms bez pamäte).
pub const S3_DOBRE_MS: u64 = 1500;
pub const S3_ZLE_MS: u64 = 4000;
/// Načítanie staníc IPTV: do 2 s dobré, do 5 s pozor.
pub const IPTV_DOBRE_MS: u64 = 2000;
pub const IPTV_ZLE_MS: u64 = 5000;
/// Blokovaný vstup (ovládač nereaguje): do 300 ms dobré, do 1 s pozor.
pub const BLOK_DOBRE_MS: u64 = 300;
pub const BLOK_ZLE_MS: u64 = 1000;
/// Prvý plagát z karty (priemer dávky): do 0,5 s dobré, do 2 s pozor.
pub const PLAGAT_DOBRE_MS: u64 = 500;
pub const PLAGAT_ZLE_MS: u64 = 2000;
/// Stanica do H75 skončila sama po výpadku siete: `FILM_SIET opakovani` aspoň toľko a `FILM_VYSLEDOK chybnych` ≥ 1
/// (7. 12. na 02: stanice 1, 3, 6, 26 – vždy `opakovani=4..6`, `chybnych=1`, `stav=ok`).
pub const OPAKOVANI_VYPADKU: u64 = 4;

/// Značka údaja – farba textu v okne a znak pred textom (aj pre poruchy farbocitu).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Hash)]
pub enum Znacka {
    /// bez hodnotenia (popis, „zatiaľ nie“)
    #[default]
    Nic,
    Dobre,
    Pozor,
    Zle,
}

impl Znacka {
    /// Farba textu ako doteraz: dobré zelené, pozor jantárové, zlé červené a tučné.
    pub fn ton(self) -> Ton {
        match self {
            Znacka::Nic => Ton::Bezny,
            Znacka::Dobre => Ton::Uspech,
            Znacka::Pozor => Ton::Jantar,
            Znacka::Zle => Ton::Chyba,
        }
    }

    /// Znak pred textom: „✓ “, „⚠ “, „✗ “ (bez hodnotenia nič).
    pub fn znak(self) -> &'static str {
        match self {
            Znacka::Nic => "",
            Znacka::Dobre => "✓ ",
            Znacka::Pozor => "⚠ ",
            Znacka::Zle => "✗ ",
        }
    }

    /// Slovo pre súhrn krabičky.
    pub fn slovo(self) -> &'static str {
        match self {
            Znacka::Nic => "",
            Znacka::Dobre => "dobré",
            Znacka::Pozor => "pozor",
            Znacka::Zle => "zlé",
        }
    }
}

/// Značka hodnoty `v`: do `dobre` dobré, do `zle` pozor, nad `zle` zlé.
pub fn znacka_do(v: f64, dobre: f64, zle: f64) -> Znacka {
    if v <= dobre {
        Znacka::Dobre
    } else if v <= zle {
        Znacka::Pozor
    } else {
        Znacka::Zle
    }
}

/// Teplotný profil krabičky (°C): (cieľ, strop) podľa mena zo zoznamu zariadení – rovnaké pravidlá ako
/// `Profil::pre_model` strážcu KLÍČA: TV krabičky (X96, Tanix) 55/65, RPi 4, 400 a 5 65/75, ostatné 60/70.
pub fn profil(meno: &str) -> (f64, f64) {
    let m = meno.to_lowercase();
    if ["x96", "tanix", "tx68"].iter().any(|x| m.contains(x)) {
        (55.0, 65.0)
    } else if ["pi 4", "pi 5", "pi 400", "rpi4", "rpi5", "rpi400"].iter().any(|x| m.contains(x)) {
        (65.0, 75.0)
    } else {
        (60.0, 70.0)
    }
}

/// Teplota počas prehrávania: do cieľa profilu dobré, nad cieľom pozor, nad stropom zlé.
pub fn znacka_teploty(najvyssia: f64, (ciel, strop): (f64, f64)) -> Znacka {
    znacka_do(najvyssia, ciel, strop)
}

/// Vynechané snímky z dekódovaných (podiel 0–1): do 1 % dobré, do 5 % pozor, viac zlé.
pub fn znacka_vynechanych(podiel: f64) -> Znacka {
    znacka_do(podiel, VYNECHANE_POZOR, VYNECHANE_ZLE)
}

/// OSD (najdlhšie kolo hostiteľa) voči perióde snímky: do jednej snímky dobré, do 100 ms pozor, viac zlé.
pub fn znacka_osd(ms: u64, snimka_ms: f64) -> Znacka {
    znacka_do(ms as f64, snimka_ms, OSD_ZLE_MS as f64)
}

// ---------------------------------------------------------------- polia riadkov `kluc=hodnota`

/// Hodnota poľa `kluc=` v riadku `FILM_… a=1 b=2` (prvý výskyt).
fn pole<'a>(t: &'a str, kluc: &str) -> Option<&'a str> {
    t.split_whitespace().find_map(|x| x.split_once('=').filter(|(k, _)| *k == kluc).map(|(_, v)| v))
}

/// Celé číslo poľa (`-`, `?` – nie je).
fn cele(t: &str, kluc: &str) -> Option<u64> {
    pole(t, kluc)?.parse().ok()
}

/// Desatinné číslo poľa.
fn desatinne(t: &str, kluc: &str) -> Option<f64> {
    pole(t, kluc)?.parse::<f64>().ok().filter(|x| x.is_finite())
}

/// Dvojica `a<sep>b` poľa (`teplota=49.2-49.8`, `chladne=1/3`).
fn dvojica(t: &str, kluc: &str, sep: char) -> Option<(f64, f64)> {
    let (a, b) = pole(t, kluc)?.split_once(sep)?;
    Some((a.parse::<f64>().ok()?, b.parse::<f64>().ok()?))
}

/// Číslo pred „ ms“ za textom `za` („stanice 363 ms“ → 363).
fn ms_za(t: &str, za: &str) -> Option<u64> {
    let (_, x) = t.split_once(za)?;
    x.split_whitespace().next()?.parse().ok()
}

/// Dvojica `priemer/najdlhšie` za menom časti rozpisu plagátov („prvý z karty 120/545“).
fn rozpis(t: &str, meno: &str) -> Option<(u64, u64)> {
    let (_, x) = t.split_once(&format!("{meno} "))?;
    let s = x.split([',', ';', ' ']).next()?;
    let (a, b) = s.split_once('/')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

// ---------------------------------------------------------------- udalosti z riadkov

/// Odkiaľ film alebo stanica.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Zdroj {
    /// skúška prehrávania A6 (film z karty pri meraní)
    SkuskaA6,
    S3,
    /// živá stanica IPTV (`subor=prud`)
    Iptv,
    /// film z karty alebo USB (médiá v Domove)
    #[default]
    Subor,
}

/// Riadok strážcu `strážca: chladné prehrávanie – strop X MHz, jadrá N (dôvod, úroveň u/max)`.
#[derive(Debug, Clone, PartialEq)]
pub struct Strazca {
    pub strop_mhz: u64,
    pub jadra: u64,
    pub dovod: String,
    pub uroven: Option<(u64, u64)>,
}

/// Čo sa stalo s nastaveniami aplikácií (H76).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Nastavenia {
    /// presunuté na 2. oddiel – „10 súborov (S3, DOMOV, IPTV)“
    Presunute(String),
    /// záložná cesta – nastavenia ostávajú na 1. oddiele (dôvod)
    Zalozna(String),
    /// presun sa nepodaril (dôvod)
    Nepodaril(String),
}

/// Stav merania (H67).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Meranie {
    /// „8 min od začiatku pri nečinnosti, prerušené 0×“
    Dokoncene(String),
    Odlozene,
    /// „5 h bez nečinnosti“
    StaleOdlozene(String),
    Spustene,
    Prerusene,
    CakaNaChlad,
}

/// Udalosť z jedného riadku denníka (bez času a krabičky).
#[derive(Debug, Clone, PartialEq)]
pub enum Udalost {
    /// `FILM verzia=1 subor=… dekoder=… fps=…` – začiatok filmu alebo stanice
    Film {
        zdroj: Zdroj,
        dekoder: String,
        fps: Option<f64>,
    },
    /// `FILM_TEPLO cast=usek|celok …` (celý riadok)
    Teplo {
        celok: bool,
        riadok: String,
    },
    /// `FILM_VYSLEDOK …` (celý riadok)
    Vysledok(String),
    /// `FILM_CHYBA <text>` – prehrávanie skončilo chybou
    Chyba(String),
    /// `FILM_SIET opakovani=…`
    Siet {
        opakovani: u64,
    },
    /// `FILM_OBNOVA pokus=… cakanie_ms=… skok_na_okraj=ano|nie prud=obraz|zvuk` (H75; H114: `prud`, bez neho obraz)
    Obnova {
        pokus: u64,
        cakanie_ms: u64,
        skok: bool,
        /// samostatný zvuk HLS (vlastné číslovanie pokusov)
        zvuk: bool,
    },
    /// `FILM_POSUN …` – pretáčanie
    Posun,
    /// `FILM_BRANA dovod=… restart_dekodera=ano|nie` (H74)
    Brana {
        dovod: String,
        restart: bool,
    },
    Strazca(Strazca),
    /// chladné prehrávanie pri filme nebeží (softvérový dekodér, vypnuté, doska bez chladnej sady)
    BezChladneho(String),
    /// pri štarte KLÍČA: chladné prehrávanie zapnuté (`strážca: chladné prehrávanie (H86) – pri hardvérovom …`)
    ChladneZapnute,
    /// `IPTV: stanica 4 (HLS)`, `IPTV: prepnutie stanice 7 …`
    Stanica(String),
    /// `S3: otvorenie z pamäte X ms (…)` / `S3: otvorenie bez pamäte – …; príprava X ms (…)`
    S3Otvorenie {
        z_pamate: bool,
        ms: u64,
    },
    /// `S3: otvorenie z pamäte X ms · obnova zo servera Y ms · zmien Z` (H71); `zmien` `None` – obnova zlyhala
    S3Obnova {
        pamat_ms: Option<u64>,
        server_ms: u64,
        zmien: Option<u64>,
    },
    /// `IPTV: načítanie – kategórie X ms, stanice Y ms (N), blokovaný vstup Z ms` (H82)
    IptvNacitanie {
        kategorie_ms: u64,
        stanice_ms: u64,
        stanic: u64,
        blokovany_ms: u64,
    },
    /// `IPTV: blokovaný vstup najviac X ms (relácia S s)` (H82)
    IptvBlokovany {
        ms: u64,
    },
    /// `plagáty: … rozpis ms (priemer/najdlhšie): … prvý z karty P/N …` (H78)
    Plagaty {
        prvy_z_karty: (u64, u64),
        zamok_karty: Option<(u64, u64)>,
    },
    Nastavenia(Nastavenia),
    Meranie(Meranie),
}

/// Hlásenie bez predpony hostiteľa: (text, zo skúšky A6).
fn bez_predpony(t: &str) -> (&str, bool) {
    if let Some(r) = t.strip_prefix("film (A6): ") {
        return (r, true);
    }
    let t = t.strip_prefix("TV (A8): ").unwrap_or(t);
    (t.strip_prefix("TV ").unwrap_or(t), false)
}

/// Riadok strážcu chladného prehrávania.
fn strazca(t: &str) -> Option<Udalost> {
    let r = t.strip_prefix("strážca: chladné prehrávanie")?;
    if let Some(r) = r.strip_prefix(" – strop ") {
        let strop_mhz = r.split_whitespace().next()?.parse().ok()?;
        let jadra = r.split_once("jadrá ")?.1.split_whitespace().next()?.parse().ok()?;
        let dovod = r.split_once(" (").map_or("", |(_, d)| d.strip_suffix(')').unwrap_or(d)).to_string();
        let uroven = dovod.split_once("úroveň ").and_then(|(_, u)| {
            let (a, b) = u.split([',', ' ', ')']).next()?.split_once('/')?;
            Some((a.parse().ok()?, b.parse().ok()?))
        });
        return Some(Udalost::Strazca(Strazca { strop_mhz, jadra, dovod, uroven }));
    }
    if let Some(r) = r.strip_prefix(" sa nepoužije – ") {
        return Some(Udalost::BezChladneho(r.trim().into()));
    }
    if r.starts_with(" (H86) – ") {
        return Some(Udalost::ChladneZapnute);
    }
    if r.starts_with(" vypnuté") {
        return Some(Udalost::BezChladneho("vypnuté v SKLENIK.TXT".into()));
    }
    let r = r.strip_prefix(" nie – ")?;
    Some(Udalost::BezChladneho(r.trim_end_matches(" (H86)").trim().into()))
}

/// Udalosť z textu hlásenia krabičky (`None` – riadok, ktorý Prehľad nezhŕňa).
pub fn udalost(hlasenie: &str) -> Option<Udalost> {
    let (t, a6) = bez_predpony(hlasenie.trim());
    if let Some(r) = t.strip_prefix("FILM verzia=") {
        let zdroj = match (a6, pole(r, "subor")) {
            (true, _) => Zdroj::SkuskaA6,
            (_, Some("prud")) => Zdroj::Iptv,
            (_, Some("s3")) => Zdroj::S3,
            _ => Zdroj::Subor,
        };
        let dekoder = pole(r, "dekoder").unwrap_or("-").to_string();
        return Some(Udalost::Film { zdroj, dekoder, fps: desatinne(r, "fps").filter(|f| *f > 1.0) });
    }
    if let Some(r) = t.strip_prefix("FILM_TEPLO ") {
        return Some(Udalost::Teplo { celok: pole(r, "cast") == Some("celok"), riadok: r.into() });
    }
    if let Some(r) = t.strip_prefix("FILM_VYSLEDOK ") {
        return Some(Udalost::Vysledok(r.into()));
    }
    if let Some(r) = t.strip_prefix("FILM_CHYBA") {
        return Some(Udalost::Chyba(r.trim().into()));
    }
    if let Some(r) = t.strip_prefix("FILM_SIET ") {
        return Some(Udalost::Siet { opakovani: cele(r, "opakovani")? });
    }
    if let Some(r) = t.strip_prefix("FILM_OBNOVA ") {
        return Some(Udalost::Obnova {
            pokus: cele(r, "pokus")?,
            cakanie_ms: cele(r, "cakanie_ms").unwrap_or(0),
            skok: pole(r, "skok_na_okraj") == Some("ano"),
            zvuk: pole(r, "prud") == Some("zvuk"),
        });
    }
    if t.starts_with("FILM_POSUN ") {
        return Some(Udalost::Posun);
    }
    if let Some(r) = t.strip_prefix("FILM_BRANA ") {
        return Some(Udalost::Brana {
            dovod: pole(r, "dovod").unwrap_or("-").into(),
            restart: pole(r, "restart_dekodera") == Some("ano"),
        });
    }
    if t.starts_with("strážca: ") {
        return strazca(t);
    }
    if let Some(r) = t.strip_prefix("IPTV: stanica ").or_else(|| t.strip_prefix("IPTV: prepnutie stanice ")) {
        let c = r.split_whitespace().next()?;
        return c.chars().all(|z| z.is_ascii_digit()).then(|| Udalost::Stanica(c.into()));
    }
    if let Some(r) = t.strip_prefix("S3: otvorenie ") {
        if let Some((pamat, obnova)) = r.split_once(" · obnova zo servera ") {
            let pamat_ms =
                pamat.strip_prefix("z pamäte ").and_then(|x| x.split_whitespace().next()?.parse().ok());
            if let Some(z) = obnova.strip_prefix("zlyhala po ") {
                let server_ms = z.split_whitespace().next()?.parse().ok()?;
                return Some(Udalost::S3Obnova { pamat_ms, server_ms, zmien: None });
            }
            let server_ms = obnova.split_whitespace().next()?.parse().ok()?;
            let zmien =
                obnova.split_once("zmien ").and_then(|(_, z)| z.split_whitespace().next()?.parse().ok());
            return Some(Udalost::S3Obnova { pamat_ms, server_ms, zmien });
        }
        let z_pamate = r.starts_with("z pamäte ");
        // „z pamäte 1051 ms (…)“, „bez pamäte – obraz až po údajoch servera; príprava 4393 ms (…)“
        let pred = r.split_once(" ms")?.0;
        let ms = pred.split_whitespace().last()?.parse().ok()?;
        return Some(Udalost::S3Otvorenie { z_pamate, ms });
    }
    if let Some(r) = t.strip_prefix("IPTV: načítanie – ") {
        let stanic = r.split_once("ms (").and_then(|(_, x)| x.split(')').next()?.parse().ok()).unwrap_or(0);
        return Some(Udalost::IptvNacitanie {
            kategorie_ms: ms_za(r, "kategórie ")?,
            stanice_ms: ms_za(r, "stanice ")?,
            stanic,
            blokovany_ms: ms_za(r, "blokovaný vstup ")?,
        });
    }
    if let Some(r) = t.strip_prefix("IPTV: blokovaný vstup najviac ") {
        return Some(Udalost::IptvBlokovany { ms: r.split_whitespace().next()?.parse().ok()? });
    }
    if t.starts_with("plagáty: ") && t.contains("prvý z karty ") {
        return Some(Udalost::Plagaty {
            prvy_z_karty: rozpis(t, "prvý z karty")?,
            zamok_karty: rozpis(t, "zámok karty"),
        });
    }
    if let Some(r) = t.strip_prefix("nastavenia: ") {
        return if let Some(x) = r.strip_prefix("presunuté na 2. oddiel ") {
            Some(Udalost::Nastavenia(Nastavenia::Presunute(x.trim().into())))
        } else if let Some(x) = r.strip_prefix("presun sa nepodaril – ") {
            let x = x.split("; staré nastavenia").next().unwrap_or(x);
            Some(Udalost::Nastavenia(Nastavenia::Nepodaril(x.trim().into())))
        } else if r.starts_with("karta nemá 2. oddiel") || r.starts_with("2. oddiel ") {
            let x = r.split(" – nastavenia aplikácií").next().unwrap_or(r);
            Some(Udalost::Nastavenia(Nastavenia::Zalozna(x.trim().into())))
        } else {
            None
        };
    }
    if let Some(r) = t.strip_prefix("meranie ") {
        let m = if let Some(x) = r.strip_prefix("dokončené (") {
            Meranie::Dokoncene(x.trim_end_matches(')').into())
        } else if r.starts_with("po štarte odložené") {
            Meranie::Odlozene
        } else if let Some(x) = r.strip_prefix("po štarte stále odložené – ") {
            Meranie::StaleOdlozene(x.split(" (").next().unwrap_or(x).trim().into())
        } else if r.starts_with("spustené pri nečinnosti") {
            Meranie::Spustene
        } else if r.starts_with("prerušené klávesom") {
            Meranie::Prerusene
        } else if r.starts_with("počká") {
            Meranie::CakaNaChlad
        } else {
            return None;
        };
        return Some(Udalost::Meranie(m));
    }
    None
}

/// Riadok denníka servera → (čas, krabička z denníka „NN Názov (MAC)“, hlásenie). Riadky bez krabičky
/// (server, GitHub) a riadky záznamov („NN … (MAC) · kľúč · 98 kB do …“) sú `None`.
pub fn riadok(r: &str) -> Option<(Cas, &str, &str)> {
    let (cas, t) = prehlad::riadok_dennika(r)?;
    let (kto, hlasenie) = t.split_once("): ")?;
    let vnutri = kto.rsplit_once(" (")?.1;
    (crate::zoznam::mac(vnutri).is_some() || crate::zoznam::seriove(vnutri).is_some()).then_some((
        cas,
        &t[..kto.len() + 1],
        hlasenie,
    ))
}

// ---------------------------------------------------------------- súhrn po krabičkách

/// Chladné prehrávanie počas filmu (H86).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Chladne {
    pub strop_mhz: u64,
    pub jadra: u64,
    pub uroven: Option<(u64, u64)>,
    /// strop čipu (plný výkon) a všetky jadrá – z `FILM_TEPLO`
    pub strop_cipu_mhz: Option<u64>,
    pub jadier_vsetkych: Option<u64>,
    /// strážca zvýšil úroveň (zhoršenie – vynechané snímky, dlhé kolo, procesor pri strope)
    pub zvyseni: u32,
    /// strážca znížil úroveň (pokoj a teplo)
    pub znizeni: u32,
}

/// Posledný film alebo stanica krabičky.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prehravanie {
    pub zdroj: Zdroj,
    /// číslo stanice IPTV
    pub stanica: Option<String>,
    pub od: Cas,
    /// koniec (`FILM_VYSLEDOK`); `None` – prehráva sa alebo výsledok neprišiel
    pub koniec: Option<Cas>,
    pub cas_s: Option<f64>,
    pub dekoder: String,
    pub fps: Option<f64>,
    pub dekodovanych: u64,
    pub zobrazenych: u64,
    pub vynechanych: u64,
    pub zahodenych: u64,
    /// zahodené pre pretáčanie (nie chyba)
    pub zahodenych_posun: u64,
    /// stav z `FILM_VYSLEDOK` (`stav=ok`)
    pub stav_ok: Option<bool>,
    pub chybnych: u64,
    /// najnižšia a najvyššia teplota počas prehrávania
    pub teplota: Option<(f64, f64)>,
    /// takt jadier (najnižší, priemer, najvyšší) – MHz
    pub takt: Option<(f64, f64, f64)>,
    pub cpu_pct: Option<f64>,
    pub chladne: Option<Chladne>,
    /// prečo chladné prehrávanie nebežalo
    pub bez_chladneho: Option<String>,
    pub osd_najviac_ms: Option<u64>,
    pub kolo_najviac_ms: Option<u64>,
    /// pokusy o obnovu spojenia živej stanice (H75; H106: z čísla pokusu – riadky sú riedené)
    pub obnov: u32,
    /// číslo pokusu z posledného riadku `FILM_OBNOVA` (H106 – menšie alebo rovnaké = nový výpadok); H114: [obraz,
    /// zvuk] – každý prúd čísluje pokusy sám
    pub obnova_pokus_posledny: [u64; 2],
    pub obnova_najdlhsie_ms: u64,
    /// najvyššie poradie pokusu od posledného stiahnutého segmentu (dlhý výpadok = veľa pokusov)
    pub obnova_pokus_najviac: u64,
    pub skokov_na_okraj: u32,
    pub opakovani_siete: Option<u64>,
    pub posunov: u32,
    /// dekodér znova od bodu prístupu (H74 – bez obrazu)
    pub restartov_dekodera: u32,
    pub chyba: Option<String>,
    /// úsekov `FILM_TEPLO cast=usek` (počty pred výsledkom sú ich súčet)
    usekov: u32,
}

/// Ako skončila stanica alebo film.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Koniec {
    /// ešte hrá (alebo výsledok neprišiel)
    Prehrava,
    /// zastavená alebo prepnutá človekom (stanica neskončila sama)
    Zastavena,
    /// skončila sama (dôvod)
    Sama(String),
}

impl Prehravanie {
    fn nove(
        zdroj: Zdroj,
        stanica: Option<String>,
        od: Cas,
        dekoder: String,
        fps: Option<f64>,
    ) -> Prehravanie {
        Prehravanie { zdroj, stanica, od, dekoder, fps, ..Prehravanie::default() }
    }

    /// Perióda snímky (ms).
    pub fn snimka_ms(&self) -> f64 {
        self.fps.map_or(SNIMKA_MS, |f| 1000.0 / f)
    }

    fn teplota(&mut self, a: f64, b: f64) {
        let (lo, hi) = (a.min(b), a.max(b));
        self.teplota = Some(self.teplota.map_or((lo, hi), |(x, y)| (x.min(lo), y.max(hi))));
    }

    fn teplo(&mut self, celok: bool, r: &str) {
        if let Some((a, b)) = dvojica(r, "teplota", '-') {
            self.teplota(a, b);
        }
        let najviac = |x: Option<u64>, k: &str| match (x, cele(r, k)) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        self.osd_najviac_ms = najviac(self.osd_najviac_ms, "osd_najviac_ms");
        self.kolo_najviac_ms = najviac(self.kolo_najviac_ms, "kolo_najviac_ms");
        if let Some(t) = pole(r, "takt_mhz") {
            let v: Vec<f64> = t.split('/').filter_map(|x| x.parse().ok()).collect();
            if let [a, b, c] = v[..] {
                self.takt = Some((a, b, c));
            }
        }
        self.cpu_pct = desatinne(r, "cpu_pct").or(self.cpu_pct);
        match dvojica(r, "chladne", '/') {
            Some((u, n)) => {
                let c = self.chladne.get_or_insert_with(Chladne::default);
                c.uroven = Some((u as u64, n as u64));
                if let Some((s, cip)) = dvojica(r, "strop_mhz", '/') {
                    if c.strop_mhz == 0 {
                        c.strop_mhz = s as u64;
                    }
                    c.strop_cipu_mhz = Some(cip as u64);
                }
                if let Some((j, v)) = dvojica(r, "jadier", '/') {
                    if c.jadra == 0 {
                        c.jadra = j as u64;
                    }
                    c.jadier_vsetkych = Some(v as u64);
                }
            }
            None if pole(r, "chladne") == Some("-")
                && self.chladne.is_none()
                && self.bez_chladneho.is_none() =>
            {
                self.bez_chladneho = Some(if self.dekoder.starts_with("sw-") {
                    format!("softvérový dekodér {} potrebuje výkon", self.dekoder)
                } else {
                    "nebežalo".into()
                });
            }
            None => {}
        }
        if celok {
            // celý film (pred výsledkom): súčty za film – platia, aj keby výsledok neprišiel (pád prehrávača)
            if let Some(d) = cele(r, "dekodovanych") {
                self.dekodovanych = d;
                self.zobrazenych = cele(r, "zobrazenych").unwrap_or(0);
                self.vynechanych = cele(r, "vynechanych").unwrap_or(0);
                self.zahodenych = cele(r, "zahodenych").unwrap_or(0);
                self.usekov = 0;
            }
            self.zahodenych_posun = cele(r, "zahodenych_posun").unwrap_or(self.zahodenych_posun);
            self.cas_s = desatinne(r, "cas_s").or(self.cas_s);
        } else if self.koniec.is_none() {
            // pred výsledkom: súčet úsekov
            self.usekov += 1;
            self.dekodovanych += cele(r, "dekodovanych").unwrap_or(0);
            self.zobrazenych += cele(r, "zobrazenych").unwrap_or(0);
            self.vynechanych += cele(r, "vynechanych").unwrap_or(0);
            self.zahodenych += cele(r, "zahodenych").unwrap_or(0);
            self.zahodenych_posun += cele(r, "zahodenych_posun").unwrap_or(0);
            self.cas_s = Some(self.cas_s.unwrap_or(0.0) + desatinne(r, "cas_s").unwrap_or(0.0));
        }
    }

    fn vysledok(&mut self, cas: Cas, r: &str) {
        self.koniec = Some(cas);
        self.cas_s = desatinne(r, "cas_s").or(self.cas_s);
        let c = |k: &str| cele(r, k).unwrap_or(0);
        self.dekodovanych = cele(r, "dekodovanych").or_else(|| cele(r, "paketov")).unwrap_or(0);
        self.zobrazenych = c("zobrazenych");
        self.vynechanych = c("vynechanych");
        self.zahodenych = c("zahodenych");
        self.chybnych = c("chybnych");
        self.stav_ok = pole(r, "stav").map(|s| s == "ok");
        if let Some((a, b)) = dvojica(r, "teplota", '-') {
            self.teplota(a, b);
        }
        if self.takt.is_none()
            && let Some(t) = pole(r, "takt_mhz")
        {
            let v: Vec<f64> = t.split('/').filter_map(|x| x.parse().ok()).collect();
            if let [a, b, c] = v[..] {
                self.takt = Some((a, b, c));
            }
        }
        self.cpu_pct = self.cpu_pct.or_else(|| desatinne(r, "cpu_pct"));
    }

    /// Ako skončila (stanica: či skončila sama – chyba prehrávača, `stav=chyba`, alebo do H75 výpadok siete).
    pub fn ako_skoncila(&self) -> Koniec {
        if let Some(e) = &self.chyba {
            return Koniec::Sama(if e.is_empty() {
                "chyba prehrávača".into()
            } else {
                format!("chyba: {e}")
            });
        }
        if self.koniec.is_none() {
            return Koniec::Prehrava;
        }
        if self.stav_ok == Some(false) {
            return Koniec::Sama("prehrávač hlási chybu".into());
        }
        let opakovani = self.opakovani_siete.unwrap_or(0);
        if self.zdroj == Zdroj::Iptv
            && opakovani >= OPAKOVANI_VYPADKU
            && self.chybnych >= 1
            && self.obnov == 0
        {
            return Koniec::Sama(format!(
                "výpadok siete, prehrávač sa vzdal po {opakovani} opakovaniach (staršia verzia – nová sa pripája \
                 znova sama)"
            ));
        }
        Koniec::Zastavena
    }

    /// Podiel vynechaných snímok z dekódovaných (0–1).
    pub fn podiel_vynechanych(&self) -> Option<f64> {
        (self.dekodovanych > 0).then(|| self.vynechanych as f64 / self.dekodovanych as f64)
    }
}

/// Priemer a najdlhšie (ms) z rozpisu dávky plagátov.
pub type PriemerNajviac = (u64, u64);

/// Všetko, čo Prehľad o krabičke vie z denníka (údaj s časom riadku).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StavKrabicky {
    /// „02 X96 Max Plus“ (zo zoznamu zariadení)
    pub meno: String,
    pub cislo: Option<u32>,
    /// posledný film alebo stanica z Domova – IPTV, S3, karta (aj prebiehajúce)
    pub prehravanie: Option<Prehravanie>,
    /// posledná skúška filmu A6 pri meraní (beží pri každom meraní – nesmie zakryť skutočné prehrávanie)
    pub skuska_a6: Option<Prehravanie>,
    /// naposledy začala skúška A6 (riadky prehrávača patria jej)
    posledna_a6: bool,
    pub s3_otvorenie: Option<(Cas, bool, u64)>,
    pub s3_obnova: Option<(Cas, Option<u64>, u64, Option<u64>)>,
    /// (čas, kategórie ms, stanice ms, staníc, blokovaný vstup ms)
    pub iptv: Option<(Cas, u64, u64, u64, u64)>,
    pub iptv_blokovany: Option<(Cas, u64)>,
    /// (čas, prvý z karty, zámok karty) – priemer/najdlhšie ms
    pub plagaty: Option<(Cas, PriemerNajviac, Option<PriemerNajviac>)>,
    pub nastavenia: Option<(Cas, Nastavenia)>,
    pub meranie: Option<(Cas, Meranie)>,
    /// posledná stanica z Domova (pre najbližší začiatok prúdu)
    stanica: Option<String>,
    /// chladné prehrávanie nebeží – dôvod zo štartu (vypnuté, doska bez chladnej sady)
    bez_chladneho: Option<String>,
}

impl StavKrabicky {
    /// Krabička bez jediného riadku (meno „02 X96 Max Plus“ zo zoznamu zariadení).
    pub fn nova(meno: String) -> StavKrabicky {
        StavKrabicky { cislo: prehlad::cislo_zariadenia(&meno), meno, ..StavKrabicky::default() }
    }

    /// Posledné začaté prehrávanie (skúška A6 alebo z Domova).
    fn posledne(&mut self) -> Option<&mut Prehravanie> {
        if self.posledna_a6 { self.skuska_a6.as_mut() } else { self.prehravanie.as_mut() }
    }

    /// Pripočíta udalosť ďalšieho riadku denníka (riadky idú od najstaršieho).
    pub fn pridaj(&mut self, cas: Cas, u: Udalost) {
        let hra = if self.posledna_a6 { self.skuska_a6.as_mut() } else { self.prehravanie.as_mut() }
            .filter(|p| p.koniec.is_none());
        match u {
            Udalost::Film { zdroj, dekoder, fps } => {
                let stanica = if zdroj == Zdroj::Iptv { self.stanica.clone() } else { None };
                let mut p = Prehravanie::nove(zdroj, stanica, cas, dekoder, fps);
                p.bez_chladneho = self.bez_chladneho.clone();
                self.posledna_a6 = zdroj == Zdroj::SkuskaA6;
                if self.posledna_a6 {
                    self.skuska_a6 = Some(p);
                } else {
                    self.prehravanie = Some(p);
                }
            }
            Udalost::Teplo { celok, riadok } => {
                if let Some(p) = hra {
                    p.teplo(celok, &riadok);
                }
            }
            Udalost::Vysledok(r) => {
                if let Some(p) = hra {
                    p.vysledok(cas, &r);
                }
            }
            Udalost::Chyba(e) => {
                if let Some(p) = self.posledne() {
                    // chyba príde pred výsledkom (aj tesne po ňom – patrí k tomu istému filmu)
                    p.chyba.get_or_insert(e);
                }
            }
            Udalost::Siet { opakovani } => {
                if let Some(p) = hra {
                    p.opakovani_siete = Some(opakovani);
                }
            }
            Udalost::Obnova { pokus, cakanie_ms, skok, zvuk } => {
                if let Some(p) = hra {
                    // H106 (H108 nález 4): riadky sú riedené (1., 2., 5., 10. pokus, potom raz za minútu; skok na
                    // okraj vždy) – pokusy z čísla pokusu: väčšie = ten istý výpadok, inak nový od 1; H114 (H112
                    // nález 2): obraz a samostatný zvuk zvlášť (inak by sa ich riadky striedali ako nové výpadky)
                    let posledny = &mut p.obnova_pokus_posledny[usize::from(zvuk)];
                    let n = if pokus > *posledny { pokus - *posledny } else { pokus };
                    *posledny = pokus;
                    p.obnov = p.obnov.saturating_add(u32::try_from(n).unwrap_or(u32::MAX));
                    p.obnova_pokus_najviac = p.obnova_pokus_najviac.max(pokus);
                    p.obnova_najdlhsie_ms = p.obnova_najdlhsie_ms.max(cakanie_ms);
                    p.skokov_na_okraj += u32::from(skok);
                }
            }
            Udalost::Posun => {
                if let Some(p) = hra {
                    p.posunov += 1;
                }
            }
            Udalost::Brana { dovod, restart } => {
                if let Some(p) = hra {
                    // H74: strážca dekodéra – bez obrazu 3 s → znova od ďalšieho bodu prístupu
                    p.restartov_dekodera += u32::from(restart || dovod == "bez_obrazu");
                }
            }
            Udalost::Strazca(s) => {
                // riadok konca („koniec filmu – normál“) príde po výsledku – k filmu už nepatrí
                if let Some(p) = hra {
                    let c = p.chladne.get_or_insert_with(Chladne::default);
                    if s.dovod.starts_with("začiatok filmu")
                        || s.dovod.starts_with("zhoršenie")
                        || s.dovod.starts_with("pokoj")
                    {
                        c.strop_mhz = s.strop_mhz;
                        c.jadra = s.jadra;
                        c.uroven = s.uroven.or(c.uroven);
                    }
                    c.zvyseni += u32::from(s.dovod.starts_with("zhoršenie"));
                    c.znizeni += u32::from(s.dovod.starts_with("pokoj"));
                    p.bez_chladneho = None;
                }
                self.bez_chladneho = None;
            }
            Udalost::ChladneZapnute => self.bez_chladneho = None,
            Udalost::BezChladneho(d) => match hra {
                Some(p) => p.bez_chladneho = Some(d),
                // pri štarte KLÍČA (vypnuté, doska bez chladnej sady) – platí pre ďalšie filmy
                None => self.bez_chladneho = Some(d),
            },
            Udalost::Stanica(c) => self.stanica = Some(c),
            Udalost::S3Otvorenie { z_pamate, ms } => self.s3_otvorenie = Some((cas, z_pamate, ms)),
            Udalost::S3Obnova { pamat_ms, server_ms, zmien } => {
                self.s3_obnova = Some((cas, pamat_ms, server_ms, zmien));
            }
            Udalost::IptvNacitanie { kategorie_ms, stanice_ms, stanic, blokovany_ms } => {
                self.iptv = Some((cas, kategorie_ms, stanice_ms, stanic, blokovany_ms));
            }
            Udalost::IptvBlokovany { ms } => self.iptv_blokovany = Some((cas, ms)),
            Udalost::Plagaty { prvy_z_karty, zamok_karty } => {
                self.plagaty = Some((cas, prvy_z_karty, zamok_karty));
            }
            Udalost::Nastavenia(n) => {
                // presunuté sa nezmení na „nič“: ďalší štart už nič nepresúva a riadok nepíše
                self.nastavenia = Some((cas, n));
            }
            Udalost::Meranie(m) => self.meranie = Some((cas, m)),
        }
    }
}

/// Súhrn denníka servera po krabičkách (zoradené podľa čísla zo zoznamu, krabičky mimo zoznamu na konci).
/// Riadky s časom 1970 (hodiny ešte nenastavené) dostanú čas predchádzajúceho riadku. Krabička bez jediného
/// zhŕňaného riadku sa neukáže.
pub fn suhrn(dennik: &str, zoznam: &[Zariadenie]) -> Vec<StavKrabicky> {
    let mut m: HashMap<String, StavKrabicky> = HashMap::new();
    let mut mena: HashMap<&str, String> = HashMap::new();
    let mut posledny: Option<Cas> = None;
    for (cas, kto, hlasenie) in dennik.lines().filter_map(riadok) {
        let cas = if cas.0 >= 2000 {
            posledny = Some(cas);
            cas
        } else {
            posledny.unwrap_or(cas)
        };
        let Some(u) = udalost(hlasenie) else { continue };
        let meno = mena.entry(kto).or_insert_with(|| prehlad::meno_krabicky(kto, zoznam)).clone();
        let k = m.entry(meno.clone()).or_insert_with(|| StavKrabicky::nova(meno));
        k.pridaj(cas, u);
    }
    let mut v: Vec<StavKrabicky> = m.into_values().collect();
    v.sort_by(|a, b| (a.cislo.is_none(), a.cislo, &a.meno).cmp(&(b.cislo.is_none(), b.cislo, &b.meno)));
    v
}

// ---------------------------------------------------------------- riadky pre okno

/// Jeden riadok tabuľky „Ako krabičky naozaj bežia“.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Riadok {
    /// „Plynulosť“ (riadok krabičky – jej meno)
    pub co: String,
    /// text so znakom značky na začiatku
    pub text: String,
    pub kedy: String,
    pub znacka: Znacka,
    /// riadok krabičky (tučne, farebný prúžok)
    pub nadpis: bool,
    pub tip: String,
}

/// Číslo s desatinnou čiarkou na jedno miesto.
fn jedno(x: f64) -> String {
    format!("{x:.1}").replace('.', ",")
}

/// Percento s čiarkou („99,8 %“, malé „0,1 %“).
fn percent(podiel: f64) -> String {
    format!("{} %", jedno(podiel * 100.0))
}

/// Trvanie pre ľudí: „36 s“, „2 min 28 s“, „1 h 5 min“.
pub fn trvanie(s: f64) -> String {
    let s = s.max(0.0).round() as u64;
    match s {
        0..60 => format!("{s} s"),
        60..3600 => format!("{} min {} s", s / 60, s % 60),
        _ => format!("{} h {} min", s / 3600, s / 60 % 60),
    }
}

/// Prvé písmeno malé („Spojenie (IPTV)“ → „spojenie (IPTV)“), skratka ostane („OSD …“).
fn male_prve(t: &str) -> String {
    let mut z = t.chars();
    match (z.next(), z.next()) {
        (Some(a), Some(b)) if b.is_lowercase() => a.to_lowercase().chain(t.chars().skip(1)).collect(),
        _ => t.into(),
    }
}

/// Názov prehrávania pre človeka.
pub fn nazov(p: &Prehravanie) -> String {
    match (p.zdroj, &p.stanica) {
        (Zdroj::Iptv, Some(c)) => format!("IPTV – stanica {c}"),
        (Zdroj::Iptv, None) => "IPTV – živá stanica".into(),
        (Zdroj::S3, _) => "film zo S3".into(),
        (Zdroj::SkuskaA6, _) => "skúška filmu A6 (pri meraní)".into(),
        (Zdroj::Subor, _) => "film z karty alebo USB".into(),
    }
}

/// Riadky jednej krabičky: riadok s menom a súhrnom značiek, potom Prehrávanie, Rýchlosť, Stav (len čo je v denníku).
pub fn riadky(k: &StavKrabicky, dnes: Den) -> Vec<Riadok> {
    let mut v: Vec<Riadok> = Vec::new();
    // čas 1970 (hodiny krabičky ani servera ešte nenastavené a pred ním nič) – „–“
    let kedy = |c: Cas| if c.0 >= 2000 { prehlad::kedy(c, dnes) } else { "–".into() };
    let mut pridaj = |co: &str, text: String, cas: Option<Cas>, znacka: Znacka, tip: String| {
        v.push(Riadok {
            co: co.into(),
            text: format!("{}{text}", znacka.znak()),
            kedy: cas.map_or(String::new(), kedy),
            znacka,
            nadpis: false,
            tip,
        });
    };
    let (ciel, strop) = profil(&k.meno);
    // ------------------------------------------------ prehrávanie: podrobne posledné z Domova, inak skúška A6
    match k.prehravanie.as_ref().or(k.skuska_a6.as_ref()) {
        None => pridaj("Prehrávanie", "zatiaľ žiadne v denníku".into(), None, Znacka::Nic, String::new()),
        Some(p) => {
            let dlzka = p.cas_s.map(trvanie);
            let text = match (p.ako_skoncila(), dlzka) {
                (Koniec::Prehrava, Some(d)) => format!("{} · prehráva sa ({d})", nazov(p)),
                (Koniec::Prehrava, None) => format!("{} · prehráva sa", nazov(p)),
                (_, Some(d)) => format!("{} · {d}", nazov(p)),
                (_, None) => nazov(p),
            };
            let tip = format!(
                "začiatok {}{} · dekodér {}{}",
                kedy(p.od),
                p.koniec.map_or(String::new(), |c| format!(", koniec {}", kedy(c))),
                p.dekoder,
                p.fps.map_or(String::new(), |f| format!(", {} snímok/s", jedno(f)))
            );
            pridaj("Prehrávanie", text, Some(p.koniec.unwrap_or(p.od)), Znacka::Nic, tip);
            // plynulosť
            match p.podiel_vynechanych() {
                Some(_) if p.zobrazenych == 0 => pridaj(
                    "   Plynulosť",
                    format!("žiadny obraz – dekódovaných {}, zobrazených 0", p.dekodovanych),
                    None,
                    Znacka::Zle,
                    "Dekodér vrátil snímky, na obrazovku nedošla žiadna (čierny obraz).".into(),
                ),
                Some(podiel) => {
                    let mut t = format!(
                        "zobrazených {} z {} ({}) · vynechaných {} ({})",
                        p.zobrazenych,
                        p.dekodovanych,
                        percent(p.zobrazenych as f64 / p.dekodovanych as f64),
                        p.vynechanych,
                        percent(podiel)
                    );
                    if p.zahodenych > 0 {
                        t += &format!(" · zahodených {}", p.zahodenych);
                    }
                    if p.koniec.is_none() && p.usekov > 0 {
                        t += &format!(" (zatiaľ, {} úsekov po 30 s)", p.usekov);
                    }
                    let tip = format!(
                        "Vynechané = snímky, ktoré nestihli svoj čas (výkon). Do 1 % dobré, do 5 % pozor. \
                         Zahodené pre pretáčanie: {}.",
                        p.zahodenych_posun
                    );
                    pridaj("   Plynulosť", t, None, znacka_vynechanych(podiel), tip);
                }
                None => pridaj(
                    "   Plynulosť",
                    "zatiaľ bez počtov snímok".into(),
                    None,
                    Znacka::Nic,
                    String::new(),
                ),
            }
            // teplota
            if let Some((lo, hi)) = p.teplota {
                pridaj(
                    "   Teplota",
                    format!("{} – {} °C (cieľ {ciel:.0} °C, strop {strop:.0} °C)", jedno(lo), jedno(hi)),
                    None,
                    znacka_teploty(hi, (ciel, strop)),
                    "Najnižšia a najvyššia teplota čipu počas prehrávania. Nad cieľom pozor, nad stropom zlé.".into(),
                );
            }
            // chladné prehrávanie
            let takt = p
                .takt
                .map_or(String::new(), |(a, b, c)| format!("takt {a:.0}–{c:.0} MHz, priemer {b:.0} MHz"));
            let cpu = p.cpu_pct.map_or(String::new(), |c| format!(" · prehrávač {c:.0} % jadra"));
            match (&p.chladne, &p.bez_chladneho) {
                (Some(c), _) => {
                    let mut t = format!("strop {} MHz", c.strop_mhz);
                    if let Some(s) = c.strop_cipu_mhz {
                        t += &format!(" z {s}");
                    }
                    t += &format!(", jadrá {}", c.jadra);
                    if let Some(j) = c.jadier_vsetkych {
                        t += &format!(" zo {j}");
                    }
                    if let Some((u, n)) = c.uroven {
                        t += &format!(" (úroveň {u}/{n})");
                    }
                    let znacka = if c.zvyseni + c.znizeni == 0 {
                        t += " · strážca úroveň nemenil";
                        Znacka::Dobre
                    } else {
                        let mut z = Vec::new();
                        if c.zvyseni > 0 {
                            z.push(format!("zvýšil {}× (snímky nestíhali)", c.zvyseni));
                        }
                        if c.znizeni > 0 {
                            z.push(format!("znížil {}× (teplo)", c.znizeni));
                        }
                        t += &format!(" · strážca zasiahol: {}", z.join(", "));
                        if c.zvyseni > 0 { Znacka::Pozor } else { Znacka::Dobre }
                    };
                    pridaj("   Chladné prehrávanie", t, None, znacka, format!("{takt}{cpu}"));
                }
                (None, Some(d)) => pridaj(
                    "   Chladné prehrávanie",
                    format!("nebežalo – {d}"),
                    None,
                    Znacka::Nic,
                    format!("{takt}{cpu}"),
                ),
                (None, None) => {}
            }
            // OSD
            if let Some(o) = p.osd_najviac_ms {
                let sn = p.snimka_ms();
                let mut t = format!("najdlhšie {o} ms (snímka {sn:.0} ms)");
                if let Some(k) = p.kolo_najviac_ms {
                    t += &format!(" · najdlhšie kolo prehrávača {k} ms");
                }
                let z = znacka_osd(o, sn).max(p.kolo_najviac_ms.map_or(Znacka::Dobre, |k| {
                    // kolo dlhšie ako snímka zmešká obnovenie obrazu
                    if k > OSD_ZLE_MS { Znacka::Pozor } else { Znacka::Dobre }
                }));
                pridaj(
                    "   OSD (nápisy na obraze)",
                    t,
                    None,
                    z,
                    "Najdlhšie kreslenie nápisov (číslo stanice, titulky, priebeh) v slučke prehrávača. Dlhšie \
                     ako jedna snímka – obraz môže trhnúť."
                        .into(),
                );
            }
            // spojenie živej stanice
            if p.zdroj == Zdroj::Iptv {
                let koniec = p.ako_skoncila();
                let obnovy = match p.obnov {
                    0 if matches!(koniec, Koniec::Sama(_)) => String::new(),
                    0 => "spojenie nevypadlo".to_string(),
                    n => format!(
                        "spojenie obnovené {n}× (najdlhšie čakanie {}{})",
                        trvanie(p.obnova_najdlhsie_ms as f64 / 1000.0),
                        if p.skokov_na_okraj > 0 {
                            format!(", skok na živý okraj {}×", p.skokov_na_okraj)
                        } else {
                            String::new()
                        }
                    ),
                };
                let (konci, z) = match &koniec {
                    Koniec::Prehrava => ("stanica hrá".to_string(), Znacka::Nic),
                    Koniec::Zastavena => ("stanica neskončila sama".to_string(), Znacka::Dobre),
                    Koniec::Sama(d) => (format!("stanica skončila sama – {d}"), Znacka::Zle),
                };
                let z = if p.obnov > 0 { z.max(Znacka::Pozor) } else { z };
                pridaj(
                    "   Spojenie (IPTV)",
                    if obnovy.is_empty() { konci } else { format!("{obnovy} · {konci}") },
                    None,
                    z,
                    format!(
                        "Od H75 sa živá stanica po výpadku siete pripája znova sama (FILM_OBNOVA) a skončí len \
                         tlačidlom Stop alebo prepnutím. Najviac pokusov za sebou: {}.",
                        p.obnova_pokus_najviac
                    ),
                );
            } else if let Koniec::Sama(d) = p.ako_skoncila() {
                pridaj("   Koniec", format!("skončilo samo – {d}"), None, Znacka::Zle, String::new());
            }
            // pretáčanie a dekodér
            if p.posunov + p.restartov_dekodera > 0 {
                let mut c = Vec::new();
                if p.posunov > 0 {
                    c.push(format!("pretáčanie {}×", p.posunov));
                }
                if p.restartov_dekodera > 0 {
                    c.push(format!("dekodér spustený znova {}× (nebol obraz)", p.restartov_dekodera));
                }
                let z = if p.restartov_dekodera > 0 { Znacka::Pozor } else { Znacka::Nic };
                pridaj("   Pretáčanie a dekodér", c.join(" · "), None, z, String::new());
            }
        }
    }
    // skúška filmu A6 jedným riadkom, keď sú podrobne prehrávanie z Domova
    if let (Some(_), Some(a)) = (&k.prehravanie, &k.skuska_a6) {
        let mut c = Vec::new();
        let mut z = Znacka::Nic;
        match a.podiel_vynechanych() {
            Some(_) if a.zobrazenych == 0 => {
                c.push("žiadny obraz".to_string());
                z = Znacka::Zle;
            }
            Some(podiel) => {
                c.push(format!(
                    "zobrazených {} · vynechaných {}",
                    percent(a.zobrazenych as f64 / a.dekodovanych as f64),
                    percent(podiel)
                ));
                z = z.max(znacka_vynechanych(podiel));
            }
            None => {
                c.push(if a.koniec.is_none() { "prehráva sa".into() } else { "bez počtov snímok".into() })
            }
        }
        if let Some((lo, hi)) = a.teplota {
            c.push(format!("{} – {} °C", jedno(lo), jedno(hi)));
            z = z.max(znacka_teploty(hi, (ciel, strop)));
        }
        if let Koniec::Sama(d) = a.ako_skoncila() {
            c.push(format!("skončila sama – {d}"));
            z = Znacka::Zle;
        }
        pridaj(
            "Skúška filmu A6",
            c.join(" · "),
            Some(a.koniec.unwrap_or(a.od)),
            z,
            "Skúška prehrávania pri každom meraní (film z karty, 30 s).".into(),
        );
    }
    // ------------------------------------------------ rýchlosť
    if let Some((cas, z_pamate, ms)) = k.s3_otvorenie {
        let mut t =
            format!("otvorenie {} {ms} ms", if z_pamate { "z pamäte" } else { "bez pamäte (zo servera)" });
        let mut cas = cas;
        if let Some((c2, _, server, zmien)) =
            k.s3_obnova.filter(|o| prehlad::poradie(o.0) >= prehlad::poradie(cas))
        {
            t += &match zmien {
                Some(z) => format!(" · obnova zo servera {server} ms (zmien {z})"),
                None => format!(" · obnova zo servera zlyhala po {server} ms"),
            };
            cas = c2;
        }
        pridaj(
            "Rýchlosť S3",
            t,
            Some(cas),
            znacka_do(ms as f64, S3_DOBRE_MS as f64, S3_ZLE_MS as f64),
            "Od stlačenia po obraz na TV. Do 1,5 s dobré, do 4 s pozor. Obnova zo servera beží potom na pozadí."
                .into(),
        );
    }
    if let Some((cas, kat, stanice, n, blok)) = k.iptv {
        let blok_najviac = k.iptv_blokovany.filter(|b| prehlad::poradie(b.0) >= prehlad::poradie(cas));
        let blok_ms = blok_najviac.map_or(blok, |b| b.1.max(blok));
        let z = znacka_do(stanice as f64, IPTV_DOBRE_MS as f64, IPTV_ZLE_MS as f64).max(znacka_do(
            blok_ms as f64,
            BLOK_DOBRE_MS as f64,
            BLOK_ZLE_MS as f64,
        ));
        pridaj(
            "Rýchlosť IPTV",
            format!(
                "stanice za {stanice} ms ({n}) · blokovaný vstup {}{blok_ms} ms",
                if blok_najviac.is_some() { "najviac " } else { "" }
            ),
            Some(blok_najviac.map_or(cas, |b| b.0)),
            z,
            format!(
                "Kategórie za {kat} ms. Blokovaný vstup = ako dlho ovládač nereagoval (do 300 ms dobré, do 1 s \
                 pozor); stanice do 2 s dobré, do 5 s pozor."
            ),
        );
    } else if let Some((cas, ms)) = k.iptv_blokovany {
        pridaj(
            "Rýchlosť IPTV",
            format!("blokovaný vstup najviac {ms} ms"),
            Some(cas),
            znacka_do(ms as f64, BLOK_DOBRE_MS as f64, BLOK_ZLE_MS as f64),
            String::new(),
        );
    }
    if let Some((cas, (priemer, najviac), zamok)) = k.plagaty {
        let mut t = format!("prvý z karty priemerne {priemer} ms (najdlhšie {najviac} ms)");
        if let Some((a, b)) = zamok {
            t += &format!(" · zámok karty {a}/{b} ms");
        }
        pridaj(
            "Rýchlosť plagátov",
            t,
            Some(cas),
            znacka_do(priemer as f64, PLAGAT_DOBRE_MS as f64, PLAGAT_ZLE_MS as f64),
            "Od začiatku dávky z karty po prvý plagát na obrazovke (H78). Do 0,5 s dobré, do 2 s pozor."
                .into(),
        );
    }
    // ------------------------------------------------ stav
    match &k.nastavenia {
        Some((cas, Nastavenia::Presunute(x))) => {
            pridaj("Nastavenia", format!("presunuté na 2. oddiel – {x}"), Some(*cas), Znacka::Dobre, String::new())
        }
        Some((cas, Nastavenia::Zalozna(x))) => pridaj(
            "Nastavenia",
            format!("nepresunuté – {x}; ostávajú na 1. oddiele"),
            Some(*cas),
            Znacka::Pozor,
            String::new(),
        ),
        Some((cas, Nastavenia::Nepodaril(x))) => pridaj(
            "Nastavenia",
            format!("presun sa nepodaril – {x}; staré nastavenia ostávajú"),
            Some(*cas),
            Znacka::Zle,
            String::new(),
        ),
        None if k.prehravanie.is_some() || k.skuska_a6.is_some() || k.s3_otvorenie.is_some() => pridaj(
            "Nastavenia",
            "v denníku nie je – presúvajú sa len raz (pri prvom štarte novej verzie), možno skôr, ako siaha denník"
                .into(),
            None,
            Znacka::Nic,
            String::new(),
        ),
        None => {}
    }
    if let Some((cas, m)) = &k.meranie {
        let (t, z) = match m {
            Meranie::Dokoncene(x) => (format!("dokončené ({x})"), Znacka::Dobre),
            Meranie::Odlozene => (
                "odložené po štarte – spustí sa pri nečinnosti (10 min bez klávesu alebo po vypnutí TV)"
                    .into(),
                Znacka::Nic,
            ),
            Meranie::StaleOdlozene(x) => (format!("stále odložené – {x}"), Znacka::Pozor),
            Meranie::Spustene => ("beží (spustené pri nečinnosti)".into(), Znacka::Nic),
            Meranie::Prerusene => {
                ("prerušené klávesom – dokončí sa pri ďalšej nečinnosti".into(), Znacka::Nic)
            }
            Meranie::CakaNaChlad => ("čaká – krabička je teplá (chladný systém)".into(), Znacka::Pozor),
        };
        pridaj("Meranie", t, Some(*cas), z, String::new());
    }
    // riadok krabičky: súhrn značiek
    let najhorsia = v.iter().map(|r| r.znacka).max().unwrap_or_default();
    let co_horsie: Vec<String> = v
        .iter()
        .filter(|r| r.znacka == najhorsia && najhorsia >= Znacka::Pozor)
        .map(|r| male_prve(r.co.trim()))
        .collect();
    let text = match najhorsia {
        Znacka::Zle | Znacka::Pozor => {
            format!("{}{}: {}", najhorsia.znak(), najhorsia.slovo(), co_horsie.join(", "))
        }
        Znacka::Dobre => format!("{}beží dobre", Znacka::Dobre.znak()),
        Znacka::Nic => "zatiaľ bez hodnotenia".into(),
    };
    v.insert(
        0,
        Riadok {
            co: k.meno.clone(),
            text,
            kedy: String::new(),
            znacka: najhorsia,
            nadpis: true,
            tip: format!("Teplotný profil: cieľ {ciel:.0} °C, strop {strop:.0} °C"),
        },
    );
    v
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn zoznam() -> Vec<Zariadenie> {
        crate::zoznam::citaj(
            "2 | 02:00:00:00:00:02 | X96 Max Plus\n3 | 02:00:00:00:00:03 | RPi 3 B+ | 0000000000000003\n\
             5 | 02:00:00:00:00:05 | RPi 400\n",
        )
    }

    const X96: &str = "02 X96 Max Plus (02-00-00-00-00-02)";

    /// Riadok denníka servera krabičky 02.
    fn dn(cas: &str, t: &str) -> String {
        format!("2026-12-08 {cas}  {X96}: {t}\n")
    }

    // ------------------------------------------------ rozbor jednotlivých riadkov (tvary z KLÍČA)

    #[test]
    fn rozbor_film_teplo_a_vysledok() {
        let f = udalost(
            "TV (A8): TV FILM verzia=1 subor=prud kontajner=MPEG-TS tok=H264 video=1920x1080 fps=25.000 \
             dekoder=meson-vdec rezim=1920x1080@25.000",
        );
        assert_eq!(
            f,
            Some(Udalost::Film { zdroj: Zdroj::Iptv, dekoder: "meson-vdec".into(), fps: Some(25.0) })
        );
        let a6 = udalost("film (A6): FILM verzia=1 subor=film_a6.mkv fps=23.976 dekoder=meson-vdec");
        assert!(matches!(a6, Some(Udalost::Film { zdroj: Zdroj::SkuskaA6, .. })));
        let s3 = udalost("TV (A8): TV FILM verzia=1 subor=s3 dekoder=meson-vdec fps=23.976");
        assert!(matches!(s3, Some(Udalost::Film { zdroj: Zdroj::S3, .. })));
        let sub = udalost("TV (A8): TV FILM verzia=1 subor=x.mkv dekoder=sw-hevc fps=-");
        assert_eq!(sub, Some(Udalost::Film { zdroj: Zdroj::Subor, dekoder: "sw-hevc".into(), fps: None }));
        let t = udalost(TEPLO_CELOK).unwrap();
        assert!(matches!(t, Udalost::Teplo { celok: true, .. }));
        assert!(matches!(udalost(TEPLO_USEK), Some(Udalost::Teplo { celok: false, .. })));
        assert!(matches!(udalost(VYSLEDOK_A6), Some(Udalost::Vysledok(_))));
        assert_eq!(
            udalost("TV (A8): TV FILM_CHYBA dekodér: Invalid argument (os error 22)"),
            Some(Udalost::Chyba("dekodér: Invalid argument (os error 22)".into()))
        );
        assert_eq!(
            udalost("TV (A8): TV FILM_SIET opakovani=4 dns_z_pamate=8 dns_zastarane=0"),
            Some(Udalost::Siet { opakovani: 4 })
        );
        // FILM_BRANA_SUHRN, FILM_ZVUK, FILM_DEKODER Prehľad nezhŕňa
        assert_eq!(udalost("film (A6): FILM_BRANA_SUHRN pred_klucom=0 veducich=0"), None);
        assert_eq!(udalost("film (A6): FILM_ZVUK zariadenie=pcmC0D0p podteceni=0"), None);
    }

    #[test]
    fn rozbor_obnovy_posunu_a_brany() {
        // H75 (`lyra_prud::Obnova::riadok`), H74 (`brana_dekodera`, `prehravac` – strážca bez obrazu)
        assert_eq!(
            udalost("TV (A8): TV FILM_OBNOVA pokus=3 cakanie_ms=2000 skok_na_okraj=ano"),
            Some(Udalost::Obnova { pokus: 3, cakanie_ms: 2000, skok: true, zvuk: false })
        );
        // H114: prúd (od H114 v každom riadku; starší riadok bez neho = obraz)
        assert_eq!(
            udalost("TV (A8): TV FILM_OBNOVA pokus=2 cakanie_ms=1000 skok_na_okraj=nie prud=zvuk"),
            Some(Udalost::Obnova { pokus: 2, cakanie_ms: 1000, skok: false, zvuk: true })
        );
        assert_eq!(
            udalost("TV (A8): TV FILM_OBNOVA pokus=2 cakanie_ms=1000 skok_na_okraj=nie prud=obraz"),
            Some(Udalost::Obnova { pokus: 2, cakanie_ms: 1000, skok: false, zvuk: false })
        );
        assert_eq!(
            udalost("TV (A8): TV FILM_POSUN ciel_ms=60000 od_ms=1000 stlaceni=2 snimok_znova=3"),
            Some(Udalost::Posun)
        );
        assert_eq!(
            udalost(
                "film (A6): FILM_BRANA dovod=start druh=idr cakanie_na_idr_ms=0 zahodenych=0 vlozene_sady=nie \
                 restart_dekodera=nie restartov=0"
            ),
            Some(Udalost::Brana { dovod: "start".into(), restart: false })
        );
        assert_eq!(
            udalost("TV (A8): TV FILM_BRANA dovod=bez_obrazu restart_dekodera=ano dekodovanych=8 drzanych=0"),
            Some(Udalost::Brana { dovod: "bez_obrazu".into(), restart: true })
        );
    }

    #[test]
    fn rozbor_strazcu() {
        // H86 (`strazca::ChladnePrehravanie::riadok_zmeny`)
        assert_eq!(
            udalost(
                "strážca: chladné prehrávanie – strop 1200 MHz, jadrá 2 (začiatok filmu, meson-vdec, úroveň 1/3)"
            ),
            Some(Udalost::Strazca(Strazca {
                strop_mhz: 1200,
                jadra: 2,
                dovod: "začiatok filmu, meson-vdec, úroveň 1/3".into(),
                uroven: Some((1, 3))
            }))
        );
        let Some(Udalost::Strazca(s)) = udalost(
            "strážca: chladné prehrávanie – strop 1404 MHz, jadrá 2 (zhoršenie: vynechaných 12, úroveň 2/3)",
        ) else {
            panic!("strážca")
        };
        assert_eq!((s.strop_mhz, s.uroven), (1404, Some((2, 3))));
        let Some(Udalost::Strazca(s)) =
            udalost("strážca: chladné prehrávanie – strop 1908 MHz, jadrá 4 (koniec filmu – normál)")
        else {
            panic!("koniec")
        };
        assert_eq!(
            (s.strop_mhz, s.jadra, s.uroven, s.dovod.as_str()),
            (1908, 4, None, "koniec filmu – normál")
        );
        assert_eq!(
            udalost("strážca: chladné prehrávanie sa nepoužije – softvérový dekodér sw-hevc potrebuje výkon"),
            Some(Udalost::BezChladneho("softvérový dekodér sw-hevc potrebuje výkon".into()))
        );
        assert_eq!(
            udalost("strážca: chladné prehrávanie vypnuté (SKLENIK.TXT chladne_prehravanie=nie) – H86"),
            Some(Udalost::BezChladneho("vypnuté v SKLENIK.TXT".into()))
        );
        assert_eq!(
            udalost("strážca: chladné prehrávanie nie – doska bez chladnej sady (H86)"),
            Some(Udalost::BezChladneho("doska bez chladnej sady".into()))
        );
        // riadok pri štarte: chladné prehrávanie zapnuté (zruší staré „vypnuté“)
        assert_eq!(
            udalost(
                "strážca: chladné prehrávanie (H86) – pri hardvérovom dekodéri strop 1200 MHz, jadrá najviac 2"
            ),
            Some(Udalost::ChladneZapnute)
        );
    }

    #[test]
    fn rozbor_rychlosti() {
        // H71 – riadok hostiteľa a riadok relácie po obnove zo servera
        assert_eq!(
            udalost(
                "TV (A8): TV S3: otvorenie z pamäte 1051 ms (vlákno z pozadia 2 ms, relácia 30 ms, obraz 1019 ms)"
            ),
            Some(Udalost::S3Otvorenie { z_pamate: true, ms: 1051 })
        );
        assert_eq!(
            udalost(
                "TV (A8): TV S3: otvorenie bez pamäte – obraz až po údajoch servera; príprava 4393 ms (vlákno \
                 spustené teraz 5 ms, relácia 10 ms, obraz 4378 ms)"
            ),
            Some(Udalost::S3Otvorenie { z_pamate: false, ms: 4393 })
        );
        assert_eq!(
            udalost("TV (A8): TV S3: otvorenie z pamäte 1051 ms · obnova zo servera 1300 ms · zmien 2"),
            Some(Udalost::S3Obnova { pamat_ms: Some(1051), server_ms: 1300, zmien: Some(2) })
        );
        assert_eq!(
            udalost(
                "TV (A8): TV S3: otvorenie z pamäte ? ms · obnova zo servera zlyhala po 5000 ms (spojenie)"
            ),
            Some(Udalost::S3Obnova { pamat_ms: None, server_ms: 5000, zmien: None })
        );
        // H82
        assert_eq!(
            udalost(
                "TV (A8): TV IPTV: načítanie – kategórie 120 ms, stanice 363 ms (356), blokovaný vstup 40 ms"
            ),
            Some(Udalost::IptvNacitanie {
                kategorie_ms: 120,
                stanice_ms: 363,
                stanic: 356,
                blokovany_ms: 40
            })
        );
        assert_eq!(
            udalost("TV (A8): TV IPTV: blokovaný vstup najviac 14869 ms (relácia 75 s)"),
            Some(Udalost::IptvBlokovany { ms: 14869 })
        );
        // H78 – riadok dávky plagátov s rozpisom
        assert_eq!(
            udalost(
                "TV (A8): TV plagáty: 12 ks (z RAM 0, z karty 12 (z toho vopred 0), zo siete 0), priemer 80 ms, \
                 najdlhšie 210 ms; rozpis ms (priemer/najdlhšie): fronta 5/20, karta 3/9, zámok karty 40/95, \
                 dekódovanie mimo zámku 30/60, prvý z karty 120/120, doručenie 1/2"
            ),
            Some(Udalost::Plagaty { prvy_z_karty: (120, 120), zamok_karty: Some((40, 95)) })
        );
        // dávka bez čítania z karty sa nezhŕňa
        assert_eq!(
            udalost(
                "TV (A8): TV plagáty: 0 ks (z RAM 0, z karty 0 (z toho vopred 0), zo siete 0), priemer 0 ms"
            ),
            None
        );
        assert_eq!(udalost("TV (A8): TV IPTV: stanica 26 (HLS)"), Some(Udalost::Stanica("26".into())));
        assert_eq!(udalost("TV (A8): TV IPTV: prepnutie stanice ďalšia (Hore, ovládač TV (CEC))"), None);
    }

    #[test]
    fn rozbor_stavu() {
        // H76
        assert_eq!(
            udalost("TV (A8): nastavenia: presunuté na 2. oddiel 10 súborov (S3, DOMOV, IPTV)"),
            Some(Udalost::Nastavenia(Nastavenia::Presunute("10 súborov (S3, DOMOV, IPTV)".into())))
        );
        assert_eq!(
            udalost(
                "TV (A8): nastavenia: karta nemá 2. oddiel – nastavenia aplikácií ostávajú na 1. oddiele (záložná cesta)"
            ),
            Some(Udalost::Nastavenia(Nastavenia::Zalozna("karta nemá 2. oddiel".into())))
        );
        assert_eq!(
            udalost(
                "TV (A8): nastavenia: presun sa nepodaril – S3: zápis (os error 30); staré nastavenia ostávajú"
            ),
            Some(Udalost::Nastavenia(Nastavenia::Nepodaril("S3: zápis (os error 30)".into())))
        );
        // „TV nastavenia: nič uložené“ je iný riadok Domova
        assert_eq!(udalost("TV (A8): TV nastavenia: nič uložené (predvolené)"), None);
        // H67
        assert_eq!(
            udalost("meranie dokončené (8 min od začiatku pri nečinnosti, prerušené 0×)"),
            Some(Udalost::Meranie(Meranie::Dokoncene(
                "8 min od začiatku pri nečinnosti, prerušené 0×".into()
            )))
        );
        assert_eq!(
            udalost(
                "meranie po štarte odložené – Domov hneď (meranie pri nečinnosti: 10 min bez klávesu alebo minúta \
                 po vypnutí obrazu TV)"
            ),
            Some(Udalost::Meranie(Meranie::Odlozene))
        );
        assert_eq!(
            udalost(
                "meranie po štarte stále odložené – 5 h bez nečinnosti (krabička sa používa, alebo je teplá); x"
            ),
            Some(Udalost::Meranie(Meranie::StaleOdlozene("5 h bez nečinnosti".into())))
        );
        assert_eq!(
            udalost("meranie spustené pri nečinnosti (10 min bez klávesu)"),
            Some(Udalost::Meranie(Meranie::Spustene))
        );
        assert_eq!(
            udalost("meranie počká – krabička je nečinná, ale čip je nad cieľom"),
            Some(Udalost::Meranie(Meranie::CakaNaChlad))
        );
    }

    #[test]
    fn riadok_dennika_s_krabickou() {
        let t = dn("10:40:19", "meranie dokončené (8 min od začiatku pri nečinnosti, prerušené 0×)");
        let (cas, kto, h) = riadok(t.trim_end()).unwrap();
        assert_eq!((cas, kto), ((2026, 12, 8, 10, 40, 19), X96));
        assert!(h.starts_with("meranie dokončené"));
        // záznam merania, server, GitHub – nie hlásenie krabičky
        assert_eq!(
            riadok(&format!("2026-12-08 10:39:49  {X96} · a60e2c61 · 98 kB do 195-X.txt · HOTOVÉ")),
            None
        );
        assert_eq!(
            riadok("2026-12-08 10:39:47  GitHub: nové vydanie aktualizacia-klic → 5fb82dd stiahnuté"),
            None
        );
        assert_eq!(riadok("2026-12-08 10:40:00  synchronizácia (x): y"), None);
    }

    // ------------------------------------------------ súhrn po krabičkách

    const TEPLO_USEK: &str = "TV (A8): TV FILM_TEPLO cast=usek cas_s=30 teplota=57.9-58.4 takt_mhz=1000/1100/1404 \
        strop_mhz=1200/1908 jadier=2/4 strazca=ano cpu_pct=9 hlavne_pct=6 osd_ms=40 osd_najviac_ms=12 \
        kolo_najviac_ms=25 posunov=0 dekodovanych=750 zobrazenych=748 vynechanych=1 bez_snimky=2 zahodenych=0 \
        zahodenych_posun=0 zahodenych_brana=0 chladne=1/3";
    const TEPLO_CELOK: &str = "film (A6): FILM_TEPLO cast=celok cas_s=29 teplota=49.2-49.8 takt_mhz=1000/1038/1800 \
        strop_mhz=1200/1908 jadier=2/4 strazca=ano cpu_pct=2 hlavne_pct=2 kolo_najviac_ms=22 osd_ms=0 \
        osd_najviac_ms=0 posunov=0 dekodovanych=710 zobrazenych=702 vynechanych=2 zahodenych=0 zahodenych_posun=0 \
        zahodenych_brana=0 chladne=1/3";
    const VYSLEDOK_A6: &str = "film (A6): FILM_VYSLEDOK cas_s=30.1 prvy_obraz_ms=723 paketov=767 dekodovanych=710 \
        zobrazenych=702 vynechanych=2 opakovanych=0 skratenych=2 chybnych=0 zmien_zdroja=1 teplota=48.8-49.5 \
        zahodenych=0 obnoveni=705 bez_snimky=2 takt_mhz=1000/1038/1800 strazca=ano cpu_pct=2 stav=ok";

    /// Skúška filmu A6 na 02 (tvar ako v denníku 8. 12. 10:39–10:40, MAC skúšobná).
    fn dennik_a6() -> String {
        [
            dn("10:39:50", "film (A6): skúška prehrávania 30 s – obrazovku preberá prehrávač"),
            dn("10:39:51", "film (A6): FILM verzia=1 subor=film_a6.mkv kontajner=Matroska tok=H264 fps=23.976 dekoder=meson-vdec"),
            dn("10:39:51", "strážca: chladné prehrávanie – strop 1200 MHz, jadrá 2 (začiatok filmu, meson-vdec, úroveň 1/3)"),
            dn("10:39:51", "film (A6): FILM_BRANA dovod=start druh=idr cakanie_na_idr_ms=0 zahodenych=0 restart_dekodera=nie"),
            dn("10:40:17", TEPLO_CELOK),
            dn("10:40:18", VYSLEDOK_A6),
            dn("10:40:18", "strážca: chladné prehrávanie – strop 1908 MHz, jadrá 4 (koniec filmu – normál)"),
            dn("10:40:19", "meranie dokončené (8 min od začiatku pri nečinnosti, prerušené 0×)"),
        ]
        .concat()
    }

    #[test]
    fn suhrn_skusky_a6() {
        let v = suhrn(&dennik_a6(), &zoznam());
        assert_eq!(v.len(), 1);
        let k = &v[0];
        assert_eq!((k.meno.as_str(), k.cislo), ("02 X96 Max Plus", Some(2)));
        assert!(k.prehravanie.is_none(), "skúška A6 nie je prehrávanie z Domova");
        let p = k.skuska_a6.as_ref().unwrap();
        assert_eq!(p.zdroj, Zdroj::SkuskaA6);
        assert_eq!((p.dekodovanych, p.zobrazenych, p.vynechanych), (710, 702, 2));
        assert_eq!(p.teplota, Some((48.8, 49.8)), "najnižšia a najvyššia z úsekov aj z výsledku");
        let c = p.chladne.as_ref().unwrap();
        assert_eq!(
            (c.strop_mhz, c.jadra, c.uroven, c.strop_cipu_mhz, c.jadier_vsetkych, c.zvyseni, c.znizeni),
            (1200, 2, Some((1, 3)), Some(1908), Some(4), 0, 0),
            "riadok konca po výsledku strop nemení"
        );
        assert_eq!((p.osd_najviac_ms, p.kolo_najviac_ms), (Some(0), Some(22)));
        assert_eq!(p.ako_skoncila(), Koniec::Zastavena);
        assert_eq!(
            k.meranie.as_ref().map(|m| &m.1),
            Some(&Meranie::Dokoncene("8 min od začiatku pri nečinnosti, prerušené 0×".into()))
        );
        let r = riadky(k, (2026, 12, 8));
        let t: Vec<(&str, &str, Znacka)> =
            r.iter().map(|x| (x.co.as_str(), x.text.as_str(), x.znacka)).collect();
        assert_eq!(
            t,
            vec![
                ("02 X96 Max Plus", "✓ beží dobre", Znacka::Dobre),
                ("Prehrávanie", "skúška filmu A6 (pri meraní) · 30 s", Znacka::Nic),
                ("   Plynulosť", "✓ zobrazených 702 z 710 (98,9 %) · vynechaných 2 (0,3 %)", Znacka::Dobre),
                ("   Teplota", "✓ 48,8 – 49,8 °C (cieľ 55 °C, strop 65 °C)", Znacka::Dobre),
                (
                    "   Chladné prehrávanie",
                    "✓ strop 1200 MHz z 1908, jadrá 2 zo 4 (úroveň 1/3) · strážca úroveň nemenil",
                    Znacka::Dobre
                ),
                (
                    "   OSD (nápisy na obraze)",
                    "✓ najdlhšie 0 ms (snímka 42 ms) · najdlhšie kolo prehrávača 22 ms",
                    Znacka::Dobre
                ),
                (
                    "Nastavenia",
                    "v denníku nie je – presúvajú sa len raz (pri prvom štarte novej verzie), možno skôr, ako siaha denník",
                    Znacka::Nic
                ),
                ("Meranie", "✓ dokončené (8 min od začiatku pri nečinnosti, prerušené 0×)", Znacka::Dobre),
            ]
        );
        assert!(r[0].nadpis && r[1..].iter().all(|x| !x.nadpis));
        assert_eq!((r[1].kedy.as_str(), r[7].kedy.as_str()), ("10:40", "10:40"));
        assert_eq!(riadky(k, (2026, 12, 9))[1].kedy, "8. 12. 10:40");
    }

    /// Živá stanica IPTV na 02 – stanica 26, dva výpadky siete (H75), strážca zvýšil úroveň, teplo nad cieľom X96.
    fn dennik_iptv() -> String {
        [
            dn("21:41:50", "TV (A8): TV IPTV: načítanie – kategórie 150 ms, stanice 1800 ms (356), blokovaný vstup 250 ms"),
            dn("21:41:56", "TV (A8): TV IPTV: stanica 26 (HLS)"),
            dn("21:41:58", "TV (A8): TV FILM verzia=1 subor=prud kontajner=MPEG-TS tok=H264 fps=25.000 dekoder=meson-vdec"),
            dn("21:41:58", "strážca: chladné prehrávanie – strop 1200 MHz, jadrá 2 (začiatok filmu, meson-vdec, úroveň 1/3)"),
            dn("21:42:28", TEPLO_USEK),
            dn("21:42:30", "TV (A8): TV FILM_OBNOVA pokus=1 cakanie_ms=500 skok_na_okraj=nie"),
            dn("21:42:31", "TV (A8): TV FILM_OBNOVA pokus=2 cakanie_ms=1000 skok_na_okraj=ano"),
            dn("21:42:40", "strážca: chladné prehrávanie – strop 1404 MHz, jadrá 2 (zhoršenie: vynechaných 12, úroveň 2/3)"),
            dn("21:42:58", &TEPLO_USEK.replace("teplota=57.9-58.4", "teplota=58.4-59.0").replace("osd_najviac_ms=12", "osd_najviac_ms=45").replace("chladne=1/3", "chladne=2/3")),
            dn("21:43:10", "TV (A8): TV IPTV: blokovaný vstup najviac 900 ms (relácia 80 s)"),
        ]
        .concat()
    }

    #[test]
    fn suhrn_stanice_pocas_prehravania_a_po_konci() {
        let d = dennik_iptv();
        let k = &suhrn(&d, &zoznam())[0];
        let p = k.prehravanie.as_ref().unwrap();
        assert_eq!((p.zdroj, p.stanica.as_deref()), (Zdroj::Iptv, Some("26")));
        // počas prehrávania: súčet úsekov
        assert_eq!((p.dekodovanych, p.zobrazenych, p.vynechanych, p.cas_s), (1500, 1496, 2, Some(60.0)));
        assert_eq!(p.ako_skoncila(), Koniec::Prehrava);
        assert_eq!((p.obnov, p.obnova_najdlhsie_ms, p.skokov_na_okraj), (2, 1000, 1));
        // H106 (H108 nález 4): riedené riadky – pokusy z čísla pokusu (1, 2, 5, 10, 25 = 25), skok na okraj vždy
        let mut d = dennik_iptv();
        for (i, (pokus, skok)) in
            [(5, "nie"), (7, "ano"), (10, "nie"), (25, "nie"), (1, "nie")].iter().enumerate()
        {
            d += &dn(
                &format!("21:43:{:02}", 20 + i),
                &format!("TV (A8): TV FILM_OBNOVA pokus={pokus} cakanie_ms=4000 skok_na_okraj={skok}"),
            );
        }
        let k2 = &suhrn(&d, &zoznam())[0];
        let p2 = k2.prehravanie.as_ref().unwrap();
        assert_eq!(
            (p2.obnov, p2.skokov_na_okraj, p2.obnova_pokus_najviac),
            (26, 2, 25),
            "25 + nový výpadok 1"
        );
        // H114 (H112 nález 2): stanica so samostatným zvukom – po dvoch pokusoch obrazu (denník) obraz aj zvuk
        // hlásia pokusy 1, 2, 5 nového výpadku striedavo; predtým sa riadok druhého prúdu rátal ako nový výpadok
        // (obnov = 15 namiesto 2 + 5 + 5 = 12)
        let mut d = dennik_iptv();
        for (i, (pokus, prud)) in
            [(1, "obraz"), (1, "zvuk"), (2, "obraz"), (2, "zvuk"), (5, "obraz"), (5, "zvuk")]
                .iter()
                .enumerate()
        {
            d += &dn(
                &format!("21:43:{:02}", 20 + i),
                &format!(
                    "TV (A8): TV FILM_OBNOVA pokus={pokus} cakanie_ms=4000 skok_na_okraj=nie prud={prud}"
                ),
            );
        }
        let k3 = &suhrn(&d, &zoznam())[0];
        let p3 = k3.prehravanie.as_ref().unwrap();
        assert_eq!((p3.obnov, p3.obnova_pokus_najviac), (2 + 5 + 5, 5), "obraz 2 + 5, zvuk 5");
        let c = p.chladne.as_ref().unwrap();
        assert_eq!((c.strop_mhz, c.uroven, c.zvyseni), (1404, Some((2, 3)), 1));
        assert_eq!(p.osd_najviac_ms, Some(45));
        let r = riadky(k, (2026, 12, 8));
        let najdi = |co: &str| r.iter().find(|x| x.co.trim() == co).unwrap_or_else(|| panic!("{co}: {r:?}"));
        assert_eq!(najdi("Prehrávanie").text, "IPTV – stanica 26 · prehráva sa (1 min 0 s)");
        assert_eq!(najdi("Teplota").znacka, Znacka::Pozor, "59 °C nad cieľom X96 55 °C");
        assert_eq!(najdi("Chladné prehrávanie").znacka, Znacka::Pozor);
        assert!(najdi("Chladné prehrávanie").text.contains("strážca zasiahol: zvýšil 1× (snímky nestíhali)"));
        assert_eq!(najdi("OSD (nápisy na obraze)").znacka, Znacka::Pozor, "45 ms > snímka 40 ms");
        let s = najdi("Spojenie (IPTV)");
        assert_eq!(
            (s.text.as_str(), s.znacka),
            (
                "⚠ spojenie obnovené 2× (najdlhšie čakanie 1 s, skok na živý okraj 1×) · stanica hrá",
                Znacka::Pozor
            )
        );
        let i = najdi("Rýchlosť IPTV");
        assert_eq!(
            (i.text.as_str(), i.znacka, i.kedy.as_str()),
            ("⚠ stanice za 1800 ms (356) · blokovaný vstup najviac 900 ms", Znacka::Pozor, "21:43")
        );
        assert_eq!(
            r[0].text,
            "⚠ pozor: teplota, chladné prehrávanie, OSD (nápisy na obraze), spojenie (IPTV), rýchlosť IPTV"
        );
        // koniec: zastavená človekom po výpadkoch – neskončila sama
        let d2 = d.clone()
            + &dn("21:44:29", "TV (A8): TV FILM_SIET opakovani=0 dns_z_pamate=8")
            + &dn(
                "21:44:29",
                "TV (A8): TV FILM_VYSLEDOK cas_s=147.7 paketov=3499 dekodovanych=3499 zobrazenych=3493 vynechanych=5 \
                 chybnych=0 teplota=58.9-58.7 zahodenych=0 stav=ok",
            );
        let k = &suhrn(&d2, &zoznam())[0];
        let p = k.prehravanie.as_ref().unwrap();
        assert_eq!(
            (p.dekodovanych, p.zobrazenych, p.vynechanych),
            (3499, 3493, 5),
            "po konci počty z výsledku"
        );
        assert_eq!(p.ako_skoncila(), Koniec::Zastavena);
        let r = riadky(k, (2026, 12, 8));
        let s = r.iter().find(|x| x.co.trim() == "Spojenie (IPTV)").unwrap();
        assert!(s.text.ends_with("· stanica neskončila sama"), "{}", s.text);
        assert_eq!(r[1].text, "IPTV – stanica 26 · 2 min 28 s");
    }

    /// Skúška A6 pri meraní po stanici: podrobne ostáva stanica (ako krabička naozaj beží), skúška jedným riadkom.
    #[test]
    fn skuska_a6_nezakryje_stanicu() {
        let d = dennik_iptv()
            + &dn(
                "21:44:29",
                "TV (A8): TV FILM_VYSLEDOK cas_s=150.0 dekodovanych=3700 zobrazenych=3690 vynechanych=5 stav=ok",
            )
            + &dennik_a6().replace("2026-12-08 10:", "2026-12-08 22:");
        let k = &suhrn(&d, &zoznam())[0];
        assert_eq!(k.prehravanie.as_ref().map(|p| p.zdroj), Some(Zdroj::Iptv));
        assert_eq!(k.skuska_a6.as_ref().map(|p| p.vynechanych), Some(2));
        let r = riadky(k, (2026, 12, 8));
        assert_eq!(r[1].text, "IPTV – stanica 26 · 2 min 30 s");
        let a = r.iter().find(|x| x.co == "Skúška filmu A6").unwrap();
        assert_eq!(
            (a.text.as_str(), a.znacka, a.kedy.as_str()),
            ("✓ zobrazených 98,9 % · vynechaných 0,3 % · 48,8 – 49,8 °C", Znacka::Dobre, "22:40")
        );
        // strážca A6 (zhoršenie počas skúšky) nepatrí stanici
        let c = k.prehravanie.as_ref().and_then(|p| p.chladne.as_ref()).map(|c| c.zvyseni);
        assert_eq!(c, Some(1));
    }

    /// Do H75 (verzia 43b7dad, 7. 12.): stanica 6 po výpadku siete skončila sama po 36 s – `FILM_SIET opakovani=4`,
    /// `FILM_VYSLEDOK chybnych=1 stav=ok`, bez `FILM_OBNOVA`.
    #[test]
    fn stanica_skoncila_sama_po_vypadku_pred_h75() {
        let d = [
            dn("21:37:01", "TV (A8): TV IPTV: stanica 6 (HLS)"),
            dn("21:37:05", "TV (A8): TV FILM verzia=1 subor=prud kontajner=MPEG-TS fps=25.000 dekoder=meson-vdec"),
            dn("21:37:43", "TV (A8): TV FILM_SIET opakovani=4 dns_z_pamate=4"),
            dn(
                "21:37:43",
                "TV (A8): TV FILM_VYSLEDOK cas_s=36.1 paketov=749 dekodovanych=749 zobrazenych=742 vynechanych=6 \
                 chybnych=1 teplota=58.6-58.4 stav=ok",
            ),
        ]
        .concat();
        let k = &suhrn(&d, &zoznam())[0];
        let p = k.prehravanie.as_ref().unwrap();
        assert!(matches!(p.ako_skoncila(), Koniec::Sama(ref d) if d.contains("výpadok siete")));
        let r = riadky(k, (2026, 12, 7));
        let s = r.iter().find(|x| x.co.trim() == "Spojenie (IPTV)").unwrap();
        assert_eq!(s.znacka, Znacka::Zle);
        assert_eq!(
            s.text,
            "✗ stanica skončila sama – výpadok siete, prehrávač sa vzdal po 4 opakovaniach (staršia verzia – nová sa \
             pripája znova sama)"
        );
        assert!(r[0].text.starts_with("✗ zlé: spojenie (IPTV)"), "{}", r[0].text);
        // čierna obrazovka (stanica 4, 7. 12. 21:36): dekódovaných 8, zobrazených 0
        let d = [
            dn("21:36:07", "TV (A8): TV IPTV: stanica 4 (HLS)"),
            dn("21:36:10", "TV (A8): TV FILM verzia=1 subor=prud fps=25.000 dekoder=meson-vdec"),
            dn("21:36:24", "TV (A8): TV FILM_VYSLEDOK cas_s=16.5 paketov=500 dekodovanych=8 zobrazenych=0 vynechanych=0 chybnych=0 stav=ok"),
        ]
        .concat();
        let k = &suhrn(&d, &zoznam())[0];
        let r = riadky(k, (2026, 12, 7));
        assert_eq!(r[2].znacka, Znacka::Zle);
        assert!(r[2].text.contains("žiadny obraz"), "{}", r[2].text);
    }

    #[test]
    fn suhrn_rychlosti_a_stavu_viac_krabiciek() {
        let rpi = "05 RPi 400 (02-00-00-00-00-05)";
        let d = format!(
            "{}{}{}{}{}{}2026-12-08 11:00:00  {rpi}: TV (A8): TV S3: otvorenie bez pamäte – obraz až po údajoch \
             servera; príprava 4393 ms (vlákno spustené teraz 3 ms, relácia 9 ms, obraz 4381 ms)\n\
             2026-12-08 11:00:05  {rpi}: TV (A8): nastavenia: karta nemá 2. oddiel – nastavenia aplikácií ostávajú \
             na 1. oddiele (záložná cesta)\n\
             2026-12-08 11:00:06  {rpi}: meranie po štarte odložené – Domov hneď (…)\n\
             1970-01-01 00:00:09  {rpi}: meranie po štarte stále odložené – 25 h bez nečinnosti (krabička sa používa)\n",
            dn("10:22:04", "TV (A8): nastavenia: presunuté na 2. oddiel 10 súborov (S3, DOMOV, IPTV)"),
            dn(
                "10:22:06",
                "TV (A8): TV S3: otvorenie z pamäte 1051 ms (vlákno z pozadia 2 ms, relácia 30 ms, obraz 1019 ms)"
            ),
            dn(
                "10:22:08",
                "TV (A8): TV S3: otvorenie z pamäte 1051 ms · obnova zo servera 1300 ms · zmien 0"
            ),
            dn(
                "10:22:09",
                "TV (A8): TV plagáty: 12 ks (z RAM 0, z karty 12 (z toho vopred 0), zo siete 0), priemer 80 ms; \
                 rozpis ms (priemer/najdlhšie): zámok karty 40/95, prvý z karty 120/545",
            ),
            dn("10:22:10", "TV (A8): TV obraz: čierny"),
            dn(
                "10:22:11",
                "meranie po štarte odložené – Domov hneď (meranie pri nečinnosti: 10 min bez klávesu)"
            ),
        );
        let v = suhrn(&d, &zoznam());
        let mena: Vec<&str> = v.iter().map(|k| k.meno.as_str()).collect();
        assert_eq!(mena, ["02 X96 Max Plus", "05 RPi 400"], "podľa čísla zo zoznamu");
        let x96 = riadky(&v[0], (2026, 12, 8));
        let t: Vec<(&str, &str, Znacka)> =
            x96.iter().map(|x| (x.co.as_str(), x.text.as_str(), x.znacka)).collect();
        assert_eq!(
            t,
            vec![
                ("02 X96 Max Plus", "✓ beží dobre", Znacka::Dobre),
                ("Prehrávanie", "zatiaľ žiadne v denníku", Znacka::Nic),
                (
                    "Rýchlosť S3",
                    "✓ otvorenie z pamäte 1051 ms · obnova zo servera 1300 ms (zmien 0)",
                    Znacka::Dobre
                ),
                (
                    "Rýchlosť plagátov",
                    "✓ prvý z karty priemerne 120 ms (najdlhšie 545 ms) · zámok karty 40/95 ms",
                    Znacka::Dobre
                ),
                ("Nastavenia", "✓ presunuté na 2. oddiel – 10 súborov (S3, DOMOV, IPTV)", Znacka::Dobre),
                (
                    "Meranie",
                    "odložené po štarte – spustí sa pri nečinnosti (10 min bez klávesu alebo po vypnutí TV)",
                    Znacka::Nic
                ),
            ]
        );
        assert_eq!(x96[2].kedy, "10:22", "čas obnovy zo servera");
        let rpi = riadky(&v[1], (2026, 12, 8));
        let z: Vec<(&str, Znacka)> = rpi.iter().map(|x| (x.co.as_str(), x.znacka)).collect();
        assert_eq!(
            z,
            vec![
                ("05 RPi 400", Znacka::Zle),
                ("Prehrávanie", Znacka::Nic),
                ("Rýchlosť S3", Znacka::Zle),
                ("Nastavenia", Znacka::Pozor),
                ("Meranie", Znacka::Pozor),
            ]
        );
        assert_eq!(rpi[2].text, "✗ otvorenie bez pamäte (zo servera) 4393 ms");
        assert_eq!(rpi[4].text, "⚠ stále odložené – 25 h bez nečinnosti");
        assert_eq!(rpi[4].kedy, "11:00", "riadok s časom 1970 má čas predošlého riadku");
        // 1970 bez predošlého riadku s platným časom
        let v = suhrn(
            &format!("1970-01-01 00:00:09  {X96}: meranie spustené pri nečinnosti (10 min)\n"),
            &zoznam(),
        );
        assert_eq!(riadky(&v[0], (2026, 12, 8))[2].kedy, "–");
        assert_eq!(rpi[0].text, "✗ zlé: rýchlosť S3");
    }

    #[test]
    fn chladne_nebezi_a_dekoder_znova() {
        let d = [
            dn("12:00:00", "strážca: chladné prehrávanie vypnuté (SKLENIK.TXT chladne_prehravanie=nie) – H86"),
            dn("12:01:00", "TV (A8): TV FILM verzia=1 subor=s3 fps=23.976 dekoder=meson-vdec"),
            dn("12:01:02", "TV (A8): TV FILM_BRANA dovod=bez_obrazu restart_dekodera=ano dekodovanych=8 drzanych=0"),
            dn("12:01:20", "TV (A8): TV FILM_POSUN ciel_ms=60000 od_ms=1000 stlaceni=1 snimok_znova=3"),
            dn("12:01:30", &TEPLO_USEK.replace("chladne=1/3", "chladne=-")),
            dn("12:01:40", "TV (A8): TV FILM_CHYBA dekodér: Invalid argument (os error 22)"),
            dn("12:01:40", "TV (A8): TV FILM_VYSLEDOK cas_s=40.0 dekodovanych=900 zobrazenych=890 vynechanych=50 stav=chyba"),
        ]
        .concat();
        let k = &suhrn(&d, &zoznam())[0];
        let p = k.prehravanie.as_ref().unwrap();
        assert_eq!((p.zdroj, p.posunov, p.restartov_dekodera), (Zdroj::S3, 1, 1));
        assert_eq!(p.bez_chladneho.as_deref(), Some("vypnuté v SKLENIK.TXT"));
        assert!(matches!(p.ako_skoncila(), Koniec::Sama(ref d) if d.starts_with("chyba: dekodér")));
        let r = riadky(k, (2026, 12, 8));
        let najdi = |co: &str| r.iter().find(|x| x.co.trim() == co).unwrap_or_else(|| panic!("{co}: {r:?}"));
        assert_eq!(najdi("Chladné prehrávanie").text, "nebežalo – vypnuté v SKLENIK.TXT");
        assert_eq!(najdi("Plynulosť").znacka, Znacka::Zle, "50 z 900 = 5,6 % > 5 %");
        assert_eq!(najdi("Koniec").znacka, Znacka::Zle);
        assert_eq!(
            najdi("Pretáčanie a dekodér").text,
            "⚠ pretáčanie 1× · dekodér spustený znova 1× (nebol obraz)"
        );
    }

    /// Prehrávač spadol po `FILM_TEPLO cast=celok` (výsledok neprišiel): počty za celý film z `celok`; po štarte
    /// so zapnutým chladným prehrávaním staré „vypnuté“ neplatí.
    #[test]
    fn celok_bez_vysledku_a_chladne_znova_zapnute() {
        let d = [
            dn("12:00:00", "strážca: chladné prehrávanie vypnuté (SKLENIK.TXT chladne_prehravanie=nie) – H86"),
            dn("12:30:00", "strážca: chladné prehrávanie (H86) – pri hardvérovom dekodéri strop 1200 MHz, jadrá najviac 2"),
            dn("12:31:00", "TV (A8): TV FILM verzia=1 subor=x.mkv fps=24.000 dekoder=sw-hevc"),
            dn("12:31:30", &TEPLO_USEK.replace("chladne=1/3", "chladne=-")),
            dn(
                "12:32:00",
                &TEPLO_CELOK.replace("film (A6): ", "TV (A8): TV ").replace("chladne=1/3", "chladne=-"),
            ),
        ]
        .concat();
        let k = &suhrn(&d, &zoznam())[0];
        let p = k.prehravanie.as_ref().unwrap();
        assert_eq!((p.zdroj, p.dekodovanych, p.zobrazenych, p.cas_s), (Zdroj::Subor, 710, 702, Some(29.0)));
        assert_eq!(p.ako_skoncila(), Koniec::Prehrava, "bez výsledku");
        assert_eq!(p.bez_chladneho.as_deref(), Some("softvérový dekodér sw-hevc potrebuje výkon"));
        let r = riadky(k, (2026, 12, 8));
        assert_eq!(r[1].text, "film z karty alebo USB · prehráva sa (29 s)");
        assert!(!r[2].text.contains("zatiaľ"), "počty za celý film, nie úseky: {}", r[2].text);
    }

    // ------------------------------------------------ hranice farieb

    #[test]
    fn hranice_znaciek() {
        // teplota podľa profilu: X96 cieľ 55, strop 65; RPi 400 65/75; RPi 3 a ODROID 60/70
        assert_eq!(profil("02 X96 Max Plus"), (55.0, 65.0));
        assert_eq!(profil("05 RPi 400"), (65.0, 75.0));
        assert_eq!(profil("06 Raspberry Pi 5"), (65.0, 75.0));
        assert_eq!(profil("03 RPi 3 B+ kovový chladič"), (60.0, 70.0));
        assert_eq!(profil("01 ODROID C4"), (60.0, 70.0));
        let x96 = profil("02 X96 Max Plus");
        assert_eq!(znacka_teploty(55.0, x96), Znacka::Dobre);
        assert_eq!(znacka_teploty(55.1, x96), Znacka::Pozor);
        assert_eq!(znacka_teploty(65.0, x96), Znacka::Pozor);
        assert_eq!(znacka_teploty(65.1, x96), Znacka::Zle);
        assert_eq!(znacka_teploty(62.0, profil("05 RPi 400")), Znacka::Dobre);
        // vynechané: nad 1 % pozor, nad 5 % zlé
        assert_eq!(znacka_vynechanych(0.0), Znacka::Dobre);
        assert_eq!(znacka_vynechanych(0.01), Znacka::Dobre);
        assert_eq!(znacka_vynechanych(0.011), Znacka::Pozor);
        assert_eq!(znacka_vynechanych(0.05), Znacka::Pozor);
        assert_eq!(znacka_vynechanych(0.051), Znacka::Zle);
        // OSD voči snímke: 25 snímok/s → 40 ms
        assert_eq!(znacka_osd(40, 40.0), Znacka::Dobre);
        assert_eq!(znacka_osd(41, 40.0), Znacka::Pozor);
        assert_eq!(znacka_osd(101, 40.0), Znacka::Zle);
        assert_eq!(znacka_osd(25, 20.0), Znacka::Pozor, "50 snímok/s – 20 ms");
        // rýchlosť
        assert_eq!(znacka_do(1500.0, S3_DOBRE_MS as f64, S3_ZLE_MS as f64), Znacka::Dobre);
        assert_eq!(znacka_do(1501.0, S3_DOBRE_MS as f64, S3_ZLE_MS as f64), Znacka::Pozor);
        assert_eq!(znacka_do(4001.0, S3_DOBRE_MS as f64, S3_ZLE_MS as f64), Znacka::Zle);
        // farby ako doteraz a znak
        assert_eq!(
            [Znacka::Nic, Znacka::Dobre, Znacka::Pozor, Znacka::Zle].map(|z| (z.ton(), z.znak())),
            [(Ton::Bezny, ""), (Ton::Uspech, "✓ "), (Ton::Jantar, "⚠ "), (Ton::Chyba, "✗ ")]
        );
        assert!(Znacka::Zle > Znacka::Pozor && Znacka::Pozor > Znacka::Dobre && Znacka::Dobre > Znacka::Nic);
        assert_eq!(
            (trvanie(36.1), trvanie(147.7), trvanie(3900.0)),
            ("36 s".into(), "2 min 28 s".into(), "1 h 5 min".into())
        );
    }

    /// Skúška okna v CI (Windows, `zostavenie.yml`): rovnaké riadky denníka servera – okno overí, že prvý riadok je
    /// krabička 01 a v riadku Prehrávanie je stanica.
    #[test]
    fn dennik_skusky_okna_v_ci() {
        let k = "01 Skusobna krabicka (02-00-00-00-00-01)";
        let d = format!(
            "2026-11-29 12:58:00  {k}: aktualizácia def5678 potvrdená (beží, zberač odpovedá)\r\n\
             2026-11-29 12:59:00  {k}: TV (A8): TV IPTV: stanica 7 (HLS)\r\n\
             2026-11-29 12:59:03  {k}: TV (A8): TV FILM verzia=1 subor=prud kontajner=MPEG-TS tok=H264 fps=25.000 \
             dekoder=meson-vdec\r\n\
             2026-11-29 12:59:33  {k}: TV (A8): TV FILM_TEPLO cast=usek cas_s=30 teplota=50.1-51.0 \
             takt_mhz=1000/1100/1404 strop_mhz=1200/1908 jadier=2/4 strazca=ano cpu_pct=9 kolo_najviac_ms=25 \
             osd_najviac_ms=12 dekodovanych=750 zobrazenych=748 vynechanych=1 zahodenych=0 zahodenych_posun=0 \
             chladne=1/3\r\n\
             2026-11-29 12:59:40  {k}: TV (A8): TV FILM_OBNOVA pokus=1 cakanie_ms=500 skok_na_okraj=nie\r\n\
             2026-11-29 13:00:00  {k}: meranie dokončené (8 min od začiatku pri nečinnosti, prerušené 0×)\r\n\
             2026-11-29 12:58:41  zberač spustený · verzia 0.1.0 · def5678 · priečinok /x\r\n"
        );
        let z = crate::zoznam::citaj(
            "1 | 02:00:00:00:00:01 | Skusobna krabicka\n2 | 02:00:00:00:00:02 | Druha krabicka\n",
        );
        let v = suhrn(&d, &z);
        assert_eq!(v.len(), 1);
        let r = riadky(&v[0], (2026, 11, 29));
        assert!(r[0].co.starts_with("01 ") && r[0].nadpis);
        assert_eq!(r[1].co, "Prehrávanie");
        assert_eq!(r[1].text, "IPTV – stanica 7 · prehráva sa (30 s)");
        assert!(r.iter().any(|x| x.co.trim() == "Spojenie (IPTV)" && x.text.contains("obnovené 1×")));
    }

    #[test]
    fn prazdny_a_cudzi_dennik() {
        assert!(suhrn("", &zoznam()).is_empty());
        // krabička bez zhŕňaných riadkov sa neukáže; krabička mimo zoznamu s menom z denníka
        let d = format!(
            "{}2026-12-08 10:00:00  09 Neznáma (02-00-00-00-00-09): meranie dokončené (3 min od začiatku pri \
             nečinnosti, prerušené 1×)\n",
            dn("09:00:00", "TV (A8): TV obraz: čierny")
        );
        let v = suhrn(&d, &zoznam());
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].meno.as_str(), v[0].cislo), ("09 Neznáma", Some(9)));
        let r = riadky(&v[0], (2026, 12, 8));
        assert_eq!(
            r.iter().map(|x| x.co.as_str()).collect::<Vec<_>>(),
            ["09 Neznáma", "Prehrávanie", "Meranie"]
        );
    }
}
