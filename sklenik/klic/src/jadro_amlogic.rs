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
//!
//! **H361 (A, 22. 12. 2026) – jadro aj bez zberača, cez podpísaný kanál používateľa (H350):** stav kanála nesie aj
//! balík `zavadzanie-aarch64` (len jadro, popisy hardvéru a extlinux Amlogic – `sklenik_korene::kanal::subor_jadra`)
//! v tom istom podpise ECDSA; [`kolo_zo_stavu`] ho overí (podpis, BLAKE3), posúdi ([`posud`] – spoločné so zberačom)
//! a zapíše do **neaktívnej** sady touto istou cestou. Ochrany: len X96 a C4 (RPi ostáva na H33), nikdy počas filmu,
//! okno zápisu H356, miesto na 2. oddiele, **nikdy staršie jadro** ([`novsie`] – čas zostavenia), nikdy počas skúšky
//! KLÍČA. Potvrdenie bez zberača ([`potvrdenie_bez_zberaca`]): posudok zdravia (H328) + 15 min behu + sieť (linka
//! a adresa IP), ak fungovala pred reštartom do skúšky; nezdravá → hneď návrat. Zlý štart vráti U-Boot (počítadlo,
//! strážny časovač) ako doteraz. **Súlad s H359:** sada dostane ten istý popis hardvéru, s akým krabička štartuje
//! z 1. oddielu ([`dtb_z_nastavenia`] – `x96.conf` gbit alebo 100 Mb/s); U-Boot ho číta zo `skl_fdt_a|b`
//! v `jadro/stav.txt` (skript H361). Starší skript (bez `skl_fdt_*`) vie len `${fdtfile}` – keď H359 vybral iný
//! popis, jadro sa po sieti nemení ([`over_volbu_siete`]). 1. oddiel ani `u-boot.ext` sa na diaľku nikdy nemenia.

use crate::zavadzanie::{Karta, zapis_atomicky, zapis_overene};
use sklenik_korene::aktualizacia::{self as balik, Balik, Subor};
use std::time::Duration;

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
/// **H361:** podľa tohto textu v `amlogic/jadro.scr` KLÍČ pozná skript, ktorý berie popis hardvéru sady zo
/// `skl_fdt_a|b` (súlad s H359). Starší skript ho nemá – vie len `${fdtfile}` zostavy U-Bootu.
pub const ZNACKA_FDT: &[u8] = b"skl_fdt_a";
/// **H361:** potvrdenie sady bez zberača najskôr po toľkom behu (ako R264/H350).
pub const LEHOTA_BEZ_ZBERACA: Duration = Duration::from_secs(15 * 60);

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
    /// **H361:** popis hardvéru sady A a B pre U-Boot (`skl_fdt_a|b`, relatívne k `jadro/<sada>/dtb/`, napr.
    /// `amlogic/meson-sm1-x96-air.dtb`); prázdne = `${fdtfile}` zostavy U-Bootu (sady spred H361).
    pub fdt_a: String,
    pub fdt_b: String,
    /// **H361:** čas zostavenia aktívnej a skúšanej sady (0 = nevie sa – sada spred H361 alebo 1. oddiel).
    pub cas: u64,
    pub cas_skusanej: u64,
    /// **H361:** stav tesne pred reštartom do skúšky (potvrdenie bez zberača): Domov bežal súvisle, sieť fungovala.
    pub pred_domov: bool,
    pub pred_siet: bool,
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
            fdt_a: String::new(),
            fdt_b: String::new(),
            cas: 0,
            cas_skusanej: 0,
            pred_domov: false,
            pred_siet: false,
        }
    }
}

/// **H361:** smie popis hardvéru ísť do `skl_fdt_a|b` (U-Boot: `jadro/<sada>/dtb/<fdt>`)? Len `amlogic/<meno>.dtb`.
pub fn platne_fdt(f: &str) -> bool {
    do_sady(&format!("dtb/{f}")) && balik::bezpecna_cesta(f)
}

/// **H361:** popis hardvéru v sade (`dtb/amlogic/x.dtb`) → hodnota `skl_fdt_*` pre U-Boot (`amlogic/x.dtb`).
pub fn fdt_z_dtb(dtb: &str) -> Option<&str> {
    dtb.strip_prefix("dtb/").filter(|f| platne_fdt(f))
}

impl Stav {
    pub fn z_textu(t: &str) -> Stav {
        let mut s = Stav::default();
        let verzia = |h: &str| Some(h.trim().to_string()).filter(|v| balik::platna_verzia(v));
        let fdt = |h: &str| Some(h.trim().to_string()).filter(|f| platne_fdt(f)).unwrap_or_default();
        let mut skusana = None;
        let mut verzia_skusanej = None;
        for r in t.lines() {
            match r.split_once('=') {
                Some(("skl_aktivne", h)) => s.aktivna = Sada::z_textu(h).unwrap_or(Sada::Koren),
                Some(("skl_skusane", h)) => skusana = Sada::z_textu(h).filter(|x| *x != Sada::Koren),
                Some(("skl_args_a", h)) => s.riadok_a = h.trim().to_string(),
                Some(("skl_args_b", h)) => s.riadok_b = h.trim().to_string(),
                Some(("skl_fdt_a", h)) => s.fdt_a = fdt(h),
                Some(("skl_fdt_b", h)) => s.fdt_b = fdt(h),
                Some(("verzia", h)) => s.verzia = verzia(h),
                Some(("verzia_skusanej", h)) => verzia_skusanej = verzia(h),
                Some(("restartov", h)) => s.restartov = h.trim().parse().unwrap_or(1),
                Some(("zlyhane", h)) => {
                    s.zlyhane =
                        h.split_whitespace().filter(|v| balik::platna_verzia(v)).map(String::from).collect()
                }
                // H361: pokazený čas = 0 (nevie sa); pokazený údaj „pred“ = nie (nič sa nevyžaduje naslepo)
                Some(("cas", h)) => s.cas = h.trim().parse().unwrap_or(0),
                Some(("cas_skusanej", h)) => s.cas_skusanej = h.trim().parse().unwrap_or(0),
                Some(("pred_domov", h)) => s.pred_domov = h.trim() == "1",
                Some(("pred_siet", h)) => s.pred_siet = h.trim() == "1",
                _ => {}
            }
        }
        if s.aktivna != Sada::Koren && s.riadok(s.aktivna).is_empty() {
            // aktívna sada bez riadku jadra – U-Boot ju nespustí, štartuje 1. oddiel
            s.aktivna = Sada::Koren;
        }
        s.skusana = skusana.zip(verzia_skusanej).filter(|(x, _)| *x != s.aktivna);
        if s.aktivna == Sada::Koren {
            s.cas = 0;
        }
        if s.skusana.is_none() {
            s.cas_skusanej = 0;
        }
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
             skl_aktivne={}\nskl_skusane={sk}\nskl_args_a={}\nskl_args_b={}\nskl_fdt_a={}\nskl_fdt_b={}\n\
             verzia={}\nverzia_skusanej={vs}\nrestartov={}\nzlyhane={}\ncas={}\ncas_skusanej={}\npred_domov={}\n\
             pred_siet={}\n",
            self.aktivna.znak(),
            self.riadok_a,
            self.riadok_b,
            self.fdt_a,
            self.fdt_b,
            self.verzia.as_deref().unwrap_or(""),
            self.restartov,
            self.zlyhane.join(" "),
            self.cas,
            self.cas_skusanej,
            u8::from(self.pred_domov),
            u8::from(self.pred_siet),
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

    /// **H361:** `skl_fdt_*` sady (prázdne = `${fdtfile}`).
    pub fn fdt(&self, s: Sada) -> &str {
        match s {
            Sada::Koren => "",
            Sada::A => &self.fdt_a,
            Sada::B => &self.fdt_b,
        }
    }

    fn nastav_fdt(&mut self, s: Sada, f: String) {
        match s {
            Sada::Koren => {}
            Sada::A => self.fdt_a = f,
            Sada::B => self.fdt_b = f,
        }
    }

    /// **H361:** popis hardvéru (`dtb/amlogic/x.dtb`), s ktorým U-Boot štartuje sadu `s` dosky `d` – `skl_fdt_*`,
    /// inak `${fdtfile}` zostavy ([`Doska::dtb`]).
    pub fn dtb_sady(&self, s: Sada, d: Doska) -> String {
        match self.fdt(s) {
            "" => d.dtb().to_string(),
            f => format!("dtb/{f}"),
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
    /// **H361:** popis hardvéru, ktorý U-Boot načítal zo spustenej sady (`dtb/amlogic/…`; 1. oddiel = `None` –
    /// popis vyberá extlinux).
    pub dtb: Option<String>,
}

/// Rozhodnutie skriptu podľa obsahu `stav.txt` a `pokus.txt` (`None` – súbor chýba). `fdtfile` – popis zostavy
/// U-Bootu (`amlogic/…dtb`); `skript_h361` – skript s `skl_fdt_a|b` (inak vždy `${fdtfile}`); `nacita` – dá sa sada
/// s týmto popisom hardvéru spustiť (súbory sú na karte a `booti` neskončí chybou).
#[cfg(test)]
pub fn uboot(
    stav: Option<&[u8]>,
    pokus: Option<&[u8]>,
    fdtfile: &str,
    skript_h361: bool,
    nacita: &dyn Fn(Sada, &str) -> bool,
) -> VolbaUBootu {
    let s = stav.map(|d| Stav::z_textu(&String::from_utf8_lossy(d))).unwrap_or_default();
    let dtb = |sada: Sada| match s.fdt(sada) {
        f if skript_h361 && !f.is_empty() => format!("dtb/{f}"),
        _ => format!("dtb/{fdtfile}"),
    };
    let nacita = |sada: Sada| nacita(sada, &dtb(sada));
    // U-Boot číta skl_skusane bez verzie – stačí písmeno (verziu potrebuje len KLÍČ)
    let skusane = stav
        .and_then(|d| {
            String::from_utf8_lossy(d)
                .lines()
                .find_map(|r| r.strip_prefix("skl_skusane=").and_then(Sada::z_textu))
        })
        .filter(|x| *x != Sada::Koren);
    let mut volba = VolbaUBootu { pokus: None, sada: Sada::Koren, strazca: false, dtb: None };
    if let Some(sk) = skusane
        && sk != s.aktivna
    {
        let p = pokus.and_then(pokus_z_textu);
        if let Some(n) = p.filter(|n| *n < NAJVIAC_POKUSOV) {
            volba.pokus = Some(n + 1);
            if !s.riadok(sk).is_empty() && nacita(sk) {
                volba.sada = sk;
                volba.strazca = true;
                volba.dtb = Some(dtb(sk));
                return volba;
            }
        }
    }
    if s.aktivna != Sada::Koren && !s.riadok(s.aktivna).is_empty() && nacita(s.aktivna) {
        volba.sada = s.aktivna;
        volba.dtb = Some(dtb(s.aktivna));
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
/// alebo sada na 2. oddiele `druhy`. **H361:** `dtb` – popis hardvéru, ktorý má sada mať (súlad s H359,
/// [`dtb_z_nastavenia`]); aktívna sada s iným popisom (`skl_fdt_*`) je rozdiel.
pub fn porovnaj(
    prvy: &dyn Karta,
    druhy: &dyn Karta,
    b: &Balik,
    d: Doska,
    stav: &Stav,
    riadok: &str,
    dtb: &str,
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
    for c in [JADRO, dtb] {
        let Some(s) = b.subor(c) else { continue };
        let rovnake = karta
            .citaj(&cesta(c))
            .is_some_and(|x| x.len() as u64 == s.velkost && balik::odtlacok(&x) == s.odtlacok);
        if !rovnake {
            p.rozdiely.push(c.to_string());
        }
    }
    // H361: aktívna sada štartuje s iným popisom hardvéru (siete) ako 1. oddiel – nová sada s tým istým ako H359
    if a != Sada::Koren && stav.dtb_sady(a, d) != dtb {
        p.rozdiely.push(format!("popis hardvéru {} → {dtb} (H359)", stav.dtb_sady(a, d)));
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

// ---------------------------------------------------------------- H361: súlad s H359, nikdy staršie, posudok

/// **H361 (súlad s H359):** popis hardvéru, s ktorým U-Boot štartuje jadro z 1. oddielu podľa nastavenia extlinux
/// dosky `conf`: `FDT /dtb/amlogic/x.dtb` → ten (H359 100 Mb/s: `meson-sm1-x96-air.dtb`), `FDTDIR` → popis zostavy
/// U-Bootu ([`Doska::dtb`] – `${fdtfile}`, X96 gbit). Iné (oba, žiadny, cesta mimo `dtb/amlogic/`) → chyba: jadro sa
/// po sieti nemení – sada by mohla dostať iný popis siete, ako má krabička teraz.
pub fn dtb_z_nastavenia(conf: &str, d: Doska) -> Result<String, String> {
    let mut fdt = None;
    let mut fdtdir = false;
    for r in conf.lines().map(str::trim).filter(|r| !r.starts_with('#')) {
        let (k, v) = r.split_once(char::is_whitespace).map_or((r, ""), |(k, v)| (k, v.trim()));
        match k.to_ascii_uppercase().as_str() {
            "FDT" | "DEVICETREE" => fdt = Some(v.trim_start_matches('/').to_string()),
            "FDTDIR" | "DEVICETREEDIR" => fdtdir = true,
            _ => {}
        }
    }
    match (fdt, fdtdir) {
        (Some(f), false) if fdt_z_dtb(&f).is_some() => Ok(f),
        (None, true) => Ok(d.dtb().to_string()),
        _ => Err(format!(
            "{}: popis hardvéru (FDT/FDTDIR) nie je jasný – jadro sa po sieti nemení (H361, súlad s H359)",
            d.nastavenie()
        )),
    }
}

/// **H361:** vie skript U-Bootu na 1. oddiele (`amlogic/jadro.scr`) popis hardvéru sady (`skl_fdt_a|b`)?
pub fn skript_vie_fdt(skript: &[u8]) -> bool {
    skript.windows(ZNACKA_FDT.len()).any(|w| w == ZNACKA_FDT)
}

/// **H361 (súlad s H359):** smie sada dostať popis hardvéru `dtb`? Starší skript (bez `skl_fdt_*`) vie len
/// `${fdtfile}` zostavy – keď H359 vybral iný popis (100 Mb/s), sada by štartovala s gbit a krabička by bola bez
/// siete. Vtedy sa jadro po sieti nemení (nový skript príde len s novým obrazom zo Zapisovača – 1. oddiel nikdy na
/// diaľku).
pub fn over_volbu_siete(d: Doska, dtb: &str, skript_vie: bool) -> Result<(), String> {
    if dtb == d.dtb() || skript_vie {
        Ok(())
    } else {
        Err(format!(
            "krabička štartuje s popisom {dtb} (H359), zavádzač (amlogic/jadro.scr) je starší ako H361 a vie len \
             {} – jadro sa po sieti nemení (pomôže nový obraz zo Zapisovača)",
            d.dtb()
        ))
    }
}

/// **H361:** popis hardvéru podľa `/proc/device-tree/model` (X96: gbit alebo 100 Mb/s – H359; C4 jediný).
pub fn dtb_z_modelu(model: &str, d: Doska) -> Option<String> {
    match (d, crate::siet_popis_x96::popis_z_modelu(model)) {
        (Doska::X96, Some(crate::siet_popis_x96::Popis::Gbit)) => Some(d.dtb().to_string()),
        (Doska::X96, Some(crate::siet_popis_x96::Popis::Sto)) => {
            Some(crate::siet_popis_x96::DTB_100M.to_string())
        }
        (Doska::X96, None) => None,
        (Doska::C4, _) => Some(d.dtb().to_string()),
    }
}

/// **H361 – nikdy staršie jadro:** balík `b` musí mať známy čas zostavenia, nie starší ako aktívna sada (rovnaký len
/// s tou istou verziou – nová sada tej istej verzie, napr. iný popis siete), nie starší ako skúšaná sada a **nie
/// starší ako bežiaci KLÍČ** (`klic_cas`; 0 = nevie sa). KLÍČ je vždy aspoň taký nový ako karta, takže jadro nikdy
/// nie je staršie ani ako jadro z 1. oddielu (Zapisovač – rovnaké zostavenie ako KLÍČ z karty).
pub fn novsie(b: &Balik, stav: &Stav, klic_cas: u64) -> Result<(), String> {
    let v = &b.verzia;
    if b.cas == 0 {
        return Err(format!("jadro {v} nemá čas zostavenia – nedá sa porovnať, nemení sa"));
    }
    if b.cas < stav.cas || (b.cas == stav.cas && stav.verzia.as_deref() != Some(v.as_str())) {
        return Err(format!(
            "jadro {v} (čas {}) nie je novšie ako aktívna sada {} (čas {}) – staršie sa nikdy nezapíše",
            b.cas,
            stav.aktivna.meno(),
            stav.cas
        ));
    }
    if let Some((s, sv)) = &stav.skusana
        && sv != v
        && stav.cas_skusanej > b.cas
    {
        return Err(format!("skúšaná sada {} ({sv}) je novšia ako jadro {v} – nemení sa", s.meno()));
    }
    if klic_cas > 0 && b.cas < klic_cas {
        return Err(format!(
            "jadro {v} (čas {}) je staršie ako bežiaci KLÍČ (čas {klic_cas}) – nezapíše sa",
            b.cas
        ));
    }
    Ok(())
}

/// **H361:** posudok balíka jadra nad kartami (spoločný pre zberač H262 aj kanál používateľa).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Posudok {
    /// Nič – dôvod do denníka.
    Nic(String),
    /// Sada tejto verzie je už pripravená (čaká na reštart do skúšky).
    Pripravena(Sada),
    /// Zapísať novú sadu: popis hardvéru (súlad s H359), súbory do sady, čo sa líši.
    Zapis { dtb: String, do_sady: Vec<Subor>, rozdiely: Vec<String> },
}

/// **H361:** posúdi balík jadra `b` (riadok jadra `riadok` z jeho nastavenia extlinux) nad 1. oddielom `prvy` (len
/// čítanie) a 2. oddielom `druhy`: doska, zlyhané verzie, popis hardvéru podľa H359 a schopnosť skriptu, beží
/// krabička s ním (`bezi_dtb` z modelu – kým H359 prepína, nič), nikdy staršie ([`novsie`]), porovnanie s aktívnou
/// sadou. Nič nezapisuje.
pub fn posud(
    prvy: &dyn Karta,
    druhy: &dyn Karta,
    b: &Balik,
    d: Doska,
    riadok: &str,
    klic_cas: u64,
    bezi_dtb: Option<&str>,
) -> Posudok {
    let v = &b.verzia;
    if !je_pre_dosku(b, d) {
        return Posudok::Nic(format!(
            "balík {v} nemá jadro Amlogic, popis hardvéru alebo extlinux pre túto dosku"
        ));
    }
    if !platny_riadok(riadok) {
        return Posudok::Nic(format!("balík {v}: riadok jadra sa nedá odovzdať U-Bootu"));
    }
    let stav = citaj_stav(druhy);
    if stav.zlyhane.iter().any(|z| z == v) {
        return Posudok::Nic(format!("verzia {v} predtým zlyhala – neskúša sa"));
    }
    if stav.vzdat() {
        return Posudok::Nic(format!(
            "{} verzie po sebe nenabehli – jadro sa po sieti už neskúša (zavádzač bez H262?)",
            stav.zlyhane.len()
        ));
    }
    let conf = prvy.citaj(d.nastavenie()).map(|x| String::from_utf8_lossy(&x).into_owned());
    let dtb = match conf.as_deref().map(|c| dtb_z_nastavenia(c, d)) {
        Some(Ok(x)) => x,
        Some(Err(e)) => return Posudok::Nic(e),
        None => {
            return Posudok::Nic(format!(
                "{} na 1. oddiele nie je – jadro sa po sieti nemení",
                d.nastavenie()
            ));
        }
    };
    if b.subor(&dtb).is_none() {
        return Posudok::Nic(format!("balík {v} nemá popis hardvéru {dtb} (H359) – jadro sa nemení"));
    }
    let skript = prvy.citaj(SKRIPT).unwrap_or_default();
    if let Err(e) = over_volbu_siete(d, &dtb, skript_vie_fdt(&skript)) {
        return Posudok::Nic(e);
    }
    if stav.aktivna == Sada::Koren
        && let Some(x) = bezi_dtb.filter(|x| *x != dtb)
    {
        return Posudok::Nic(format!(
            "krabička beží s popisom {x}, 1. oddiel má {dtb} (H359 práve prepína?) – jadro počká na ďalší štart"
        ));
    }
    if let Err(e) = novsie(b, &stav, klic_cas) {
        return Posudok::Nic(e);
    }
    let p = porovnaj(prvy, druhy, b, d, &stav, riadok, &dtb);
    if p.rozdiely.is_empty() {
        return Posudok::Nic(format!("sada {} zhodná s verziou {v}", stav.aktivna.meno()));
    }
    if let Some((s, sv)) = &stav.skusana
        && sv == v
        && stav.dtb_sady(*s, d) == dtb
        && stav.riadok(*s) == riadok
    {
        return Posudok::Pripravena(*s);
    }
    Posudok::Zapis { dtb, do_sady: p.do_sady, rozdiely: p.rozdiely }
}

/// **H361:** aktívna sada má popis hardvéru (`skl_fdt_*`), ktorý zavádzač na 1. oddiele nevie (starší skript, napr.
/// kľúč prepísaný starším obrazom pri zachovanom 2. oddiele) – U-Boot by ju štartoval s `${fdtfile}`. Vtedy sa
/// aktívna sada vypne (štart z 1. oddielu podľa `x96.conf`), aby krabička neostala bez siete.
pub fn nesuladny_zavadzac(stav: &Stav, d: Doska, skript_vie: bool) -> bool {
    stav.aktivna != Sada::Koren && !skript_vie && stav.dtb_sady(stav.aktivna, d) != d.dtb()
}

/// **H361:** vypne aktívnu sadu (U-Boot štartuje jadro z 1. oddielu); súbory sady ostávajú, kým ich neprepíše ďalšia.
pub fn vypni_aktivnu(k: &mut dyn Karta) -> Result<Sada, String> {
    let mut stav = citaj_stav(k);
    let a = stav.aktivna;
    stav.aktivna = Sada::Koren;
    stav.verzia = None;
    stav.cas = 0;
    zapis_stav(k, &stav)?;
    Ok(a)
}

/// **H361:** rozhodnutie o skúšanej sade bez zberača (obraz u používateľa).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Potvrdenie {
    /// Ešte nie – dôvod (beží menej ako 15 min, posudok zdravia nerozhodol, sieť, ktorá pred reštartom do skúšky
    /// fungovala, teraz nefunguje).
    Caka(&'static str),
    /// Potvrdiť (sada sa stane aktívnou).
    Potvrd,
    /// Posudok zdravia: nezdravá – hneď návrat (skúška sa zruší, U-Boot štartuje predošlú sadu).
    Navrat(String),
}

/// **H361 – potvrdenie bez zberača:** posudok zdravia (H328 – `zdravie`: `None` posudzuje sa, `Some(Ok)` zdravá,
/// `Some(Err(dôvod))` nezdravá) **a** [`LEHOTA_BEZ_ZBERACA`] (15 min) behu **a** sieť (linka a adresa IP), ak
/// fungovala pred reštartom do skúšky (`siet_pred`). Nezdravá → hneď návrat; inak sa čaká (bez potvrdenia reštart po
/// 15 min, keď sa nepozerá – U-Boot ďalší pokus alebo návrat).
pub fn potvrdenie_bez_zberaca(
    beh: Duration,
    zdravie: Option<Result<(), String>>,
    siet_pred: bool,
    siet_teraz: bool,
) -> Potvrdenie {
    match zdravie {
        Some(Err(d)) => Potvrdenie::Navrat(d),
        _ if beh < LEHOTA_BEZ_ZBERACA => Potvrdenie::Caka("beží menej ako 15 min"),
        None => Potvrdenie::Caka("posudok zdravia ešte nerozhodol"),
        Some(Ok(())) if siet_pred && !siet_teraz => {
            Potvrdenie::Caka("sieť pred aktualizáciou fungovala, teraz nie (linka alebo adresa IP)")
        }
        Some(Ok(())) => Potvrdenie::Potvrd,
    }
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
/// **H361:** `dtb` – popis hardvéru sady (súlad s H359; musí byť medzi súbormi) ide do `skl_fdt_*`, čas zostavenia
/// balíka do `cas_skusanej`.
pub fn priprav_sadu(
    k: &mut dyn Karta,
    b: &Balik,
    subory: &[(Subor, Vec<u8>)],
    riadok: &str,
    dtb: &str,
) -> Result<Sada, Chyba> {
    if !platny_riadok(riadok) {
        return Err(Chyba::Ina(format!("riadok jadra sa nedá zapísať pre U-Boot: {riadok:?}")));
    }
    let fdt = fdt_z_dtb(dtb).ok_or_else(|| Chyba::Ina(format!("{dtb} nie je popis hardvéru Amlogic")))?;
    let mut stav = citaj_stav(k);
    let sada = stav.aktivna.druha();
    let p = sada.priecinok().ok_or_else(|| Chyba::Ina("druhá sada nemá priečinok".into()))?;
    if subory.iter().all(|(s, _)| s.cesta != JADRO) {
        return Err(Chyba::Ina(format!("balík nemá {JADRO}")));
    }
    if subory.iter().all(|(s, _)| s.cesta != dtb) {
        return Err(Chyba::Ina(format!("balík nemá popis hardvéru {dtb} (H359)")));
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
        stav.nastav_fdt(sada, fdt.to_string());
        stav.cas_skusanej = b.cas;
        stav.restartov = 0;
        // H361: sieť práve fungovala (balík sa stiahol) – keby skúšku spustil iný štart ako náš reštart (vypnutie
        // prúdu), potvrdenie bez zberača ju vyžaduje; presne sa oba údaje zmerajú pred reštartom (pred_restartom)
        stav.pred_siet = true;
        stav.pred_domov = false;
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

/// Tesne pred reštartom do skúšky: overí sadu a počítadlo, zapíše reštart. Vráti počet reštartov. **H361:**
/// `domov`, `siet` – Domov beží súvisle, sieť funguje (linka a adresa IP) – základ potvrdenia bez zberača.
pub fn pred_restartom(k: &mut dyn Karta, domov: bool, siet: bool) -> Result<u32, String> {
    let mut stav = citaj_stav(k);
    let (sada, _) = stav.skusana.clone().ok_or("nič sa neskúša")?;
    over_sadu(k, sada)?;
    match citaj_pokus(k) {
        Some(n) if n < NAJVIAC_POKUSOV => {}
        Some(n) => return Err(format!("počítadlo štartov je už {n}")),
        None => return Err("počítadlo štartov chýba".into()),
    }
    stav.restartov += 1;
    stav.pred_domov = domov;
    stav.pred_siet = siet;
    zapis_stav(k, &stav)?;
    Ok(stav.restartov)
}

/// **H361:** stav „pred“ hneď po príprave sady (Domov beží súvisle, sieť funguje) – keby skúšku spustil iný štart ako
/// náš reštart do skúšky (vypnutie prúdu), potvrdenie bez zberača má aj tak čo vyžadovať. Bez skúšky nič.
pub fn zapis_pred(k: &mut dyn Karta, domov: bool, siet: bool) -> Result<(), String> {
    let mut stav = citaj_stav(k);
    if stav.skusana.is_none() {
        return Ok(());
    }
    stav.pred_domov = domov;
    stav.pred_siet = siet;
    zapis_stav(k, &stav)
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
        stav.nastav_fdt(sada, String::new());
        stav.cas_skusanej = 0;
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
    stav.cas = std::mem::take(&mut stav.cas_skusanej);
    if predosla != sada {
        stav.nastav_riadok(predosla, String::new());
        stav.nastav_fdt(predosla, String::new());
    }
    zapis_stav(k, &stav)?;
    if predosla != sada
        && let Some(p) = predosla.priecinok()
    {
        k.zmaz_priecinok(&p);
    }
    Ok(sada)
}

/// **H361:** návrat zo skúšky hneď (posudok zdravia: nezdravá) – verzia zlyhala, stav bez skúšky (U-Boot pri ďalšom
/// štarte spustí predošlú sadu alebo 1. oddiel), sada preč. Vráti (sada, verzia).
pub fn zrus_skusku(k: &mut dyn Karta) -> Result<(Sada, String), String> {
    let mut stav = citaj_stav(k);
    let s = stav.skusana.clone().ok_or("nič sa neskúša")?;
    zlyhala(k, &mut stav);
    if citaj_stav(k).skusana.is_some() {
        return Err("stav jadra sa nedá zapísať – skúšku zruší U-Boot počítadlom".into());
    }
    Ok(s)
}

// ---------------------------------------------------------------- H361: kanál používateľa (bez zberača)

/// **H361:** prístup ku kartám pre jednu kontrolu jadra – na krabičke pripojí 1. oddiel (len čítanie) a 2. oddiel
/// (zápis), zavolá `f` a odpojí ich; v skúškach falošné alebo dočasné karty.
pub trait PristupKariet {
    fn s_kartami(&mut self, f: &mut dyn FnMut(&dyn Karta, &mut dyn Karta)) -> Result<(), String>;
}

/// **H361:** súbory balíka jadra (overené veľkosťou a BLAKE3) v poradí žiadosti.
pub type StiahniJadro<'a> = dyn FnMut(&[Subor]) -> Result<Vec<Vec<u8>>, String> + 'a;
/// **H361:** súbory balíka jadra `b` (overené veľkosťou a BLAKE3) v poradí žiadosti.
pub type StiahniZBaliku<'a> = dyn FnMut(&Balik, &[Subor]) -> Result<Vec<Vec<u8>>, String> + 'a;

/// **H361:** výsledok jednej kontroly jadra z kanála používateľa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VysledokKanala {
    /// Nič (stav jadro nenesie, nie je to X96/C4, zhodné, staršie, zlyhané, nesúlad s H359…) – dôvod do denníka.
    Nic(String),
    /// Podpis, stav, veľkosť alebo BLAKE3 nesedí – nič sa nezapísalo.
    Odmietnute(String),
    /// Novšie jadro je, ale nie je okno zápisu (H356) – nič sa nesťahuje.
    CakaNaOkno(String),
    /// Sada zapísaná a overená (alebo už pripravená) – reštart do skúšky, keď sa nepozerá.
    Pripravena(Sada, String),
    /// Chyba siete alebo karty – skúsi sa neskôr.
    Chyba(String),
    /// Prerušené (film, teplo) – skúsi sa o chvíľu.
    Prerusene,
}

/// Chyba sťahovania súborov jadra → výsledok (prerušenie, odmietnutie pre BLAKE3/veľkosť/404, inak chyba siete).
fn chyba_stahovania(v: &str, e: String) -> VysledokKanala {
    if e.starts_with("prerušené") {
        VysledokKanala::Prerusene
    } else if e.contains("BLAKE3")
        || e.contains("404")
        || e.contains("veľkosť")
        || e.contains("nie je v popise")
    {
        VysledokKanala::Odmietnute(format!("jadro {v}: {e}; nič sa nezapísalo"))
    } else {
        VysledokKanala::Chyba(format!("jadro {v}: {e}"))
    }
}

/// **H361 – jedna kontrola jadra z kanála** nad overeným balíkom `b` (podpis už overil [`kolo_zo_stavu`]): doska
/// `d`, procesor `arch`, čas bežiaceho KLÍČA `klic_cas`, popis hardvéru podľa modelu `bezi_dtb`. Najprv nastavenie
/// extlinux (riadok jadra), potom [`posud`] nad kartami, potom **len v okne zápisu** (`okno`) a mimo filmu
/// (`pokracuj`) súbory sady (každý BLAKE3) a zápis do neaktívnej sady ([`priprav_sadu`]). `stiahni` – súbory
/// balíka (overené BLAKE3 a veľkosťou) v poradí žiadosti.
#[allow(clippy::too_many_arguments)]
pub fn kolo_kanala(
    b: &Balik,
    d: Doska,
    arch: &str,
    klic_cas: u64,
    bezi_dtb: Option<&str>,
    karty: &mut dyn PristupKariet,
    stiahni: &mut StiahniJadro<'_>,
    pokracuj: &mut dyn FnMut() -> bool,
    okno: &mut dyn FnMut() -> bool,
) -> VysledokKanala {
    let v = b.verzia.clone();
    if b.druh != DRUH {
        return VysledokKanala::Odmietnute(format!("balík jadra má druh {} (len {DRUH})", b.druh));
    }
    if b.arch != arch {
        return VysledokKanala::Nic(format!("jadro {v} je pre {} (táto krabička {arch})", b.arch));
    }
    if !je_pre_dosku(b, d) {
        return VysledokKanala::Nic(format!(
            "balík {v} nemá jadro Amlogic, popis hardvéru alebo extlinux pre túto dosku"
        ));
    }
    if b.cas == 0 {
        return VysledokKanala::Nic(format!("jadro {v} nemá čas zostavenia – nemení sa"));
    }
    if !pokracuj() {
        return VysledokKanala::Prerusene;
    }
    let conf: Vec<Subor> = b.subor(d.nastavenie()).cloned().into_iter().collect();
    let riadok = match stiahni(&conf) {
        Ok(t) => t.first().and_then(|t| riadok_jadra(&String::from_utf8_lossy(t))),
        Err(e) => return chyba_stahovania(&v, e),
    };
    let Some(riadok) = riadok else {
        return VysledokKanala::Nic(format!("balík {v}: {} nemá riadok APPEND", d.nastavenie()));
    };
    let mut posudok = None;
    if let Err(e) =
        karty.s_kartami(&mut |p1, p2| posudok = Some(posud(p1, p2, b, d, &riadok, klic_cas, bezi_dtb)))
    {
        return VysledokKanala::Chyba(e);
    }
    let (dtb, do_sady) = match posudok {
        None => return VysledokKanala::Chyba("karty sa nedali prečítať".into()),
        Some(Posudok::Nic(r)) => return VysledokKanala::Nic(r),
        Some(Posudok::Pripravena(s)) => return VysledokKanala::Pripravena(s, v),
        Some(Posudok::Zapis { dtb, do_sady, .. }) => (dtb, do_sady),
    };
    if !pokracuj() {
        return VysledokKanala::Prerusene;
    }
    if !okno() {
        return VysledokKanala::CakaNaOkno(v);
    }
    let data = match stiahni(&do_sady) {
        Ok(d) => d,
        Err(e) => return chyba_stahovania(&v, e),
    };
    // film mohol začať počas sťahovania – nič sa nezapíše
    if !pokracuj() {
        return VysledokKanala::Prerusene;
    }
    let subory: Vec<(Subor, Vec<u8>)> = do_sady.into_iter().zip(data).collect();
    let mut r = None;
    if let Err(e) = karty.s_kartami(&mut |_, p2| r = Some(priprav_sadu(p2, b, &subory, &riadok, &dtb))) {
        return VysledokKanala::Chyba(e);
    }
    match r {
        Some(Ok(s)) => VysledokKanala::Pripravena(s, v),
        Some(Err(e @ Chyba::Miesto { .. })) => {
            VysledokKanala::Nic(format!("jadro {v} sa na 2. oddiel nezmestí ({e}) – nič sa nezapísalo"))
        }
        Some(Err(Chyba::Ina(e))) => VysledokKanala::Chyba(format!("jadro {v}: {e}")),
        None => VysledokKanala::Chyba("karty sa nedali pripojiť".into()),
    }
}

/// **H361 – kontrola jadra z podpísaného stavu kanála** (`stav`, `podpis`, verejný kľúč `kluc`): len X96 a C4
/// (`doska` – RPi a iné dosky: nič, ani sa nič nesťahuje), **len pri platnom podpise** stavu (balík jadra
/// `sklenik_korene::kanal::jadro_zo_stavu`), potom [`kolo_kanala`].
#[allow(clippy::too_many_arguments)]
pub fn kolo_zo_stavu(
    stav: &[u8],
    podpis: Option<&str>,
    kluc: &str,
    doska: Option<Doska>,
    arch: &str,
    klic_cas: u64,
    bezi_dtb: Option<&str>,
    karty: &mut dyn PristupKariet,
    stiahni: &mut StiahniZBaliku<'_>,
    pokracuj: &mut dyn FnMut() -> bool,
    okno: &mut dyn FnMut() -> bool,
) -> VysledokKanala {
    let Some(d) = doska else {
        return VysledokKanala::Nic("nie je X96 ani C4 – jadro sa kanálom nemení (RPi: H33)".into());
    };
    let b = match sklenik_korene::kanal::jadro_zo_stavu(stav, podpis, kluc) {
        Ok(Some(b)) => b,
        Ok(None) => return VysledokKanala::Nic("stav kanála jadro nenesie".into()),
        Err(e) => return VysledokKanala::Odmietnute(e),
    };
    kolo_kanala(&b, d, arch, klic_cas, bezi_dtb, karty, &mut |s| stiahni(&b, s), pokracuj, okno)
}

// ---------------------------------------------------------------- Linux: oddiely, sieť, reštart

#[cfg(target_os = "linux")]
pub use beh::{
    blokuje_klic, domov_bezal_pred, krok_bez_zberaca, po_odpovedi, pri_starte, siet_teraz, z_kanala,
    zdravie_posudok, zdravie_sa_posudzuje,
};

#[cfg(target_os = "linux")]
mod beh {
    use super::*;
    use crate::linux::hlas;
    use crate::sys;
    use crate::zavadzanie::KartaNaDisku;
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
    use std::time::{Duration, Instant};

    const BOD1: &str = "/run/karta-jadro1";
    const BOD2: &str = "/run/karta-jadro2";
    /// Do kedy musí skúšaná sada dostať overenú odpoveď zberača (ako R264 a H33).
    const LEHOTA_POTVRDENIA: Duration = Duration::from_secs(15 * 60);
    const ZNOVA_PO_CHYBE: Duration = Duration::from_secs(30 * 60);
    /// **H361:** bez zberača sa reštart do pripravenej sady skúša najviac raz za toľko (hlavná slučka volá často).
    const RESTART_NAJSKOR_PO: Duration = Duration::from_secs(60);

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
    /// **H361:** posudok zdravia skúšanej sady bez zberača: 0 = neposudzuje sa, 1 = posudzuje, 2 = zdravá,
    /// 3 = nezdravá.
    static ZDRAVIE: AtomicU8 = AtomicU8::new(0);
    const ZDRAVIE_POSUDZUJE: u8 = 1;
    const ZDRAVIE_ZDRAVA: u8 = 2;
    const ZDRAVIE_NEZDRAVA: u8 = 3;
    static ZDRAVIE_UDAJE: Mutex<String> = Mutex::new(String::new());
    /// **H361:** sieť práve funguje – linka a adresa IP (hlási hlavná slučka každý krok).
    static SIET: AtomicBool = AtomicBool::new(false);
    /// **H361:** pred reštartom do skúšky Domov bežal súvisle (zo `stav.txt` – posudok ho vtedy vyžaduje).
    static PRED_DOMOV: AtomicBool = AtomicBool::new(false);
    /// **H361:** posledný pokus o reštart do skúšky bez zberača.
    static POKUS_RESTARTU: Mutex<Option<Instant>> = Mutex::new(None);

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

    /// Pripojí 1. oddiel (len čítanie; keď je inde pripojený na zápis, tak na zápis – nič sa naň nezapisuje) a
    /// 2. oddiel (zápis), zavolá `f` a odpojí ich. `druhy` = false – len 1. oddiel (2. dostane prázdnu kartu).
    fn s_kartami<T>(druhy: bool, f: impl FnOnce(&KartaNaDisku, &mut KartaNaDisku) -> T) -> Result<T, String> {
        let _z = ZAMOK.lock().unwrap_or_else(|e| e.into_inner());
        let (_, p1, disk) =
            crate::posledna_sanca::zamkni(&NOSIC).clone().ok_or("zavádzací oddiel nie je známy")?;
        pripoj(&p1, BOD1, sys::MS_RDONLY).or_else(|_| pripoj(&p1, BOD1, 0))?;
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

    /// **H361:** karty krabičky pre [`kolo_kanala`].
    struct KartyKrabicky;

    impl PristupKariet for KartyKrabicky {
        fn s_kartami(&mut self, f: &mut dyn FnMut(&dyn Karta, &mut dyn Karta)) -> Result<(), String> {
            s_kartami(true, |p1, p2| f(p1, p2))
        }
    }

    /// Pri štarte (proces 1, keď je známy spúšťací disk a nastavenie karty): doska, zavádzač, stav skúšky.
    /// **H361:** aj v obraze u používateľa (bez zberača – volá sa po `aktualizacia::rezim_bez_zberaca`).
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
            // zavádzač s háčikom H262? (1. oddiel len na čítanie; pri chybe ešte 4 pokusy po 10 s); H361: vie skript
            // popis hardvéru sady (skl_fdt_*)?
            let mut pokus = 0;
            let (skript, skript_fdt) = loop {
                match s_kartami(false, |p1, _| {
                    let s = p1.citaj(SKRIPT);
                    (s.is_some(), s.as_deref().is_some_and(skript_vie_fdt))
                }) {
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
            let po = s_kartami(true, |_, k| {
                let po = po_starte(k, &cmd);
                (po, citaj_stav(k))
            });
            let bez_zberaca = crate::aktualizacia::bez_zberaca();
            match &po {
                Ok((PoStarte::NaSkuske(s, v, p), stav)) if bez_zberaca => {
                    skusaj_bez_zberaca(*s, v.clone(), *p, stav.pred_domov, stav.pred_siet);
                }
                Ok((PoStarte::NaSkuske(s, v, p), _)) => {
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
                        while NA_SKUSKE.load(Ordering::SeqCst) && !crate::aktualizacia::smie_restart_teraz() {
                            if !ohlasene {
                                ohlas("nové jadro sa do 15 min nespojilo so zberačom – reštart počká na nečinnosť");
                                ohlasene = true;
                            }
                            std::thread::sleep(Duration::from_secs(30));
                        }
                        if NA_SKUSKE.load(Ordering::SeqCst) {
                            ohlas("nové jadro sa do 15 min nespojilo so zberačom – reštart (U-Boot: ďalší pokus alebo návrat)");
                            crate::media::pred_restartom();
                            std::thread::sleep(Duration::from_secs(2));
                            let _ = sys::vypni(true);
                        }
                    });
                }
                Ok((PoStarte::Zlyhala(s, v, p), _)) => ohlas(&format!(
                    "aktualizácia jadra zlyhala – návrat (verzia {v}, sada {} nenabehla na {p} pokus(y) U-Bootu; \
                     beží jadro {} zo sady {}; verzia sa už neskúsi)",
                    s.meno(),
                    jadro_teraz(),
                    sada_z_cmdline(&cmd).meno()
                )),
                Ok((PoStarte::BezPodpory(s, v), _)) => ohlas(&format!(
                    "zavádzač U-Boot sadu {} neskúsil (počítadlo ostalo 0) – starý u-boot.ext/zavádzač bez H262? \
                     Verzia {v} zapísaná ako zlyhaná, jadro sa po sieti nemení",
                    s.meno()
                )),
                Ok((PoStarte::Inak { aktivna, bezi }, _)) => ohlas(&format!(
                    "aktívna sada {} sa nespustila (U-Boot ju nenačítal) – beží jadro zo sady {}",
                    aktivna.meno(),
                    bezi.meno()
                )),
                Ok((PoStarte::Pripravena(_), _)) => CAKA_NA_RESTART.store(true, Ordering::SeqCst),
                Ok((PoStarte::Nic(_), _)) | Err(_) => {}
            }
            // H361: aktívna sada s popisom hardvéru, ktorý tento zavádzač nevie (starší skript) → štart z 1. oddielu
            if skript
                && let Ok((PoStarte::Nic(_) | PoStarte::Inak { .. }, stav)) = &po
                && nesuladny_zavadzac(stav, doska, skript_fdt)
            {
                match s_kartami(true, |_, k| vypni_aktivnu(k)).and_then(|r| r) {
                    Ok(a) => ohlas(&format!(
                        "sada {} má popis hardvéru {}, ktorý zavádzač nevie (amlogic/jadro.scr bez H361) – sada \
                         vypnutá, od ďalšieho štartu jadro z 1. oddielu (H361, súlad s H359)",
                        a.meno(),
                        stav.dtb_sady(a, doska)
                    )),
                    Err(e) => ohlas(&format!("nesúlad popisu hardvéru so zavádzačom – sada sa nedá vypnúť: {e}")),
                }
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
                "jadro Amlogic (H262): aktualizácia jadra po sieti zapnutá ({}, sada {}{}{})",
                model.trim_end_matches('\0').trim(),
                sada_z_cmdline(&cmd).meno(),
                if bez_zberaca { ", kanál používateľa H361" } else { "" },
                match &po {
                    Err(e) => format!("; {e}"),
                    Ok(_) => String::new(),
                }
            ));
        });
    }

    /// **H361:** skúšaná sada v obraze u používateľa (bez zberača): posudok zdravia (hlavná slučka), 15 min behu,
    /// sieť (ak fungovala pred reštartom do skúšky). Nezdravá → hneď návrat; nepotvrdená → reštart, keď sa nepozerá
    /// (U-Boot: ďalší pokus alebo návrat).
    fn skusaj_bez_zberaca(sada: Sada, verzia: String, pokus: u32, pred_domov: bool, pred_siet: bool) {
        NA_SKUSKE.store(true, Ordering::SeqCst);
        PRED_DOMOV.store(pred_domov, Ordering::SeqCst);
        ZDRAVIE.store(ZDRAVIE_POSUDZUJE, Ordering::SeqCst);
        let od = Instant::now();
        ohlas(&format!(
            "beží nové jadro zo sady {} (verzia {verzia}, pokus U-Bootu {pokus} z {NAJVIAC_POKUSOV}, jadro {}) – \
             potvrdí ho posudok zdravia, 15 min behu a sieť{} (H361, bez zberača)",
            sada.meno(),
            jadro_teraz(),
            if pred_siet {
                " (pred aktualizáciou fungovala)"
            } else {
                " (pred aktualizáciou nefungovala – nevyžaduje sa)"
            }
        ));
        let _ = std::thread::Builder::new().name("jadro-amlogic-skuska".into()).spawn(move || {
            let mut caka_ohlasene = false;
            loop {
                std::thread::sleep(Duration::from_secs(30));
                if !NA_SKUSKE.load(Ordering::SeqCst) {
                    return;
                }
                let zdravie = match ZDRAVIE.load(Ordering::SeqCst) {
                    ZDRAVIE_ZDRAVA => Some(Ok(())),
                    ZDRAVIE_NEZDRAVA => Some(Err(crate::posledna_sanca::zamkni(&ZDRAVIE_UDAJE).clone())),
                    _ => None,
                };
                match potvrdenie_bez_zberaca(od.elapsed(), zdravie, pred_siet, SIET.load(Ordering::SeqCst)) {
                    Potvrdenie::Potvrd => {
                        let cmd = cmdline();
                        match s_kartami(true, |_, k| potvrd(k, &cmd)).and_then(|r| r) {
                            Ok(s) => {
                                NA_SKUSKE.store(false, Ordering::SeqCst);
                                ohlas(&format!(
                                    "sada {} potvrdená – zdravá, beží 15 min{} (H361, bez zberača); U-Boot ju \
                                     odteraz štartuje (jadro {}; {})",
                                    s.meno(),
                                    if pred_siet { ", sieť funguje" } else { "" },
                                    jadro_teraz(),
                                    crate::posledna_sanca::zamkni(&ZDRAVIE_UDAJE).clone()
                                ));
                                return;
                            }
                            Err(e) => ohlas(&format!("potvrdenie sa nedá zapísať – {e} (skúsi sa o 30 s)")),
                        }
                    }
                    Potvrdenie::Navrat(d) => {
                        navrat(&verzia, &d);
                        return;
                    }
                    Potvrdenie::Caka(d) => {
                        if od.elapsed() < LEHOTA_BEZ_ZBERACA {
                            continue;
                        }
                        if !crate::aktualizacia::smie_restart_teraz() {
                            if !caka_ohlasene {
                                ohlas(&format!(
                                    "nové jadro sa po 15 min nepotvrdilo ({d}) – reštart počká, kým sa nepozerá"
                                ));
                                caka_ohlasene = true;
                            }
                            continue;
                        }
                        ohlas(&format!(
                            "nové jadro sa po 15 min nepotvrdilo ({d}) – reštart (U-Boot: ďalší pokus alebo návrat)"
                        ));
                        crate::media::pred_restartom();
                        std::thread::sleep(Duration::from_secs(2));
                        let _ = sys::vypni(true);
                        return;
                    }
                }
            }
        });
    }

    /// **H361:** nezdravá sada bez zberača – skúška sa zruší (U-Boot ju už nespustí), reštart hneď, keď nebeží film
    /// ani hybrid a človek práve nestláča (ako návrat KLÍČA H328).
    fn navrat(verzia: &str, dovod: &str) {
        match s_kartami(true, |_, k| zrus_skusku(k)).and_then(|r| r) {
            Ok((s, _)) => ohlas(&format!(
                "nové jadro {verzia} (sada {}) nie je zdravé: {dovod} – návrat na predošlé, verzia sa už neskúsi \
                 (H361)",
                s.meno()
            )),
            Err(e) => ohlas(&format!(
                "nové jadro {verzia} nie je zdravé: {dovod} – {e}; reštart (U-Boot: ďalší pokus alebo návrat)"
            )),
        }
        NA_SKUSKE.store(false, Ordering::SeqCst);
        let od = Instant::now();
        while crate::aktualizacia::pouziva_sa() && od.elapsed() < Duration::from_secs(30 * 60) {
            std::thread::sleep(Duration::from_secs(10));
        }
        crate::media::pred_restartom();
        std::thread::sleep(Duration::from_secs(2));
        let _ = sys::vypni(true);
    }

    /// **H361:** hlavná slučka hlási, či sieť práve funguje (linka na niektorom rozhraní a adresa IP).
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // volá ju hlavná slučka s Domovom (64-bit)
    pub fn siet_teraz(ok: bool) {
        SIET.store(ok, Ordering::Relaxed);
    }

    /// **H361:** hlavná slučka má posudzovať zdravie skúšanej sady (bez zberača, ešte nerozhodnuté).
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // volá ju hlavná slučka s Domovom (64-bit)
    pub fn zdravie_sa_posudzuje() -> bool {
        ZDRAVIE.load(Ordering::SeqCst) == ZDRAVIE_POSUDZUJE && NA_SKUSKE.load(Ordering::SeqCst)
    }

    /// **H361:** pred reštartom do skúšky Domov bežal súvisle – posudok ho vyžaduje.
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // volá ju hlavná slučka s Domovom (64-bit)
    pub fn domov_bezal_pred() -> bool {
        PRED_DOMOV.load(Ordering::SeqCst)
    }

    /// **H361:** výsledok posudku zdravia skúšanej sady (hlavná slučka, `crate::zdravie_verzie`).
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // volá ju hlavná slučka s Domovom (64-bit)
    pub fn zdravie_posudok(p: crate::zdravie_verzie::Posudok) {
        if ZDRAVIE.load(Ordering::SeqCst) != ZDRAVIE_POSUDZUJE {
            return;
        }
        let (stav, udaje) = match p {
            crate::zdravie_verzie::Posudok::Zdrava(u) => (ZDRAVIE_ZDRAVA, u),
            crate::zdravie_verzie::Posudok::Nezdrava(d) => (ZDRAVIE_NEZDRAVA, d),
        };
        hlas(&format!(
            "jadro Amlogic (H361): posudok zdravia nového jadra – {} ({udaje})",
            if stav == ZDRAVIE_ZDRAVA { "zdravé" } else { "NEZDRAVÉ" }
        ));
        *crate::posledna_sanca::zamkni(&ZDRAVIE_UDAJE) = udaje;
        ZDRAVIE.store(stav, Ordering::SeqCst);
    }

    /// **H361:** jadro je na skúške alebo čaká na reštart do nej – nová verzia KLÍČA z kanála počká (nikdy dve skúšky
    /// naraz).
    pub fn blokuje_klic() -> bool {
        NA_SKUSKE.load(Ordering::SeqCst) || CAKA_NA_RESTART.load(Ordering::SeqCst)
    }

    /// **H361:** hlavná slučka (obraz u používateľa, každý krok): pripravená sada čaká na reštart – keď sa nepozerá,
    /// reštart do skúšky (najviac raz za minútu).
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // volá ju hlavná slučka s Domovom (64-bit)
    pub fn krok_bez_zberaca() {
        if !ZAPNUTE.load(Ordering::SeqCst)
            || !CAKA_NA_RESTART.load(Ordering::SeqCst)
            || NA_SKUSKE.load(Ordering::SeqCst)
            || !crate::aktualizacia::smie_restart_teraz()
        {
            return;
        }
        {
            let mut p = crate::posledna_sanca::zamkni(&POKUS_RESTARTU);
            if p.is_some_and(|t| t.elapsed() < RESTART_NAJSKOR_PO) {
                return;
            }
            *p = Some(Instant::now());
        }
        restartuj_do_skusky();
    }

    /// **H361 – jadro z kanála používateľa** (vlákno kanála, po kontrole KLÍČA): stav a podpis z toho istého kola,
    /// súbory zo `zdroj` (GitHub). `None` – netýka sa (nie X96/C4, H262 vypnuté – zavádzač bez háčika, nie obraz
    /// u používateľa). `pokracuj` – mimo filmu a tepla; `okno` – okno zápisu H356.
    pub fn z_kanala(
        zdroj: &mut dyn crate::aktualizacia_pouzivatel::Zdroj,
        stav: &[u8],
        podpis: Option<&str>,
        pokracuj: &dyn Fn() -> bool,
        okno: &dyn Fn() -> bool,
    ) -> Option<VysledokKanala> {
        let doska = crate::posledna_sanca::zamkni(&NOSIC).as_ref().map(|x| x.0);
        if doska.is_none() || !ZAPNUTE.load(Ordering::SeqCst) || !crate::aktualizacia::bez_zberaca() {
            return None;
        }
        // nikdy dve skúšky naraz – skúsi sa o hodinu (ako po chybe)
        if crate::aktualizacia::na_skuske_nepotvrdena() {
            return Some(VysledokKanala::Chyba("KLÍČ je na skúške – jadro počká na jeho potvrdenie".into()));
        }
        if NA_SKUSKE.load(Ordering::SeqCst) {
            return Some(VysledokKanala::Chyba("nové jadro je práve na skúške".into()));
        }
        let model = std::fs::read_to_string("/proc/device-tree/model").unwrap_or_default();
        let bezi_dtb = doska.and_then(|d| dtb_z_modelu(&model, d));
        let mut ziskaj = |m: &str, n: usize| match zdroj.ziskaj(m, n) {
            Ok(Some(d)) => Ok(d),
            Ok(None) => Err(format!("{m}: vo vydaní chýba (404)")),
            Err(e) => Err(format!("{m}: {e}")),
        };
        let r = kolo_zo_stavu(
            stav,
            podpis,
            sklenik_korene::kanal::VEREJNY_KLUC,
            doska,
            crate::aktualizacia::arch(),
            crate::aktualizacia::cas(),
            bezi_dtb.as_deref(),
            &mut KartyKrabicky,
            &mut |b, s| sklenik_korene::kanal::stiahni_vybrane(b, s, &mut ziskaj, &mut || pokracuj()),
            &mut || pokracuj(),
            &mut || okno(),
        );
        if let VysledokKanala::Pripravena(..) = &r {
            CAKA_NA_RESTART.store(true, Ordering::SeqCst);
            let (domov, siet) = (crate::aktualizacia::domov_stabilny_teraz(), SIET.load(Ordering::Relaxed));
            if let Err(e) = s_kartami(true, |_, k| zapis_pred(k, domov, siet)).and_then(|r| r) {
                hlas(&format!("jadro Amlogic (H361): stav pred skúškou sa nedá zapísať ({e})"));
            }
        }
        Some(r)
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

    /// Kontrola verzie `v` (zberač): `Ok(Some(hlásenie))` – nič netreba (prázdne = nehlásiť), `Ok(None)` – sada
    /// pripravená. **H361:** posudok spoločný s kanálom ([`posud`] – súlad s H359, nikdy staršie).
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
        let model = std::fs::read_to_string("/proc/device-tree/model").unwrap_or_default();
        let bezi_dtb = dtb_z_modelu(&model, doska);
        let (stav, p) = s_kartami(true, |p1, p2| {
            let p = posud(p1, p2, &b, doska, &riadok, crate::aktualizacia::cas(), bezi_dtb.as_deref());
            (citaj_stav(p2), p)
        })?;
        let (dtb, do_sady, rozdiely) = match p {
            Posudok::Nic(r) => return Ok(Some(format!("{r} (jadro {})", jadro_teraz()))),
            Posudok::Pripravena(_) => return Ok(None),
            Posudok::Zapis { dtb, do_sady, rozdiely } => (dtb, do_sady, rozdiely),
        };
        hlas(&format!(
            "jadro Amlogic (H262): verzia {v} sa líši od sady {} ({}) – sťahujem {} súborov",
            stav.aktivna.meno(),
            rozdiely.join(", "),
            do_sady.len()
        ));
        let t = Instant::now();
        let data = balik::stiahni_subory(&mut ziadaj, &zaklad, &b, &do_sady, &mut |_, _| {})?;
        let subory: Vec<(Subor, Vec<u8>)> = do_sady.iter().cloned().zip(data).collect();
        let bajtov: u64 = subory.iter().map(|(s, _)| s.velkost).sum();
        match s_kartami(true, |_, k| priprav_sadu(k, &b, &subory, &riadok, &dtb))? {
            Ok(s) => {
                ohlas(&format!(
                    "verzia {v} zapísaná a overená do sady {} na 2. oddiele ({:.1} MB, {:.0} s, popis {dtb}) – \
                     reštart, keď bude krabička nečinná (U-Boot: počítadlo štartov, strážny časovač)",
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

    /// Reštart do skúšky (U-Boot spustí skúšanú sadu), keď je krabička nečinná (H44 – ako H33 a R264). **H361:** bez
    /// zberača len keď sa nepozerá (`aktualizacia::smie_restart_teraz`); do `stav.txt` ide, či Domov bežal a sieť
    /// fungovala (základ potvrdenia bez zberača).
    fn restartuj_do_skusky() {
        if !crate::aktualizacia::vyhrad_restart() {
            return;
        }
        let _ = std::thread::Builder::new().name("jadro-amlogic-restart".into()).spawn(|| {
            std::thread::sleep(Duration::from_secs(3));
            if !crate::aktualizacia::smie_restart_teraz() {
                odloz_restart(false);
                return;
            }
            let (domov, siet) = (crate::aktualizacia::domov_stabilny_teraz(), SIET.load(Ordering::Relaxed));
            match s_kartami(true, |_, k| pred_restartom(k, domov, siet)).and_then(|r| r) {
                Ok(n) => {
                    let od = Instant::now();
                    std::thread::sleep(Duration::from_secs(1));
                    while !crate::zber::rad_prazdny() && od.elapsed() < Duration::from_secs(10) {
                        std::thread::sleep(Duration::from_millis(250));
                    }
                    if !crate::aktualizacia::smie_restart_teraz() {
                        odloz_restart(true);
                        return;
                    }
                    ohlas(&format!(
                        "reštart do nového jadra ({n}. reštart; Domov {}, sieť {}) – U-Boot ho skúsi najviac \
                         {NAJVIAC_POKUSOV}-krát so strážnym časovačom, potom spustí predošlé",
                        if domov { "beží" } else { "nebeží" },
                        if siet { "funguje" } else { "nefunguje" }
                    ));
                    crate::media::pred_restartom();
                    std::thread::sleep(Duration::from_secs(1));
                    let _ = sys::vypni(true);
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
    /// Popis hardvéru X96 gbit (`${fdtfile}` nášho U-Bootu) a 100 Mb/s (H359).
    const GBIT: &str = "dtb/amlogic/meson-sm1-x96-air-gbit.dtb";
    const STO: &str = "dtb/amlogic/meson-sm1-x96-air.dtb";
    const FDTFILE: &str = "amlogic/meson-sm1-x96-air-gbit.dtb";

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
        start_s(k, zasekne, true).map(|(c, _)| c)
    }

    /// [`start`] so skriptom H361 (`skript_h361`) alebo starším; vráti aj načítaný popis hardvéru sady.
    fn start_s(k: &mut Falosna, zasekne: bool, skript_h361: bool) -> Option<(String, Option<String>)> {
        let v =
            uboot(k.citaj(STAV).as_deref(), k.citaj(POKUS).as_deref(), FDTFILE, skript_h361, &|s, dtb| {
                s.priecinok().is_some_and(|p| k.je(&format!("{p}/{JADRO}")) && k.je(&format!("{p}/{dtb}")))
            });
        if let Some(n) = v.pokus {
            k.s.insert(POKUS.into(), pokus_do_textu(n));
        }
        if v.strazca && zasekne {
            return None;
        }
        let cmd = match v.sada {
            Sada::Koren => APPEND.to_string(),
            s => format!(
                "{APPEND} {ZNACKA}{}{}",
                s.znak(),
                if v.strazca { " watchdog.open_timeout=180" } else { "" }
            ),
        };
        Some((cmd, v.dtb))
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
            // H361: popis hardvéru sady, časy zostavenia, stav pred skúškou
            fdt_a: String::new(),
            fdt_b: "amlogic/meson-sm1-x96-air.dtb".into(),
            cas: 1000,
            cas_skusanej: 2000,
            pred_domov: true,
            pred_siet: false,
        };
        let t = s.do_textu();
        assert_eq!(Stav::z_textu(&t), s);
        assert!(t.contains("\nskl_fdt_a=\nskl_fdt_b=amlogic/meson-sm1-x96-air.dtb\n"));
        // H361: nebezpečný popis hardvéru sa do U-Bootu nedostane (KLÍČ ho pri čítaní zahodí)
        assert_eq!(Stav::z_textu("skl_fdt_a=../../x.dtb\n").fdt_a, "");
        assert_eq!(Stav::z_textu("skl_fdt_a=amlogic/x y.dtb\n").fdt_a, "");
        // čas aktívnej sady pri 1. oddiele a skúšanej bez skúšky sa nepamätá
        let k = Stav::z_textu("cas=5\ncas_skusanej=6\n");
        assert_eq!((k.cas, k.cas_skusanej), (0, 0));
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
        let p = porovnaj(&p1, &p2, &b, Doska::X96, &stav, APPEND, GBIT);
        assert!(p.rozdiely.is_empty(), "čerstvá karta = balík tej istej verzie: {:?}", p.rozdiely);
        assert_eq!(p.do_sady.len(), 3, "jadro a 2 popisy hardvéru");
        let (b2, _) = balik_v("def5678", b"IMAGE-2", APPEND);
        assert_eq!(
            porovnaj(&p1, &p2, &b2, Doska::X96, &stav, APPEND, GBIT).rozdiely,
            vec![JADRO.to_string()]
        );
        let iny = format!("{APPEND} nieco=1");
        let r = porovnaj(&p1, &p2, &b, Doska::X96, &stav, &iny, GBIT).rozdiely;
        assert_eq!(r, vec!["extlinux/x96.conf (APPEND)".to_string()]);
        // aktívna sada A na 2. oddiele
        let mut p2 = Falosna::default();
        p2.s.insert(format!("jadro/a/{JADRO}"), b"IMAGE-2".to_vec());
        p2.s.insert("jadro/a/dtb/amlogic/meson-sm1-x96-air-gbit.dtb".into(), b"X96-1".to_vec());
        let stav = Stav { aktivna: Sada::A, riadok_a: APPEND.into(), ..Stav::default() };
        assert!(porovnaj(&p1, &p2, &b2, Doska::X96, &stav, APPEND, GBIT).rozdiely.is_empty());
        assert_eq!(porovnaj(&p1, &p2, &b, Doska::X96, &stav, APPEND, GBIT).rozdiely, vec![JADRO.to_string()]);
    }

    #[test]
    fn h262_skuska_potvrdena_a_dalsia_verzia_do_druhej_sady() {
        let p1 = prvy_v1();
        let mut k = Falosna::default();
        let (b, subory) = balik_v("def5678", b"IMAGE-2", APPEND);
        assert_eq!(priprav_sadu(&mut k, &b, &subory, APPEND, GBIT), Ok(Sada::A));
        assert_eq!(k.citaj(&format!("jadro/a/{JADRO}")).as_deref(), Some(&b"IMAGE-2"[..]));
        assert_eq!(k.citaj(POKUS), Some(pokus_do_textu(0)));
        assert!(over_sadu(&k, Sada::A).is_ok());
        // KLÍČ ešte nereštartoval: pripravená
        assert_eq!(po_starte(&mut k.clone(), APPEND), PoStarte::Pripravena(Sada::A));
        assert_eq!(pred_restartom(&mut k, true, true), Ok(1));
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
        assert!(porovnaj(&p1, &k, &b, Doska::X96, &s, APPEND, GBIT).rozdiely.is_empty());
        // ďalšia verzia → sada B; A ostáva celá
        let (b3, subory3) = balik_v("aaa0003", b"IMAGE-3", APPEND);
        assert_eq!(priprav_sadu(&mut k, &b3, &subory3, APPEND, GBIT), Ok(Sada::B));
        assert!(over_sadu(&k, Sada::A).is_ok() && over_sadu(&k, Sada::B).is_ok());
        pred_restartom(&mut k, true, true).unwrap();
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
        priprav_sadu(&mut k, &b, &subory, APPEND, GBIT).unwrap();
        pred_restartom(&mut k, true, true).unwrap();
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
        priprav_sadu(&mut k, &b, &subory, APPEND, GBIT).unwrap();
        pred_restartom(&mut k, true, true).unwrap();
        let cmd = start(&mut k, false).unwrap();
        potvrd(&mut k, &cmd).unwrap();
        let (b3, subory3) = balik_v("aaa0003", b"IMAGE-3", APPEND);
        priprav_sadu(&mut k, &b3, &subory3, APPEND, GBIT).unwrap();
        pred_restartom(&mut k, true, true).unwrap();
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
        priprav_sadu(&mut k, &b, &subory, APPEND, GBIT).unwrap();
        pred_restartom(&mut k, true, true).unwrap();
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
        assert!(matches!(priprav_sadu(&mut k, &b, &subory, APPEND, GBIT), Err(Chyba::Ina(_))));
        assert!(!k.s.keys().any(|c| c.starts_with("jadro/a/")));
        assert_eq!(citaj_stav(&k).skusana, None);
        assert_eq!(start(&mut k, false).as_deref(), Some(APPEND), "U-Boot nič neskúša");
        // málo miesta
        let mut k = Falosna { volne: Some(10 << 20), ..Falosna::default() };
        assert!(matches!(priprav_sadu(&mut k, &b, &subory, APPEND, GBIT), Err(Chyba::Miesto { .. })));
        // zlý riadok jadra
        assert!(priprav_sadu(&mut Falosna::default(), &b, &subory, "a\\b", GBIT).is_err());
        // stav poškodený / zmazaný (výpadok počas premenovania) → U-Boot štartuje 1. oddiel
        let mut k = Falosna::default();
        priprav_sadu(&mut k, &b, &subory, APPEND, GBIT).unwrap();
        k.s.remove(STAV);
        assert_eq!(start(&mut k, false).as_deref(), Some(APPEND));
        k.s.insert(STAV.into(), b"\xff\xfe nezmysel".to_vec());
        assert_eq!(start(&mut k, false).as_deref(), Some(APPEND));
        // počítadlo chýba → U-Boot neskúša; KLÍČ pred reštartom odmietne
        let mut k = Falosna::default();
        priprav_sadu(&mut k, &b, &subory, APPEND, GBIT).unwrap();
        k.s.remove(POKUS);
        assert_eq!(start(&mut k, false).as_deref(), Some(APPEND));
        assert!(pred_restartom(&mut k, true, true).is_err());
        // jadro sady chýba (U-Boot ho nenačíta) → aktívna sada / 1. oddiel, počítadlo sa zvýši
        let mut k = Falosna::default();
        priprav_sadu(&mut k, &b, &subory, APPEND, GBIT).unwrap();
        k.s.remove(&format!("jadro/a/{JADRO}"));
        let cmd = start(&mut k, false).unwrap();
        assert_eq!(sada_z_cmdline(&cmd), Sada::Koren);
        assert_eq!(po_starte(&mut k, &cmd), PoStarte::Zlyhala(Sada::A, "def5678".into(), 1));
    }

    #[test]
    fn h262_odlozeny_restart_a_aktivna_sada_sa_nenacitala() {
        let mut k = Falosna::default();
        let (b, subory) = balik_v("def5678", b"IMAGE-2", APPEND);
        priprav_sadu(&mut k, &b, &subory, APPEND, GBIT).unwrap();
        assert_eq!(pred_restartom(&mut k, true, true), Ok(1));
        zrus_restart(&mut k).unwrap();
        assert_eq!(po_starte(&mut k.clone(), APPEND), PoStarte::Pripravena(Sada::A));
        // potvrdená sada A, potom jej jadro zmizne → U-Boot štartuje 1. oddiel, KLÍČ to ohlási
        pred_restartom(&mut k, true, true).unwrap();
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
            "env import -t ${scriptaddr} ${filesize} skl_aktivne skl_skusane skl_args_a skl_args_b skl_fdt_a skl_fdt_b",
            "env import -t ${scriptaddr} ${filesize} skl_pokus",
            "jadro/${skl_s}/amlogic/Image",
            // H361: popis hardvéru sady (súlad s H359), inak ${fdtfile} zostavy
            "jadro/${skl_s}/dtb/${skl_fdt}",
            "setenv skl_fdt ${fdtfile};",
            "if test -n \"${skl_fdt_a}\"; then setenv skl_fdt \"${skl_fdt_a}\"; fi;",
            "if test -n \"${skl_fdt_b}\"; then setenv skl_fdt \"${skl_fdt_b}\"; fi;",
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
        // H361: KLÍČ pozná skript so skl_fdt_* podľa značky, ktorá v staršom skripte nie je
        assert!(skript_vie_fdt(t.as_bytes()));
        assert!(!skript_vie_fdt(t.replace("skl_fdt_a", "skl_xxx_a").as_bytes()));
        assert!(
            !t.contains("${fdtfile}; then") && !t.contains("dtb/${fdtfile}"),
            "sada nikdy priamo z ${{fdtfile}}"
        );
        assert_eq!(JADRO, "amlogic/Image");
        assert!(SKRIPT.ends_with("jadro.scr"));
        // háčik v oboch zavádzačoch a vypnutý AUTOSTART (CI ho vynúti)
        let x96 = include_str!("../../boot/amlogic/x96-uboot.config");
        assert!(x96.contains("fatload usb ${d}:1 ${pxefile_addr_r} amlogic/jadro.scr"));
        assert!(x96.contains("CONFIG_FAT_WRITE=y") && x96.contains("# CONFIG_WATCHDOG_AUTOSTART is not set"));
        let c4 = include_str!("../../boot/amlogic/c4-uboot.config");
        assert!(c4.contains("CONFIG_WDT_MESON_GXBB=y") && c4.contains("CONFIG_FAT_WRITE=y"));
    }
    // ------------------------------------------------------------ H361: kanál používateľa, súlad s H359

    use sklenik_korene::kanal;
    use std::collections::HashMap;

    /// Nastavenie X96 s pevným popisom 100 Mb/s (H355/H359 – `x96-100m.conf`).
    fn x96_100m_conf(append: &str) -> String {
        format!(
            "# SKLENIK\nTIMEOUT 1\nDEFAULT sklenik\n\nLABEL sklenik\n  LINUX /amlogic/Image\n  INITRD \
             /initramfs8.cpio.gz\n  FDT /{STO}\n  APPEND {append}\n"
        )
    }

    /// 1. oddiel: skript H361 (so `skl_fdt_*`) alebo starší, `x96.conf` gbit alebo 100 Mb/s.
    fn prvy(skript_h361: bool, sto: bool) -> Falosna {
        let mut k = prvy_v1();
        k.s.insert(STO.into(), b"STO-1".to_vec());
        if skript_h361 {
            k.s.insert(SKRIPT.into(), include_bytes!("../../boot/amlogic/jadro.cmd").to_vec());
        }
        if sto {
            k.s.insert("extlinux/x96.conf".into(), x96_100m_conf(APPEND).into_bytes());
        }
        k
    }

    /// Súbory balíka jadra pre kanál (jadro, popisy hardvéru X96 gbit a 100 Mb/s a C4, extlinux).
    fn subory_kanala(image: &[u8]) -> Vec<(&'static str, Vec<u8>)> {
        vec![
            (JADRO, image.to_vec()),
            (GBIT, b"X96-1".to_vec()),
            (STO, b"STO-1".to_vec()),
            ("dtb/amlogic/meson-sm1-odroid-c4.dtb", b"C4-1".to_vec()),
            ("extlinux/x96.conf", x96_conf(APPEND).into_bytes()),
            ("extlinux/extlinux.conf", x96_conf(APPEND).into_bytes()),
        ]
    }

    /// Balík jadra pre kanál a súbory vydania (meno súboru vydania → obsah).
    fn jadro_kanal(verzia: &str, cas: u64, image: &[u8]) -> (Balik, HashMap<String, Vec<u8>>) {
        let subory = subory_kanala(image);
        let (mut b, _) = balik_z(verzia, &subory);
        b.cas = cas;
        let v = subory.into_iter().map(|(c, d)| (kanal::subor_vydania(&b.druh, &b.arch, c), d)).collect();
        (b, v)
    }

    /// Podpísaný stav kanála s KLÍČOM tej istej verzie a s jadrom `bj`.
    fn podpisany_stav(tajny: &[u8; 32], bj: &Balik) -> (String, String) {
        let klic = Balik { druh: "klic".into(), ..bj.clone() };
        let stav = kanal::stav_s_jadrom(&kanal::stav_z_popisu(&klic), Some(bj));
        let podpis = kanal::podpis(tajny, stav.as_bytes()).unwrap();
        (stav, podpis)
    }

    /// Falošné karty (1. a 2. oddiel) pre [`kolo_kanala`]; ráta pripojenia.
    struct KartyF {
        p1: Falosna,
        p2: Falosna,
        pripojeni: usize,
    }

    impl KartyF {
        fn nove(p1: Falosna) -> KartyF {
            KartyF { p1, p2: Falosna::default(), pripojeni: 0 }
        }
    }

    impl PristupKariet for KartyF {
        fn s_kartami(&mut self, f: &mut dyn FnMut(&dyn Karta, &mut dyn Karta)) -> Result<(), String> {
            self.pripojeni += 1;
            f(&self.p1, &mut self.p2);
            Ok(())
        }
    }

    /// Súbory vydania z mapy `v` (ráta stiahnuté do `n`); `film` – sťahovanie sa preruší.
    fn zo_suborov<'a>(
        v: &'a HashMap<String, Vec<u8>>,
        n: &'a mut Vec<String>,
        film: bool,
    ) -> impl FnMut(&Balik, &[Subor]) -> Result<Vec<Vec<u8>>, String> + 'a {
        move |b, s| {
            kanal::stiahni_vybrane(
                b,
                s,
                &mut |m, _| {
                    n.push(m.to_string());
                    v.get(m).cloned().ok_or(format!("{m}: vo vydaní chýba (404)"))
                },
                &mut || !film,
            )
        }
    }

    /// Jedna kontrola z podpísaného stavu na X96 (bežiaci KLÍČ má čas `klic_cas`, model hovorí `bezi`).
    #[allow(clippy::too_many_arguments)]
    fn kolo_x96(
        stav: &[u8],
        podpis: Option<&str>,
        kluc: &str,
        klic_cas: u64,
        bezi: Option<&str>,
        karty: &mut dyn PristupKariet,
        stiahni: &mut StiahniZBaliku<'_>,
        okno: bool,
        film: bool,
    ) -> VysledokKanala {
        kolo_zo_stavu(
            stav,
            podpis,
            kluc,
            Some(Doska::X96),
            "aarch64",
            klic_cas,
            bezi,
            karty,
            stiahni,
            &mut || !film,
            &mut || okno,
        )
    }

    /// **H361 – rozhodovanie** ([`posud`], [`novsie`]): novšie jadro → zápis; zlyhané, staršie (ako aktívna sada,
    /// skúšaná sada aj bežiaci KLÍČ), bez času, zhodné, nejasné nastavenie, bez extlinux → nič; pripravená → reštart.
    #[test]
    fn h361_rozhodovanie() {
        let p1 = prvy(false, false);
        let p2 = Falosna::default();
        let (b, _) = jadro_kanal("bbb2222", 2000, b"IMAGE-2");
        let posud_s = |p1: &Falosna, p2: &Falosna, b: &Balik, klic: u64| {
            posud(p1, p2, b, Doska::X96, APPEND, klic, None)
        };
        // novšie jadro (gbit – starší skript stačí) → zápis
        match posud_s(&p1, &p2, &b, 2000) {
            Posudok::Zapis { dtb, do_sady, rozdiely } => {
                assert_eq!(dtb, GBIT);
                assert_eq!(do_sady.len(), 4, "jadro a 3 popisy hardvéru");
                assert_eq!(rozdiely, vec![JADRO.to_string()]);
            }
            p => panic!("{p:?}"),
        }
        // rovnaké ako 1. oddiel → nič
        let (b1, _) = jadro_kanal("aaa1111", 1000, b"IMAGE-1");
        assert!(matches!(posud_s(&p1, &p2, &b1, 0), Posudok::Nic(r) if r.contains("zhodná")));
        // nikdy staršie: bez času, staršie ako bežiaci KLÍČ
        let (b0, _) = jadro_kanal("bbb2222", 0, b"IMAGE-2");
        assert!(matches!(posud_s(&p1, &p2, &b0, 0), Posudok::Nic(r) if r.contains("čas")));
        assert!(
            matches!(posud_s(&p1, &p2, &b, 2001), Posudok::Nic(r) if r.contains("staršie ako bežiaci KLÍČ"))
        );
        // staršie ako aktívna sada (A, čas 3000)
        let mut p2a = Falosna::default();
        let stav = Stav {
            aktivna: Sada::A,
            verzia: Some("ccc3333".into()),
            riadok_a: APPEND.into(),
            cas: 3000,
            ..Stav::default()
        };
        p2a.s.insert(STAV.into(), stav.do_textu().into_bytes());
        p2a.s.insert(format!("jadro/a/{JADRO}"), b"IMAGE-3".to_vec());
        p2a.s.insert(format!("jadro/a/{GBIT}"), b"X96-1".to_vec());
        assert!(matches!(posud_s(&p1, &p2a, &b, 0), Posudok::Nic(r) if r.contains("nie je novšie")));
        // iná verzia s tým istým časom ako aktívna sada – nie
        let (b3x, _) = jadro_kanal("ddd4444", 3000, b"IMAGE-X");
        assert!(matches!(posud_s(&p1, &p2a, &b3x, 0), Posudok::Nic(_)));
        // skúšaná sada je novšia
        let mut st = stav.clone();
        st.skusana = Some((Sada::B, "eee5555".into()));
        st.cas_skusanej = 5000;
        st.riadok_b = APPEND.into();
        let mut p2s = p2a.clone();
        p2s.s.insert(STAV.into(), st.do_textu().into_bytes());
        let (b4, _) = jadro_kanal("fff6666", 4000, b"IMAGE-4");
        assert!(matches!(posud_s(&p1, &p2s, &b4, 0), Posudok::Nic(r) if r.contains("skúšaná sada")));
        // zlyhaná verzia, vzdať
        let mut p2z = Falosna::default();
        let z = Stav { zlyhane: vec!["bbb2222".into()], ..Stav::default() };
        p2z.s.insert(STAV.into(), z.do_textu().into_bytes());
        assert!(matches!(posud_s(&p1, &p2z, &b, 0), Posudok::Nic(r) if r.contains("zlyhala")));
        let z = Stav { zlyhane: vec!["a1".into(), "a2".into(), "a3".into()], ..Stav::default() };
        p2z.s.insert(STAV.into(), z.do_textu().into_bytes());
        assert!(matches!(posud_s(&p1, &p2z, &b, 0), Posudok::Nic(r) if r.contains("neskúša")));
        // nejasné nastavenie (FDT aj FDTDIR), nastavenie chýba → nič
        let mut p1x = p1.clone();
        let nejasne = x96_conf(APPEND).replace("FDTDIR /dtb", &format!("FDTDIR /dtb\n  FDT /{STO}"));
        p1x.s.insert("extlinux/x96.conf".into(), nejasne.into_bytes());
        assert!(matches!(posud_s(&p1x, &p2, &b, 0), Posudok::Nic(r) if r.contains("nie je jasný")));
        p1x.s.remove("extlinux/x96.conf");
        assert!(matches!(posud_s(&p1x, &p2, &b, 0), Posudok::Nic(_)));
        // balík bez nastavenia extlinux, zlý riadok jadra
        let mut bez = b.clone();
        bez.subory.retain(|s| s.cesta != "extlinux/x96.conf");
        assert!(matches!(posud_s(&p1, &p2, &bez, 0), Posudok::Nic(_)));
        assert!(matches!(posud(&p1, &p2, &b, Doska::X96, "a\\b", 0, None), Posudok::Nic(_)));
        // pripravená sada tej istej verzie → len reštart (nič sa nesťahuje)
        let mut k = Falosna::default();
        let (bv, subory) = balik_v("bbb2222", b"IMAGE-2", APPEND);
        let bv = Balik { cas: 2000, ..bv };
        priprav_sadu(&mut k, &bv, &subory, APPEND, GBIT).unwrap();
        assert_eq!(posud_s(&p1, &k, &b, 0), Posudok::Pripravena(Sada::A));
        // H359 práve prepína: beží 100 Mb/s, 1. oddiel má gbit → počká
        let r = posud(&p1, &p2, &b, Doska::X96, APPEND, 0, Some(STO));
        assert!(matches!(r, Posudok::Nic(t) if t.contains("prepína")));
        // „nikdy staršie“ priamo
        assert!(novsie(&b, &Stav::default(), 2000).is_ok());
        assert!(novsie(&b, &Stav::default(), 1999).is_ok());
        assert!(
            novsie(&b, &Stav { cas: 2000, verzia: Some("bbb2222".into()), ..Stav::default() }, 0).is_ok()
        );
    }

    /// **H361 – súlad s H359:** sada dostane ten istý popis hardvéru ako `x96.conf` (gbit alebo 100 Mb/s); U-Boot so
    /// skriptom H361 ho načíta zo `skl_fdt_*`; starší skript vie len gbit → s 100 Mb/s sa jadro nemení; zmena popisu
    /// pri aktívnej sade = nová sada; nesúladný zavádzač → aktívna sada vypnutá.
    #[test]
    fn h361_h359_sulad() {
        // nastavenia v repozitári
        let x96 = include_str!("../../boot/extlinux/x96.conf");
        let sto = include_str!("../../boot/extlinux/x96-100m.conf");
        let c4 = include_str!("../../boot/extlinux/extlinux.conf");
        assert_eq!(dtb_z_nastavenia(x96, Doska::X96).as_deref(), Ok(GBIT));
        assert_eq!(dtb_z_nastavenia(sto, Doska::X96).as_deref(), Ok(STO));
        assert_eq!(dtb_z_nastavenia(sto, Doska::X96).unwrap(), crate::siet_popis_x96::DTB_100M);
        assert_eq!(dtb_z_nastavenia(c4, Doska::C4).as_deref(), Ok("dtb/amlogic/meson-sm1-odroid-c4.dtb"));
        assert!(dtb_z_nastavenia("LABEL x\n  FDT /dtb/iny/x.dtb\n", Doska::X96).is_err());
        assert!(dtb_z_nastavenia("LABEL x\n  LINUX /a\n", Doska::X96).is_err());
        assert_eq!(fdt_z_dtb(STO), Some("amlogic/meson-sm1-x96-air.dtb"));
        assert_eq!(fdt_z_dtb("dtb/amlogic/../x.dtb"), None);
        assert_eq!(dtb_z_modelu("Amediatech X96 Max Plus\0", Doska::X96).as_deref(), Some(GBIT));
        let m100 = "Amediatech X96 Max Plus (Ethernet 100 Mb/s)\0";
        assert_eq!(dtb_z_modelu(m100, Doska::X96).as_deref(), Some(STO));
        // 100 Mb/s a starší skript → nič (sada by štartovala s gbit – bez siete)
        let (b, _) = jadro_kanal("bbb2222", 2000, b"IMAGE-2");
        let p2 = Falosna::default();
        let r = posud(&prvy(false, true), &p2, &b, Doska::X96, APPEND, 0, Some(STO));
        assert!(matches!(&r, Posudok::Nic(t) if t.contains("starší ako H361")), "{r:?}");
        assert!(over_volbu_siete(Doska::X96, GBIT, false).is_ok());
        // 100 Mb/s a skript H361 → sada so skl_fdt 100 Mb/s
        let p1 = prvy(true, true);
        let Posudok::Zapis { dtb, .. } = posud(&p1, &p2, &b, Doska::X96, APPEND, 0, Some(STO)) else {
            panic!("zápis")
        };
        assert_eq!(dtb, STO);
        let mut k = Falosna::default();
        let (bv, mut subory) = balik_v("bbb2222", b"IMAGE-2", APPEND);
        let s = Subor { cesta: STO.into(), velkost: 5, odtlacok: balik::odtlacok(b"STO-2") };
        subory.push((s, b"STO-2".to_vec()));
        assert_eq!(
            priprav_sadu(&mut k, &Balik { cas: 2000, ..bv.clone() }, &subory, APPEND, STO),
            Ok(Sada::A)
        );
        let st = citaj_stav(&k);
        assert_eq!((st.fdt_a.as_str(), st.cas_skusanej), ("amlogic/meson-sm1-x96-air.dtb", 2000));
        let text = String::from_utf8(k.citaj(STAV).unwrap()).unwrap();
        assert!(text.contains("\nskl_fdt_a=amlogic/meson-sm1-x96-air.dtb\n"), "{text}");
        // U-Boot so skriptom H361 načíta 100 Mb/s; starší skript by vzal gbit (preto sa vtedy nič nezapisuje)
        pred_restartom(&mut k, true, true).unwrap();
        let mut stary = k.clone();
        let (cmd, dtb) = start_s(&mut k, false, true).unwrap();
        assert_eq!((sada_z_cmdline(&cmd), dtb.as_deref()), (Sada::A, Some(STO)));
        assert_eq!(start_s(&mut stary, false, false).unwrap().1.as_deref(), Some(GBIT));
        // potvrdená sada A so 100 Mb/s; ďalší štart opäť 100 Mb/s (aktívna)
        potvrd(&mut k, &cmd).unwrap();
        assert_eq!(start_s(&mut k, false, true).unwrap().1.as_deref(), Some(STO));
        // popis hardvéru v balíku chýba → nič; priprav_sadu bez neho → chyba
        let mut bez = b.clone();
        bez.subory.retain(|s| s.cesta != STO);
        let r = posud(&p1, &p2, &bez, Doska::X96, APPEND, 0, None);
        assert!(matches!(r, Posudok::Nic(t) if t.contains("H359")));
        let (bv2, subory2) = balik_v("ccc3333", b"IMAGE-3", APPEND);
        assert!(priprav_sadu(&mut Falosna::default(), &bv2, &subory2, APPEND, STO).is_err());
        // aktívna sada A s gbit, x96.conf medzitým 100 Mb/s (skript H361) → tá istá verzia, nová sada so 100 Mb/s
        let mut k = Falosna::default();
        let (bg, sg) = balik_v("bbb2222", b"IMAGE-2", APPEND);
        let bg = Balik { cas: 2000, ..bg };
        priprav_sadu(&mut k, &bg, &sg, APPEND, GBIT).unwrap();
        pred_restartom(&mut k, true, true).unwrap();
        let cmd = start(&mut k, false).unwrap();
        potvrd(&mut k, &cmd).unwrap();
        assert_eq!(citaj_stav(&k).cas, 2000);
        let (b2, _) = jadro_kanal("bbb2222", 2000, b"IMAGE-2");
        match posud(&p1, &k, &b2, Doska::X96, APPEND, 0, None) {
            Posudok::Zapis { dtb, rozdiely, .. } => {
                assert_eq!(dtb, STO);
                assert!(rozdiely.iter().any(|r| r.contains("H359")), "{rozdiely:?}");
            }
            p => panic!("{p:?}"),
        }
        // gbit na oboch stranách → zhodné
        assert!(matches!(posud(&prvy(true, false), &k, &b2, Doska::X96, APPEND, 0, None), Posudok::Nic(_)));
        // nesúladný zavádzač: aktívna sada so 100 Mb/s a starší skript → sada vypnutá, U-Boot štartuje 1. oddiel
        let mut k = Falosna::default();
        let st = Stav {
            aktivna: Sada::A,
            riadok_a: APPEND.into(),
            fdt_a: "amlogic/meson-sm1-x96-air.dtb".into(),
            cas: 9,
            ..Stav::default()
        };
        k.s.insert(STAV.into(), st.do_textu().into_bytes());
        assert!(nesuladny_zavadzac(&citaj_stav(&k), Doska::X96, false));
        assert!(!nesuladny_zavadzac(&citaj_stav(&k), Doska::X96, true));
        let gbit = Stav { fdt_a: String::new(), ..st.clone() };
        assert!(!nesuladny_zavadzac(&gbit, Doska::X96, false));
        assert_eq!(vypni_aktivnu(&mut k), Ok(Sada::A));
        let s = citaj_stav(&k);
        assert_eq!((s.aktivna, s.cas, s.verzia.clone()), (Sada::Koren, 0, None));
        assert!(!nesuladny_zavadzac(&s, Doska::X96, false));
    }

    /// **H361 – zápis do neaktívnej sady** na dočasných priečinkoch (skutočný zápis súborov): podpísaný stav kanála,
    /// súbory vydania overené BLAKE3, sada A na 2. oddiele, 1. oddiel bez zmeny; ďalšia verzia do sady B (A ostáva);
    /// mimo okna zápisu a počas filmu sa nič nestiahne ani nezapíše.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    fn h361_zapis_do_neaktivnej_sady() {
        use crate::zavadzanie::KartaNaDisku;
        struct KartyD {
            p1: KartaNaDisku,
            p2: KartaNaDisku,
        }
        impl PristupKariet for KartyD {
            fn s_kartami(&mut self, f: &mut dyn FnMut(&dyn Karta, &mut dyn Karta)) -> Result<(), String> {
                f(&self.p1, &mut self.p2);
                Ok(())
            }
        }
        let koren = std::env::temp_dir().join(format!("orchidea-h361-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&koren);
        let mut karty = KartyD {
            p1: KartaNaDisku { koren: koren.join("p1") },
            p2: KartaNaDisku { koren: koren.join("p2") },
        };
        // 1. oddiel zo Zapisovača: X96 so 100 Mb/s (H359 prepol), skript H361
        for (c, d) in prvy(true, true).s {
            karty.p1.zapis(&c, &d).unwrap();
        }
        std::fs::create_dir_all(&karty.p2.koren).unwrap();
        let obsah_p1 = |k: &KartaNaDisku| -> Vec<(String, [u8; 32])> {
            prvy(true, true).s.keys().map(|c| (c.clone(), balik::odtlacok(&k.citaj(c).unwrap()))).collect()
        };
        let pred = obsah_p1(&karty.p1);
        let (tajny, kluc) = kanal::par_klucov(&[9; 40]);
        let (bj, vyd) = jadro_kanal("bbb2222", 2000, b"IMAGE-2");
        let (stav, podpis) = podpisany_stav(&tajny, &bj);
        let (s, p) = (stav.as_bytes(), Some(podpis.as_str()));
        // mimo okna zápisu: len nastavenie extlinux (riadok jadra), nič sa nezapíše
        let mut n = Vec::new();
        let r = kolo_x96(
            s,
            p,
            &kluc,
            2000,
            Some(STO),
            &mut karty,
            &mut zo_suborov(&vyd, &mut n, false),
            false,
            false,
        );
        assert_eq!(r, VysledokKanala::CakaNaOkno("bbb2222".into()));
        assert_eq!(n, ["zavadzanie-aarch64--extlinux--x96.conf"]);
        assert!(!karty.p2.je(STAV) && !karty.p2.je(&format!("jadro/a/{JADRO}")));
        // počas filmu nič
        let mut n = Vec::new();
        let r = kolo_x96(
            s,
            p,
            &kluc,
            2000,
            Some(STO),
            &mut karty,
            &mut zo_suborov(&vyd, &mut n, true),
            true,
            true,
        );
        assert_eq!(r, VysledokKanala::Prerusene);
        assert!(n.is_empty());
        // v okne: sada A, každý súbor overený, stav so skúšanou sadou a popisom 100 Mb/s
        let mut n = Vec::new();
        let r = kolo_x96(
            s,
            p,
            &kluc,
            2000,
            Some(STO),
            &mut karty,
            &mut zo_suborov(&vyd, &mut n, false),
            true,
            false,
        );
        assert_eq!(r, VysledokKanala::Pripravena(Sada::A, "bbb2222".into()));
        assert_eq!(n.len(), 5, "nastavenie + jadro + 3 popisy hardvéru: {n:?}");
        assert_eq!(karty.p2.citaj(&format!("jadro/a/{JADRO}")).as_deref(), Some(&b"IMAGE-2"[..]));
        assert_eq!(karty.p2.citaj(&format!("jadro/a/{STO}")).as_deref(), Some(&b"STO-1"[..]));
        assert!(over_sadu(&karty.p2, Sada::A).is_ok());
        assert_eq!(karty.p2.citaj(POKUS), Some(pokus_do_textu(0)));
        let st = citaj_stav(&karty.p2);
        assert_eq!(st.skusana, Some((Sada::A, "bbb2222".into())));
        assert_eq!(
            (st.aktivna, st.fdt_a.as_str(), st.cas_skusanej),
            (Sada::Koren, "amlogic/meson-sm1-x96-air.dtb", 2000)
        );
        assert_eq!(obsah_p1(&karty.p1), pred, "1. oddiel sa nemení");
        // druhé kolo: už pripravená – stiahne sa len nastavenie
        let mut n = Vec::new();
        let r = kolo_x96(
            s,
            p,
            &kluc,
            2000,
            Some(STO),
            &mut karty,
            &mut zo_suborov(&vyd, &mut n, false),
            true,
            false,
        );
        assert_eq!(r, VysledokKanala::Pripravena(Sada::A, "bbb2222".into()));
        assert_eq!(n.len(), 1);
        // skúška a potvrdenie (model U-Bootu na bajtoch z disku)
        pred_restartom(&mut karty.p2, true, true).unwrap();
        let p2 = &karty.p2;
        let v = uboot(p2.citaj(STAV).as_deref(), p2.citaj(POKUS).as_deref(), FDTFILE, true, &|s, d| {
            s.priecinok().is_some_and(|x| p2.je(&format!("{x}/{JADRO}")) && p2.je(&format!("{x}/{d}")))
        });
        assert_eq!((v.sada, v.dtb.as_deref(), v.pokus), (Sada::A, Some(STO), Some(1)));
        karty.p2.zapis(POKUS, &pokus_do_textu(1)).unwrap();
        assert_eq!(potvrd(&mut karty.p2, &format!("{APPEND} {ZNACKA}a")), Ok(Sada::A));
        // ďalšia verzia → sada B, A ostáva celá
        let (bj3, vyd3) = jadro_kanal("ccc3333", 3000, b"IMAGE-3");
        let (stav3, podpis3) = podpisany_stav(&tajny, &bj3);
        let mut n = Vec::new();
        let r = kolo_x96(
            stav3.as_bytes(),
            Some(&podpis3),
            &kluc,
            3000,
            Some(STO),
            &mut karty,
            &mut zo_suborov(&vyd3, &mut n, false),
            true,
            false,
        );
        assert_eq!(r, VysledokKanala::Pripravena(Sada::B, "ccc3333".into()));
        assert!(over_sadu(&karty.p2, Sada::A).is_ok() && over_sadu(&karty.p2, Sada::B).is_ok());
        assert_eq!(citaj_stav(&karty.p2).aktivna, Sada::A);
        assert_eq!(obsah_p1(&karty.p1), pred, "1. oddiel sa nemení ani pri druhej sade");
        // staršie vydanie (bbb2222, čas 2000) sa po potvrdenej sade A (čas 2000) a bežiacom KLÍČI 3000 nezapíše
        let mut n = Vec::new();
        let r = kolo_x96(
            s,
            p,
            &kluc,
            3000,
            Some(STO),
            &mut karty,
            &mut zo_suborov(&vyd, &mut n, false),
            true,
            false,
        );
        assert!(matches!(r, VysledokKanala::Nic(_)), "{r:?}");
        let _ = std::fs::remove_dir_all(&koren);
    }

    /// **H361 – potvrdenie bez zberača a návrat:** posudok zdravia + 15 min + sieť (ak fungovala pred reštartom),
    /// nezdravá → hneď návrat (U-Boot štartuje predošlú sadu, verzia sa už neskúsi), zaseknutie → U-Boot vráti
    /// predošlú potvrdenú sadu aj s jej popisom hardvéru.
    #[test]
    fn h361_potvrdenie_a_navrat() {
        let min = |m: u64| Duration::from_secs(m * 60);
        let zdrava = || Some(Ok(()));
        use Potvrdenie::*;
        assert!(matches!(potvrdenie_bez_zberaca(min(14), zdrava(), true, true), Caka(_)), "15 min");
        assert!(matches!(potvrdenie_bez_zberaca(min(20), None, true, true), Caka(_)), "posudok nerozhodol");
        assert!(
            matches!(potvrdenie_bez_zberaca(min(15), zdrava(), true, false), Caka(d) if d.contains("sieť"))
        );
        assert_eq!(potvrdenie_bez_zberaca(min(15), zdrava(), true, true), Potvrd);
        assert_eq!(potvrdenie_bez_zberaca(min(15), zdrava(), false, false), Potvrd, "sieť pred nefungovala");
        assert_eq!(
            potvrdenie_bez_zberaca(min(6), Some(Err("domov_nebezi".into())), true, true),
            Navrat("domov_nebezi".into()),
            "nezdravá – hneď, nečaká 15 min"
        );
        // celý cyklus: stav „pred“ ide do stav.txt a skúšaná verzia ho po štarte prečíta
        let mut k = Falosna::default();
        let (b, subory) = balik_v("bbb2222", b"IMAGE-2", APPEND);
        let b = Balik { cas: 2000, ..b };
        priprav_sadu(&mut k, &b, &subory, APPEND, GBIT).unwrap();
        // po príprave: sieť fungovala (stiahnutie), Domov podľa merania (zapis_pred) – keby skúšku spustil iný štart
        let s = citaj_stav(&k);
        assert_eq!((s.pred_domov, s.pred_siet), (false, true));
        zapis_pred(&mut k, true, true).unwrap();
        assert!(citaj_stav(&k).pred_domov);
        assert!(zapis_pred(&mut Falosna::default(), true, true).is_ok(), "bez skúšky nič");
        // tesne pred reštartom sa oba údaje zmerajú znova
        pred_restartom(&mut k, true, false).unwrap();
        let s = citaj_stav(&k);
        assert_eq!((s.pred_domov, s.pred_siet), (true, false));
        let cmd = start(&mut k, false).unwrap();
        assert_eq!(po_starte(&mut k, &cmd), PoStarte::NaSkuske(Sada::A, "bbb2222".into(), 1));
        assert_eq!(potvrd(&mut k, &cmd), Ok(Sada::A));
        let s = citaj_stav(&k);
        assert_eq!(
            (s.aktivna, s.verzia.as_deref(), s.cas, s.cas_skusanej),
            (Sada::A, Some("bbb2222"), 2000, 0)
        );
        // ďalšia verzia: nezdravá → zrušená skúška, U-Boot ju už neskúša, beží A; verzia sa nikdy neskúsi znova
        let (b3, subory3) = balik_v("ccc3333", b"IMAGE-3", APPEND);
        let b3 = Balik { cas: 3000, ..b3 };
        assert_eq!(priprav_sadu(&mut k, &b3, &subory3, APPEND, GBIT), Ok(Sada::B));
        pred_restartom(&mut k, true, true).unwrap();
        let cmd = start(&mut k, false).unwrap();
        assert_eq!(sada_z_cmdline(&cmd), Sada::B);
        assert_eq!(zrus_skusku(&mut k), Ok((Sada::B, "ccc3333".into())));
        assert!(zrus_skusku(&mut k).is_err(), "nič sa neskúša");
        assert!(!k.je(&format!("jadro/b/{JADRO}")), "sada B zmazaná");
        let pred = k.citaj(POKUS);
        let cmd = start(&mut k, false).unwrap();
        assert_eq!(sada_z_cmdline(&cmd), Sada::A, "návrat na potvrdenú sadu A");
        assert_eq!(k.citaj(POKUS), pred, "U-Boot už nič neskúša");
        assert_eq!(po_starte(&mut k, &cmd), PoStarte::Nic(Sada::A));
        let (bj3, _) = jadro_kanal("ccc3333", 3000, b"IMAGE-3");
        let r = posud(&prvy(true, false), &k, &bj3, Doska::X96, APPEND, 0, None);
        assert!(matches!(r, Posudok::Nic(t) if t.contains("zlyhala")));
        // zaseknutie novej sady (100 Mb/s pri aktívnej A so 100 Mb/s): U-Boot 2 pokusy, potom A so svojím popisom
        let mut k = Falosna::default();
        let (bs, mut ss) = balik_v("ddd4444", b"IMAGE-4", APPEND);
        ss.push((
            Subor { cesta: STO.into(), velkost: 5, odtlacok: balik::odtlacok(b"STO-4") },
            b"STO-4".to_vec(),
        ));
        priprav_sadu(&mut k, &Balik { cas: 4000, ..bs }, &ss, APPEND, STO).unwrap();
        pred_restartom(&mut k, true, true).unwrap();
        let cmd = start(&mut k, false).unwrap();
        potvrd(&mut k, &cmd).unwrap();
        let (b5, mut s5) = balik_v("eee5555", b"IMAGE-5", APPEND);
        s5.push((
            Subor { cesta: STO.into(), velkost: 5, odtlacok: balik::odtlacok(b"STO-5") },
            b"STO-5".to_vec(),
        ));
        priprav_sadu(&mut k, &Balik { cas: 5000, ..b5 }, &s5, APPEND, STO).unwrap();
        pred_restartom(&mut k, true, true).unwrap();
        assert_eq!(start_s(&mut k, true, true), None);
        assert_eq!(start_s(&mut k, true, true), None);
        let (cmd, dtb) = start_s(&mut k, true, true).unwrap();
        assert_eq!(
            (sada_z_cmdline(&cmd), dtb.as_deref()),
            (Sada::A, Some(STO)),
            "predošlá sada so svojím popisom"
        );
        assert_eq!(po_starte(&mut k, &cmd), PoStarte::Zlyhala(Sada::B, "eee5555".into(), 2));
        assert_eq!(citaj_stav(&k).cas, 4000);
    }

    /// **H361 – zlý podpis, zlý BLAKE3, stav bez jadra, málo miesta:** nič sa nestiahne ani nezapíše (pri zlom
    /// podpise sa karty ani nepripoja); zlý súbor vydania → odmietnuté, stav bez skúšky, sada nevznikla.
    #[test]
    fn h361_zly_podpis_a_blake3() {
        let (tajny, kluc) = kanal::par_klucov(&[3; 40]);
        let (bj, vyd) = jadro_kanal("bbb2222", 2000, b"IMAGE-2");
        let (stav, podpis) = podpisany_stav(&tajny, &bj);
        let s = stav.as_bytes();
        let mut karty = KartyF::nove(prvy(true, false));
        let mut n = Vec::new();
        // zlý podpis (zmenený čas jadra po podpise), chýba podpis, cudzí kľúč
        let zmeneny = stav.replace("zavadzanie cas=2000", "zavadzanie cas=2999");
        assert_ne!(zmeneny, stav);
        let r = kolo_x96(
            zmeneny.as_bytes(),
            Some(&podpis),
            &kluc,
            0,
            None,
            &mut karty,
            &mut zo_suborov(&vyd, &mut n, false),
            true,
            false,
        );
        assert!(matches!(r, VysledokKanala::Odmietnute(e) if e.contains("✗")));
        let r =
            kolo_x96(s, None, &kluc, 0, None, &mut karty, &mut zo_suborov(&vyd, &mut n, false), true, false);
        assert!(matches!(r, VysledokKanala::Odmietnute(_)));
        let (t2, _) = kanal::par_klucov(&[4; 40]);
        let cudzi = kanal::podpis(&t2, s).unwrap();
        let r = kolo_x96(
            s,
            Some(&cudzi),
            &kluc,
            0,
            None,
            &mut karty,
            &mut zo_suborov(&vyd, &mut n, false),
            true,
            false,
        );
        assert!(matches!(r, VysledokKanala::Odmietnute(_)));
        assert!(n.is_empty() && karty.pripojeni == 0, "nič sa nestiahlo, karty sa nepripojili");
        // stav bez jadra → nič
        let bez = kanal::stav_z_popisu(&Balik { druh: "klic".into(), ..bj.clone() });
        let pb = kanal::podpis(&tajny, bez.as_bytes()).unwrap();
        let r = kolo_x96(
            bez.as_bytes(),
            Some(&pb),
            &kluc,
            0,
            None,
            &mut karty,
            &mut zo_suborov(&vyd, &mut n, false),
            true,
            false,
        );
        assert!(matches!(r, VysledokKanala::Nic(t) if t.contains("nenesie")));
        // zlý súbor vydania (jadro z inej verzie) → odmietnuté, nič na karte
        let mut zle = vyd.clone();
        zle.insert(kanal::subor_vydania(&bj.druh, &bj.arch, JADRO), b"IMAGE-X".to_vec());
        let r = kolo_x96(
            s,
            Some(&podpis),
            &kluc,
            0,
            None,
            &mut karty,
            &mut zo_suborov(&zle, &mut n, false),
            true,
            false,
        );
        assert!(matches!(r, VysledokKanala::Odmietnute(e) if e.contains("BLAKE3")));
        assert!(karty.p2.s.is_empty(), "na 2. oddiel sa nič nezapísalo: {:?}", karty.p2.s.keys());
        // súbor vydania chýba (404) → odmietnuté
        let mut chyba = vyd.clone();
        chyba.remove(&kanal::subor_vydania(&bj.druh, &bj.arch, STO));
        let r = kolo_x96(
            s,
            Some(&podpis),
            &kluc,
            0,
            None,
            &mut karty,
            &mut zo_suborov(&chyba, &mut n, false),
            true,
            false,
        );
        assert!(matches!(r, VysledokKanala::Odmietnute(e) if e.contains("404")));
        assert!(karty.p2.s.is_empty());
        // málo miesta na 2. oddiele → nič, sada nevznikne
        karty.p2.volne = Some(10 << 20);
        let r = kolo_x96(
            s,
            Some(&podpis),
            &kluc,
            0,
            None,
            &mut karty,
            &mut zo_suborov(&vyd, &mut n, false),
            true,
            false,
        );
        assert!(matches!(r, VysledokKanala::Nic(t) if t.contains("nezmestí")));
        assert!(!karty.p2.s.keys().any(|c| c.starts_with("jadro/a/")));
        assert_eq!(citaj_stav(&karty.p2).skusana, None);
        // dobré → pripravená
        karty.p2.volne = None;
        let r = kolo_x96(
            s,
            Some(&podpis),
            &kluc,
            0,
            None,
            &mut karty,
            &mut zo_suborov(&vyd, &mut n, false),
            true,
            false,
        );
        assert_eq!(r, VysledokKanala::Pripravena(Sada::A, "bbb2222".into()));
        // pokazený zápis na kartu (BLAKE3 čítaním z karty) → chyba, sada zmazaná, stav bez skúšky
        let mut karty = KartyF::nove(prvy(true, false));
        karty.p2.pokaz = Some(format!("jadro/a/{JADRO}"));
        let r = kolo_x96(
            s,
            Some(&podpis),
            &kluc,
            0,
            None,
            &mut karty,
            &mut zo_suborov(&vyd, &mut n, false),
            true,
            false,
        );
        assert!(matches!(r, VysledokKanala::Chyba(_)));
        assert!(!karty.p2.s.keys().any(|c| c.starts_with("jadro/a/")));
        assert_eq!(citaj_stav(&karty.p2).skusana, None);
        // iný druh alebo procesor balíka jadra
        let mut n = Vec::new();
        let mut nic = zo_suborov(&vyd, &mut n, false);
        let ina = Balik { druh: "klic".into(), ..bj.clone() };
        let mut k = KartyF::nove(prvy(true, false));
        let r = kolo_kanala(
            &ina,
            Doska::X96,
            "aarch64",
            0,
            None,
            &mut k,
            &mut |s| nic(&ina, s),
            &mut || true,
            &mut || true,
        );
        assert!(matches!(r, VysledokKanala::Odmietnute(_)));
        let arm = Balik { arch: "arm".into(), ..bj.clone() };
        let r = kolo_kanala(
            &arm,
            Doska::X96,
            "aarch64",
            0,
            None,
            &mut k,
            &mut |s| nic(&arm, s),
            &mut || true,
            &mut || true,
        );
        assert!(matches!(r, VysledokKanala::Nic(_)));
        drop(nic);
        assert!(n.is_empty() && k.pripojeni == 0);
    }

    /// **H361 – RPi nič:** iná doska ako X96/C4 – žiadne sťahovanie, žiadne karty, ani pri dobrom podpise; model RPi
    /// nie je doska Amlogic; balík jadra v kanáli súbory RPi nenesie.
    #[test]
    fn h361_rpi_nic() {
        let (tajny, kluc) = kanal::par_klucov(&[5; 40]);
        let (bj, _) = jadro_kanal("bbb2222", 2000, b"IMAGE-2");
        let (stav, podpis) = podpisany_stav(&tajny, &bj);
        let mut karty = KartyF::nove(Falosna::default());
        for model in
            ["Raspberry Pi 4 Model B Rev 1.5\0", "Raspberry Pi 400 Rev 1.0\0", "Raspberry Pi 5 Model B\0"]
        {
            assert_eq!(doska_z_modelu(model), None, "{model}");
            let r = kolo_zo_stavu(
                stav.as_bytes(),
                Some(&podpis),
                &kluc,
                doska_z_modelu(model),
                "aarch64",
                0,
                None,
                &mut karty,
                &mut |_, _| panic!("RPi nič nesťahuje"),
                &mut || panic!("RPi sa nepýta"),
                &mut || panic!("RPi sa nepýta"),
            );
            assert!(matches!(r, VysledokKanala::Nic(t) if t.contains("H33")));
        }
        assert_eq!(karty.pripojeni, 0);
        assert!(karty.p2.s.is_empty() && karty.p1.s.is_empty());
        assert!(!kanal::subor_jadra("kernel8.img") && !kanal::subor_jadra("bcm2711-rpi-4-b.dtb"));
        assert!(bj.subory.iter().all(|s| kanal::subor_jadra(&s.cesta)));
    }
}
