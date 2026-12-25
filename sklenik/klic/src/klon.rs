//! **H318 (A, 18. 12. 2026) – klon karty priamo v krabičke** (vlastník 18. 12.: do USB portu krabičky pripojí novú SD
//! kartu v čítačke alebo USB kľúč ≥ 8 GB; krabička ho overí, ukáže na TV, po potvrdení ovládačom urobí oddiel 1 = 4 GB
//! a oddiel 2 cez zvyšok, skopíruje systém aj všetky nastavenia a údaje, overí kópiu kontrolným súčtom a napíše
//! „Hotovo – vymeňte kartu“).
//!
//! **Bezpečnosť na prvom mieste:**
//!
//! - **Cieľ je len novo pripojený disk na zbernici USB** ([`posud`]): meno `sd…`, cesta v `/sys` cez `…/usb…/`, nie
//!   spúšťací disk (podľa mena ani podľa totožnosti – podpis MBR a číslo zväzku 1. oddielu, [`Totoznost`]), žiadny jeho
//!   oddiel nie je pripojený, nie je len na čítanie. **Vstavaná pamäť (eMMC – `mmcblk…`, napr. X96) ani karta v slote
//!   krabičky nikdy** – zapisovač ich ani neotvorí ([`linux::otvor_ciel`] znova overí meno a cestu USB a otvára výlučne,
//!   `O_EXCL` – pripojený disk jadro nepustí). Disky, ktoré boli pripojené už pri štarte, sa neponúkajú.
//! - **Nič sa nemaže bez potvrdenia:** ponuka → (1. potvrdenie) šetrné overenie, ktoré obsah disku nemení → výsledok →
//!   (2. potvrdenie s veľkosťou a modelom, zameranie na „Zrušiť“) → klon. Potvrdenie platí len od človeka
//!   ([`crate::otazka::BranaCloveka`] – Hýfa nič nepotvrdí).
//! - **Polovičný klon sa nikdy nepoužije:** prvý zápis klonu vynuluje sektor 0 (bez tabuľky oddielov sa z disku
//!   nedá naštartovať a nič ho nepovažuje za kartu ORCHIDEA); tabuľka oddielov sa zapíše **úplne nakoniec**, až keď
//!   sú všetky súbory, zavádzač a súborové systémy overené čítaním z média. Prerušenie, chyba alebo výpadok prúdu
//!   = sektor 0 ostane nulový (pri chybe sa vynuluje ešte raz) – disk je neplatný.
//! - **Počas klonu nebeží film ani aktualizácia:** ponuka len bez filmu a hybridu, otázka je v Domove modálna,
//!   aktualizácia sa nesťahuje ani nereštartuje ([`crate::aktualizacia::klon_bezi`]).
//! - **Teplo:** zápis po dávkach [`DAVKA`] (zápis na médium, potom rozhodnutie [`Tempo`]): pri teplote krabičky
//!   [`PAUZA_NAD_CIELOM`] °C nad cieľom strážcu pauza do [`POKRACUJ_NAD_CIELOM`]; kľúč teplotu nehlási – keď jeho
//!   zápis spadne pod tretinu počiatočnej rýchlosti (typické prehriatie radiča), pauza [`PAUZA_KLUCA`] (hypotéza).
//!
//! **Rozloženie kópie** ([`naplanuj_pre`]): prvé 4 MiB (zavádzač – na Odroide U-Boot od sektora 1, na RPi nič) sa
//! skopírujú bajt po bajte, kód zavádzača a podpis disku v sektore 0 tiež; oddiel 1 FAT32 od sektora 8192 vždy
//! 4 GiB (generácia H263, `korene::oddiel::NOVA` – aj zo starej karty s 1 GiB alebo 256 MiB), oddiel 2 FAT32 od
//! sektora 8 396 800 po koniec disku (zarovnané na 4 MiB; **H434:** najviac 8 GiB, ak údaje nepotrebujú viac – za ním
//! nepridelené miesto pre budúci `MEDIA`, H432). Oba súborové systémy sa vytvoria nanovo (vlastný FAT32 –
//! `korene::oddiel`) s **rovnakou menovkou a číslom zväzku** ako originál a súbory sa skopírujú po jednom
//! (`korene::zaloha_karty::Zvazok` → `korene::oddiel::zapis_subory`) – obsah je rovnaký ako dnes, len oddiel 2 je
//! väčší. Každý súbor má **CRC-32** zo zdroja (počítaný pri čítaní); po zápise a vyprázdnení vyrovnávacej pamäte sa
//! všetky súbory, oba stromy priečinkov a zavádzač prečítajú z cieľa a porovnajú (CRC-32 ako Zapisovač pri obraze
//! so S2 – SHA-256 by na čipe bez kryptografických inštrukcií hrial procesor 3–4× viac).
//!
//! Všetko okrem otvárania zariadení a vlákien je čistá logika nad `Read + Write + Seek` – skúšky na obraze disku
//! v súbore. `Write::flush` cieľa musí zapísať na médium a zahodiť vyrovnávaciu pamäť (inak by overenie čítalo
//! z RAM) – [`linux::Zariadenie`].

use crate::otazka::Otazka;
use sklenik_korene::oddiel::{self, NAJMENEJ_SEKTOROV, NOVA, PRVY_OD, SEKTOR, Zaznam};
use sklenik_korene::skuska_uloziska as skuska;
use sklenik_korene::zaloha_karty::{Polozka, Zvazok};
use sklenik_korene::zip::Crc32;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::{Duration, Instant};

/// Dávka zápisu: po nej zápis na médium, priebeh a rozhodnutie o teple.
pub const DAVKA: u64 = 32 << 20;
/// Pauza pri teplote krabičky toľko °C nad cieľom strážcu …
pub const PAUZA_NAD_CIELOM: f64 = 8.0;
/// … pokračuje sa, keď klesne na toľko °C nad cieľom.
pub const POKRACUJ_NAD_CIELOM: f64 = 3.0;
/// Cieľ, keď strážca nehlási svoj (`/run/sklenik/teplo` chýba).
pub const CIEL_BEZ_STRAZCU: f64 = 60.0;
/// Pauza po prudkom spomalení zápisu kľúča (najviac raz za [`ODSTUP_PAUZY_KLUCA`]).
pub const PAUZA_KLUCA: Duration = Duration::from_secs(60);
const ODSTUP_PAUZY_KLUCA: Duration = Duration::from_secs(300);
/// Najdlhšia súvislá pauza pre teplo – potom sa klon zastaví (disk ostane neplatný).
pub const NAJDLHSIA_PAUZA: Duration = Duration::from_secs(15 * 60);
/// Otázka bez odpovede sa po tomto čase zavrie.
pub const LEHOTA_OTAZKY: Duration = Duration::from_secs(10 * 60);
/// Výsledok (hotovo, chyba) ostane na obrazovke najviac toľko.
pub const LEHOTA_VYSLEDKU: Duration = Duration::from_secs(30 * 60);
/// Otázka sa Domovu zopakuje (napr. po obnove Domova poistkou) …
const OPAKOVANIE: Duration = Duration::from_secs(15);
/// … priebeh najčastejšie raz za.
const PRIEBEH_KAZDYCH: Duration = Duration::from_secs(2);
/// Rezerva miesta na priečinky a zaokrúhlenie (bajty) pri odhade, či sa údaje zmestia.
const REZERVA: u64 = 64 << 20;
/// Blok šetrnej skúšky (násobok 4096 – zarovnanie O_DIRECT).
const BLOK_SKUSKY: u64 = 4096;
/// Miest rovnomerne pri skúške falošnej kapacity (ako Zapisovač).
const MIEST_SKUSKY: usize = 256;
/// Súvislé čítanie a zápis pri meraní rýchlosti.
const MERANIE: u64 = 16 << 20;
const MIB: u64 = 1 << 20;

// ---------------------------------------------------------------- disky a výber cieľa

/// Blokové zariadenie podľa `/sys/block`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    pub meno: String,
    pub bajtov: u64,
    /// výrobca a model (`device/vendor`, `device/model`) – bez sériového čísla
    pub popis: String,
    /// cesta zariadenia v `/sys/devices` vedie cez USB
    pub usb: bool,
    pub len_citanie: bool,
    /// druh pamäťovej karty podľa jadra (`MMC` = eMMC, `SD`), pri USB prázdny
    pub druh: String,
    /// **H327:** disk je úplne prázdny (bez oddielov, alebo len FAT32 bez súborov –
    /// [`oddiel::obsah_disku`]). Len taký disk sa po zasunutí ponúkne sám; disk s údajmi používateľa len na
    /// žiadosť z Nastavení. Kým sa obsah neprečítal, `false` (zatvorené pri neistote).
    pub prazdny: bool,
}

/// Prečo disk nemôže byť cieľom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vylucenie {
    /// karta v slote krabičky alebo vstavaná pamäť eMMC (`mmcblk…`)
    Vstavana,
    /// nie je to disk na zbernici USB
    NieJeUsb,
    /// disk, z ktorého krabička beží
    Spustaci,
    /// niektorý jeho oddiel je pripojený
    Pripojeny,
    LenCitanie,
    /// čítačka bez karty
    Prazdny,
    /// menší ako najmenšia karta (bajty)
    Maly,
}

impl Vylucenie {
    pub fn slovo(self) -> &'static str {
        match self {
            Vylucenie::Vstavana => "vstavana",
            Vylucenie::NieJeUsb => "nie_usb",
            Vylucenie::Spustaci => "spustaci",
            Vylucenie::Pripojeny => "pripojeny",
            Vylucenie::LenCitanie => "len_citanie",
            Vylucenie::Prazdny => "prazdny",
            Vylucenie::Maly => "maly",
        }
    }
}

/// Najmenší cieľ: oddiel 1 = 4 GiB a aspoň 2 GiB oddielu 2 (karta „8 GB“).
pub const fn najmensi_ciel() -> u64 {
    oddiel::najmensia_karta(&NOVA, true)
}

fn citaj(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok().map(|t| t.trim().to_string())
}

/// Disky v `<koren>/sys/block` (bez `loop`, `ram`, `zram`, oddielov eMMC `boot`/`rpmb`).
pub fn disky(koren: &Path) -> Vec<Disk> {
    let bloky = koren.join("sys/block");
    let Ok(rd) = std::fs::read_dir(&bloky) else { return Vec::new() };
    let mut v: Vec<Disk> = rd
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|m| {
            !["ram", "loop", "zram", "dm-", "md"].iter().any(|p| m.starts_with(p))
                && !m.contains("boot")
                && !m.contains("rpmb")
        })
        .map(|meno| {
            let b = bloky.join(&meno);
            let bajtov = citaj(&b.join("size")).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0) * SEKTOR;
            let cesta =
                std::fs::canonicalize(&b).map(|c| c.to_string_lossy().into_owned()).unwrap_or_default();
            let popis = ["device/vendor", "device/model"]
                .iter()
                .filter_map(|f| citaj(&b.join(f)))
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .filter(|c| !c.is_control())
                .take(48)
                .collect();
            Disk {
                bajtov,
                popis,
                usb: cesta.split('/').any(|c| c.starts_with("usb")),
                len_citanie: citaj(&b.join("ro")).as_deref() == Some("1"),
                druh: citaj(&b.join("device/type")).unwrap_or_default(),
                prazdny: false,
                meno,
            }
        })
        .collect();
    v.sort_by(|a, b| a.meno.cmp(&b.meno));
    v
}

/// Je niektorý oddiel disku `meno` (alebo celý disk) v zozname pripojení (`/proc/mounts`)?
pub fn pripojeny(meno: &str, pripojenia: &str) -> bool {
    let dev = format!("/dev/{meno}");
    pripojenia.lines().filter_map(|r| r.split_whitespace().next()).any(|z| {
        z == dev
            || z.strip_prefix(&dev).is_some_and(|zv| {
                // sda → sda1; mmcblk0 → mmcblk0p1
                let zv = zv
                    .strip_prefix('p')
                    .filter(|_| meno.ends_with(|c: char| c.is_ascii_digit()))
                    .unwrap_or(zv);
                !zv.is_empty() && zv.chars().all(|c| c.is_ascii_digit())
            })
    })
}

/// Smie byť disk cieľom klonu? `spustaci` = disk, z ktorého krabička beží (`sda`, `mmcblk0`).
pub fn posud(d: &Disk, spustaci: Option<&str>, pripojenia: &str) -> Result<(), Vylucenie> {
    if d.meno.starts_with("mmcblk") || d.druh == "MMC" || d.druh == "SD" {
        return Err(Vylucenie::Vstavana);
    }
    if !d.meno.starts_with("sd") || !d.usb {
        return Err(Vylucenie::NieJeUsb);
    }
    if spustaci.is_some_and(|s| s.trim_start_matches("/dev/") == d.meno) {
        return Err(Vylucenie::Spustaci);
    }
    if pripojeny(&d.meno, pripojenia) {
        return Err(Vylucenie::Pripojeny);
    }
    if d.len_citanie {
        return Err(Vylucenie::LenCitanie);
    }
    if d.bajtov == 0 {
        return Err(Vylucenie::Prazdny);
    }
    if d.bajtov < najmensi_ciel() {
        return Err(Vylucenie::Maly);
    }
    Ok(())
}

/// Totožnosť karty: podpis disku v MBR (bajty 440–443) a číslo zväzku 1. oddielu FAT. Rovnaká totožnosť ako spúšťací
/// disk = je to on (napr. kľúč 02 sa po resete USB ohlásil pod iným menom) alebo jeho staršia kópia – nikdy cieľ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Totoznost {
    pub podpis: u32,
    pub zvazok: u32,
}

/// Totožnosť disku (len čítanie sektora 0 a zavádzacieho sektora 1. oddielu); `None` = nie je karta s FAT.
pub fn totoznost<D: Read + Seek>(d: &mut D) -> Option<Totoznost> {
    let mbr = oddiel::citaj_sektor(d, 0).ok()?;
    let z = oddiel::zaznamy(&mbr)?;
    if !matches!(z[0].typ, 0x0B | 0x0C) || z[0].zaciatok == 0 {
        return None;
    }
    let bs = oddiel::citaj_sektor(d, u64::from(z[0].zaciatok)).ok()?;
    let t = Totoznost {
        podpis: u32::from_le_bytes([mbr[440], mbr[441], mbr[442], mbr[443]]),
        zvazok: u32::from_le_bytes([bs[67], bs[68], bs[69], bs[70]]),
    };
    (t.podpis != 0 || t.zvazok != 0).then_some(t)
}

/// H327: má cieľ rovnakú totožnosť ako spúšťací disk? Disk bez totožnosti (nie je karta s FAT) spúšťacím nie je.
pub fn je_ten_isty(ciel: Option<Totoznost>, spustaci: Option<Totoznost>) -> bool {
    matches!((ciel, spustaci), (Some(a), Some(b)) if a == b)
}

// ---------------------------------------------------------------- zdroj a plán

/// Rozobraný zdroj (spúšťací disk): tabuľka, zväzky FAT32 a ich súbory.
#[derive(Debug)]
pub struct Zdroj {
    pub mbr: [u8; 512],
    pub p1: Zaznam,
    pub p2: Option<Zaznam>,
    pub subory1: Vec<Polozka>,
    pub subory2: Vec<Polozka>,
    /// súbory s neúplnou reťazou klastrov (poškodené) – nekopírujú sa
    pub vynechane: Vec<String>,
    v1: Zvazok,
    v2: Option<Zvazok>,
    /// (číslo zväzku, menovka) oddielov
    id1: (u32, [u8; 11]),
    id2: Option<(u32, [u8; 11])>,
}

impl Zdroj {
    /// Bajtov súborov (oddiel 1, oddiel 2).
    pub fn bajtov(&self) -> (u64, u64) {
        (self.subory1.iter().map(|p| p.dlzka).sum(), self.subory2.iter().map(|p| p.dlzka).sum())
    }

    pub fn suborov(&self) -> usize {
        self.subory1.len() + self.subory2.len()
    }
}

fn je_fat(typ: u8) -> bool {
    matches!(typ, 0x0B | 0x0C)
}

fn id_zvazku<D: Read + Seek>(d: &mut D, z: &Zaznam) -> Result<(u32, [u8; 11]), String> {
    let bs = oddiel::citaj_sektor(d, u64::from(z.zaciatok)).map_err(|e| format!("zavádzací sektor: {e}"))?;
    let mut m = [0u8; 11];
    m.copy_from_slice(&bs[71..82]);
    Ok((u32::from_le_bytes([bs[67], bs[68], bs[69], bs[70]]), m))
}

/// Rozoberie zdroj: MBR s 1. oddielom FAT32 a nanajvýš 2. oddielom FAT32 (3. a 4. prázdne), všetky súbory.
pub fn rozober_zdroj<Z: Read + Seek>(z: &mut Z) -> Result<Zdroj, String> {
    let mbr = oddiel::citaj_sektor(z, 0).map_err(|e| format!("sektor 0 zdroja: {e}"))?;
    let t = oddiel::zaznamy(&mbr).ok_or("zdroj nemá tabuľku oddielov MBR")?;
    if !je_fat(t[0].typ) || t[0].dlzka == 0 {
        return Err(format!("1. oddiel zdroja nie je FAT32 (typ 0x{:02X})", t[0].typ));
    }
    if t[2] != Zaznam::default() || t[3] != Zaznam::default() {
        return Err("zdroj má viac ako dva oddiely – neznáme rozloženie".into());
    }
    let p2 = match t[1] {
        z2 if z2 == Zaznam::default() => None,
        z2 if je_fat(z2.typ) && z2.dlzka > 0 => Some(z2),
        z2 => return Err(format!("2. oddiel zdroja nie je FAT32 (typ 0x{:02X})", z2.typ)),
    };
    let v1 = Zvazok::otvor(z, &t[0]).map_err(|e| format!("1. oddiel: {e}"))?;
    let mut vynechane = Vec::new();
    let mut cele = |v: &Zvazok, s: Vec<Polozka>, n: u8| -> Vec<Polozka> {
        let (cele, poskodene): (Vec<Polozka>, Vec<Polozka>) = s.into_iter().partition(|p| v.je_cely(p));
        vynechane.extend(poskodene.into_iter().map(|p| format!("{n}/{}", p.cesta)));
        cele
    };
    let subory1 = cele(&v1, v1.subory(z).map_err(|e| format!("1. oddiel: {e}"))?, 1);
    let id1 = id_zvazku(z, &t[0])?;
    let (v2, subory2, id2) = match &p2 {
        Some(z2) => {
            let v = Zvazok::otvor(z, z2).map_err(|e| format!("2. oddiel: {e}"))?;
            let s = cele(&v, v.subory(z).map_err(|e| format!("2. oddiel: {e}"))?, 2);
            let id = id_zvazku(z, z2)?;
            (Some(v), s, Some(id))
        }
        None => (None, Vec::new(), None),
    };
    Ok(Zdroj { mbr, p1: t[0], p2, subory1, subory2, vynechane, v1, v2, id1, id2 })
}

/// Rozloženie cieľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    pub p1: Zaznam,
    pub p2: Zaznam,
}

/// Plán pre cieľ so `sektorov` sektormi: oddiel 1 FAT32 od sektora 8192 vždy 4 GiB (typ ako zdroj), oddiel 2 FAT32 od
/// 4100 MiB po koniec (zarovnané na 4 MiB, MBR najviac 2 TiB); musí mať aspoň 2 GiB. **H434:** oddiel 2 najviac
/// 8 GiB a za ním nepridelené miesto pre budúci `MEDIA` (`oddiel::dlzka_druheho`) – [`naplanuj_pre`] (klon ho volá
/// s miestom na údaje zdroja; táto podoba bez údajov je pre skúšky).
#[cfg(test)]
pub fn naplanuj(typ1: u8, sektorov: u64) -> Result<Plan, String> {
    naplanuj_pre(typ1, sektorov, 0)
}

/// **H434:** ako `naplanuj`, ale súbory 2. oddielu zdroja potrebujú `najmenej` sektorov
/// (`oddiel::sektorov_pre_subory`) – oddiel 2 kópie bude aspoň taký, aj keď je to viac ako 8 GiB.
pub fn naplanuj_pre(typ1: u8, sektorov: u64, najmenej: u64) -> Result<Plan, String> {
    let p1 = Zaznam { typ: typ1, zaciatok: PRVY_OD, dlzka: NOVA.prvy_sektorov };
    let od = u64::from(NOVA.druhy_od());
    let koniec = sektorov.min(1 << 32) / 8192 * 8192;
    if koniec < od + NAJMENEJ_SEKTOROV {
        return Err(format!(
            "disk má {} MiB – kópia potrebuje aspoň {} MiB (karta „8 GB“)",
            sektorov * SEKTOR / MIB,
            najmensi_ciel() / MIB
        ));
    }
    let dlzka = oddiel::dlzka_druheho(koniec - od, najmenej);
    Ok(Plan { p1, p2: Zaznam { typ: 0x0C, zaciatok: od as u32, dlzka: dlzka as u32 } })
}

/// Miesto, ktoré súbory zaberú na oddiele s klastrom `klaster_b`.
fn zaberie(subory: &[Polozka], klaster_b: u64) -> u64 {
    subory.iter().map(|p| p.dlzka.div_ceil(klaster_b) * klaster_b).sum::<u64>() + REZERVA
}

/// Zmestia sa súbory zdroja do plánu?
pub fn zmesti_sa(zdroj: &Zdroj, plan: &Plan) -> Result<(), String> {
    for (subory, z, n) in [(&zdroj.subory1, &plan.p1, 1), (&zdroj.subory2, &plan.p2, 2)] {
        let f = oddiel::rozvrh(u64::from(z.dlzka), z.zaciatok)?;
        let volne = u64::from(f.klastrov()) * u64::from(f.na_klaster) * SEKTOR;
        let treba = zaberie(subory, u64::from(f.na_klaster) * SEKTOR);
        if treba > volne {
            return Err(format!(
                "údaje {n}. oddielu ({} MiB) sa na nový disk nezmestia ({} MiB)",
                treba / MIB,
                volne / MIB
            ));
        }
    }
    Ok(())
}

/// Sektor 0 kópie: kód zavádzača a podpis disku zo zdroja (bajty 0–445), oddiel 1 – pri rovnakom začiatku a dĺžke
/// záznam zdroja bajt po bajte, inak príznak zavedenia a typ zo zdroja s adresou LBA (CHS mimo rozsahu), oddiel 2
/// ([`oddiel::s_oddielom`]), 3. a 4. prázdne, podpis 0x55AA.
pub fn sektor_nula(zdroj_mbr: &[u8; 512], plan: &Plan) -> [u8; 512] {
    let mut s = [0u8; 512];
    s[..446].copy_from_slice(&zdroj_mbr[..446]);
    let e1 = &zdroj_mbr[446..462];
    let zac = u32::from_le_bytes([e1[8], e1[9], e1[10], e1[11]]);
    let dlz = u32::from_le_bytes([e1[12], e1[13], e1[14], e1[15]]);
    if zac == plan.p1.zaciatok && dlz == plan.p1.dlzka {
        s[446..462].copy_from_slice(e1);
    } else {
        let e = &mut s[446..462];
        e[0] = e1[0];
        e[1..4].copy_from_slice(&[0xFE, 0xFF, 0xFF]);
        e[4] = plan.p1.typ;
        e[5..8].copy_from_slice(&[0xFE, 0xFF, 0xFF]);
        e[8..12].copy_from_slice(&plan.p1.zaciatok.to_le_bytes());
        e[12..16].copy_from_slice(&plan.p1.dlzka.to_le_bytes());
    }
    s[510] = 0x55;
    s[511] = 0xAA;
    oddiel::s_oddielom(&s, plan.p2)
}

/// Je na disku platný (dokončený) klon? Tabuľka oddielov s oddielmi 1 a 2 FAT32 podľa plánu.
pub fn je_platny<D: Read + Seek>(d: &mut D) -> bool {
    oddiel::citaj_sektor(d, 0)
        .ok()
        .and_then(|s| oddiel::zaznamy(&s))
        .is_some_and(|z| je_fat(z[0].typ) && z[0].zaciatok == PRVY_OD && je_fat(z[1].typ) && z[1].dlzka > 0)
}

// ---------------------------------------------------------------- klonovanie

/// Fáza klonu (do priebehu a denníka).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Faza {
    /// šetrné overenie disku
    Overenie,
    Priprava,
    Prvy,
    Druhy,
    Kontrola,
    Zavadzac,
    Tabulka,
}

impl Faza {
    pub fn slovo(self) -> &'static str {
        match self {
            Faza::Overenie => "overenie",
            Faza::Priprava => "priprava",
            Faza::Prvy => "prvy",
            Faza::Druhy => "druhy",
            Faza::Kontrola => "kontrola",
            Faza::Zavadzac => "zavadzac",
            Faza::Tabulka => "tabulka",
        }
    }
}

/// Výsledok hotového klonu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vysledok {
    pub suborov: usize,
    pub bajtov: u64,
    pub vynechane: Vec<String>,
    /// CRC-32 všetkých CRC súborov za sebou (do denníka – dva klony toho istého zdroja majú rovnaký)
    pub sucet: u32,
    pub plan: Plan,
}

/// Cieľ zapisovaný po dávkach: po každých [`DAVKA`] bajtoch `flush` (na médium) a `po_davke(fáza, zapísané)` –
/// tam sa rozhodne o teple a prerušení. Chyba z `po_davke` sa vráti až **ďalším** zápisom (alebo `flush`), lebo
/// bajty tohto zápisu už sú zapísané – a nikdy ako `Interrupted` (`write_all` by zápis zopakoval).
struct PoDavkach<'a, C: Read + Write + Seek> {
    c: &'a mut C,
    faza: Faza,
    zapisane: u64,
    od_davky: u64,
    po_davke: &'a mut dyn FnMut(Faza, u64) -> io::Result<()>,
    chyba: Option<io::Error>,
}

/// Chyba z riadenia (zastavenie, prehriatie) pre zapisovač – nikdy `Interrupted`.
fn chyba_riadenia(e: io::Error) -> io::Error {
    if e.kind() == io::ErrorKind::Interrupted {
        io::Error::other(PRERUSENE)
    } else {
        io::Error::other(e.to_string())
    }
}

/// Text chyby pri zastavení klonu.
pub const PRERUSENE: &str = "prerušené";

impl<C: Read + Write + Seek> Write for PoDavkach<'_, C> {
    fn write(&mut self, d: &[u8]) -> io::Result<usize> {
        if let Some(e) = self.chyba.take() {
            return Err(e);
        }
        let n = self.c.write(d)?;
        self.zapisane += n as u64;
        self.od_davky += n as u64;
        if self.od_davky >= DAVKA {
            self.od_davky = 0;
            if let Err(e) = self.c.flush().and_then(|()| (self.po_davke)(self.faza, self.zapisane)) {
                self.chyba = Some(chyba_riadenia(e));
            }
        }
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        if let Some(e) = self.chyba.take() {
            return Err(e);
        }
        self.c.flush()
    }
}

impl<C: Read + Write + Seek> Read for PoDavkach<'_, C> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        self.c.read(b)
    }
}

impl<C: Read + Write + Seek> Seek for PoDavkach<'_, C> {
    fn seek(&mut self, p: SeekFrom) -> io::Result<u64> {
        self.c.seek(p)
    }
}

/// Zápis s priebežným CRC-32 (súbor zo zdroja do cieľa).
struct SoSuctom<'a> {
    w: &'a mut dyn Write,
    crc: Crc32,
}

impl Write for SoSuctom<'_> {
    fn write(&mut self, d: &[u8]) -> io::Result<usize> {
        let n = self.w.write(d)?;
        self.crc.pridaj(&d[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.w.flush()
    }
}

fn zapis_na<C: Write + Seek>(c: &mut C, kde: u64, d: &[u8]) -> io::Result<()> {
    c.seek(SeekFrom::Start(kde))?;
    c.write_all(d)
}

fn citaj_na<C: Read + Seek>(c: &mut C, kde: u64, d: &mut [u8]) -> io::Result<()> {
    c.seek(SeekFrom::Start(kde))?;
    c.read_exact(d)
}

/// CRC-32 úseku disku (po kusoch 1 MiB); `po_kuse(prečítané)` po každom kuse.
fn crc_useku<C: Read + Seek>(
    c: &mut C,
    kde: u64,
    n: u64,
    po_kuse: &mut dyn FnMut(u64) -> io::Result<()>,
) -> io::Result<u32> {
    let mut crc = Crc32::default();
    let mut buf = vec![0u8; MIB as usize];
    let mut p = 0;
    c.seek(SeekFrom::Start(kde))?;
    while p < n {
        let k = (n - p).min(MIB) as usize;
        c.read_exact(&mut buf[..k])?;
        crc.pridaj(&buf[..k]);
        p += k as u64;
        po_kuse(k as u64)?;
    }
    Ok(crc.hodnota())
}

/// Súbory jedného oddielu do cieľa: nový FAT32 s menovkou a číslom zväzku zo zdroja, súbory s CRC-32. Vráti
/// (posuny súborov v cieli, CRC).
fn oddiel_do_ciela<Z: Read + Seek, C: Read + Write + Seek>(
    zdroj: &mut Z,
    v: Option<&Zvazok>,
    subory: &[Polozka],
    ciel: &mut PoDavkach<'_, C>,
    z: &Zaznam,
    id: (u32, [u8; 11]),
    unix_s: i64,
) -> Result<(Vec<u64>, Vec<u32>), String> {
    let f = oddiel::rozvrh(u64::from(z.dlzka), z.zaciatok)?;
    oddiel::naformatuj(ciel, u64::from(z.zaciatok) * SEKTOR, &f, id.0, &id.1)
        .map_err(|e| format!("formátovanie: {e}"))?;
    let zoznam: Vec<oddiel::SuborNaOddiel> = subory
        .iter()
        .map(|p| oddiel::SuborNaOddiel { cesta: p.cesta.clone(), dlzka: p.dlzka, cas: Some(p.cas) })
        .collect();
    let mut crc = vec![0u32; subory.len()];
    let posuny = match v {
        Some(v) => oddiel::zapis_subory(ciel, z, unix_s, &zoznam, &mut |i, w| {
            let mut s = SoSuctom { w, crc: Crc32::default() };
            v.citaj_subor(zdroj, &subory[i], &mut s).map_err(io::Error::other)?;
            crc[i] = s.crc.hodnota();
            Ok(())
        })?,
        None => Vec::new(),
    };
    Ok((posuny, crc))
}

/// Strom priečinkov cieľa sa zhoduje so zdrojom (cesty bez ohľadu na veľkosť písmen, dĺžky)?
fn over_strom<C: Read + Seek>(c: &mut C, z: &Zaznam, subory: &[Polozka], n: u32) -> Result<(), String> {
    let v = Zvazok::otvor(c, z).map_err(|e| format!("kópia {n}. oddielu: {e}"))?;
    let mut ciel: Vec<(String, u64)> = v
        .subory(c)
        .map_err(|e| format!("kópia {n}. oddielu: {e}"))?
        .into_iter()
        .map(|p| (p.cesta.to_lowercase(), p.dlzka))
        .collect();
    let mut zdroj: Vec<(String, u64)> = subory.iter().map(|p| (p.cesta.to_lowercase(), p.dlzka)).collect();
    ciel.sort();
    zdroj.sort();
    if ciel != zdroj {
        let rozdiel = zdroj.iter().find(|x| !ciel.contains(x)).map_or("navyše", |x| x.0.as_str());
        return Err(format!("strom priečinkov kópie {n}. oddielu sa líši od originálu ({rozdiel})"));
    }
    Ok(())
}

/// **Klon** zdroja na cieľ so `sektorov_ciela` sektormi. `po_davke(fáza, hotovo)` sa volá po každej dávke zápisu
/// a čítania pri overovaní (hotovo v bajtoch z [`spolu`] = 2 × údaje); chyba z neho klon zastaví. Pri akejkoľvek
/// chybe ostane sektor 0 cieľa nulový – disk je neplatný.
pub fn klonuj<Z: Read + Seek, C: Read + Write + Seek>(
    zdroj: &mut Z,
    z: &Zdroj,
    ciel: &mut C,
    sektorov_ciela: u64,
    unix_s: i64,
    po_davke: &mut dyn FnMut(Faza, u64) -> io::Result<()>,
) -> Result<Vysledok, String> {
    let najmenej = oddiel::sektorov_pre_subory(z.subory2.iter().map(|p| p.dlzka));
    let plan = naplanuj_pre(z.p1.typ, sektorov_ciela, najmenej)?;
    zmesti_sa(z, &plan)?;
    let r = klonuj_podla_planu(zdroj, z, ciel, &plan, unix_s, po_davke);
    if r.is_err() {
        // polovičný klon sa nikdy nepoužije: sektor 0 nulový (bol od začiatku – ešte raz pre istotu)
        let _ = zapis_na(ciel, 0, &[0u8; 512]).and_then(|()| ciel.flush());
    }
    r
}

/// Spolu bajtov priebehu pre zdroj (zápis + overenie).
pub fn spolu(z: &Zdroj) -> u64 {
    let (a, b) = z.bajtov();
    2 * (a + b + u64::from(PRVY_OD) * SEKTOR)
}

fn klonuj_podla_planu<Z: Read + Seek, C: Read + Write + Seek>(
    zdroj: &mut Z,
    z: &Zdroj,
    ciel: &mut C,
    plan: &Plan,
    unix_s: i64,
    po_davke: &mut dyn FnMut(Faza, u64) -> io::Result<()>,
) -> Result<Vysledok, String> {
    let chyba = |e: io::Error| {
        if e.kind() == io::ErrorKind::Interrupted { PRERUSENE.to_string() } else { e.to_string() }
    };
    po_davke(Faza::Priprava, 0).map_err(chyba)?;
    // 1. neplatný hneď na začiatku: sektor 0 nulový
    zapis_na(ciel, 0, &[0u8; 512]).and_then(|()| ciel.flush()).map_err(|e| format!("sektor 0: {e}"))?;
    // 2. oddiely: nový FAT32 a súbory (súbor po súbore z originálu, CRC pri čítaní)
    // zdroj bez 2. oddielu (staršia karta): prázdny 2. oddiel ORCHIDEA ako od Zapisovača (R274)
    let id2 = z.p2.and(z.id2).unwrap_or((unix_s as u32, *oddiel::MENOVKA_KARTY));
    let (posuny1, crc1, posuny2, crc2, zapisane) = {
        let mut d = PoDavkach { c: ciel, faza: Faza::Prvy, zapisane: 0, od_davky: 0, po_davke, chyba: None };
        let (p1, c1) = oddiel_do_ciela(zdroj, Some(&z.v1), &z.subory1, &mut d, &plan.p1, z.id1, unix_s)
            .map_err(|e| format!("1. oddiel: {e}"))?;
        d.faza = Faza::Druhy;
        let (p2, c2) = oddiel_do_ciela(zdroj, z.v2.as_ref(), &z.subory2, &mut d, &plan.p2, id2, unix_s)
            .map_err(|e| format!("2. oddiel: {e}"))?;
        d.flush().map_err(|e| format!("zápis na médium: {e}"))?;
        (p1, c1, p2, c2, d.zapisane)
    };
    // 3. zavádzač (sektory 1 … pred 1. oddielom) bajt po bajte
    let zav = u64::from(z.p1.zaciatok.min(PRVY_OD)) * SEKTOR - SEKTOR;
    let mut zavadzac = vec![0u8; zav as usize];
    citaj_na(zdroj, SEKTOR, &mut zavadzac).map_err(|e| format!("zavádzač zdroja: {e}"))?;
    po_davke(Faza::Zavadzac, zapisane).map_err(chyba)?;
    zapis_na(ciel, SEKTOR, &zavadzac).and_then(|()| ciel.flush()).map_err(|e| format!("zavádzač: {e}"))?;
    // 4. overenie čítaním z média (flush cieľa zahodil vyrovnávaciu pamäť): súbory, stromy, zavádzač
    let mut hotovo = zapisane.max(spolu(z) / 2);
    // začiatok kontroly hneď (Domov ukáže fázu aj pri malom objeme údajov)
    po_davke(Faza::Kontrola, hotovo).map_err(chyba)?;
    let mut kus = |n: u64| -> io::Result<()> {
        let pred = hotovo / DAVKA;
        hotovo += n;
        if hotovo / DAVKA != pred { po_davke(Faza::Kontrola, hotovo) } else { Ok(()) }
    };
    for (subory, posuny, crc) in [(&z.subory1, &posuny1, &crc1), (&z.subory2, &posuny2, &crc2)] {
        for ((p, &kde), &ocak) in subory.iter().zip(posuny.iter()).zip(crc.iter()) {
            let c = crc_useku(ciel, kde, p.dlzka, &mut kus)
                .map_err(|e| format!("kontrola {}: {}", p.cesta, chyba(e)))?;
            if c != ocak {
                return Err(format!(
                    "kontrolný súčet kópie nesedí: {} (CRC-32 {c:08X}, originál {ocak:08X})",
                    p.cesta
                ));
            }
        }
    }
    over_strom(ciel, &plan.p1, &z.subory1, 1)?;
    over_strom(ciel, &plan.p2, &z.subory2, 2)?;
    let mut spat = vec![0u8; zav as usize];
    citaj_na(ciel, SEKTOR, &mut spat).map_err(|e| format!("kontrola zavádzača: {e}"))?;
    if spat != zavadzac {
        return Err("zavádzač na kópii sa nezhoduje s originálom".into());
    }
    // 5. úplne nakoniec tabuľka oddielov – až teraz je disk platný
    po_davke(Faza::Tabulka, hotovo).map_err(chyba)?;
    let s0 = sektor_nula(&z.mbr, plan);
    zapis_na(ciel, 0, &s0).and_then(|()| ciel.flush()).map_err(|e| format!("tabuľka oddielov: {e}"))?;
    let mut precitany = [0u8; 512];
    citaj_na(ciel, 0, &mut precitany).map_err(|e| format!("kontrola tabuľky: {e}"))?;
    if precitany != s0 {
        return Err("tabuľka oddielov na kópii sa po zápise nezhoduje".into());
    }
    let mut sucet = Crc32::default();
    for c in crc1.iter().chain(&crc2) {
        sucet.pridaj(&c.to_le_bytes());
    }
    let (a, b) = z.bajtov();
    Ok(Vysledok {
        suborov: z.suborov(),
        bajtov: a + b,
        vynechane: z.vynechane.clone(),
        sucet: sucet.hodnota(),
        plan: *plan,
    })
}

// ---------------------------------------------------------------- šetrné overenie disku

/// Výsledok šetrného overenia (obsah disku sa nemení).
#[derive(Debug, Clone, PartialEq)]
pub struct Overenie {
    pub hlasena: u64,
    pub skutocna: u64,
    pub falosna: bool,
    pub zlych: u64,
    /// `ano`, `len_citanie`, `chyba` ([`skuska::Zapis::slovo`])
    pub zapis: &'static str,
    pub zapis_mbs: f64,
    pub citanie_mbs: f64,
}

/// **Šetrné overenie** cieľa (obsah ostane): zapisovateľnosť (1 blok, vráti sa), čítanie 16 MiB, zápis 16 MiB
/// v strede disku (pôvodný obsah sa prečíta do pamäte a po meraní vráti), falošná kapacita na ~300 miestach
/// (`korene::skuska_uloziska`, H317 – obsah sa vráti). `pokracuj(‰)` po každom kroku; `false` = zastaviť.
pub fn over<D: Read + Write + Seek>(
    d: &mut D,
    hlasena: u64,
    semeno: u64,
    pokracuj: &mut dyn FnMut(u16) -> bool,
) -> io::Result<Overenie> {
    let mut v = Overenie {
        hlasena,
        skutocna: hlasena,
        falosna: false,
        zlych: 0,
        zapis: "chyba",
        zapis_mbs: 0.0,
        citanie_mbs: 0.0,
    };
    let stred = hlasena / 2 / (4 * MIB) * (4 * MIB);
    let zapis = skuska::zapisovatelnost(d, stred, BLOK_SKUSKY, semeno, true);
    v.zapis = zapis.slovo();
    if zapis != skuska::Zapis::Ano {
        return Ok(v);
    }
    let prerusene = || io::Error::new(io::ErrorKind::Interrupted, "zrušené");
    let dlzka = MERANIE.min(hlasena / 4) / BLOK_SKUSKY * BLOK_SKUSKY;
    let t = skuska::zmeraj_citanie(d, 0, dlzka, MIB, &mut |h, s| pokracuj((h * 100 / s.max(1)) as u16))?;
    v.citanie_mbs = skuska::rychlost_mbs(dlzka, t);
    // zápis: pôvodný obsah do pamäte, meranie, vrátenie (aj pri chybe merania)
    let mut povodne = vec![0u8; dlzka as usize];
    citaj_na(d, stred, &mut povodne)?;
    let meranie = skuska::zmeraj_zapis(d, stred, dlzka, MIB, semeno, &mut |h, s| {
        pokracuj(100 + (h * 150 / s.max(1)) as u16)
    });
    zapis_na(d, stred, &povodne).and_then(|()| d.flush())?;
    v.zapis_mbs = skuska::rychlost_mbs(dlzka, meranie?);
    if !pokracuj(250) {
        return Err(prerusene());
    }
    let k = skuska::falosna_kapacita(d, 0, hlasena, BLOK_SKUSKY, MIEST_SKUSKY, semeno, true, &mut |h, s| {
        pokracuj(250 + (h * 750 / s.max(1)) as u16)
    })?;
    v.skutocna = k.skutocna();
    v.falosna = k.falosna(hlasena);
    v.zlych = k.zlych;
    Ok(v)
}

/// Prečo sa disk na kópiu nehodí (slovo pre Domov a denník).
pub fn nevhodny(o: &Overenie, potrebne: u64) -> Option<&'static str> {
    if o.zapis == "len_citanie" {
        Some("len_citanie")
    } else if o.zapis != "ano" {
        Some("chyba_zapisu")
    } else if o.falosna {
        Some("falosna")
    } else if o.zlych > 0 {
        Some("chybne_miesta")
    } else if o.skutocna < najmensi_ciel() {
        Some("maly")
    } else if potrebne + najmensi_ciel() - NAJMENEJ_SEKTOROV * SEKTOR + REZERVA > o.skutocna {
        Some("nezmesti")
    } else {
        None
    }
}

/// Odhad trvania klonu (s): zápis údajov a ich prečítanie dvakrát (zo zdroja a pri overení), + 20 s príprava.
pub fn odhad_s(o: &Overenie, potrebne: u64) -> u64 {
    let zapis = o.zapis_mbs.max(0.5) * 1e6;
    let citanie = o.citanie_mbs.max(1.0) * 1e6;
    (potrebne as f64 / zapis + 2.0 * potrebne as f64 / citanie) as u64 + 20
}

// ---------------------------------------------------------------- tempo (teplo)

/// Prečo klon stojí.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pauza {
    /// krabička je horúca
    Teplo,
    /// zápis kľúča prudko spomalil (pravdepodobne horúci radič kľúča – hypotéza)
    Kluc,
}

impl Pauza {
    pub fn slovo(self) -> &'static str {
        match self {
            Pauza::Teplo => "teplo",
            Pauza::Kluc => "kluc",
        }
    }
}

/// Rozhodnutie o tempe po dávke a v pauze.
#[derive(Debug, Default)]
pub struct Tempo {
    teplo: bool,
    rychlosti: Vec<f64>,
    pomalych: u32,
    pauza_kluca: Option<Instant>,
}

impl Tempo {
    /// Po dávke: teplota krabičky, cieľ strážcu a rýchlosť zápisu dávky (MB/s). `Some` = pauza.
    pub fn po_davke(
        &mut self,
        teplota: Option<f64>,
        ciel: Option<f64>,
        mbs: Option<f64>,
        teraz: Instant,
    ) -> Option<Pauza> {
        let ciel = ciel.unwrap_or(CIEL_BEZ_STRAZCU);
        if teplota.is_some_and(|t| t >= ciel + PAUZA_NAD_CIELOM) {
            self.teplo = true;
            return Some(Pauza::Teplo);
        }
        if let Some(r) = mbs.filter(|r| r.is_finite() && *r > 0.0) {
            if self.rychlosti.len() < 4 {
                self.rychlosti.push(r);
            } else {
                let mut v = self.rychlosti.clone();
                v.sort_by(f64::total_cmp);
                let zaklad = (v[1] + v[2]) / 2.0;
                self.pomalych = if r < zaklad / 3.0 { self.pomalych + 1 } else { 0 };
                if self.pomalych >= 2
                    && self.pauza_kluca.is_none_or(|t| teraz.duration_since(t) >= ODSTUP_PAUZY_KLUCA)
                {
                    self.pomalych = 0;
                    self.pauza_kluca = Some(teraz);
                    return Some(Pauza::Kluc);
                }
            }
        }
        None
    }

    /// V pauze pre teplo: smie sa pokračovať?
    pub fn moze_pokracovat(&mut self, teplota: Option<f64>, ciel: Option<f64>) -> bool {
        let ciel = ciel.unwrap_or(CIEL_BEZ_STRAZCU);
        if teplota.is_none_or(|t| t <= ciel + POKRACUJ_NAD_CIELOM) {
            self.teplo = false;
        }
        !self.teplo
    }
}

/// Teplota a cieľ strážcu z `/run/sklenik/teplo` (`teplota=…`, `ciel=…`).
pub fn z_rozpoctu(t: &str, k: &str) -> Option<f64> {
    t.lines().find_map(|r| r.strip_prefix(k)?.strip_prefix('=')?.trim().parse().ok())
}

// ---------------------------------------------------------------- stavový automat (proces 1)

/// Správa vlákna klonu.
#[derive(Debug, Clone, PartialEq)]
pub enum Sprava {
    Priebeh {
        faza: Faza,
        promile: u16,
        teplota: Option<f64>,
        pauza: Option<Pauza>,
    },
    /// šetrné overenie hotové: (overenie, bajtov údajov zdroja) alebo chyba
    Overene(Result<(Overenie, u64), String>),
    /// klon hotový (trvanie s) alebo chyba
    Hotovo(Result<(Vysledok, u64), String>),
}

/// Príkaz pre vlákno klonu (vykoná ho proces 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prikaz {
    Overit(Disk),
    Klonovat(Disk),
    Zrus,
}

/// Výstup automatu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Vystup {
    /// riadok pre Domov (`OTAZKA …`, `OTAZKA_ZAVRI …`)
    Domovu(String),
    /// riadok denníka a zberaču (`KLON …`)
    Dennik(String),
    Prikaz(Prikaz),
}

/// Na čo krabička spúšťa: karta (01, RPi) alebo USB kľúč (02) – text „vymeňte kartu / USB kľúč“.
pub fn nosic(spustaci: Option<&str>) -> &'static str {
    if spustaci.is_some_and(|s| s.trim_start_matches("/dev/").starts_with("sd")) { "kluc" } else { "karta" }
}

#[derive(Debug, Clone)]
enum Stav {
    Nic,
    Ponuka { disk: Disk },
    Overuje { disk: Disk, promile: u16 },
    Vysledok { disk: Disk, dovod: Option<&'static str> },
    Potvrdenie { disk: Disk },
    Kopiruje { disk: Disk, promile: u16, faza: Faza, teplota: Option<f64>, pauza: Option<Pauza>, od: Instant },
    Koniec,
}

/// Automat klonu v procese 1 – čistý, čas zvonka (skúšky bez vlákien).
#[derive(Debug)]
pub struct Automat {
    stav: Stav,
    id: u64,
    /// otázka na obrazovke a kedy odišla
    otazka: Option<(Otazka, Instant)>,
    /// od kedy čaká otázka alebo výsledok
    od: Instant,
    /// mená diskov z posledného prehľadu (`None` = ešte nebol – disky pri štarte sa neponúkajú)
    zname: Option<Vec<String>>,
    /// disky, ktoré človek odmietol (do odpojenia)
    odmietnute: Vec<String>,
    /// nový vhodný disk čaká, kým Domov bude môcť ukázať otázku
    caka: Option<(Disk, Instant)>,
    spustaci: Option<String>,
}

impl Automat {
    pub fn novy(spustaci: Option<&str>, teraz: Instant) -> Automat {
        Automat {
            stav: Stav::Nic,
            id: 0,
            otazka: None,
            od: teraz,
            zname: None,
            odmietnute: Vec::new(),
            caka: None,
            spustaci: spustaci.map(|s| s.trim_start_matches("/dev/").to_string()),
        }
    }

    /// Je klon v behu (otázka, overenie, kopírovanie, výsledok na obrazovke)? Vtedy je to činnosť človeka (obraz
    /// nezhasne, meranie pri nečinnosti a Hýfa počkajú).
    pub fn aktivny(&self) -> bool {
        !matches!(self.stav, Stav::Nic)
    }

    /// Zapisuje sa / overuje sa disk – aktualizácia nesmie sťahovať ani reštartovať.
    pub fn pracuje(&self) -> bool {
        matches!(self.stav, Stav::Overuje { .. } | Stav::Kopiruje { .. })
    }

    pub fn spustaci(&self) -> Option<&str> {
        self.spustaci.as_deref()
    }

    fn otazka(&mut self, o: Otazka, teraz: Instant, v: &mut Vec<Vystup>) {
        v.push(Vystup::Domovu(o.riadok()));
        self.otazka = Some((o, teraz));
    }

    fn nova_otazka(&mut self, druh: &'static str) -> Otazka {
        self.id += 1;
        Otazka::nova(self.id, druh)
    }

    fn zavri(&mut self, teraz: Instant, v: &mut Vec<Vystup>) {
        if let Some((o, _)) = self.otazka.take() {
            v.push(Vystup::Domovu(crate::otazka::riadok_zavri(o.id)));
        }
        self.stav = Stav::Nic;
        self.od = teraz;
    }

    fn koniec(&mut self, o: Otazka, teraz: Instant, v: &mut Vec<Vystup>) {
        self.stav = Stav::Koniec;
        self.od = teraz;
        self.otazka(o, teraz, v);
    }

    /// Prehľad diskov po udalosti jadra (pripojenie, odpojenie). `posudok` = [`posud`] a totožnosť každého disku.
    pub fn disky(&mut self, d: Vec<(Disk, Result<(), Vylucenie>)>, teraz: Instant) -> Vec<Vystup> {
        let mut v = Vec::new();
        let mena: Vec<String> = d.iter().map(|(x, _)| x.meno.clone()).collect();
        let Some(zname) = self.zname.replace(mena.clone()) else {
            // prvý prehľad (štart): tieto disky sa neponúkajú
            return v;
        };
        // odpojené
        self.odmietnute.retain(|m| mena.contains(m));
        if self.caka.as_ref().is_some_and(|(c, _)| !mena.contains(&c.meno)) {
            self.caka = None;
        }
        let aktualny = match &self.stav {
            Stav::Ponuka { disk }
            | Stav::Overuje { disk, .. }
            | Stav::Vysledok { disk, .. }
            | Stav::Potvrdenie { disk }
            | Stav::Kopiruje { disk, .. } => Some(disk.clone()),
            _ => None,
        };
        if let Some(disk) = aktualny
            && !d.iter().any(|(x, _)| x.meno == disk.meno && x.bajtov == disk.bajtov)
        {
            let pracoval = self.pracuje();
            v.push(Vystup::Dennik(format!(
                "KLON odpojený disk {} – {}",
                disk.meno,
                if pracoval { "klon zastavený, disk je neplatný" } else { "otázka zavretá" }
            )));
            if pracoval {
                v.push(Vystup::Prikaz(Prikaz::Zrus));
                let o = self.nova_otazka("klon_chyba").s("dovod", "odpojeny");
                self.koniec(o, teraz, &mut v);
            } else {
                self.zavri(teraz, &mut v);
            }
        }
        // nové
        for (disk, posudok) in d {
            if zname.contains(&disk.meno) {
                continue;
            }
            match posudok {
                Ok(()) if self.spustaci.is_none() => v.push(Vystup::Dennik(format!(
                    "KLON nový disk {} – nevie sa, z ktorého disku krabička beží (SKLENIK.TXT) – klon sa neponúka",
                    disk.meno
                ))),
                // H327: na disku sú (alebo môžu byť) údaje človeka – nič sa neponúka samo
                Ok(()) if !disk.prazdny => v.push(Vystup::Dennik(format!(
                    "KLON nový disk {} {} – nie je prázdny, kópia systému sa neponúka (len z Nastavení)",
                    disk.meno,
                    gb(disk.bajtov)
                ))),
                Ok(()) => {
                    v.push(Vystup::Dennik(format!(
                        "KLON nový disk {} {} ({}) – prázdny, vhodný cieľ, ponuka na TV",
                        disk.meno,
                        gb(disk.bajtov),
                        if disk.popis.is_empty() { "bez mena" } else { &disk.popis }
                    )));
                    self.caka = Some((disk, teraz));
                }
                Err(e) => v.push(Vystup::Dennik(format!(
                    "KLON nový disk {} {} – nie je cieľ ({})",
                    disk.meno,
                    gb(disk.bajtov),
                    e.slovo()
                ))),
            }
        }
        v
    }

    /// **H327 – žiadosť z Nastavení („Kópia systému“).** `d` = čerstvý prehľad diskov s posudkom ([`posud`],
    /// totožnosť). Ponuka vznikne, len keď je vhodný **práve jeden** disk – pri viacerých sa nevyberá (človek
    /// nevie, ktorý by sa zmazal). `od_cloveka` = žiadosť prešla bránou človeka (Hýfa kópiu nezačne). Disk s údajmi
    /// dostane v otázke `udaje=1` – Domov povie hneď v prvom kroku, že sa celý zmaže.
    pub fn z_nastaveni(
        &mut self,
        d: Vec<(Disk, Result<(), Vylucenie>)>,
        od_cloveka: bool,
        teraz: Instant,
    ) -> Vec<Vystup> {
        let mut v = Vec::new();
        if !od_cloveka {
            v.push(Vystup::Dennik("KLON žiadosť z Nastavení bez klávesu človeka (robot?) – zahodená".into()));
            return v;
        }
        if !matches!(self.stav, Stav::Nic) {
            v.push(Vystup::Dennik(
                "KLON žiadosť z Nastavení – kópia systému už beží alebo čaká na odpoveď".into(),
            ));
            return v;
        }
        self.zname = Some(d.iter().map(|(x, _)| x.meno.clone()).collect());
        self.caka = None;
        let mut vhodne: Vec<Disk> = d.into_iter().filter(|(_, p)| p.is_ok()).map(|(x, _)| x).collect();
        let dovod = match (self.spustaci.is_some(), vhodne.len()) {
            (false, _) => Some("spustaci"),
            (true, 0) => Some("ziadny"),
            (true, 1) => None,
            (true, _) => Some("viac"),
        };
        if let Some(dovod) = dovod {
            v.push(Vystup::Dennik(format!(
                "KLON žiadosť z Nastavení – nič sa neponúka ({dovod}, vhodných diskov {})",
                vhodne.len()
            )));
            let o = self.nova_otazka("klon_ziadny").s("dovod", dovod);
            self.koniec(o, teraz, &mut v);
            return v;
        }
        let Some(disk) = vhodne.pop() else { return v };
        v.push(Vystup::Dennik(format!(
            "KLON žiadosť z Nastavení – disk {} {} ({}), {}",
            disk.meno,
            gb(disk.bajtov),
            if disk.popis.is_empty() { "bez mena" } else { &disk.popis },
            if disk.prazdny { "prázdny" } else { "sú na ňom údaje – otázka na to upozorní" }
        )));
        self.odmietnute.retain(|m| *m != disk.meno);
        let o = self
            .nova_otazka("klon_najdeny")
            .s("model", &disk.popis)
            .s("bajtov", disk.bajtov)
            .s("nosic", nosic(self.spustaci.as_deref()))
            .s("zdroj", "nastavenia")
            .s("udaje", u8::from(!disk.prazdny));
        self.stav = Stav::Ponuka { disk };
        self.od = teraz;
        self.otazka(o, teraz, &mut v);
        v
    }

    /// Odpoveď Domova. `od_cloveka` = prešla bránou človeka (Hýfa nič nespustí).
    pub fn odpoved(&mut self, id: u64, volba: &str, od_cloveka: bool, teraz: Instant) -> Vec<Vystup> {
        let mut v = Vec::new();
        if self.otazka.as_ref().is_none_or(|(o, _)| o.id != id) {
            return v;
        }
        let zrusit = matches!(volba, "nie" | "zrusit" | "zastavit" | "ok" | "zavri" | crate::otazka::SPAT);
        if !zrusit && !od_cloveka {
            v.push(Vystup::Dennik(format!("KLON odpoveď „{volba}“ bez klávesu človeka (robot?) – zahodená")));
            return v;
        }
        match (self.stav.clone(), volba) {
            (Stav::Ponuka { disk }, "overit") => {
                v.push(Vystup::Dennik(format!("KLON 1. potvrdenie – šetrné overenie disku {}", disk.meno)));
                v.push(Vystup::Prikaz(Prikaz::Overit(disk.clone())));
                let o = self
                    .nova_otazka("klon_overuje")
                    .s("model", &disk.popis)
                    .s("bajtov", disk.bajtov)
                    .s("priebeh", 0);
                self.stav = Stav::Overuje { disk, promile: 0 };
                self.od = teraz;
                self.otazka(o, teraz, &mut v);
            }
            (Stav::Ponuka { disk }, _) => {
                v.push(Vystup::Dennik(format!("KLON ponuka odmietnutá ({volba}) – disk {}", disk.meno)));
                self.odmietnute.push(disk.meno);
                self.zavri(teraz, &mut v);
            }
            (Stav::Overuje { disk, .. }, "zrusit" | crate::otazka::SPAT) => {
                v.push(Vystup::Prikaz(Prikaz::Zrus));
                v.push(Vystup::Dennik("KLON overenie zrušené človekom".into()));
                self.odmietnute.push(disk.meno);
                self.zavri(teraz, &mut v);
            }
            (Stav::Vysledok { disk, dovod: None, .. }, "pokracovat") => {
                let o = self.nova_otazka("klon_potvrd").s("model", &disk.popis).s("bajtov", disk.bajtov);
                self.stav = Stav::Potvrdenie { disk };
                self.od = teraz;
                self.otazka(o, teraz, &mut v);
            }
            (Stav::Vysledok { disk, .. } | Stav::Potvrdenie { disk }, _) if volba != "potvrdzujem" => {
                v.push(Vystup::Dennik(format!(
                    "KLON zrušené pred zápisom ({volba}) – disk {} sa nezmenil",
                    disk.meno
                )));
                self.odmietnute.push(disk.meno);
                self.zavri(teraz, &mut v);
            }
            (Stav::Potvrdenie { disk }, "potvrdzujem") => {
                v.push(Vystup::Dennik(format!(
                    "KLON 2. potvrdenie – klon na {} {} ({}) začína",
                    disk.meno,
                    gb(disk.bajtov),
                    disk.popis
                )));
                v.push(Vystup::Prikaz(Prikaz::Klonovat(disk.clone())));
                let o = self.nova_otazka("klon_kopiruje").s("faza", Faza::Priprava.slovo()).s("priebeh", 0);
                self.stav = Stav::Kopiruje {
                    disk,
                    promile: 0,
                    faza: Faza::Priprava,
                    teplota: None,
                    pauza: None,
                    od: teraz,
                };
                self.od = teraz;
                self.otazka(o, teraz, &mut v);
            }
            (Stav::Kopiruje { .. }, "zastavit") => {
                v.push(Vystup::Prikaz(Prikaz::Zrus));
                v.push(Vystup::Dennik("KLON zastavený človekom – disk ostane neplatný".into()));
            }
            (Stav::Koniec, _) => self.zavri(teraz, &mut v),
            _ => {}
        }
        v
    }

    /// Správa vlákna.
    pub fn sprava(&mut self, s: Sprava, teraz: Instant) -> Vec<Vystup> {
        let mut v = Vec::new();
        match (self.stav.clone(), s) {
            (Stav::Overuje { disk, .. }, Sprava::Priebeh { promile, .. }) => {
                self.stav = Stav::Overuje { disk, promile };
            }
            (Stav::Overuje { disk, .. }, Sprava::Overene(Ok((o, potrebne)))) => {
                let dovod = nevhodny(&o, potrebne);
                v.push(Vystup::Dennik(format!(
                    "KLON overenie {}: kapacita {} (skutočná {}{}) zápis {:.1} MB/s čítanie {:.1} MB/s \
                     zapisovatelny={} zlych={} údajov {} – {}",
                    disk.meno,
                    gb(o.hlasena),
                    gb(o.skutocna),
                    if o.falosna { ", FALOŠNÁ" } else { "" },
                    o.zapis_mbs,
                    o.citanie_mbs,
                    o.zapis,
                    o.zlych,
                    gb(potrebne),
                    dovod.unwrap_or("vhodný")
                )));
                let ot = self
                    .nova_otazka("klon_vysledok")
                    .s("model", &disk.popis)
                    .s("bajtov", o.hlasena)
                    .s("skutocne", o.skutocna)
                    .s("falosna", u8::from(o.falosna))
                    .s("zapis", (o.zapis_mbs * 10.0).round() as u64)
                    .s("citanie", (o.citanie_mbs * 10.0).round() as u64)
                    .s("zapisovatelny", o.zapis)
                    .s("potrebne", potrebne)
                    .s("odhad_s", odhad_s(&o, potrebne))
                    .s("dovod", dovod.unwrap_or("-"));
                self.stav = Stav::Vysledok { disk, dovod };
                self.od = teraz;
                self.otazka(ot, teraz, &mut v);
            }
            (Stav::Overuje { disk, .. }, Sprava::Overene(Err(e))) => {
                v.push(Vystup::Dennik(format!("KLON overenie {} zlyhalo: {e}", disk.meno)));
                self.odmietnute.push(disk.meno);
                let o = self.nova_otazka("klon_chyba").s("dovod", "overenie").s("sprava", e);
                self.koniec(o, teraz, &mut v);
            }
            (Stav::Kopiruje { disk, od, .. }, Sprava::Priebeh { faza, promile, teplota, pauza }) => {
                let predtym = match &self.stav {
                    Stav::Kopiruje { pauza, .. } => *pauza,
                    _ => None,
                };
                if pauza != predtym {
                    v.push(Vystup::Dennik(match pauza {
                        Some(p) => format!(
                            "KLON pauza ({}) pri {:.0} %, teplota {}",
                            p.slovo(),
                            f64::from(promile) / 10.0,
                            teplota.map_or("?".into(), |t| format!("{t:.1} °C"))
                        ),
                        None => "KLON pokračuje po pauze".into(),
                    }));
                }
                self.stav = Stav::Kopiruje { disk, promile, faza, teplota, pauza, od };
            }
            (Stav::Kopiruje { disk, od, .. }, Sprava::Hotovo(Ok((r, trvanie_s)))) => {
                v.push(Vystup::Dennik(format!(
                    "KLON hotovo na {} ({}): {} súborov, {}, CRC-32 overené (súčet {:08X}), oddiel 2 = {}, {} s{}",
                    disk.meno,
                    disk.popis,
                    r.suborov,
                    gb(r.bajtov),
                    r.sucet,
                    gb(u64::from(r.plan.p2.dlzka) * SEKTOR),
                    trvanie_s.max(teraz.duration_since(od).as_secs()),
                    if r.vynechane.is_empty() {
                        String::new()
                    } else {
                        format!(", vynechané poškodené: {}", r.vynechane.len())
                    }
                )));
                let o = self
                    .nova_otazka("klon_hotovo")
                    .s("suborov", r.suborov)
                    .s("bajtov", r.bajtov)
                    .s("vynechane", r.vynechane.len())
                    .s("nosic", nosic(self.spustaci.as_deref()));
                self.koniec(o, teraz, &mut v);
            }
            (Stav::Kopiruje { disk, .. }, Sprava::Hotovo(Err(e))) => {
                v.push(Vystup::Dennik(format!(
                    "KLON na {} sa nedokončil: {e} – disk je neplatný",
                    disk.meno
                )));
                let dovod =
                    if e.contains("prerušené") || e.contains("zrušené") { "zastaveny" } else { "zapis" };
                let o = self.nova_otazka("klon_chyba").s("dovod", dovod).s("sprava", e);
                self.koniec(o, teraz, &mut v);
            }
            _ => {}
        }
        v
    }

    /// Krok hlavnej slučky: odložená ponuka (keď `domov_moze` – Domov beží, nehrá film ani hybrid), lehoty,
    /// opakovanie otázky a priebeh pre Domov.
    pub fn krok(&mut self, teraz: Instant, domov_moze: bool) -> Vec<Vystup> {
        let mut v = Vec::new();
        if matches!(self.stav, Stav::Nic)
            && let Some((disk, kedy)) = self.caka.take()
        {
            if self.odmietnute.contains(&disk.meno) {
            } else if domov_moze {
                let o = self
                    .nova_otazka("klon_najdeny")
                    .s("model", &disk.popis)
                    .s("bajtov", disk.bajtov)
                    .s("nosic", nosic(self.spustaci.as_deref()));
                self.stav = Stav::Ponuka { disk };
                self.od = teraz;
                self.otazka(o, teraz, &mut v);
                return v;
            } else if teraz.duration_since(kedy) < LEHOTA_OTAZKY {
                self.caka = Some((disk, kedy));
            } else {
                v.push(Vystup::Dennik(format!(
                    "KLON ponuka pre {} neodišla – Domov nebol voľný 10 min",
                    disk.meno
                )));
            }
        }
        let caka_na_cloveka =
            matches!(self.stav, Stav::Ponuka { .. } | Stav::Vysledok { .. } | Stav::Potvrdenie { .. });
        if caka_na_cloveka && teraz.duration_since(self.od) >= LEHOTA_OTAZKY {
            v.push(Vystup::Dennik("KLON otázka bez odpovede 10 min – zavretá, disk sa nezmenil".into()));
            if let Stav::Ponuka { disk } | Stav::Vysledok { disk, .. } | Stav::Potvrdenie { disk } =
                &self.stav
            {
                self.odmietnute.push(disk.meno.clone());
            }
            self.zavri(teraz, &mut v);
            return v;
        }
        if matches!(self.stav, Stav::Koniec) && teraz.duration_since(self.od) >= LEHOTA_VYSLEDKU {
            self.zavri(teraz, &mut v);
            return v;
        }
        // priebeh a opakovanie
        if let Some((stara, kedy)) = self.otazka.clone() {
            let nova = self.otazka_priebehu(&stara, teraz);
            match nova {
                Some(n) if n != stara && teraz.duration_since(kedy) >= PRIEBEH_KAZDYCH => {
                    self.otazka(n, teraz, &mut v)
                }
                _ if teraz.duration_since(kedy) >= OPAKOVANIE => {
                    let o = nova.unwrap_or(stara);
                    self.otazka(o, teraz, &mut v);
                }
                _ => {}
            }
        }
        v
    }

    /// Otázka s aktuálnym priebehom (overenie, kopírovanie) – to isté `id` a druh; inak `None`.
    fn otazka_priebehu(&self, stara: &Otazka, teraz: Instant) -> Option<Otazka> {
        let o = Otazka::nova(stara.id, stara.druh);
        match &self.stav {
            Stav::Overuje { disk, promile } => {
                Some(o.s("model", &disk.popis).s("bajtov", disk.bajtov).s("priebeh", promile))
            }
            Stav::Kopiruje { promile, faza, teplota, pauza, od, .. } => {
                let ubehlo = teraz.duration_since(*od).as_secs();
                let p = u64::from((*promile).min(1000));
                let zostava = if p >= 20 { ubehlo * (1000 - p) / p } else { 0 };
                Some(
                    o.s("faza", faza.slovo())
                        .s("priebeh", p)
                        .s("zostava_s", zostava)
                        .s("teplota", teplota.map_or("-".into(), |t| format!("{t:.0}")))
                        .s("pauza", pauza.map_or("-", Pauza::slovo)),
                )
            }
            _ => None,
        }
    }

    /// Kedy sa má hlavná slučka prebudiť (priebeh, opakovanie, lehoty).
    pub fn termin(&self, teraz: Instant) -> Option<Instant> {
        match self.stav {
            Stav::Nic if self.caka.is_some() => Some(teraz + Duration::from_secs(1)),
            Stav::Nic => None,
            Stav::Overuje { .. } | Stav::Kopiruje { .. } => Some(teraz + PRIEBEH_KAZDYCH),
            _ => Some(teraz + OPAKOVANIE),
        }
    }
}

/// Veľkosť v GB (10⁹, ako na obale karty) s jedným desatinným miestom.
pub fn gb(b: u64) -> String {
    format!("{:.1} GB", b as f64 / 1e9)
}

// ---------------------------------------------------------------- Linux: zariadenia a vlákna

#[cfg(target_os = "linux")]
pub mod linux {
    //! Otváranie diskov a vlákno klonu v procese 1.

    use super::*;
    use std::fs::{File, OpenOptions};
    use std::os::unix::fs::OpenOptionsExt;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{self, Receiver, Sender};

    /// `O_EXCL` pre blokové zariadenie – otvorenie zlyhá, keď je disk alebo jeho oddiel pripojený (a kým je otvorený,
    /// jadro ho nepripojí).
    const O_EXCL: i32 = 0o200;

    /// Blokové zariadenie: `flush` = zápis na médium (`fdatasync`) a zahodenie vyrovnávacej pamäte
    /// (`POSIX_FADV_DONTNEED`) – nasledujúce čítanie ide z média (overenie, skúška falošnej kapacity).
    #[derive(Debug)]
    pub struct Zariadenie(pub File);

    impl Read for Zariadenie {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            self.0.read(b)
        }
    }
    impl Write for Zariadenie {
        fn write(&mut self, d: &[u8]) -> io::Result<usize> {
            self.0.write(d)
        }
        fn flush(&mut self) -> io::Result<()> {
            self.0.sync_data()?;
            crate::sys::zabudni_v_pamati(&self.0);
            Ok(())
        }
    }
    impl Seek for Zariadenie {
        fn seek(&mut self, p: SeekFrom) -> io::Result<u64> {
            self.0.seek(p)
        }
    }

    /// Otvorí **cieľ** na zápis – znova overí, že je to disk USB (`sd…`, cesta cez USB), nie spúšťací, nepripojený,
    /// s rovnakou veľkosťou ako pri potvrdení; výlučne (`O_EXCL`).
    pub fn otvor_ciel(d: &Disk, spustaci: Option<&str>) -> Result<Zariadenie, String> {
        let teraz =
            disky(Path::new("/")).into_iter().find(|x| x.meno == d.meno).ok_or("disk už nie je pripojený")?;
        if teraz.bajtov != d.bajtov || teraz.popis != d.popis {
            return Err("na mieste disku je iný disk – nič sa nezapísalo".into());
        }
        let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
        posud(&teraz, spustaci, &mounts).map_err(|e| format!("disk nie je cieľ ({})", e.slovo()))?;
        if !d.meno.starts_with("sd") || !teraz.usb {
            return Err("nie je disk USB".into());
        }
        let f = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(O_EXCL)
            .open(format!("/dev/{}", d.meno))
            .map_err(|e| format!("disk sa nedá otvoriť výlučne: {e}"))?;
        // H327: totožnosť ešte raz tesne pred zápisom – medzi ponukou a potvrdením ubehnú minúty a spúšťací kľúč sa
        // po resete USB môže ohlásiť pod iným menom (H189). Bez známeho spúšťacieho disku sa nezapisuje vôbec.
        let spustaci = spustaci.ok_or("nevie sa, z ktorého disku krabička beží – nič sa nezapísalo")?;
        let mut f = f;
        let nas = File::open(format!("/dev/{}", spustaci.trim_start_matches("/dev/")))
            .ok()
            .and_then(|mut z| totoznost(&mut z));
        if nas.is_none() {
            return Err("totožnosť spúšťacieho disku sa nedá prečítať – nič sa nezapísalo".into());
        }
        if je_ten_isty(totoznost(&mut f), nas) {
            return Err(
                "disk má totožnosť spúšťacieho disku (je to on alebo jeho kópia) – nič sa nezapísalo".into(),
            );
        }
        Ok(Zariadenie(f))
    }

    /// Otvorí zdroj (spúšťací disk) len na čítanie: najprv všetko na disky (`sync`), potom zahodí vyrovnávaciu
    /// pamäť zariadenia – čítanie ide z média, aj súbory, ktoré pripojený oddiel práve zapísal.
    pub fn otvor_zdroj(spustaci: &str) -> Result<Zariadenie, String> {
        crate::sys::zapis_vyrovnavacie();
        let f = File::open(format!("/dev/{}", spustaci.trim_start_matches("/dev/")))
            .map_err(|e| format!("spúšťací disk: {e}"))?;
        crate::sys::zabudni_v_pamati(&f);
        Ok(Zariadenie(f))
    }

    fn teplota() -> (Option<f64>, Option<f64>) {
        let r = std::fs::read_to_string("/run/sklenik/teplo").unwrap_or_default();
        let t = z_rozpoctu(&r, "teplota").or_else(|| {
            std::fs::read_to_string("/sys/class/thermal/thermal_zone0/temp")
                .ok()
                .and_then(|t| t.trim().parse::<f64>().ok())
                .map(|m| m / 1000.0)
        });
        (t, z_rozpoctu(&r, "ciel"))
    }

    fn semeno() -> u64 {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(7, |d| d.as_nanos() as u64);
        t ^ 0x9E37_79B9_7F4A_7C15
    }

    /// H327: najdlhšie čakanie hlavnej slučky na prečítanie obsahu jedného nového disku (zdravý disk odpovie do
    /// desatín sekundy; kratšie ako strážny časovač).
    const LEHOTA_OBSAHU: Duration = Duration::from_secs(3);

    /// Klon v procese 1: automat, vlákno a brána človeka.
    #[derive(Debug)]
    pub struct KlonVKlici {
        pub automat: Automat,
        pub brana: crate::otazka::BranaCloveka,
        rx: Option<Receiver<Sprava>>,
        zrus: Arc<AtomicBool>,
        prehlad: bool,
    }

    impl KlonVKlici {
        pub fn novy(spustaci: Option<&str>) -> KlonVKlici {
            let mut k = KlonVKlici {
                automat: Automat::novy(spustaci, Instant::now()),
                brana: Default::default(),
                rx: None,
                zrus: Arc::new(AtomicBool::new(false)),
                prehlad: true,
            };
            // prvý prehľad hneď: disky pri štarte sa neponúkajú
            let _ = k.prehlad();
            k
        }

        /// Udalosť jadra (pripojenie, odpojenie) – v najbližšom kroku nový prehľad diskov.
        pub fn udalost_jadra(&mut self) {
            self.prehlad = true;
        }

        fn prehlad(&mut self) -> Vec<Vystup> {
            self.prehlad = false;
            let d = self.posudene();
            self.automat.disky(d, Instant::now())
        }

        /// **H327:** žiadosť z Nastavení („Kópia systému“) – čerstvý prehľad diskov a ponuka pre jediný vhodný.
        pub fn z_nastaveni(&mut self) -> Vec<Vystup> {
            self.prehlad = false;
            let teraz = Instant::now();
            let od_cloveka = self.brana.od_cloveka(teraz);
            let d = self.posudene();
            self.automat.z_nastaveni(d, od_cloveka, teraz)
        }

        /// Disky s posudkom ([`posud`]), totožnosťou a – pri vhodných – obsahom (H327, len čítanie).
        /// Obsah jedného disku sa číta najviac [`LEHOTA_OBSAHU`].
        fn posudene(&mut self) -> Vec<(Disk, Result<(), Vylucenie>)> {
            let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
            let spustaci = self.automat.spustaci().map(str::to_string);
            let mut d: Vec<(Disk, Result<(), Vylucenie>)> = disky(Path::new("/"))
                .into_iter()
                .map(|d| {
                    let p = posud(&d, spustaci.as_deref(), &mounts);
                    (d, p)
                })
                .collect();
            // tá istá karta pod iným menom (reset USB) alebo jej kópia – nikdy cieľ (číta sa len pri vhodnom disku)
            if d.iter().any(|(_, p)| p.is_ok()) {
                let ident =
                    |m: &str| File::open(format!("/dev/{m}")).ok().and_then(|mut f| totoznost(&mut f));
                if let Some(z) = spustaci.as_deref().and_then(ident) {
                    for (x, p) in d.iter_mut().filter(|(_, p)| p.is_ok()) {
                        if ident(&x.meno) == Some(z) {
                            *p = Err(Vylucenie::Spustaci);
                        }
                    }
                }
            }
            // H327: obsah vhodných diskov – sama sa ponúkne len kópia na úplne prázdny disk. Číta sa najviac pár MiB,
            // vo vlastnom vlákne s lehotou (R215): chorý disk, ktorý neodpovedá, nezastaví hlavnú slučku (strážny
            // časovač 15 s) – bez odpovede v lehote sa berie ako disk s údajmi
            for (x, _) in d.iter_mut().filter(|(_, p)| p.is_ok()) {
                let (cesta, sektorov) = (format!("/dev/{}", x.meno), x.bajtov / SEKTOR);
                x.prazdny = crate::uloziska::na_pozadi("klon-obsah", move || {
                    File::open(cesta).is_ok_and(|mut f| oddiel::obsah_disku(&mut f, sektorov).je_prazdny())
                })
                .pockaj(LEHOTA_OBSAHU)
                .unwrap_or(false);
            }
            d
        }

        /// Krok hlavnej slučky: prehľad diskov po udalosti, správy vlákna, odpovede Domova, automat, príkazy.
        pub fn krok(&mut self, domov_moze: bool, odpovede: Vec<String>) -> Vec<Vystup> {
            let teraz = Instant::now();
            let mut v = Vec::new();
            if self.prehlad {
                v.extend(self.prehlad());
            }
            let mut spravy = Vec::new();
            if let Some(rx) = &self.rx {
                while let Ok(s) = rx.try_recv() {
                    spravy.push(s);
                }
            }
            for s in spravy {
                if matches!(s, Sprava::Overene(_) | Sprava::Hotovo(_)) {
                    self.rx = None;
                }
                v.extend(self.automat.sprava(s, teraz));
            }
            for r in odpovede {
                if let Some((id, volba)) = crate::otazka::odpoved_z_riadku(&r) {
                    let od_cloveka = self.brana.od_cloveka(teraz);
                    v.extend(self.automat.odpoved(id, &volba, od_cloveka, teraz));
                }
            }
            v.extend(self.automat.krok(teraz, domov_moze));
            let mut vysledok = Vec::with_capacity(v.len());
            for x in v {
                match x {
                    Vystup::Prikaz(p) => {
                        if let Some(r) = self.vykonaj(p) {
                            vysledok.push(Vystup::Dennik(r));
                        }
                    }
                    x => vysledok.push(x),
                }
            }
            vysledok
        }

        fn vykonaj(&mut self, p: Prikaz) -> Option<String> {
            match p {
                Prikaz::Zrus => {
                    self.zrus.store(true, Ordering::SeqCst);
                    None
                }
                Prikaz::Overit(d) => self.spusti("klon-overenie", d, false),
                Prikaz::Klonovat(d) => self.spusti("klon", d, true),
            }
        }

        fn spusti(&mut self, meno: &str, d: Disk, klon: bool) -> Option<String> {
            let (tx, rx) = mpsc::channel();
            self.zrus = Arc::new(AtomicBool::new(false));
            let zrus = self.zrus.clone();
            let spustaci = self.automat.spustaci().map(str::to_string);
            let tx2 = tx.clone();
            let r = std::thread::Builder::new().name(meno.into()).spawn(move || {
                let _ = crate::sys::nizka_priorita();
                let s = if klon {
                    Sprava::Hotovo(vlakno_klonu(&d, spustaci.as_deref(), &zrus, &tx2))
                } else {
                    Sprava::Overene(vlakno_overenia(&d, spustaci.as_deref(), &zrus, &tx2))
                };
                let _ = tx2.send(s);
            });
            match r {
                Ok(_) => {
                    self.rx = Some(rx);
                    None
                }
                Err(e) => {
                    let s = if klon {
                        Sprava::Hotovo(Err(format!("vlákno sa nespustilo: {e}")))
                    } else {
                        Sprava::Overene(Err(format!("vlákno sa nespustilo: {e}")))
                    };
                    let _ = tx.send(s);
                    self.rx = Some(rx);
                    Some(format!("KLON vlákno sa nespustilo: {e}"))
                }
            }
        }
    }

    fn vlakno_overenia(
        d: &Disk,
        spustaci: Option<&str>,
        zrus: &AtomicBool,
        tx: &Sender<Sprava>,
    ) -> Result<(Overenie, u64), String> {
        let spustaci = spustaci.ok_or("nevie sa, z ktorého disku krabička beží")?;
        // zdroj najprv (len čítanie): rozloženie a koľko údajov sa bude kopírovať
        let mut z = otvor_zdroj(spustaci)?;
        let zdroj = rozober_zdroj(&mut z)?;
        let (a, b) = zdroj.bajtov();
        let mut c = otvor_ciel(d, Some(spustaci))?;
        let mut posledne = Instant::now();
        let o = over(&mut c, d.bajtov, semeno(), &mut |p| {
            if posledne.elapsed() >= Duration::from_millis(500) {
                posledne = Instant::now();
                let _ =
                    tx.send(Sprava::Priebeh { faza: Faza::Overenie, promile: p, teplota: None, pauza: None });
            }
            !zrus.load(Ordering::SeqCst)
        })
        .map_err(|e| if e.kind() == io::ErrorKind::Interrupted { "zrušené".into() } else { e.to_string() })?;
        Ok((o, a + b))
    }

    fn vlakno_klonu(
        d: &Disk,
        spustaci: Option<&str>,
        zrus: &AtomicBool,
        tx: &Sender<Sprava>,
    ) -> Result<(Vysledok, u64), String> {
        let zaciatok = Instant::now();
        let spustaci = spustaci.ok_or("nevie sa, z ktorého disku krabička beží")?;
        let mut z = otvor_zdroj(spustaci)?;
        let zdroj = rozober_zdroj(&mut z)?;
        let mut c = otvor_ciel(d, Some(spustaci))?;
        let spolu_b = spolu(&zdroj).max(1);
        let unix_s = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let mut tempo = Tempo::default();
        let mut posledna = (Instant::now(), 0u64);
        let mut po_davke = |faza: Faza, hotovo: u64| -> io::Result<()> {
            let prerusene = || io::Error::new(io::ErrorKind::Interrupted, "zrušené");
            if zrus.load(Ordering::SeqCst) {
                return Err(prerusene());
            }
            let promile = (hotovo.min(spolu_b) * 1000 / spolu_b) as u16;
            let (t, ciel) = teplota();
            let mbs = (faza != Faza::Kontrola && hotovo > posledna.1)
                .then(|| skuska::rychlost_mbs(hotovo - posledna.1, posledna.0.elapsed()));
            posledna = (Instant::now(), hotovo);
            let mut pauza = tempo.po_davke(t, ciel, mbs, Instant::now());
            let _ = tx.send(Sprava::Priebeh { faza, promile, teplota: t, pauza });
            let od = Instant::now();
            while let Some(p) = pauza {
                std::thread::sleep(Duration::from_secs(2));
                if zrus.load(Ordering::SeqCst) {
                    return Err(prerusene());
                }
                let (t, ciel) = teplota();
                let hotova = match p {
                    Pauza::Teplo => tempo.moze_pokracovat(t, ciel),
                    Pauza::Kluc => od.elapsed() >= PAUZA_KLUCA,
                };
                if hotova {
                    pauza = None;
                } else if od.elapsed() >= NAJDLHSIA_PAUZA {
                    return Err(io::Error::other("krabička sa 15 min neochladila – klon zastavený"));
                }
                let _ = tx.send(Sprava::Priebeh { faza, promile, teplota: t, pauza });
            }
            posledna = (Instant::now(), hotovo);
            Ok(())
        };
        let r = klonuj(&mut z, &zdroj, &mut c, d.bajtov / SEKTOR, unix_s, &mut po_davke)?;
        // posledná poistka: tabuľka oddielov z média (vyrovnávacia pamäť zahodená pri `flush`)
        if !je_platny(&mut c) {
            return Err("tabuľka oddielov kópie sa po zápise nedá prečítať".into());
        }
        Ok((r, zaciatok.elapsed().as_secs()))
    }
}

#[cfg(test)]
mod skusky;
