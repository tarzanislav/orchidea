//! H262 (A, 14. 12. 2026): **jadro Amlogic po sieti s poistkou** – 02 X96 Max Plus a 01 ODROID C4 (S905X3).
//!
//! Aktualizácia R264 mení len KLÍČ; jadro `amlogic/Image` na 1. oddiele ostávalo staré (13. 12. ho vlastník na 02
//! vymenil ručne). RPi to robí H33 skúšobným štartom firmvéru (tryboot, [`crate::zavadzanie`]); Amlogic tryboot nemá,
//! preto to robí **náš U-Boot** skriptom `amlogic/jadro.scr` (`sklenik/boot/amlogic/jadro.cmd`). Do vnútornej pamäte
//! X96 sa nezapisuje nič – všetko je na karte / USB kľúči.
//!
//! **Kde čo je** (1. oddiel na 02 má len 36,4 MB voľných, jadro má 37 MB → nové jadro ide na 2. oddiel):
//! - prvý oddiel (len čítanie): `amlogic/Image`, `dtb/amlogic/*.dtb`, `extlinux/*.conf` zo Zapisovača – **trvalá
//!   poistka, H262 ich nikdy nemení**; `amlogic/jadro.scr` = zavádzač má háčik H262 (inak modul nerobí nič);
//! - druhý oddiel (FAT32 ORCHIDEA): `jadro/a|b/amlogic/Image`, `jadro/a|b/dtb/amlogic/*.dtb`, `jadro/a|b/popis.txt`
//!   (odtlačky BLAKE3), `jadro/stav.txt` (zapisuje len KLÍČ, U-Boot z neho číta premenné `skl_*`),
//!   `jadro/pokus.txt` (**počítadlo štartov**: KLÍČ ho nuluje, U-Boot ho zvyšuje zápisom na miesto – presne
//!   [`DLZKA_POKUSU`] B).
//!
//! **Postup:** balík `zavadzanie-aarch64` tej istej verzie ako KLÍČ (H33, CI doň dáva aj Image, DTB a extlinux
//! Amlogic) → porovnanie s aktívnou sadou (jadro, popis hardvéru tejto dosky, riadok APPEND) → pri rozdiele zápis do
//! **druhej** sady (každý súbor so `fsync` a overením BLAKE3 čítaním z karty), `pokus.txt` = 0, nakoniec `stav.txt`
//! (atomicky) so skúšanou sadou → reštart, keď je krabička nečinná (ako H33/H44). U-Boot: pokus+1, **strážny časovač
//! 60 s**, štart skúšanej sady so značkou `sklenik.jadro=<a|b>`. Overená odpoveď zberača (ako R264) **potvrdí** sadu
//! (stane sa aktívnou); bez potvrdenia do 15 min reštart. Zaseknutie → strážny časovač → U-Boot pokus 2 → po
//! [`NAJVIAC_POKUSOV`] štartuje aktívnu sadu (alebo 1. oddiel) a KLÍČ verziu zapíše ako zlyhanú.

use crate::zavadzanie::{Karta, zapis_atomicky, zapis_overene};
use sklenik_korene::aktualizacia::{self as balik, Balik, Subor};

/// Druh balíka na zberači (ten istý ako H33 – Image, DTB a extlinux Amlogic sú v ňom navyše).
pub const DRUH: &str = "zavadzanie";
/// Skript U-Boot na 1. oddiele – jeho prítomnosť = zavádzač s háčikom H262.
pub const SKRIPT: &str = "amlogic/jadro.scr";
/// Jadro na 1. oddiele (zo Zapisovača) a v sade.
pub const JADRO: &str = "amlogic/Image";
const PRIECINOK: &str = "jadro";
const STAV: &str = "jadro/stav.txt";
const POKUS: &str = "jadro/pokus.txt";
const POPIS_SADY: &str = "popis.txt";
/// Značka sady v príkazovom riadku jadra (pridáva ju U-Boot, `jadro.cmd`).
pub const ZNACKA: &str = "sklenik.jadro=";
/// Najviac štartov skúšanej sady – musí sedieť s `jadro.cmd` (pokus 0 → 1 → 2).
pub const NAJVIAC_POKUSOV: u32 = 2;
/// Po toľkých zlyhaných verziách bez jedinej úspešnej sa už neskúša (zavádzač zrejme H262 nepozná).
pub const NAJVIAC_ZLYHANI: usize = 3;
/// Dĺžka `jadro/pokus.txt` – U-Boot ho prepisuje na mieste (`env export -t -s 0x20`, `fatwrite … 0x20`).
pub const DLZKA_POKUSU: usize = 0x20;
/// Voľné miesto, ktoré musí na 2. oddiele po zápise sady ostať (médiá, merania).
pub const REZERVA: u64 = 64 << 20;
/// Najdlhší riadok jadra, ktorý sa zapíše do `stav.txt` (U-Boot ho skladá do `bootargs`).
const NAJDLHSI_RIADOK: usize = 1024;

// ---------------------------------------------------------------- doska

/// Doska s procesorom Amlogic S905X3 a naším U-Bootom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doska {
    /// X96 Max Plus (u-boot.ext, popis x96-air-gbit, nastavenie `extlinux/x96.conf`).
    X96,
    /// ODROID-C4 (U-Boot na SD karte, nastavenie `extlinux/extlinux.conf`).
    C4,
}

/// Doska podľa `/proc/device-tree/model` (model X96 dopĺňa CI do popisu hardvéru).
pub fn doska_z_modelu(t: &str) -> Option<Doska> {
    let t = t.trim_end_matches('\0').trim();
    if t.starts_with("Amediatech X96 Max Plus") {
        Some(Doska::X96)
    } else if t.contains("ODROID-C4") {
        Some(Doska::C4)
    } else {
        None
    }
}

impl Doska {
    /// Nastavenie extlinux, z ktorého U-Boot štartuje jadro z 1. oddielu (riadok APPEND).
    pub fn nastavenie(self) -> &'static str {
        match self {
            Doska::X96 => "extlinux/x96.conf",
            Doska::C4 => "extlinux/extlinux.conf",
        }
    }

    /// Popis hardvéru, ktorý U-Boot načíta (`${fdtfile}` jeho zostavy).
    pub fn dtb(self) -> &'static str {
        match self {
            Doska::X96 => "dtb/amlogic/meson-sm1-x96-air-gbit.dtb",
            Doska::C4 => "dtb/amlogic/meson-sm1-odroid-c4.dtb",
        }
    }
}

/// Patrí súbor balíka do sady Amlogic (jadro a popisy hardvéru)?
pub fn do_sady(cesta: &str) -> bool {
    cesta == JADRO
        || (cesta.starts_with("dtb/amlogic/") && cesta.ends_with(".dtb") && cesta.matches('/').count() == 2)
}

/// Riadok `APPEND` z nastavenia extlinux (bez značky sady).
pub fn riadok_jadra(conf: &str) -> Option<String> {
    let r = conf.lines().map(str::trim).find_map(|r| r.strip_prefix("APPEND "))?;
    let r: Vec<&str> = r.split_whitespace().filter(|w| !w.starts_with(ZNACKA)).collect();
    Some(r.join(" ")).filter(|r| !r.is_empty())
}

/// Smie riadok jadra ísť do `stav.txt` (U-Boot ho importuje ako text: jeden riadok, bez `\`, len ASCII)?
pub fn platny_riadok(r: &str) -> bool {
    !r.is_empty() && r.len() <= NAJDLHSI_RIADOK && r.bytes().all(|b| (0x20..0x7f).contains(&b) && b != b'\\')
}

// ---------------------------------------------------------------- sada a stav

/// Sada jadra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sada {
    /// Jadro z 1. oddielu (Zapisovač) – poistka.
    Koren,
    A,
    B,
}

impl Sada {
    pub fn znak(self) -> &'static str {
        match self {
            Sada::Koren => "",
            Sada::A => "a",
            Sada::B => "b",
        }
    }

    pub fn z_textu(t: &str) -> Option<Sada> {
        match t.trim() {
            "" => Some(Sada::Koren),
            "a" => Some(Sada::A),
            "b" => Some(Sada::B),
            _ => None,
        }
    }

    pub fn meno(self) -> &'static str {
        match self {
            Sada::Koren => "1. oddiel",
            Sada::A => "A",
            Sada::B => "B",
        }
    }

    /// Sada, do ktorej sa zapisuje nová verzia (nikdy nie aktívna).
    pub fn druha(self) -> Sada {
        match self {
            Sada::A => Sada::B,
            Sada::Koren | Sada::B => Sada::A,
        }
    }

    /// Priečinok sady na 2. oddiele.
    pub fn priecinok(self) -> Option<String> {
        match self {
            Sada::Koren => None,
            s => Some(format!("{PRIECINOK}/{}", s.znak())),
        }
    }
}

/// Sada podľa značky v `/proc/cmdline`; bez značky 1. oddiel.
pub fn sada_z_cmdline(cmdline: &str) -> Sada {
    cmdline
        .split_whitespace()
        .find_map(|w| w.strip_prefix(ZNACKA))
        .and_then(Sada::z_textu)
        .unwrap_or(Sada::Koren)
}

/// `jadro/stav.txt` na 2. oddiele. Riadky `skl_*` číta U-Boot (`env import -t` so zoznamom premenných).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stav {
    pub aktivna: Sada,
    /// Verzia aktívnej sady (`None` – jadro zo Zapisovača).
    pub verzia: Option<String>,
    pub skusana: Option<(Sada, String)>,
    /// Riadok jadra sady A a B (bez značky).
    pub riadok_a: String,
    pub riadok_b: String,
    /// Reštarty KLÍČA do skúšanej sady – po reštarte s počítadlom 0 zavádzač H262 nepozná.
    pub restartov: u32,
    pub zlyhane: Vec<String>,
}

impl Default for Stav {
    fn default() -> Stav {
        Stav {
            aktivna: Sada::Koren,
            verzia: None,
            skusana: None,
            riadok_a: String::new(),
            riadok_b: String::new(),
            restartov: 0,
            zlyhane: Vec::new(),
        }
    }
}

impl Stav {
    pub fn z_textu(t: &str) -> Stav {
        let mut s = Stav::default();
        let verzia = |h: &str| Some(h.trim().to_string()).filter(|v| balik::platna_verzia(v));
        let mut skusana = None;
        let mut verzia_skusanej = None;
        for r in t.lines() {
            match r.split_once('=') {
                Some(("skl_aktivne", h)) => s.aktivna = Sada::z_textu(h).unwrap_or(Sada::Koren),
                Some(("skl_skusane", h)) => skusana = Sada::z_textu(h).filter(|x| *x != Sada::Koren),
                Some(("skl_args_a", h)) => s.riadok_a = h.trim().to_string(),
                Some(("skl_args_b", h)) => s.riadok_b = h.trim().to_string(),
                Some(("verzia", h)) => s.verzia = verzia(h),
                Some(("verzia_skusanej", h)) => verzia_skusanej = verzia(h),
                Some(("restartov", h)) => s.restartov = h.trim().parse().unwrap_or(1),
                Some(("zlyhane", h)) => {
                    s.zlyhane =
                        h.split_whitespace().filter(|v| balik::platna_verzia(v)).map(String::from).collect()
                }
                _ => {}
            }
        }
        if s.aktivna != Sada::Koren && s.riadok(s.aktivna).is_empty() {
            // aktívna sada bez riadku jadra – U-Boot ju nespustí, štartuje 1. oddiel
            s.aktivna = Sada::Koren;
        }
        s.skusana = skusana.zip(verzia_skusanej).filter(|(x, _)| *x != s.aktivna);
        s
    }

    pub fn do_textu(&self) -> String {
        let (sk, vs) = match &self.skusana {
            Some((s, v)) => (s.znak(), v.as_str()),
            None => ("", ""),
        };
        format!(
            "# ORCHIDEA OS – jadro Amlogic po sieti s poistkou (H262). Zapisuje KLÍČ, riadky skl_* číta U-Boot\n\
             # (amlogic/jadro.scr). Nemeniť ručne – návrat na jadro z 1. oddielu: zmazať tento súbor.\n\
             skl_aktivne={}\nskl_skusane={sk}\nskl_args_a={}\nskl_args_b={}\nverzia={}\nverzia_skusanej={vs}\n\
             restartov={}\nzlyhane={}\n",
            self.aktivna.znak(),
            self.riadok_a,
            self.riadok_b,
            self.verzia.as_deref().unwrap_or(""),
            self.restartov,
            self.zlyhane.join(" ")
        )
    }

    pub fn riadok(&self, s: Sada) -> &str {
        match s {
            Sada::Koren => "",
            Sada::A => &self.riadok_a,
            Sada::B => &self.riadok_b,
        }
    }

    fn nastav_riadok(&mut self, s: Sada, r: String) {
        match s {
            Sada::Koren => {}
            Sada::A => self.riadok_a = r,
            Sada::B => self.riadok_b = r,
        }
    }

    /// Skúšanie vzdať (opakovane zlyhalo a nikdy neuspelo – zavádzač zrejme H262 nepozná)?
    pub fn vzdat(&self) -> bool {
        self.verzia.is_none() && self.zlyhane.len() >= NAJVIAC_ZLYHANI
    }

    fn pridaj_zlyhanu(&mut self, v: &str) {
        if !self.zlyhane.iter().any(|z| z == v) {
            self.zlyhane.push(v.to_string());
        }
        let n = self.zlyhane.len();
        if n > 16 {
            self.zlyhane.drain(..n - 16);
        }
    }
}

/// Obsah `jadro/pokus.txt`: presne [`DLZKA_POKUSU`] B – ako `env export -t -s 0x20` v U-Boote.
pub fn pokus_do_textu(n: u32) -> Vec<u8> {
    let mut d = format!("skl_pokus={n}\n").into_bytes();
    d.resize(DLZKA_POKUSU, 0);
    d
}

/// Počítadlo z `jadro/pokus.txt` (text po prvú nulu, ako `env import -t`).
pub fn pokus_z_textu(d: &[u8]) -> Option<u32> {
    let t = d.split(|b| *b == 0).next().unwrap_or_default();
    let t = std::str::from_utf8(t).ok()?;
    t.lines().find_map(|r| r.trim().strip_prefix("skl_pokus=")).and_then(|h| h.trim().parse().ok())
}

fn citaj_stav(k: &dyn Karta) -> Stav {
    k.citaj(STAV).map(|d| Stav::z_textu(&String::from_utf8_lossy(&d))).unwrap_or_default()
}

fn citaj_pokus(k: &dyn Karta) -> Option<u32> {
    k.citaj(POKUS).and_then(|d| pokus_z_textu(&d))
}

fn zapis_stav(k: &mut dyn Karta, s: &Stav) -> Result<(), String> {
    zapis_atomicky(k, STAV, s.do_textu().as_bytes())
}

// ---------------------------------------------------------------- model skriptu U-Boot

/// Čo urobí U-Boot (`jadro.cmd`) pri štarte – **model skriptu v Ruste** na skúšky celého cyklu (skript a tento
/// model musia zodpovedať; skúšky kontrolujú aj text skriptu). Len pre skúšky – na krabičke rozhoduje U-Boot.
#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolbaUBootu {
    /// Nový obsah `jadro/pokus.txt` (zapísaný pred skúšobným štartom).
    pub pokus: Option<u32>,
    /// Spustená sada (Koren = extlinux z 1. oddielu) a či so strážnym časovačom.
    pub sada: Sada,
    pub strazca: bool,
}

/// Rozhodnutie skriptu podľa obsahu `stav.txt` a `pokus.txt` (`None` – súbor chýba). `nacita` – dá sa sada spustiť
/// (súbory sú na karte a `booti` neskončí chybou).
#[cfg(test)]
pub fn uboot(stav: Option<&[u8]>, pokus: Option<&[u8]>, nacita: &dyn Fn(Sada) -> bool) -> VolbaUBootu {
    let s = stav.map(|d| Stav::z_textu(&String::from_utf8_lossy(d))).unwrap_or_default();
    // U-Boot číta skl_skusane bez verzie – stačí písmeno (verziu potrebuje len KLÍČ)
    let skusane = stav
        .and_then(|d| {
            String::from_utf8_lossy(d)
                .lines()
                .find_map(|r| r.strip_prefix("skl_skusane=").and_then(Sada::z_textu))
        })
        .filter(|x| *x != Sada::Koren);
    let mut volba = VolbaUBootu { pokus: None, sada: Sada::Koren, strazca: false };
    if let Some(sk) = skusane
        && sk != s.aktivna
    {
        let p = pokus.and_then(pokus_z_textu);
        if let Some(n) = p.filter(|n| *n < NAJVIAC_POKUSOV) {
            volba.pokus = Some(n + 1);
            if !s.riadok(sk).is_empty() && nacita(sk) {
                volba.sada = sk;
                volba.strazca = true;
                return volba;
            }
        }
    }
    if s.aktivna != Sada::Koren && !s.riadok(s.aktivna).is_empty() && nacita(s.aktivna) {
        volba.sada = s.aktivna;
    }
    volba
}

// ---------------------------------------------------------------- porovnanie a zápis sady

/// Výsledok porovnania balíka s aktívnou sadou.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Porovnanie {
    /// Čo sa líši (neprázdne = treba novú sadu).
    pub rozdiely: Vec<String>,
    /// Súbory balíka pre sadu (jadro a všetky popisy hardvéru Amlogic).
    pub do_sady: Vec<Subor>,
}

/// Má balík jadro, popis hardvéru a nastavenie extlinux pre túto dosku?
pub fn je_pre_dosku(b: &Balik, d: Doska) -> bool {
    b.subor(JADRO).is_some() && b.subor(d.dtb()).is_some() && b.subor(d.nastavenie()).is_some()
}

/// Porovná balík `b` (s riadkom jadra `riadok` z jeho nastavenia extlinux) s aktívnou sadou: 1. oddiel `prvy`
/// alebo sada na 2. oddiele `druhy`.
pub fn porovnaj(
    prvy: &dyn Karta,
    druhy: &dyn Karta,
    b: &Balik,
    d: Doska,
    stav: &Stav,
    riadok: &str,
) -> Porovnanie {
    let mut p = Porovnanie {
        do_sady: b.subory.iter().filter(|s| do_sady(&s.cesta)).cloned().collect(),
        ..Default::default()
    };
    let a = stav.aktivna;
    let cesta = |c: &str| match a.priecinok() {
        Some(pr) => format!("{pr}/{c}"),
        None => c.to_string(),
    };
    let karta: &dyn Karta = if a == Sada::Koren { prvy } else { druhy };
    for c in [JADRO, d.dtb()] {
        let Some(s) = b.subor(c) else { continue };
        let rovnake = karta
            .citaj(&cesta(c))
            .is_some_and(|x| x.len() as u64 == s.velkost && balik::odtlacok(&x) == s.odtlacok);
        if !rovnake {
            p.rozdiely.push(c.to_string());
        }
    }
    let teraz = match a {
        Sada::Koren => prvy.citaj(d.nastavenie()).and_then(|x| riadok_jadra(&String::from_utf8_lossy(&x))),
        s => Some(stav.riadok(s).to_string()),
    };
    if teraz.as_deref() != Some(riadok) {
        p.rozdiely.push(format!("{} (APPEND)", d.nastavenie()));
    }
    p
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Chyba {
    Miesto { treba: u64, volne: u64 },
    Ina(String),
}

impl std::fmt::Display for Chyba {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mb = |b: u64| b as f64 / 1_048_576.0;
        match self {
            Chyba::Miesto { treba, volne } => {
                write!(f, "treba {:.1} MB, voľných {:.1} MB", mb(*treba), mb(*volne))
            }
            Chyba::Ina(e) => f.write_str(e),
        }
    }
}

/// Zapíše stiahnuté súbory do druhej sady na 2. oddiele `k`, overí ich, vynuluje počítadlo a nakoniec zapíše stav so
/// skúšanou sadou (atomicky). Aktívna sada ani 1. oddiel sa nemenia. Pri chybe sa nová sada zmaže (stav ostáva).
pub fn priprav_sadu(
    k: &mut dyn Karta,
    b: &Balik,
    subory: &[(Subor, Vec<u8>)],
    riadok: &str,
) -> Result<Sada, Chyba> {
    if !platny_riadok(riadok) {
        return Err(Chyba::Ina(format!("riadok jadra sa nedá zapísať pre U-Boot: {riadok:?}")));
    }
    let mut stav = citaj_stav(k);
    let sada = stav.aktivna.druha();
    let p = sada.priecinok().ok_or_else(|| Chyba::Ina("druhá sada nemá priečinok".into()))?;
    if subory.iter().all(|(s, _)| s.cesta != JADRO) {
        return Err(Chyba::Ina(format!("balík nemá {JADRO}")));
    }
    // skúšaná sada (aj napoly zapísaná) sa ruší ešte pred meraním miesta: U-Boot ju už nespustí
    if stav.skusana.take().is_some() {
        stav.restartov = 0;
        zapis_stav(k, &stav).map_err(Chyba::Ina)?;
    }
    k.zmaz_priecinok(&p);
    let spolu: u64 = subory.iter().map(|(s, _)| s.velkost).sum();
    if let Some(volne) = k.volne() {
        let treba = spolu + REZERVA;
        if volne < treba {
            return Err(Chyba::Miesto { treba, volne });
        }
    }
    let r = (|| -> Result<(), String> {
        let mut popis = Balik {
            druh: DRUH.into(),
            arch: b.arch.clone(),
            verzia: b.verzia.clone(),
            cas: b.cas,
            subory: Vec::new(),
        };
        for (s, data) in subory {
            if !do_sady(&s.cesta) || !balik::bezpecna_cesta(&s.cesta) {
                return Err(format!("{} nepatrí do sady jadra", s.cesta));
            }
            if data.len() as u64 != s.velkost || balik::odtlacok(data) != s.odtlacok {
                return Err(format!("{}: obsah nesedí s popisom balíka", s.cesta));
            }
            zapis_overene(k, &format!("{p}/{}", s.cesta), data)?;
            popis.subory.push(s.clone());
        }
        zapis_overene(k, &format!("{p}/{POPIS_SADY}"), popis.do_textu().as_bytes())?;
        // počítadlo pred stavom: stav so skúšanou sadou bez vynulovaného počítadla nesmie nikdy vzniknúť
        zapis_overene(k, POKUS, &pokus_do_textu(0))?;
        stav.skusana = Some((sada, b.verzia.clone()));
        stav.nastav_riadok(sada, riadok.to_string());
        stav.restartov = 0;
        zapis_stav(k, &stav)
    })();
    r.map(|()| sada).map_err(|e| {
        k.zmaz_priecinok(&p);
        Chyba::Ina(e)
    })
}

/// Overí súbory sady podľa jej popisu (pred reštartom do skúšky a pred potvrdením).
pub fn over_sadu(k: &dyn Karta, sada: Sada) -> Result<(), String> {
    let p = sada.priecinok().ok_or("1. oddiel sa neoveruje")?;
    let d = k.citaj(&format!("{p}/{POPIS_SADY}")).ok_or("sada nemá popis")?;
    let popis = Balik::z_textu(&String::from_utf8_lossy(&d))?;
    if popis.subor(JADRO).is_none() {
        return Err("sada nemá jadro".into());
    }
    for s in &popis.subory {
        let d = k.citaj(&format!("{p}/{}", s.cesta)).ok_or_else(|| format!("{} chýba", s.cesta))?;
        if d.len() as u64 != s.velkost || balik::odtlacok(&d) != s.odtlacok {
            return Err(format!("{}: nesedí s popisom sady (karta?)", s.cesta));
        }
    }
    Ok(())
}

/// Tesne pred reštartom do skúšky: overí sadu a počítadlo, zapíše reštart. Vráti počet reštartov.
pub fn pred_restartom(k: &mut dyn Karta) -> Result<u32, String> {
    let mut stav = citaj_stav(k);
    let (sada, _) = stav.skusana.clone().ok_or("nič sa neskúša")?;
    over_sadu(k, sada)?;
    match citaj_pokus(k) {
        Some(n) if n < NAJVIAC_POKUSOV => {}
        Some(n) => return Err(format!("počítadlo štartov je už {n}")),
        None => return Err("počítadlo štartov chýba".into()),
    }
    stav.restartov += 1;
    zapis_stav(k, &stav)?;
    Ok(stav.restartov)
}

/// Reštart po [`pred_restartom`] sa nekoná (H44: človek začal používať Domov) – reštart sa vráti.
pub fn zrus_restart(k: &mut dyn Karta) -> Result<(), String> {
    let mut stav = citaj_stav(k);
    stav.skusana.as_ref().ok_or("nič sa neskúša")?;
    stav.restartov = stav.restartov.saturating_sub(1);
    zapis_stav(k, &stav)
}

// ---------------------------------------------------------------- po štarte, potvrdenie, návrat

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PoStarte {
    /// Nič sa neskúša; beží aktívna sada.
    Nic(Sada),
    /// Nič sa neskúša, ale beží iná sada ako aktívna (U-Boot ju nenačítal) – len hlásenie.
    Inak { aktivna: Sada, bezi: Sada },
    /// Sada pripravená, U-Boot ju ešte neskúšal (reštart KLÍČA ešte nebol).
    Pripravena(Sada),
    /// Beží skúšaná sada (pokus U-Bootu) – čaká na potvrdenie zberačom.
    NaSkuske(Sada, String, u32),
    /// Skúšaná sada nenabehla (U-Boot ju skúsil `pokusov`-krát) – návrat, verzia zlyhala, sada zmazaná.
    Zlyhala(Sada, String, u32),
    /// Po reštarte KLÍČA ostalo počítadlo 0 – zavádzač H262 nepozná (starý u-boot.ext) – verzia zlyhala.
    BezPodpory(Sada, String),
}

/// Rozhodnutie pri štarte podľa stavu, počítadla a značky v `/proc/cmdline` (kartu mení len pri zlyhaní).
pub fn po_starte(k: &mut dyn Karta, cmdline: &str) -> PoStarte {
    let mut stav = citaj_stav(k);
    let bezi = sada_z_cmdline(cmdline);
    let Some((sada, verzia)) = stav.skusana.clone() else {
        if bezi != stav.aktivna {
            return PoStarte::Inak { aktivna: stav.aktivna, bezi };
        }
        return PoStarte::Nic(stav.aktivna);
    };
    let pokus = citaj_pokus(k).unwrap_or(0);
    if bezi == sada {
        return PoStarte::NaSkuske(sada, verzia, pokus);
    }
    if pokus == 0 && stav.restartov == 0 {
        return PoStarte::Pripravena(sada);
    }
    zlyhala(k, &mut stav);
    if pokus == 0 { PoStarte::BezPodpory(sada, verzia) } else { PoStarte::Zlyhala(sada, verzia, pokus) }
}

/// Skúšaná sada zlyhala: stav najprv (U-Boot ju už nespustí), potom sada preč.
fn zlyhala(k: &mut dyn Karta, stav: &mut Stav) {
    if let Some((sada, v)) = stav.skusana.take() {
        stav.pridaj_zlyhanu(&v);
        stav.nastav_riadok(sada, String::new());
        stav.restartov = 0;
        if zapis_stav(k, stav).is_ok()
            && let Some(p) = sada.priecinok()
        {
            k.zmaz_priecinok(&p);
        }
    }
}

/// Potvrdenie bežiacej skúšanej sady: stane sa aktívnou, predošlá sada (nie 1. oddiel) preč. Opakované volanie
/// nič nepokazí.
pub fn potvrd(k: &mut dyn Karta, cmdline: &str) -> Result<Sada, String> {
    let mut stav = citaj_stav(k);
    let bezi = sada_z_cmdline(cmdline);
    let Some((sada, verzia)) = stav.skusana.clone() else {
        return if bezi == stav.aktivna && bezi != Sada::Koren {
            Ok(bezi)
        } else {
            Err("nič sa neskúša".into())
        };
    };
    if bezi != sada {
        return Err(format!("beží iná sada ako skúšaná ({})", sada.meno()));
    }
    over_sadu(k, sada)?;
    let predosla = stav.aktivna;
    stav.aktivna = sada;
    stav.verzia = Some(verzia);
    stav.skusana = None;
    stav.restartov = 0;
    if predosla != sada {
        stav.nastav_riadok(predosla, String::new());
    }
    zapis_stav(k, &stav)?;
    if predosla != sada
        && let Some(p) = predosla.priecinok()
    {
        k.zmaz_priecinok(&p);
    }
    Ok(sada)
}

// ---------------------------------------------------------------- Linux: oddiely, sieť, reštart

#[cfg(target_os = "linux")]
pub use beh::{po_odpovedi, pri_starte};

#[cfg(target_os = "linux")]
mod beh {
    use super::*;
    use crate::linux::hlas;
    use crate::sys;
    use crate::zavadzanie::KartaNaDisku;
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    const BOD1: &str = "/run/karta-jadro1";
    const BOD2: &str = "/run/karta-jadro2";
    /// Do kedy musí skúšaná sada dostať overenú odpoveď zberača (ako R264 a H33).
    const LEHOTA_POTVRDENIA: Duration = Duration::from_secs(15 * 60);
    const ZNOVA_PO_CHYBE: Duration = Duration::from_secs(30 * 60);

    static ZAPNUTE: AtomicBool = AtomicBool::new(false);
    static PRACUJE: AtomicBool = AtomicBool::new(false);
    static CAKA_NA_RESTART: AtomicBool = AtomicBool::new(false);
    static NA_SKUSKE: AtomicBool = AtomicBool::new(false);
    static POTVRDZUJE: AtomicBool = AtomicBool::new(false);
    static HOTOVA: Mutex<Option<String>> = Mutex::new(None);
    static CHYBA_OD: Mutex<Option<Instant>> = Mutex::new(None);
    /// (doska, 1. oddiel, disk)
    static NOSIC: Mutex<Option<(Doska, String, String)>> = Mutex::new(None);
    static ZAMOK: Mutex<()> = Mutex::new(());

    fn cmdline() -> String {
        std::fs::read_to_string("/proc/cmdline").unwrap_or_default()
    }

    fn ohlas(t: &str) {
        hlas(&format!("jadro Amlogic (H262): {t}"));
        crate::zber::hlasenie(&format!("jadro Amlogic (H262): {t}"));
    }

    /// 2. oddiel disku `disk`, ak je to náš oddiel FAT32 (nikdy vstavaná pamäť).
    fn druhy_oddiel(disk: &str) -> Result<String, String> {
        if crate::zaznam::druh_disku(disk).1 == "eMMC" {
            return Err("spúšťací disk je vstavaná pamäť – nezapisuje sa naň".into());
        }
        let o = crate::oddiel_merani::meno_oddielu(disk, 2);
        if !std::path::Path::new("/sys/class/block").join(&o).exists() {
            return Err(format!("2. oddiel ({o}) ešte nie je"));
        }
        let s = std::fs::File::open(format!("/dev/{o}"))
            .and_then(|mut f| crate::oddiel_merani::citaj_sektor(&mut f, 0))
            .map_err(|e| format!("2. oddiel ({o}): {e}"))?;
        if !crate::oddiel_merani::je_nas_zvazok(&s) {
            return Err(format!("{o} nie je oddiel ORCHIDEA"));
        }
        Ok(o)
    }

    fn pripoj(oddiel: &str, bod: &str, priznaky: std::ffi::c_ulong) -> Result<(), String> {
        let _ = std::fs::create_dir_all(bod);
        crate::kontrola_karty::pripoj_fat(
            &format!("/dev/{oddiel}"),
            bod,
            priznaky | sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC | sys::MS_NOATIME,
        )
        .map_err(|e| format!("pripojenie {oddiel}: {e}"))
    }

    fn odpoj(bod: &str) {
        if sys::odpoj(bod).is_err() {
            let _ = sys::odpoj_s(bod, true);
        }
        sys::zapis_vyrovnavacie();
    }

    /// Pripojí 1. oddiel (H372: s tými istými voľbami ako ostatní – na zápis, nič sa naň nezapisuje; pripojenie len
    /// na čítanie by kým trvá, odmietlo pripojenie na zápis iným vláknam a procesom – `EBUSY`, napr. prenos
    /// `API-TOKENY.TXT` pri štarte Domova; len na čítanie až keď na zápis nejde) a
    /// 2. oddiel (zápis), zavolá `f` a odpojí ich. `druhy` = false – len 1. oddiel (2. dostane prázdnu kartu).
    fn s_kartami<T>(druhy: bool, f: impl FnOnce(&KartaNaDisku, &mut KartaNaDisku) -> T) -> Result<T, String> {
        let _z = ZAMOK.lock().unwrap_or_else(|e| e.into_inner());
        let (_, p1, disk) =
            crate::posledna_sanca::zamkni(&NOSIC).clone().ok_or("zavádzací oddiel nie je známy")?;
        pripoj(&p1, BOD1, 0).or_else(|_| pripoj(&p1, BOD1, sys::MS_RDONLY))?;
        let prvy = KartaNaDisku { koren: PathBuf::from(BOD1) };
        let r = if druhy {
            match druhy_oddiel(&disk).and_then(|o| pripoj(&o, BOD2, 0)) {
                Ok(()) => {
                    let mut k2 = KartaNaDisku { koren: PathBuf::from(BOD2) };
                    let r = f(&prvy, &mut k2);
                    odpoj(BOD2);
                    Ok(r)
                }
                Err(e) => Err(e),
            }
        } else {
            let mut nic = KartaNaDisku { koren: PathBuf::from("/nonexistent-h262") };
            Ok(f(&prvy, &mut nic))
        };
        odpoj(BOD1);
        r
    }

    /// Pri štarte (proces 1, keď je známy spúšťací disk a nastavenie karty): doska, zavádzač, stav skúšky.
    pub fn pri_starte(spustaci: Option<String>, server: bool) {
        let _ = std::thread::Builder::new().name("jadro-amlogic".into()).spawn(move || {
            let model = std::fs::read_to_string("/proc/device-tree/model").unwrap_or_default();
            let Some(doska) = doska_z_modelu(&model) else { return };
            let Some(disk) = spustaci else { return };
            if crate::zaznam::druh_disku(&disk).1 == "eMMC" {
                return;
            }
            let Some(n) = crate::zaznam::nosic_spustaciho(Some(&disk)) else {
                return;
            };
            {
                let mut x = crate::posledna_sanca::zamkni(&NOSIC);
                *x = Some((doska, n.oddiel.clone(), disk.clone()));
            }
            // zavádzač s háčikom H262? (1. oddiel len na čítanie; pri chybe ešte 4 pokusy po 10 s)
            let mut pokus = 0;
            let skript = loop {
                match s_kartami(false, |p1, _| p1.je(SKRIPT)) {
                    Ok(x) => break x,
                    Err(e) if pokus >= 4 => {
                        hlas(&format!("jadro Amlogic (H262): zavádzací oddiel sa nedá pripojiť ({e})"));
                        return;
                    }
                    Err(_) => {
                        pokus += 1;
                        std::thread::sleep(Duration::from_secs(10));
                    }
                }
            };
            let cmd = cmdline();
            // stav skúšky sa spracuje vždy, keď je 2. oddiel (aj bez skriptu – napr. karta prepísaná počas skúšky)
            let po = s_kartami(true, |_, k| po_starte(k, &cmd));
            match &po {
                Ok(PoStarte::NaSkuske(s, v, p)) => {
                    NA_SKUSKE.store(true, Ordering::SeqCst);
                    let wdt = std::fs::read_to_string("/sys/class/watchdog/watchdog0/identity").unwrap_or_default();
                    ohlas(&format!(
                        "beží nové jadro zo sady {} (verzia {v}, pokus U-Bootu {p} z {NAJVIAC_POKUSOV}, jadro {}, \
                         strážny časovač „{}“) – potvrdí ho odpoveď zberača do 15 min",
                        s.meno(),
                        jadro_teraz(),
                        wdt.trim()
                    ));
                    let _ = std::thread::Builder::new().name("jadro-amlogic-lehota".into()).spawn(|| {
                        std::thread::sleep(LEHOTA_POTVRDENIA);
                        let mut ohlasene = false;
                        while NA_SKUSKE.load(Ordering::SeqCst) && crate::aktualizacia::pouziva_sa() {
                            if !ohlasene {
                                ohlas("nové jadro sa do 15 min nespojilo so zberačom – reštart počká na nečinnosť");
                                ohlasene = true;
                            }
                            std::thread::sleep(Duration::from_secs(30));
                        }
                        if NA_SKUSKE.load(Ordering::SeqCst) {
                            ohlas("nové jadro sa do 15 min nespojilo so zberačom – reštart (U-Boot: ďalší pokus alebo návrat)");
                            // H405 (24. 12.): čierna skrinka pred reštartom (ako riadený reštart H196) – chyby od posledného zápisu sa nestratia
                            crate::cierna_skrinka::zapis_hned();
                            crate::media::pred_restartom();
                            std::thread::sleep(Duration::from_secs(2));
                            let _ = crate::strazca_zivota::restartuj("jadro_amlogic");
                        }
                    });
                }
                Ok(PoStarte::Zlyhala(s, v, p)) => ohlas(&format!(
                    "aktualizácia jadra zlyhala – návrat (verzia {v}, sada {} nenabehla na {p} pokus(y) U-Bootu; \
                     beží jadro {} zo sady {}; verzia sa už neskúsi)",
                    s.meno(),
                    jadro_teraz(),
                    sada_z_cmdline(&cmd).meno()
                )),
                Ok(PoStarte::BezPodpory(s, v)) => ohlas(&format!(
                    "zavádzač U-Boot sadu {} neskúsil (počítadlo ostalo 0) – starý u-boot.ext/zavádzač bez H262? \
                     Verzia {v} zapísaná ako zlyhaná, jadro sa po sieti nemení",
                    s.meno()
                )),
                Ok(PoStarte::Inak { aktivna, bezi }) => ohlas(&format!(
                    "aktívna sada {} sa nespustila (U-Boot ju nenačítal) – beží jadro zo sady {}",
                    aktivna.meno(),
                    bezi.meno()
                )),
                Ok(PoStarte::Pripravena(_)) => CAKA_NA_RESTART.store(true, Ordering::SeqCst),
                Ok(PoStarte::Nic(_)) | Err(_) => {}
            }
            if server {
                return;
            }
            if !skript {
                if po.is_ok() {
                    hlas("jadro Amlogic (H262): na 1. oddiele nie je amlogic/jadro.scr – jadro sa po sieti nemení");
                }
                return;
            }
            ZAPNUTE.store(true, Ordering::SeqCst);
            hlas(&format!(
                "jadro Amlogic (H262): aktualizácia jadra po sieti zapnutá ({}, sada {}{})",
                model.trim_end_matches('\0').trim(),
                sada_z_cmdline(&cmd).meno(),
                match &po {
                    Err(e) => format!("; {e}"),
                    Ok(_) => String::new(),
                }
            ));
        });
    }

    /// Overená odpoveď zberača (po R264): potvrdenie skúšanej sady, inak kontrola balíka alebo reštart do skúšky.
    pub fn po_odpovedi() {
        if NA_SKUSKE.load(Ordering::SeqCst) {
            if !POTVRDZUJE.swap(true, Ordering::SeqCst) {
                let _ = std::thread::Builder::new().name("jadro-amlogic-potvrd".into()).spawn(|| {
                    let cmd = cmdline();
                    match s_kartami(true, |_, k| potvrd(k, &cmd)).and_then(|r| r) {
                        Ok(s) => {
                            NA_SKUSKE.store(false, Ordering::SeqCst);
                            ohlas(&format!(
                                "sada {} potvrdená – zberač odpovedá; U-Boot ju odteraz štartuje (jadro {})",
                                s.meno(),
                                jadro_teraz()
                            ));
                        }
                        Err(e) => {
                            POTVRDZUJE.store(false, Ordering::SeqCst);
                            ohlas(&format!(
                                "potvrdenie sa nedá zapísať – {e} (skúsi sa pri ďalšej odpovedi)"
                            ));
                        }
                    }
                });
            }
            return;
        }
        if !ZAPNUTE.load(Ordering::SeqCst) || !crate::aktualizacia::smu_media() {
            return;
        }
        if CAKA_NA_RESTART.load(Ordering::SeqCst) {
            restartuj_do_skusky();
            return;
        }
        let v = crate::aktualizacia::verzia().to_string();
        if crate::posledna_sanca::zamkni(&HOTOVA).as_deref() == Some(v.as_str())
            || crate::posledna_sanca::zamkni(&CHYBA_OD).is_some_and(|t| t.elapsed() < ZNOVA_PO_CHYBE)
            || PRACUJE.swap(true, Ordering::SeqCst)
        {
            return;
        }
        let _ = std::thread::Builder::new().name("jadro-amlogic".into()).spawn(move || {
            let _ = sys::nizka_priorita();
            let r = skontroluj(&v);
            PRACUJE.store(false, Ordering::SeqCst);
            match r {
                Ok(Some(t)) if t.is_empty() => {
                    let mut c = crate::posledna_sanca::zamkni(&CHYBA_OD);
                    *c = Some(Instant::now());
                }
                Ok(Some(t)) => {
                    {
                        let mut h = crate::posledna_sanca::zamkni(&HOTOVA);
                        *h = Some(v);
                    }
                    ohlas(&t);
                }
                Ok(None) => {
                    CAKA_NA_RESTART.store(true, Ordering::SeqCst);
                    restartuj_do_skusky();
                }
                Err(e) => {
                    {
                        let mut c = crate::posledna_sanca::zamkni(&CHYBA_OD);
                        *c = Some(Instant::now());
                    }
                    ohlas(&format!("{e} (znova o 30 min)"));
                }
            }
        });
    }

    fn jadro_teraz() -> String {
        std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default().trim().to_string()
    }

    /// Kontrola verzie `v`: `Ok(Some(hlásenie))` – nič netreba (prázdne = nehlásiť), `Ok(None)` – sada pripravená.
    fn skontroluj(v: &str) -> Result<Option<String>, String> {
        let doska =
            crate::posledna_sanca::zamkni(&NOSIC).as_ref().map(|x| x.0).ok_or("doska nie je známa")?;
        let mut ziadaj = |s: sklenik_korene::zber::Sprava| crate::zber::poziadaj(s);
        let zaklad = crate::zber::identita_spravy();
        let (b, _) = match balik::stiahni_popis(&mut ziadaj, &zaklad, DRUH, crate::aktualizacia::arch(), v) {
            Ok(x) => x,
            Err(e) if e.contains("balík už nie je") || e.contains("ponúkaná je už") => {
                return Ok(Some(String::new()));
            }
            Err(e) => return Err(format!("popis balíka {DRUH}: {e}")),
        };
        if !je_pre_dosku(&b, doska) {
            return Ok(Some(format!(
                "balík {v} nemá jadro Amlogic, popis hardvéru alebo extlinux pre túto dosku"
            )));
        }
        let conf: Vec<Subor> = b.subor(doska.nastavenie()).cloned().into_iter().collect();
        let texty = balik::stiahni_subory(&mut ziadaj, &zaklad, &b, &conf, &mut |_, _| {})?;
        let Some(riadok) = texty.first().and_then(|t| riadok_jadra(&String::from_utf8_lossy(t))) else {
            return Ok(Some(format!("balík {v}: {} nemá riadok APPEND", doska.nastavenie())));
        };
        if !platny_riadok(&riadok) {
            return Ok(Some(format!("balík {v}: riadok jadra sa nedá odovzdať U-Bootu")));
        }
        let (stav, p) = s_kartami(true, |p1, p2| {
            let stav = citaj_stav(p2);
            let p = porovnaj(p1, p2, &b, doska, &stav, &riadok);
            (stav, p)
        })?;
        if stav.zlyhane.iter().any(|z| z == v) {
            return Ok(Some(format!("verzia {v} predtým zlyhala – neskúša sa")));
        }
        if stav.vzdat() {
            return Ok(Some(format!(
                "{} verzie po sebe nenabehli – jadro sa po sieti už neskúša (zavádzač bez H262?)",
                stav.zlyhane.len()
            )));
        }
        if p.rozdiely.is_empty() {
            return Ok(Some(format!(
                "sada {} zhodná s verziou {v} (jadro {})",
                stav.aktivna.meno(),
                jadro_teraz()
            )));
        }
        if stav.skusana.as_ref().is_some_and(|(_, x)| x == v) {
            return Ok(None);
        }
        hlas(&format!(
            "jadro Amlogic (H262): verzia {v} sa líši od sady {} ({}) – sťahujem {} súborov",
            stav.aktivna.meno(),
            p.rozdiely.join(", "),
            p.do_sady.len()
        ));
        let t = Instant::now();
        let data = balik::stiahni_subory(&mut ziadaj, &zaklad, &b, &p.do_sady, &mut |_, _| {})?;
        let subory: Vec<(Subor, Vec<u8>)> = p.do_sady.iter().cloned().zip(data).collect();
        let bajtov: u64 = subory.iter().map(|(s, _)| s.velkost).sum();
        match s_kartami(true, |_, k| priprav_sadu(k, &b, &subory, &riadok))? {
            Ok(s) => {
                ohlas(&format!(
                    "verzia {v} zapísaná a overená do sady {} na 2. oddiele ({:.1} MB, {:.0} s) – reštart, keď bude \
                     krabička nečinná (U-Boot: počítadlo štartov, strážny časovač)",
                    s.meno(),
                    bajtov as f64 / 1_048_576.0,
                    t.elapsed().as_secs_f64()
                ));
                Ok(None)
            }
            Err(e @ Chyba::Miesto { .. }) => Ok(Some(format!("verzia {v} sa na 2. oddiel nezmestí ({e})"))),
            Err(e) => Err(e.to_string()),
        }
    }

    fn odloz_restart(zapisany: bool) {
        if zapisany {
            let _ = s_kartami(true, |_, k| zrus_restart(k));
        }
        crate::aktualizacia::zrus_vyhradeny_restart();
        hlas(
            "jadro Amlogic (H262): krabička sa práve používa (Domov, film, hybrid) – reštart do nového jadra počká",
        );
    }

    /// Reštart do skúšky (U-Boot spustí skúšanú sadu), keď je krabička nečinná (H44 – ako H33 a R264).
    fn restartuj_do_skusky() {
        if !crate::aktualizacia::vyhrad_restart() {
            return;
        }
        let _ = std::thread::Builder::new().name("jadro-amlogic-restart".into()).spawn(|| {
            std::thread::sleep(Duration::from_secs(3));
            if crate::aktualizacia::pouziva_sa() {
                odloz_restart(false);
                return;
            }
            match s_kartami(true, |_, k| pred_restartom(k)).and_then(|r| r) {
                Ok(n) => {
                    let od = Instant::now();
                    std::thread::sleep(Duration::from_secs(1));
                    while !crate::zber::rad_prazdny() && od.elapsed() < Duration::from_secs(10) {
                        std::thread::sleep(Duration::from_millis(250));
                    }
                    if crate::aktualizacia::pouziva_sa() {
                        odloz_restart(true);
                        return;
                    }
                    ohlas(&format!(
                        "reštart do nového jadra ({n}. reštart) – U-Boot ho skúsi najviac {NAJVIAC_POKUSOV}-krát so \
                         strážnym časovačom, potom spustí predošlé"
                    ));
                    // H405 (24. 12.): čierna skrinka pred reštartom (ako riadený reštart H196) – chyby od posledného zápisu sa nestratia
                    crate::cierna_skrinka::zapis_hned();
                    crate::media::pred_restartom();
                    std::thread::sleep(Duration::from_secs(1));
                    let _ = crate::strazca_zivota::restartuj("jadro_amlogic");
                }
                Err(e) => {
                    CAKA_NA_RESTART.store(false, Ordering::SeqCst);
                    crate::aktualizacia::zrus_vyhradeny_restart();
                    let _ = s_kartami(true, |_, k| {
                        let mut s = citaj_stav(k);
                        zlyhala(k, &mut s);
                    });
                    ohlas(&format!("skúška nového jadra sa nedá pripraviť – {e}; sada zahodená"));
                }
            }
        });
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::collections::BTreeMap;
    use std::io;

    #[derive(Default, Clone)]
    struct Falosna {
        s: BTreeMap<String, Vec<u8>>,
        pokaz: Option<String>,
        volne: Option<u64>,
    }

    impl Karta for Falosna {
        fn citaj(&self, c: &str) -> Option<Vec<u8>> {
            self.s.get(c).cloned()
        }
        fn zapis(&mut self, c: &str, d: &[u8]) -> io::Result<()> {
            let mut d = d.to_vec();
            if self.pokaz.as_deref() == Some(c) && !d.is_empty() {
                d[0] ^= 0x55;
            }
            self.s.insert(c.into(), d);
            Ok(())
        }
        fn premenuj(&mut self, z: &str, na: &str) -> io::Result<()> {
            let d = self.s.remove(z).ok_or_else(|| io::Error::from_raw_os_error(2))?;
            self.s.insert(na.into(), d);
            Ok(())
        }
        fn zmaz(&mut self, c: &str) {
            self.s.remove(c);
        }
        fn zmaz_priecinok(&mut self, c: &str) {
            let p = format!("{c}/");
            self.s.retain(|k, _| !k.starts_with(&p));
        }
        fn volne(&self) -> Option<u64> {
            self.volne
        }
    }

    const APPEND: &str = "console=ttyAML0,115200 quiet loglevel=1 vt.global_cursor_default=0 logo.nologo panic=5 \
                          rdinit=/init video=HDMI-A-1:1920x1080@60";

    fn x96_conf(append: &str) -> String {
        format!(
            "# SKLENIK\nTIMEOUT 1\nDEFAULT sklenik\n\nLABEL sklenik\n  MENU LABEL SKLENIK (X96 Max Plus)\n  LINUX \
             /amlogic/Image\n  INITRD /initramfs8.cpio.gz\n  FDTDIR /dtb\n  APPEND {append}\n"
        )
    }

    /// 1. oddiel zo Zapisovača (jadro verzie 1) so skriptom H262.
    fn prvy_v1() -> Falosna {
        let mut k = Falosna::default();
        for (c, d) in [
            (JADRO, b"IMAGE-1".to_vec()),
            ("dtb/amlogic/meson-sm1-x96-air-gbit.dtb", b"X96-1".to_vec()),
            ("dtb/amlogic/meson-sm1-odroid-c4.dtb", b"C4-1".to_vec()),
            ("extlinux/x96.conf", x96_conf(APPEND).into_bytes()),
            ("initramfs8.cpio.gz", b"SYSTEM".to_vec()),
            (SKRIPT, b"SCRIPT".to_vec()),
        ] {
            k.s.insert(c.into(), d);
        }
        k
    }

    /// Balík: súbory (cesta, obsah) → popis a obsah súborov sady.
    fn balik_z(verzia: &str, subory: &[(&str, Vec<u8>)]) -> (Balik, Vec<(Subor, Vec<u8>)>) {
        let mut b = Balik {
            druh: DRUH.into(),
            arch: "aarch64".into(),
            verzia: verzia.into(),
            cas: 1,
            subory: vec![],
        };
        let mut obsah = Vec::new();
        for (c, d) in subory {
            let s = Subor { cesta: (*c).into(), velkost: d.len() as u64, odtlacok: balik::odtlacok(d) };
            b.subory.push(s.clone());
            if do_sady(c) {
                obsah.push((s, d.clone()));
            }
        }
        (b, obsah)
    }

    fn balik_v(verzia: &str, jadro: &[u8], append: &str) -> (Balik, Vec<(Subor, Vec<u8>)>) {
        balik_z(
            verzia,
            &[
                ("kernel8.img", b"RPI".to_vec()),
                (JADRO, jadro.to_vec()),
                ("dtb/amlogic/meson-sm1-x96-air-gbit.dtb", b"X96-1".to_vec()),
                ("dtb/amlogic/meson-sm1-odroid-c4.dtb", b"C4-1".to_vec()),
                ("extlinux/x96.conf", x96_conf(append).into_bytes()),
            ],
        )
    }

    /// Štart: U-Boot (model skriptu) rozhodne, zapíše počítadlo a „spustí“ sadu; `zasekne` – nové jadro zamrzne.
    /// Vráti `/proc/cmdline` bežiaceho jadra (alebo `None`, keď zamrzlo – strážny časovač reštartuje).
    fn start(k: &mut Falosna, zasekne: bool) -> Option<String> {
        let v = uboot(k.citaj(STAV).as_deref(), k.citaj(POKUS).as_deref(), &|s| {
            s.priecinok().is_some_and(|p| k.je(&format!("{p}/{JADRO}")))
        });
        if let Some(n) = v.pokus {
            k.s.insert(POKUS.into(), pokus_do_textu(n));
        }
        if v.strazca && zasekne {
            return None;
        }
        Some(match v.sada {
            Sada::Koren => APPEND.to_string(),
            s => format!(
                "{APPEND} {ZNACKA}{}{}",
                s.znak(),
                if v.strazca { " watchdog.open_timeout=180" } else { "" }
            ),
        })
    }

    #[test]
    fn h262_doska_a_riadok_jadra() {
        assert_eq!(doska_z_modelu("Amediatech X96 Max Plus\0"), Some(Doska::X96));
        assert_eq!(doska_z_modelu("Amediatech X96 Max Plus (Ethernet 100 Mb/s)"), Some(Doska::X96));
        assert_eq!(doska_z_modelu("Hardkernel ODROID-C4\0"), Some(Doska::C4));
        assert_eq!(doska_z_modelu("Raspberry Pi 400 Rev 1.0"), None);
        assert_eq!(riadok_jadra(&x96_conf(APPEND)).as_deref(), Some(APPEND));
        assert_eq!(riadok_jadra(&x96_conf(&format!("{APPEND} sklenik.jadro=b"))).as_deref(), Some(APPEND));
        assert_eq!(riadok_jadra("LABEL x\n  LINUX /a\n"), None);
        assert!(platny_riadok(APPEND));
        assert!(
            !platny_riadok("a\\b") && !platny_riadok("") && !platny_riadok("čaj") && !platny_riadok("a\nb")
        );
        assert!(do_sady(JADRO) && do_sady("dtb/amlogic/meson-sm1-odroid-c4.dtb"));
        assert!(!do_sady("kernel8.img") && !do_sady("dtb/amlogic/x/y.dtb") && !do_sady("extlinux/x96.conf"));
        assert_eq!(sada_z_cmdline(&format!("{APPEND} sklenik.jadro=b watchdog.open_timeout=180")), Sada::B);
        assert_eq!(sada_z_cmdline(APPEND), Sada::Koren);
        assert_eq!(sada_z_cmdline("sklenik.jadro=x"), Sada::Koren);
    }

    #[test]
    fn h262_stav_a_pocitadlo_pre_uboot() {
        let s = Stav {
            aktivna: Sada::A,
            verzia: Some("abc1234".into()),
            skusana: Some((Sada::B, "def5678".into())),
            riadok_a: APPEND.into(),
            riadok_b: format!("{APPEND} novy=1"),
            restartov: 1,
            zlyhane: vec!["0000001".into()],
        };
        let t = s.do_textu();
        assert_eq!(Stav::z_textu(&t), s);
        // U-Boot (env import -t) – riadky skl_* bez medzier okolo „=“, jeden riadok na premennú
        assert!(t.contains("\nskl_aktivne=a\nskl_skusane=b\n"));
        assert!(t.contains(&format!("\nskl_args_b={APPEND} novy=1\n")));
        assert!(t.lines().filter(|r| !r.starts_with('#')).all(|r| r.contains('=')));
        // 1. oddiel = prázdna hodnota (env import ju zmaže → skript štartuje extlinux)
        let k = Stav::default().do_textu();
        assert!(k.contains("\nskl_aktivne=\nskl_skusane=\n"));
        // aktívna sada bez riadku jadra → U-Boot by ju nespustil → 1. oddiel
        assert_eq!(Stav::z_textu("skl_aktivne=b\n").aktivna, Sada::Koren);
        // skúšaná = aktívna sa ignoruje (skript ju tiež neskúša)
        assert_eq!(
            Stav::z_textu("skl_aktivne=a\nskl_args_a=x\nskl_skusane=a\nverzia_skusanej=abc\n").skusana,
            None
        );
        // počítadlo: presne 32 B, text po prvú nulu – ako env export -t -s 0x20 / env import -t
        let p = pokus_do_textu(1);
        assert_eq!(p.len(), DLZKA_POKUSU);
        assert!(p.starts_with(b"skl_pokus=1\n\0"));
        assert_eq!(pokus_z_textu(&p), Some(1));
        let mut zvysok = pokus_do_textu(2);
        zvysok[20] = b'9';
        assert_eq!(pokus_z_textu(&zvysok), Some(2), "za nulou sa nič nečíta");
        assert_eq!(pokus_z_textu(b"nieco"), None);
        assert_eq!(pokus_z_textu(b"skl_pokus=x\n"), None);
    }

    #[test]
    fn h262_porovnanie_s_1_oddielom_a_sadou() {
        let p1 = prvy_v1();
        let p2 = Falosna::default();
        let stav = Stav::default();
        let (b, _) = balik_v("abc1234", b"IMAGE-1", APPEND);
        assert!(je_pre_dosku(&b, Doska::X96));
        assert!(!je_pre_dosku(&b, Doska::C4), "balík bez extlinux.conf");
        let p = porovnaj(&p1, &p2, &b, Doska::X96, &stav, APPEND);
        assert!(p.rozdiely.is_empty(), "čerstvá karta = balík tej istej verzie: {:?}", p.rozdiely);
        assert_eq!(p.do_sady.len(), 3, "jadro a 2 popisy hardvéru");
        let (b2, _) = balik_v("def5678", b"IMAGE-2", APPEND);
        assert_eq!(porovnaj(&p1, &p2, &b2, Doska::X96, &stav, APPEND).rozdiely, vec![JADRO.to_string()]);
        let iny = format!("{APPEND} nieco=1");
        let r = porovnaj(&p1, &p2, &b, Doska::X96, &stav, &iny).rozdiely;
        assert_eq!(r, vec!["extlinux/x96.conf (APPEND)".to_string()]);
        // aktívna sada A na 2. oddiele
        let mut p2 = Falosna::default();
        p2.s.insert(format!("jadro/a/{JADRO}"), b"IMAGE-2".to_vec());
        p2.s.insert("jadro/a/dtb/amlogic/meson-sm1-x96-air-gbit.dtb".into(), b"X96-1".to_vec());
        let stav = Stav { aktivna: Sada::A, riadok_a: APPEND.into(), ..Stav::default() };
        assert!(porovnaj(&p1, &p2, &b2, Doska::X96, &stav, APPEND).rozdiely.is_empty());
        assert_eq!(porovnaj(&p1, &p2, &b, Doska::X96, &stav, APPEND).rozdiely, vec![JADRO.to_string()]);
    }

    #[test]
    fn h262_skuska_potvrdena_a_dalsia_verzia_do_druhej_sady() {
        let p1 = prvy_v1();
        let mut k = Falosna::default();
        let (b, subory) = balik_v("def5678", b"IMAGE-2", APPEND);
        assert_eq!(priprav_sadu(&mut k, &b, &subory, APPEND), Ok(Sada::A));
        assert_eq!(k.citaj(&format!("jadro/a/{JADRO}")).as_deref(), Some(&b"IMAGE-2"[..]));
        assert_eq!(k.citaj(POKUS), Some(pokus_do_textu(0)));
        assert!(over_sadu(&k, Sada::A).is_ok());
        // KLÍČ ešte nereštartoval: pripravená
        assert_eq!(po_starte(&mut k.clone(), APPEND), PoStarte::Pripravena(Sada::A));
        assert_eq!(pred_restartom(&mut k), Ok(1));
        // U-Boot: pokus 1, strážny časovač, sada A
        let cmd = start(&mut k, false).unwrap();
        assert!(cmd.ends_with("sklenik.jadro=a watchdog.open_timeout=180"));
        assert_eq!(citaj_pokus(&k), Some(1));
        assert_eq!(po_starte(&mut k, &cmd), PoStarte::NaSkuske(Sada::A, "def5678".into(), 1));
        assert_eq!(potvrd(&mut k, &cmd), Ok(Sada::A));
        assert_eq!(potvrd(&mut k, &cmd), Ok(Sada::A), "opakované potvrdenie nič nepokazí");
        let s = citaj_stav(&k);
        assert_eq!((s.aktivna, s.verzia.as_deref(), s.skusana.clone()), (Sada::A, Some("def5678"), None));
        // ďalší štart: aktívna sada A bez strážneho časovača a bez zápisu počítadla
        let pred = k.citaj(POKUS);
        let cmd = start(&mut k, false).unwrap();
        assert!(cmd.ends_with("sklenik.jadro=a"));
        assert_eq!(k.citaj(POKUS), pred);
        assert_eq!(po_starte(&mut k, &cmd), PoStarte::Nic(Sada::A));
        assert!(porovnaj(&p1, &k, &b, Doska::X96, &s, APPEND).rozdiely.is_empty());
        // ďalšia verzia → sada B; A ostáva celá
        let (b3, subory3) = balik_v("aaa0003", b"IMAGE-3", APPEND);
        assert_eq!(priprav_sadu(&mut k, &b3, &subory3, APPEND), Ok(Sada::B));
        assert!(over_sadu(&k, Sada::A).is_ok() && over_sadu(&k, Sada::B).is_ok());
        pred_restartom(&mut k).unwrap();
        let cmd = start(&mut k, false).unwrap();
        assert!(cmd.contains("sklenik.jadro=b"));
        assert_eq!(potvrd(&mut k, &cmd), Ok(Sada::B));
        assert!(!k.je(&format!("jadro/a/{JADRO}")), "predošlá sada A zmazaná");
        assert_eq!(citaj_stav(&k).riadok_a, "", "riadok zmazanej sady preč");
    }

    #[test]
    fn h262_zaseknute_jadro_dva_pokusy_a_navrat_bez_slucky() {
        let mut k = Falosna::default();
        let (b, subory) = balik_v("def5678", b"IMAGE-2", APPEND);
        priprav_sadu(&mut k, &b, &subory, APPEND).unwrap();
        pred_restartom(&mut k).unwrap();
        // pokus 1 a 2: nové jadro zamrzne → strážny časovač reštartuje
        assert_eq!(start(&mut k, true), None);
        assert_eq!(start(&mut k, true), None);
        assert_eq!(citaj_pokus(&k), Some(2));
        // tretí štart: U-Boot už nič neskúša ani nezapisuje – jadro z 1. oddielu
        let cmd = start(&mut k, true).unwrap();
        assert_eq!(sada_z_cmdline(&cmd), Sada::Koren);
        assert_eq!(citaj_pokus(&k), Some(2));
        assert_eq!(po_starte(&mut k, &cmd), PoStarte::Zlyhala(Sada::A, "def5678".into(), 2));
        let s = citaj_stav(&k);
        assert_eq!(
            (s.skusana.clone(), s.zlyhane.clone(), s.aktivna),
            (None, vec!["def5678".to_string()], Sada::Koren)
        );
        assert!(!k.je(&format!("jadro/a/{JADRO}")), "zlyhaná sada zmazaná");
        // ďalšie štarty: stále 1. oddiel, nič sa nemení (žiadna slučka)
        for _ in 0..3 {
            let pred = k.s.clone();
            let cmd = start(&mut k, true).unwrap();
            assert_eq!(sada_z_cmdline(&cmd), Sada::Koren);
            assert_eq!(po_starte(&mut k, &cmd), PoStarte::Nic(Sada::Koren));
            assert_eq!(k.s, pred);
        }
    }

    #[test]
    fn h262_nepotvrdene_jadro_a_zaseknutie_po_potvrdenej_sade() {
        // aktívna A (potvrdená), skúšaná B: prvý štart beží, ale zberač neodpovie (reštart po 15 min),
        // druhý zamrzne → návrat na A
        let mut k = Falosna::default();
        let (b, subory) = balik_v("def5678", b"IMAGE-2", APPEND);
        priprav_sadu(&mut k, &b, &subory, APPEND).unwrap();
        pred_restartom(&mut k).unwrap();
        let cmd = start(&mut k, false).unwrap();
        potvrd(&mut k, &cmd).unwrap();
        let (b3, subory3) = balik_v("aaa0003", b"IMAGE-3", APPEND);
        priprav_sadu(&mut k, &b3, &subory3, APPEND).unwrap();
        pred_restartom(&mut k).unwrap();
        let cmd = start(&mut k, false).unwrap();
        assert_eq!(po_starte(&mut k, &cmd), PoStarte::NaSkuske(Sada::B, "aaa0003".into(), 1));
        assert_eq!(start(&mut k, true), None);
        let cmd = start(&mut k, false).unwrap();
        assert_eq!(sada_z_cmdline(&cmd), Sada::A, "návrat na potvrdenú sadu, nie na 1. oddiel");
        assert_eq!(po_starte(&mut k, &cmd), PoStarte::Zlyhala(Sada::B, "aaa0003".into(), 2));
        assert!(over_sadu(&k, Sada::A).is_ok());
        assert_eq!(citaj_stav(&k).aktivna, Sada::A);
    }

    #[test]
    fn h262_stary_zavadzac_bez_pocitadla() {
        // u-boot.ext bez háčika: skript sa nespustí, počítadlo ostane 0 → po reštarte KLÍČA „bez podpory“
        let mut k = Falosna::default();
        let (b, subory) = balik_v("def5678", b"IMAGE-2", APPEND);
        priprav_sadu(&mut k, &b, &subory, APPEND).unwrap();
        pred_restartom(&mut k).unwrap();
        assert_eq!(po_starte(&mut k, APPEND), PoStarte::BezPodpory(Sada::A, "def5678".into()));
        let s = citaj_stav(&k);
        assert_eq!((s.skusana, s.zlyhane.len()), (None, 1));
        // po 3 zlyhaných verziách bez úspechu sa vzdá
        let mut s = Stav::default();
        for v in ["a1", "a2", "a3"] {
            s.pridaj_zlyhanu(v);
        }
        assert!(s.vzdat());
        s.verzia = Some("b1".into());
        assert!(!s.vzdat());
    }

    #[test]
    fn h262_chyby_zapisu_miesto_a_poskodeny_stav() {
        let (b, subory) = balik_v("def5678", b"IMAGE-2", APPEND);
        // pokazený zápis jadra → chyba, sada zmazaná, stav bez skúšky
        let mut k = Falosna { pokaz: Some(format!("jadro/a/{JADRO}")), ..Falosna::default() };
        assert!(matches!(priprav_sadu(&mut k, &b, &subory, APPEND), Err(Chyba::Ina(_))));
        assert!(!k.s.keys().any(|c| c.starts_with("jadro/a/")));
        assert_eq!(citaj_stav(&k).skusana, None);
        assert_eq!(start(&mut k, false).as_deref(), Some(APPEND), "U-Boot nič neskúša");
        // málo miesta
        let mut k = Falosna { volne: Some(10 << 20), ..Falosna::default() };
        assert!(matches!(priprav_sadu(&mut k, &b, &subory, APPEND), Err(Chyba::Miesto { .. })));
        // zlý riadok jadra
        assert!(priprav_sadu(&mut Falosna::default(), &b, &subory, "a\\b").is_err());
        // stav poškodený / zmazaný (výpadok počas premenovania) → U-Boot štartuje 1. oddiel
        let mut k = Falosna::default();
        priprav_sadu(&mut k, &b, &subory, APPEND).unwrap();
        k.s.remove(STAV);
        assert_eq!(start(&mut k, false).as_deref(), Some(APPEND));
        k.s.insert(STAV.into(), b"\xff\xfe nezmysel".to_vec());
        assert_eq!(start(&mut k, false).as_deref(), Some(APPEND));
        // počítadlo chýba → U-Boot neskúša; KLÍČ pred reštartom odmietne
        let mut k = Falosna::default();
        priprav_sadu(&mut k, &b, &subory, APPEND).unwrap();
        k.s.remove(POKUS);
        assert_eq!(start(&mut k, false).as_deref(), Some(APPEND));
        assert!(pred_restartom(&mut k).is_err());
        // jadro sady chýba (U-Boot ho nenačíta) → aktívna sada / 1. oddiel, počítadlo sa zvýši
        let mut k = Falosna::default();
        priprav_sadu(&mut k, &b, &subory, APPEND).unwrap();
        k.s.remove(&format!("jadro/a/{JADRO}"));
        let cmd = start(&mut k, false).unwrap();
        assert_eq!(sada_z_cmdline(&cmd), Sada::Koren);
        assert_eq!(po_starte(&mut k, &cmd), PoStarte::Zlyhala(Sada::A, "def5678".into(), 1));
    }

    #[test]
    fn h262_odlozeny_restart_a_aktivna_sada_sa_nenacitala() {
        let mut k = Falosna::default();
        let (b, subory) = balik_v("def5678", b"IMAGE-2", APPEND);
        priprav_sadu(&mut k, &b, &subory, APPEND).unwrap();
        assert_eq!(pred_restartom(&mut k), Ok(1));
        zrus_restart(&mut k).unwrap();
        assert_eq!(po_starte(&mut k.clone(), APPEND), PoStarte::Pripravena(Sada::A));
        // potvrdená sada A, potom jej jadro zmizne → U-Boot štartuje 1. oddiel, KLÍČ to ohlási
        pred_restartom(&mut k).unwrap();
        let cmd = start(&mut k, false).unwrap();
        potvrd(&mut k, &cmd).unwrap();
        k.s.remove(&format!("jadro/a/{JADRO}"));
        let cmd = start(&mut k, false).unwrap();
        assert_eq!(po_starte(&mut k, &cmd), PoStarte::Inak { aktivna: Sada::A, bezi: Sada::Koren });
    }

    /// Skript U-Boot (`sklenik/boot/amlogic/jadro.cmd`): štruktúra príkazov hush a zhoda s konštantami KLÍČA.
    #[test]
    fn h262_skript_uboot_sedi_s_klicom() {
        let t = include_str!("../../boot/amlogic/jadro.cmd");
        let riadky: Vec<&str> = t.lines().filter(|r| !r.starts_with('#')).collect();
        assert!(riadky.iter().all(|r| r.is_ascii() && !r.contains('\t')), "skript len ASCII bez tabulátorov");
        // úvodzovky v každom riadku spárované (hush ich nepresahuje cez riadky)
        for r in &riadky {
            let mut jednoduche = false;
            let mut dvojite = false;
            for c in r.chars() {
                match c {
                    '\'' if !dvojite => jednoduche = !jednoduche,
                    '"' if !jednoduche => dvojite = !dvojite,
                    _ => {}
                }
            }
            assert!(!jednoduche && !dvojite, "nespárované úvodzovky: {r}");
        }
        // if/then/fi a vnorené ify v reťazci skl_spusti
        let slova: Vec<&str> = riadky
            .iter()
            .flat_map(|r| r.split(|c: char| c.is_whitespace() || c == ';' || c == '\''))
            .collect();
        let pocet = |w: &str| slova.iter().filter(|x| **x == w).count();
        assert_eq!(pocet("if"), pocet("fi"));
        assert_eq!(pocet("if") + pocet("elif"), pocet("then"));
        assert!(pocet("if") >= 15);
        // konštanty: súbory, dĺžka počítadla, pokusy, značka, premenné stavu
        for s in [
            "jadro/stav.txt",
            "jadro/pokus.txt 0x20",
            "env export -t -s 0x20",
            "env import -t ${scriptaddr} ${filesize} skl_aktivne skl_skusane skl_args_a skl_args_b",
            "env import -t ${scriptaddr} ${filesize} skl_pokus",
            "jadro/${skl_s}/amlogic/Image",
            "jadro/${skl_s}/dtb/${fdtfile}",
            "initramfs8.cpio.gz",
            "sklenik.jadro=${skl_s}",
            "wdt start 60000",
            "watchdog.open_timeout=180",
            "\"${skl_pokus}\" = 0; then",
            "\"${skl_pokus}\" = 1; then",
            "setenv skl_novy 2",
        ] {
            assert!(t.contains(s), "skript nemá: {s}");
        }
        assert_eq!(NAJVIAC_POKUSOV, 2);
        assert_eq!(DLZKA_POKUSU, 0x20);
        assert!(t.contains(&format!("{}${{skl_s}}", ZNACKA)));
        // U-Boot číta jadro presne tam, kam ho zapisuje priprav_sadu ({sada}/{cesta v balíku})
        assert!(t.contains(&format!("jadro/${{skl_s}}/{JADRO};")), "cesta jadra v skripte ≠ KLÍČ");
        assert_eq!(JADRO, "amlogic/Image");
        assert!(SKRIPT.ends_with("jadro.scr"));
        // háčik v oboch zavádzačoch a vypnutý AUTOSTART (CI ho vynúti)
        let x96 = include_str!("../../boot/amlogic/x96-uboot.config");
        assert!(x96.contains("fatload usb ${d}:1 ${pxefile_addr_r} amlogic/jadro.scr"));
        assert!(x96.contains("CONFIG_FAT_WRITE=y") && x96.contains("# CONFIG_WATCHDOG_AUTOSTART is not set"));
        let c4 = include_str!("../../boot/amlogic/c4-uboot.config");
        assert!(c4.contains("CONFIG_WDT_MESON_GXBB=y") && c4.contains("CONFIG_FAT_WRITE=y"));
    }
}
