//! A8 – domovská obrazovka TV (Domov) na KMS s diaľkovým ovládačom a film zo zdroja (USB kľúč).
//!
//! Samostatný proces `klic --tv` (ako prehrávač – chyba v obrazovke nikdy nezastaví správcu systému, proces 1):
//! - kreslí Domov z balíka `tv` (vlákno C, Mozaika) priamo do obrazového buffra KMS; mierka podľa režimu,
//!   stupnica písma podľa veľkosti televízora z EDID (rozhranie R8);
//! - tlačidlá dostáva od správcu systému (KLÍČ) na štandardnom vstupe – riadky `CEC <kód>` a `KLAVES <kód>`
//!   (KLÍČ číta CEC aj vstupné zariadenia); bez udalosti nič nekreslí (chladný systém) – len raz za minútu hodiny;
//! - **Zdroje → USB kľúč** pripojí kľúč len na čítanie a prehrá prvý film (LÝRA – obrazovky súborov sú D3);
//!   počas filmu idú tlačidlá prehrávaču (pauza, posun, koniec), potom späť na Domov;
//! - **Vypnúť** pošle správcovi systému riadok `VYPNUT` (potvrdenie a pohotovosť TV cez CEC rieši KLÍČ).
//! - **Zdroje → Domáca sieť** otvorí server médií S3 (vlákno F, R434 – `s3::RelaciaS3`): sieť beží vo vlákne `s3`,
//!   jeho správy idú do toho istého kanála ako tlačidlá ([`Vstup`]) – slučka sa budí len tlačidlom, správou zo
//!   siete alebo minútou (chladný systém). Tokeny ani adresy servera nejdú na výstup (záznam).
//!
//! Riadky na štandardnom výstupe idú do záznamu (`TV …`, a pri filme `FILM …` ako pri skúške prehrávania).

use crate::kms::{Kms, Kreslenie};
use crate::ovladac::{self, Tlacidlo};
use crate::sys;
use orchidea_tv::kreslenie::{self, Vzhlad};
use orchidea_tv::udalosti::{Cas, Datum, DruhZdroja};
use orchidea_tv::{Akcia, Domov, Kluc, UdajeDomova, Udalost};
use orchidea_vzhlad::ikony_aplikacii::Aplikacia;
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

/// Vstup hlavnej slučky Domova: tlačidlo od správcu systému alebo správa vlákna S3 (R434) – jeden kanál.
/// Kanál drží otvorený aj vlákno S3, preto koniec vstupu od správcu systému je vlastná správa `Koniec`.
enum Vstup {
    /// tlačidlo CEC
    Tlacidlo(Tlacidlo),
    /// kláves vstupného zariadenia (kód Linuxu) – R436: pri písaní adresy servera znak, inak tlačidlo
    Klaves(u16),
    S3(crate::s3::SpravaS3),
    /// správca systému zavrel štandardný vstup – koniec Domova
    Koniec,
    /// R437: riadok výstupu prehrávača `klic --prehraj --s3`
    Prehravac(String),
    /// R437: prehrávač zavrel výstup (skončil)
    PrehravacKoniec,
}

/// Kam sa pripojí USB kľúč (len na čítanie).
const USB: &str = "/run/tv-usb";
/// Prípony filmov, ktoré LÝRA otvorí (kontajnery jadra prehrávania R5d).
const FILMY: [&str; 8] = ["mkv", "webm", "mp4", "m4v", "mov", "ts", "m2ts", "mts"];

/// Miestny čas v Česku a na Slovensku (SEČ, letný čas SELČ podľa smernice EÚ 2000/84/ES: od poslednej nedele
/// v marci 1:00 UTC do poslednej nedele v októbri 1:00 UTC). Vráti (dátum, čas) z času Unix v sekundách.
pub fn miestny_cas(unix_s: i64) -> (Datum, Cas) {
    let (r, _, _) = datum_z_dni(unix_s.div_euclid(86_400));
    let posledna_nedela = |mesiac: u32| {
        // deň v týždni 31. dňa (1 = pondelok … 7 = nedeľa), posledná nedeľa = 31 − (dw mod 7)
        let dni = dni_z_datumu(r, mesiac, 31);
        let dw = (dni + 3).rem_euclid(7) + 1;
        dni_z_datumu(r, mesiac, 31 - (dw % 7) as u32) * 86_400 + 3600
    };
    let letny = unix_s >= posledna_nedela(3) && unix_s < posledna_nedela(10);
    let t = unix_s + if letny { 7200 } else { 3600 };
    let dni = t.div_euclid(86_400);
    let (r, m2, d2) = datum_z_dni(dni);
    let sek = t.rem_euclid(86_400);
    let den_v_tyzdni = ((dni + 3).rem_euclid(7) + 1) as u8;
    (
        Datum { rok: r as u16, mesiac: m2 as u8, den: d2 as u8, den_v_tyzdni },
        Cas { hodina: (sek / 3600) as u8, minuta: (sek / 60 % 60) as u8 },
    )
}

/// Dni od 1. 1. 1970 → (rok, mesiac, deň) – gregoriánsky kalendár (algoritmus „days from civil“, H. Hinnant).
fn datum_z_dni(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let r = (yoe + era * 400 + i64::from(m <= 2)) as i32;
    (r, m, d)
}

fn dni_z_datumu(r: i32, m: u32, d: u32) -> i64 {
    let r = i64::from(r) - i64::from(m <= 2);
    let era = r.div_euclid(400);
    let yoe = r.rem_euclid(400);
    let mp = (i64::from(m) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Tlačidlo ovládača → kláves Domova (ostatné Domov nepoužíva).
pub fn kluc_domova(t: Tlacidlo) -> Option<Kluc> {
    Some(match t {
        Tlacidlo::Hore => Kluc::Hore,
        Tlacidlo::Dole => Kluc::Dole,
        Tlacidlo::Vlavo => Kluc::Vlavo,
        Tlacidlo::Vpravo => Kluc::Vpravo,
        Tlacidlo::Ok | Tlacidlo::Prehraj | Tlacidlo::PrehrajPauza => Kluc::Ok,
        Tlacidlo::Spat => Kluc::Spat,
        Tlacidlo::Domov => Kluc::Domov,
        Tlacidlo::Ponuka => Kluc::Ponuka,
        _ => return None,
    })
}

/// R436: riadok od správcu systému → vstup slučky (kláves ostáva kódom – pri písaní je z neho znak).
fn vstup_z_riadku(r: &str) -> Option<Vstup> {
    match r.trim().split_once(' ')? {
        ("KLAVES", kod) => Some(Vstup::Klaves(kod.parse().ok()?)),
        _ => tlacidlo_z_riadku(r).map(Vstup::Tlacidlo),
    }
}

/// Riadok od správcu systému (`CEC <kód>`, `KLAVES <kód>`) → tlačidlo.
pub fn tlacidlo_z_riadku(r: &str) -> Option<Tlacidlo> {
    let (druh, kod) = r.trim().split_once(' ')?;
    match druh {
        "CEC" => ovladac::z_cec(kod.parse().ok()?),
        "KLAVES" => ovladac::z_klavesu(kod.parse().ok()?),
        _ => None,
    }
}

/// Filmy v priečinku (bez podpriečinkov), zoradené podľa mena bez ohľadu na veľkosť písmen.
pub fn filmy(priecinok: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(priecinok)
        .into_iter()
        .flatten()
        .flatten()
        .map(|z| z.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| FILMY.contains(&e.to_ascii_lowercase().as_str()))
                && !p.file_name().and_then(|m| m.to_str()).is_some_and(|m| m.starts_with('.'))
        })
        .collect();
    v.sort_by_key(|p| p.file_name().map(|m| m.to_string_lossy().to_lowercase()));
    v
}

/// Oddiely USB kľúčov (`/sys/block/sd*` s `removable` alebo na zbernici USB) – `/dev/sdX1` …, inak celé zariadenie.
fn oddiely_usb() -> Vec<String> {
    let mut v = Vec::new();
    for z in std::fs::read_dir("/sys/block").into_iter().flatten().flatten() {
        let meno = z.file_name().to_string_lossy().to_string();
        if !meno.starts_with("sd") {
            continue;
        }
        let mut oddiely: Vec<String> = std::fs::read_dir(z.path())
            .into_iter()
            .flatten()
            .flatten()
            .map(|o| o.file_name().to_string_lossy().to_string())
            .filter(|o| o.starts_with(&meno))
            .collect();
        oddiely.sort();
        if oddiely.is_empty() {
            oddiely.push(meno);
        }
        v.extend(oddiely.into_iter().map(|o| format!("/dev/{o}")));
    }
    v
}

/// Pripojí USB kľúč len na čítanie (súborové systémy kľúčov: FAT, exFAT, NTFS, ext4) a vráti filmy na ňom
/// (koreň kľúča a priečinok `Filmy`). Pri ďalšom volaní pripojí znova (kľúč mohol byť vymenený).
fn filmy_na_usb() -> Result<Vec<PathBuf>, String> {
    let _ = sys::odpoj(USB);
    let _ = std::fs::create_dir_all(USB);
    let mut chyby = Vec::new();
    for o in oddiely_usb() {
        for typ in ["vfat", "exfat", "ntfs3", "ext4"] {
            match sys::pripoj(&o, USB, typ, sys::MS_RDONLY | sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC)
            {
                Ok(()) => {
                    let mut f = filmy(Path::new(USB));
                    f.extend(filmy(&Path::new(USB).join("Filmy")));
                    if !f.is_empty() {
                        return Ok(f);
                    }
                    let _ = sys::odpoj(USB);
                    chyby.push(format!("{o}: bez filmov"));
                    break;
                }
                Err(e) if e.raw_os_error() == Some(16) => {
                    chyby.push(format!("{o}: už pripojený (EBUSY)"));
                    break;
                }
                Err(_) => {}
            }
        }
    }
    Err(if chyby.is_empty() { "USB kľúč nenájdený".into() } else { chyby.join("; ") })
}

/// A14: kraje a obce SK a CZ so súradnicami (Wikidata, CC0 – `nastroje/obce_wikidata.py`, `zdroje.json`).
const OBCE: &str = include_str!("../data/obce-sk-cz.tsv");

/// Poradie písmen v abecede (čeština a slovenčina spolu): samostatné písmená č, ř, š, ž, ľ, ĺ, ŕ, ä, ô a „ch“
/// za „h“; samohlásky s dĺžňom a ď, ť, ň, ě, ů sa na prvej úrovni radia ako základné písmeno (ČSN 97 6030,
/// STN 01 0181 – zjednodušene, rovnaké pre oba jazyky).
pub fn kluc_abecedy(t: &str) -> Vec<u16> {
    const PORADIE: &str = "aäbcčdefghijklľmnoôpqrřsštuvwxyzž";
    let mut v = Vec::new();
    let mut z = t.chars().flat_map(char::to_lowercase).peekable();
    while let Some(c) = z.next() {
        let zakladne = match c {
            'á' => 'a',
            'é' | 'ě' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ů' => 'u',
            'ý' => 'y',
            'ď' => 'd',
            'ť' => 't',
            'ň' => 'n',
            'ĺ' => 'l',
            'ŕ' => 'r',
            x => x,
        };
        if zakladne == 'c' && z.peek() == Some(&'h') {
            z.next();
            // „ch“ hneď za „h“
            v.push(PORADIE.chars().position(|p| p == 'h').unwrap_or(0) as u16 * 2 + 1);
            continue;
        }
        v.push(match PORADIE.chars().position(|p| p == zakladne) {
            Some(i) => i as u16 * 2,
            None if c.is_ascii_digit() => 200 + c as u16,
            None => 1000 + (c as u32).min(60_000) as u16,
        });
    }
    v
}

/// Kraje a obce na výber miesta (Domov → Počasie): kraje krajiny jazyka prostredia najprv (čeština → CZ, inak SK
/// najprv), kraje aj obce podľa abecedy.
pub fn kraje_obce(jazyk: orchidea_tv::texty::Jazyk) -> Vec<orchidea_tv::pocasie::KrajObce> {
    kraje_obce_z(OBCE, jazyk)
}

fn kraje_obce_z(data: &str, jazyk: orchidea_tv::texty::Jazyk) -> Vec<orchidea_tv::pocasie::KrajObce> {
    use std::collections::BTreeMap;
    let prva = if jazyk == orchidea_tv::texty::Jazyk::Cestina { "CZ" } else { "SK" };
    let mut kraje: BTreeMap<(bool, Vec<u16>, String), Vec<String>> = BTreeMap::new();
    for r in data.lines().filter(|r| !r.starts_with('#')) {
        let mut c = r.split('\t');
        let (Some(krajina), Some(kraj), Some(obec)) = (c.next(), c.next(), c.next()) else { continue };
        kraje
            .entry((krajina != prva, kluc_abecedy(kraj), kraj.to_string()))
            .or_default()
            .push(obec.to_string());
    }
    kraje
        .into_iter()
        .map(|((_, _, kraj), mut obce)| {
            obce.sort_by_cached_key(|o| kluc_abecedy(o));
            orchidea_tv::pocasie::KrajObce { kraj, obce }
        })
        .collect()
}

/// Súradnice obce (šírka, dĺžka; zaokrúhlené na 0,1°) – pre službu počasia až po súhlase používateľa.
pub fn suradnice(kraj: &str, obec: &str) -> Option<(f32, f32)> {
    OBCE.lines().filter(|r| !r.starts_with('#')).find_map(|r| {
        let c: Vec<&str> = r.split('\t').collect();
        (c.len() >= 5 && c[1] == kraj && c[2] == obec)
            .then(|| Some((c[3].parse().ok()?, c[4].parse().ok()?)))?
    })
}

/// Údaje Domova pre tento okamih (A14 doplní meniny, počasie a pokračovanie; zatiaľ hodiny, zdroje a aplikácie).
fn udaje() -> UdajeDomova {
    let teraz = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (datum, cas) = miestny_cas(teraz);
    let usb = !oddiely_usb().is_empty();
    // Domáca sieť (S3, R434) sa dá otvoriť vždy – bez siete alebo servera ukáže obrazovka S3 vlastnú chybu
    // (vlastník 3. 12. 22:02 na 05 RPi 400: zdroj bol tlmený, zameranie ho preskočilo – nedal sa otvoriť)
    UdajeDomova {
        cas,
        datum,
        meniny: Vec::new(),
        pocasie: None,
        pokracovanie: Vec::new(),
        zdroje: vec![(DruhZdroja::UsbKluc, usb), (DruhZdroja::Karta, false), (DruhZdroja::DomacaSiet, true)],
        aplikacie: vec![Aplikacia::Lyra, Aplikacia::Nastavenia, Aplikacia::StavKrabicky],
    }
}

/// Obrazovka Domova na KMS.
struct Obrazovka {
    kms: Kms,
    mierka: f32,
}

impl Obrazovka {
    fn otvor() -> Result<(Obrazovka, StupnicaTv), String> {
        let mut kms = Kms::otvor().map_err(|e| format!("obrazovka (KMS): {e}"))?;
        let rezimy = kms.rezimy();
        let ri =
            crate::kms::vyber_rezim(&rezimy, crate::chlad::Ciel::Chladny).ok_or("televízor bez režimu")?;
        let r = rezimy[ri];
        // Domov v plnom rozlíšení (text a ikony ostré), 32 bitov; obnova najnižšia, akú TV ponúka (chladné)
        let k = Kreslenie { sirka: r.sirka as u32, vyska: r.vyska as u32, bitov: 32 };
        kms.nastav(ri, k).map_err(|e| format!("režim {}: {e}", r.popis()))?;
        // R8: veľkosť televízora z EDID (bajty 21, 22 základného bloku), bežná vzdialenosť
        let edid = kms.edid().unwrap_or_default();
        let (b21, b22) = (edid.get(21).copied().unwrap_or(0), edid.get(22).copied().unwrap_or(0));
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(b21, b22, VelkostPisma::Bezne));
        println!("TV obrazovka {} · EDID {b21}×{b22} cm", r.popis());
        Ok((Obrazovka { kms, mierka: r.vyska as f32 / 1080.0 }, st))
    }

    /// Nakreslí Domov a prenesie ho do obrazového buffra (XRGB8888 – farby 0xRRGGBB sú v pamäti rovnako).
    fn kresli(&mut self, d: &Domov, v: &Vzhlad) {
        let k = kreslenie::domov(d, v, self.mierka);
        self.prenes(&k);
    }

    /// Okno výberu miesta pre Počasie nad Domovom (A14).
    fn kresli_pocasie(&mut self, d: &Domov, v: &Vzhlad, w: &orchidea_tv::pocasie::OknoPocasia) {
        let k = kreslenie::prve_spustenie_pocasia(d, v, self.mierka, w);
        self.prenes(&k);
    }

    fn prenes(&mut self, k: &orchidea_vzhlad::kreslic::Kreslic) {
        let Some((pamat, riadok, w, h, _)) = self.kms.pamat() else { return };
        let (w, h) = (w as usize, h as usize);
        let (pw, ph) = (k.p.sirka, k.p.vyska);
        for y in 0..h.min(ph) {
            let ciel = &mut pamat[y * riadok..y * riadok + w.min(pw) * 4];
            for (x, b) in ciel.chunks_exact_mut(4).enumerate() {
                b.copy_from_slice(&k.p.body[y * pw + x].to_le_bytes());
            }
        }
    }
}

/// `klic --tv` – Domov na obrazovke, kým ho správca systému nezastaví (koniec vstupu). Návratový kód 0 / 1.
pub fn prikaz() -> i32 {
    // tlačidlá od správcu systému (a správy vlákna S3 – R434) v jednom kanáli
    let (tx, rx) = mpsc::channel::<Vstup>();
    let tx_s3 = tx.clone();
    let _ = std::thread::Builder::new().name("tlacidla".into()).spawn(move || {
        use std::io::BufRead;
        for r in std::io::stdin().lock().lines().map_while(Result::ok) {
            if let Some(u) = vstup_z_riadku(&r)
                && tx.send(u).is_err()
            {
                return;
            }
        }
        let _ = tx.send(Vstup::Koniec);
    });
    match beh(&rx, &tx_s3) {
        Ok(()) => 0,
        Err(e) => {
            println!("TV CHYBA {e}");
            1
        }
    }
}

/// R434: spustí vlákno S3 – karta s nastavením ORCHIDEA (proces TV ju nájde sám), profil tejto krabičky, klient
/// cez sieť (`https://` s overením servera a časom zo siete – R435), správy do kanála slučky.
fn spusti_s3(odosli: &mpsc::Sender<Vstup>) -> Result<mpsc::Sender<crate::s3::PrikazS3>, String> {
    let disk = crate::s3::disk_karty().ok_or("karta s nastavením ORCHIDEA nie je")?;
    let miesto = crate::s3::OddielKarty::spustacieho_disku(&disk).map_err(|e| format!("karta: {e}"))?;
    let tx = odosli.clone();
    crate::s3::spusti_vlakno(
        miesto,
        Box::new(|m| {
            let (s, suhrn) = crate::s3::profil_krabicky(m);
            println!("TV {suhrn}");
            s
        }),
        Box::new(lyra_s3::Klient::cez_siet),
        Box::new(move |s| {
            let _ = tx.send(Vstup::S3(s));
        }),
    )
    .map_err(|e| format!("vlákno: {e}"))
}

/// R434: vykoná krok relácie S3 – riadky do záznamu, príkazy vláknu, kreslenie alebo návrat na Domov.
fn vykonaj_s3(
    v: crate::s3::VysledokS3,
    vlakno: Option<&mpsc::Sender<crate::s3::PrikazS3>>,
    relacia: &mut Option<crate::s3::RelaciaS3>,
    o: &mut Obrazovka,
    d: &Domov,
    vz: &Vzhlad,
) -> Option<lyra_prud::UlohaS3> {
    for z in v.zaznam {
        println!("TV {z}");
    }
    if let Some(t) = vlakno {
        for p in v.prikazy {
            let _ = t.send(p);
        }
    }
    match v.krok {
        crate::s3::KrokS3::Nic => {}
        crate::s3::KrokS3::Kresli => {
            if let Some(k) = relacia.as_ref().and_then(|r| r.kresli(vz)) {
                o.prenes(&k);
            }
        }
        crate::s3::KrokS3::Zavriet => {
            *relacia = None;
            o.kresli(d, vz);
        }
        // R437: film – obrazovku uvoľní a prehrávač spustí volajúci (`prehraj_s3`)
        crate::s3::KrokS3::Prehraj(u) => return Some(u),
    }
    None
}

/// Riadok prehrávača S3 smie do záznamu? Úloha a adresy (`S3_ULOHA`, `S3_USEK`, `S3_ADRESA`) nikdy; ani riadok
/// s adresou (`://`) – obrana navyše, prehrávač ich podľa D nevypisuje.
fn riadok_prehravaca_do_zaznamu(r: &str) -> bool {
    !r.contains("://")
        && (!r.starts_with("S3_") || r.starts_with("S3_PRIEBEH ") || r.starts_with("S3_NOVA_ADRESA "))
}

/// R437: film zo servera S3 – `klic --prehraj --s3` ako samostatný proces (ako A6). Úloha ide na jeho vstup **ako
/// prvá**, potom príkazy ovládača (`ovladac::riadok`); výstup chodí do kanála slučky (`Vstup::Prehravac`):
/// `S3_PRIEBEH` a `S3_NOVA_ADRESA` → vlákno S3, nová adresa prúdu → `S3_ADRESA` na vstup, `FILM…` do záznamu.
/// Vráti, či správca systému medzitým zavrel vstup (Domov potom skončí), a správy S3 odložené počas filmu.
fn prehraj_s3(
    uloha: &lyra_prud::UlohaS3,
    vstup: &mpsc::Receiver<Vstup>,
    odosli: &mpsc::Sender<Vstup>,
    vlakno: Option<&mpsc::Sender<crate::s3::PrikazS3>>,
) -> (bool, Vec<crate::s3::SpravaS3>) {
    use std::io::{BufRead, Write};
    use std::process::{Command, Stdio};
    let mut odlozene = Vec::new();
    let koniec_filmu = |vlakno: Option<&mpsc::Sender<crate::s3::PrikazS3>>| {
        if let Some(t) = vlakno {
            let _ = t.send(crate::s3::PrikazS3::KoniecFilmu);
        }
    };
    let mut dieta = match Command::new("/proc/self/exe")
        .args(["--prehraj", "--s3"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(d) => d,
        Err(e) => {
            println!("TV S3: prehrávač sa nespustil: {e}");
            koniec_filmu(vlakno);
            return (false, odlozene);
        }
    };
    let (Some(mut vstup_prehravaca), Some(vystup)) = (dieta.stdin.take(), dieta.stdout.take()) else {
        let _ = dieta.kill();
        let _ = dieta.wait();
        koniec_filmu(vlakno);
        return (false, odlozene);
    };
    // úloha ako prvá – pred akýmkoľvek príkazom ovládača (D)
    if let Err(e) = uloha.zapis(&mut vstup_prehravaca) {
        println!("TV S3: úloha pre prehrávač sa nezapísala: {e}");
        let _ = dieta.kill();
        let _ = dieta.wait();
        koniec_filmu(vlakno);
        return (false, odlozene);
    }
    println!("TV S3: film – prehrávač spustený ({uloha:?})");
    let tx = odosli.clone();
    let citanie = std::thread::Builder::new().name("prehravac-s3".into()).spawn(move || {
        for r in std::io::BufReader::new(vystup).lines().map_while(Result::ok) {
            if tx.send(Vstup::Prehravac(r)).is_err() {
                return;
            }
        }
        let _ = tx.send(Vstup::PrehravacKoniec);
    });
    if citanie.is_err() {
        let _ = dieta.kill();
        let _ = dieta.wait();
        koniec_filmu(vlakno);
        return (false, odlozene);
    }
    let mut koniec_vstupu = false;
    let posli = |w: &mut std::process::ChildStdin, p: ovladac::Prikaz| {
        let _ = writeln!(w, "{}", ovladac::riadok(p));
    };
    loop {
        match vstup.recv() {
            Ok(Vstup::Prehravac(r)) => {
                if riadok_prehravaca_do_zaznamu(&r) {
                    println!("TV {r}");
                }
                if (r.starts_with("S3_PRIEBEH ") || r.starts_with("S3_NOVA_ADRESA "))
                    && let Some(t) = vlakno
                {
                    let _ = t.send(crate::s3::PrikazS3::Prehravac(r));
                }
            }
            Ok(Vstup::PrehravacKoniec) | Err(_) => break,
            Ok(Vstup::Tlacidlo(t)) => {
                if let Some(p) = ovladac::prikaz_filmu(t) {
                    posli(&mut vstup_prehravaca, p);
                }
            }
            Ok(Vstup::Klaves(k)) => {
                if let Some(p) = ovladac::z_klavesu(k).and_then(ovladac::prikaz_filmu) {
                    posli(&mut vstup_prehravaca, p);
                }
            }
            Ok(Vstup::S3(crate::s3::SpravaS3::AdresaPrehravaca(a))) => {
                let _ = writeln!(vstup_prehravaca, "{}", lyra_prud::s3::riadok_adresy(a.ako_text()));
            }
            Ok(Vstup::S3(sprava)) => odlozene.push(sprava),
            // správca systému zavrel vstup – film sa zastaví, Domov potom skončí
            Ok(Vstup::Koniec) => {
                koniec_vstupu = true;
                posli(&mut vstup_prehravaca, ovladac::Prikaz::Stop);
            }
        }
    }
    drop(vstup_prehravaca);
    // proces TV nie je správca systému – dieťa pozbiera sám
    let _ = dieta.wait();
    koniec_filmu(vlakno);
    (koniec_vstupu, odlozene)
}

/// Jazyk Domova z nastavenia karty (`jazyk=` cs, sk, en – ako KLÍČ); bez nastavenia predvolený jazyk balíka `tv`.
/// Vlastník 3. 12. 2026 na 05 RPi 400: Domov bol po česky („Domáca síť“), hoci karta má `jazyk sk`.
fn jazyk_karty() -> orchidea_tv::texty::Jazyk {
    let kod = crate::s3::disk_karty()
        .and_then(|d| std::fs::File::open(format!("/dev/{d}")).ok())
        .and_then(|mut f| sklenik_karta::citaj_nastavenie(&mut f).ok())
        .and_then(|t| sklenik_karta::NastavenieZariadenia::z_textu(&t).0.jazyk);
    jazyk_z_kodu(kod.as_deref())
}

fn jazyk_z_kodu(kod: Option<&str>) -> orchidea_tv::texty::Jazyk {
    use orchidea_tv::texty::Jazyk;
    let kod = kod.map(str::trim).unwrap_or("");
    Jazyk::VSETKY.into_iter().find(|j| kod.eq_ignore_ascii_case(j.kod())).unwrap_or_default()
}

fn beh(vstup: &mpsc::Receiver<Vstup>, odosli: &mpsc::Sender<Vstup>) -> Result<(), String> {
    let tema = orchidea_vzhlad::tema::TEMY[0];
    let v = Vzhlad { tema, pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne, jazyk: jazyk_karty() };
    let (mut o, st) = Obrazovka::otvor()?;
    let mut d = Domov::so_stupnicou(udaje(), st);
    // S3-6 (d, F – R434): server médií S3 – vlákno siete (raz za beh procesu) a relácia obrazoviek
    let mut s3_vlakno: Option<mpsc::Sender<crate::s3::PrikazS3>> = None;
    let mut s3: Option<crate::s3::RelaciaS3> = None;
    // R436: číslice ovládača a USB klávesnica → znaky pri písaní adresy servera
    let mut znaky = crate::s3::VstupZnakov::default();
    o.kresli(&d, &v);
    // A 3. 12. 2026: po štarte raz skúsi spojenie so serverom S3 (uložená, inak posledná neoverená adresa) – dôvod
    // chyby ide do záznamu bez adresy servera; vlastník nemusí nič stláčať ani mať zapojený televízor
    let _ = std::thread::Builder::new().name("s3-skuska".into()).spawn(|| {
        let Some(disk) = crate::s3::disk_karty() else { return };
        let Ok(miesto) = crate::s3::OddielKarty::spustacieho_disku(&disk) else { return };
        let vytvor: crate::s3::VytvorKlienta = Box::new(lyra_s3::Klient::cez_siet);
        if let Some(r) = crate::s3::skuska_spojenia(&miesto, &vytvor) {
            println!("TV {r}");
        }
    });
    let mut minuta = udaje().cas;
    // A14: okno výberu miesta pre Počasie (kraj → obec z miestneho zoznamu) – miesto do záznamu ani von nejde
    // (súkromie; služba počasia až po súhlase v okne, A14 ďalej)
    let mut okno: Option<orchidea_tv::pocasie::OknoPocasia> = None;
    loop {
        let prijate = match vstup.recv_timeout(Duration::from_secs(5)) {
            // R436: pri písaní adresy servera je kláves znak, inak bežné tlačidlo
            Ok(Vstup::Klaves(kod)) => match s3.as_mut() {
                Some(r) if r.pise_adresu() => {
                    if let Some(k) = znaky.klaves(kod) {
                        let krok = r.kluc(k);
                        vykonaj_s3(krok, s3_vlakno.as_ref(), &mut s3, &mut o, &d, &v);
                    }
                    continue;
                }
                _ => match ovladac::z_klavesu(kod) {
                    Some(t) => Ok(Vstup::Tlacidlo(t)),
                    None => continue,
                },
            },
            // R436: číslica ovládača pri písaní adresy – ako v SMS
            Ok(Vstup::Tlacidlo(Tlacidlo::Cislo(c))) if s3.as_ref().is_some_and(|r| r.pise_adresu()) => {
                for k in znaky.cislica(c, std::time::Instant::now()) {
                    if let Some(r) = s3.as_mut() {
                        let krok = r.kluc(k);
                        vykonaj_s3(krok, s3_vlakno.as_ref(), &mut s3, &mut o, &d, &v);
                    }
                }
                continue;
            }
            x => x,
        };
        match prijate {
            Ok(Vstup::S3(sprava)) => {
                if let Some(r) = s3.as_mut() {
                    let krok = r.sprava(sprava);
                    // R437: film zo servera – obrazovku uvoľniť, prehrávač, potom detail späť
                    if let Some(uloha) = vykonaj_s3(krok, s3_vlakno.as_ref(), &mut s3, &mut o, &d, &v) {
                        drop(o);
                        let (koniec_vstupu, odlozene) = prehraj_s3(&uloha, vstup, odosli, s3_vlakno.as_ref());
                        if koniec_vstupu {
                            return Ok(());
                        }
                        let (o2, _) = Obrazovka::otvor()?;
                        o = o2;
                        if let Some(r) = s3.as_mut() {
                            let krok = r.po_filme();
                            vykonaj_s3(krok, s3_vlakno.as_ref(), &mut s3, &mut o, &d, &v);
                        } else {
                            o.kresli(&d, &v);
                        }
                        for sprava in odlozene {
                            if let Some(r) = s3.as_mut() {
                                let krok = r.sprava(sprava);
                                vykonaj_s3(krok, s3_vlakno.as_ref(), &mut s3, &mut o, &d, &v);
                            }
                        }
                    }
                }
            }
            // R437: výstup prehrávača mimo filmu (oneskorený riadok) – nič
            Ok(Vstup::Prehravac(_) | Vstup::PrehravacKoniec) => {}
            Ok(Vstup::Tlacidlo(t)) => {
                let Some(k) = kluc_domova(t) else { continue };
                if let Some(r) = s3.as_mut() {
                    let krok = r.kluc(k);
                    vykonaj_s3(krok, s3_vlakno.as_ref(), &mut s3, &mut o, &d, &v);
                    continue;
                }
                if let Some(w) = okno.as_mut() {
                    use orchidea_tv::pocasie::VysledokOkna;
                    match w.kluc(k) {
                        VysledokOkna::Nic => {}
                        VysledokOkna::Prekresli => o.kresli_pocasie(&d, &v, w),
                        VysledokOkna::Zadane { kraj, obec } => {
                            let kraj_obce = &w.kraje()[kraj];
                            // A14 ďalej: súradnice → služba počasia (HTTPS, R7) po súhlase v okne
                            let miesto =
                                kraj_obce.obce.get(obec).and_then(|ob| suradnice(&kraj_obce.kraj, ob));
                            println!(
                                "TV počasie: miesto zadané ({})",
                                if miesto.is_some() { "súradnice 0,1°" } else { "bez súradníc" }
                            );
                            okno = None;
                            o.kresli(&d, &v);
                        }
                        VysledokOkna::BezPocasia => {
                            println!("TV počasie: bez počasia");
                            okno = None;
                            o.kresli(&d, &v);
                        }
                    }
                    continue;
                }
                match d.udalost(Udalost::Kluc(k)) {
                    Akcia::Nic => {}
                    Akcia::OtvorZdroj(DruhZdroja::UsbKluc) => {
                        match filmy_na_usb() {
                            Ok(f) => {
                                drop(o);
                                let koniec_vstupu = prehraj_film(&f[0], vstup);
                                let _ = sys::odpoj(USB);
                                if koniec_vstupu {
                                    return Ok(());
                                }
                                let (o2, _) = Obrazovka::otvor()?;
                                o = o2;
                            }
                            Err(e) => println!("TV USB kľúč: {e}"),
                        }
                        d.udalost(Udalost::Udaje(Box::new(udaje())));
                        o.kresli(&d, &v);
                    }
                    // R434: Zdroje → Domáca sieť = server médií S3
                    Akcia::OtvorZdroj(DruhZdroja::DomacaSiet) => {
                        if s3_vlakno.is_none() {
                            match spusti_s3(odosli) {
                                Ok(t) => s3_vlakno = Some(t),
                                Err(e) => println!("TV S3: {e}"),
                            }
                        }
                        if s3_vlakno.is_some() {
                            let (r, prikazy) = crate::s3::RelaciaS3::nova(st, o.mierka);
                            s3 = Some(r);
                            let krok = crate::s3::VysledokS3 {
                                krok: crate::s3::KrokS3::Nic,
                                prikazy,
                                zaznam: vec!["S3: otvorené (Domáca sieť)".into()],
                            };
                            vykonaj_s3(krok, s3_vlakno.as_ref(), &mut s3, &mut o, &d, &v);
                        }
                    }
                    Akcia::Vypnut => {
                        println!("VYPNUT");
                    }
                    Akcia::Prekresli(_) => o.kresli(&d, &v),
                    Akcia::Pocasie => {
                        let dva_kroky = d.usporiadanie() == orchidea_tv::domov::Usporiadanie::Riadky;
                        let w = orchidea_tv::pocasie::OknoPocasia::nove(kraje_obce(v.jazyk), dva_kroky);
                        o.kresli_pocasie(&d, &v, &w);
                        okno = Some(w);
                    }
                    a => {
                        println!("TV akcia {a:?} – zatiaľ nie je (A8 ďalej)");
                        o.kresli(&d, &v);
                    }
                }
            }
            Ok(Vstup::Koniec) => return Ok(()),
            // premenený vyššie
            Ok(Vstup::Klaves(_)) => {}
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            // správca systému zavrel vstup – koniec Domova (obrazovku si vezme späť)
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
        }
        // hodiny raz za minútu (Domov nemá vlastný časovač – chladný systém)
        let u = udaje();
        if u.cas != minuta {
            minuta = u.cas;
            let zmena = d.udalost(Udalost::Minuta(u.cas, u.datum)) != Akcia::Nic;
            if let Some(r) = s3.as_mut() {
                // R434: odpočet kódu párovania; Domov TV je pod obrazovkou S3 – nekreslí sa
                let krok = r.minuta(crate::s3::teraz_ms());
                vykonaj_s3(krok, s3_vlakno.as_ref(), &mut s3, &mut o, &d, &v);
            } else if zmena {
                o.kresli(&d, &v);
            }
        }
    }
}

/// Prehrá film (obrazovku má na ten čas prehrávač); tlačidlá → príkazy prehrávača.
/// Vráti `true`, ak správca systému počas filmu zavrel vstup (Domov potom skončí).
fn prehraj_film(subor: &Path, tlacidla: &mpsc::Receiver<Vstup>) -> bool {
    println!("TV film {}", subor.file_name().map(|m| m.to_string_lossy()).unwrap_or_default());
    let koniec = std::cell::Cell::new(false);
    let mut prikazy = || loop {
        match tlacidla.try_recv() {
            Ok(Vstup::Tlacidlo(t)) => {
                if let Some(p) = ovladac::prikaz_filmu(t) {
                    return Some(p);
                }
            }
            Ok(Vstup::Klaves(kod)) => {
                if let Some(p) = ovladac::z_klavesu(kod).and_then(ovladac::prikaz_filmu) {
                    return Some(p);
                }
            }
            // počas filmu z USB relácia S3 nebeží – správa sa zahodí
            Ok(Vstup::S3(_) | Vstup::Prehravac(_) | Vstup::PrehravacKoniec) => {}
            // ako predtým: film dobehne, Domov potom skončí
            Ok(Vstup::Koniec) => koniec.set(true),
            Err(_) => return None,
        }
    };
    let (v, r) = crate::prehravac::prehraj(subor, None, &|riadok| println!("{riadok}"), &mut prikazy);
    let stav = match r {
        Ok(()) => "ok",
        Err(e) => {
            println!("FILM_CHYBA {e}");
            "chyba"
        }
    };
    println!("{}", v.riadok(stav));
    koniec.get()
}

// ---------------------------------------------------------------------------------------------------------------
// Riadenie Domova z hlavnej slučky správcu systému (KLÍČ): `domov=ano` v SKLENIK.TXT – po meraní, skúškach,
// skúške prehrávania a hybride KLÍČ uvoľní obrazovku a spustí `klic --tv`; tlačidlá CEC a IR mu posiela riadkami.
// Pri páde ho spustí znova o 10 s (najviac 5×), potom ostane stavová obrazovka.
// ---------------------------------------------------------------------------------------------------------------

use crate::prehravac::Krok;
use std::time::Instant;

const NAJVIAC_POKUSOV: u32 = 5;

#[derive(Default)]
enum FazaTv {
    #[default]
    Caka,
    Uvolnena,
    Bezi {
        riadky: mpsc::Receiver<String>,
        vstup: std::process::ChildStdin,
    },
    Konci {
        od: Instant,
    },
    Vzdane,
}

/// Domov TV riadený z hlavnej slučky.
#[derive(Default)]
pub struct RiadenieTv {
    faza: FazaTv,
    pokusov: u32,
    dalsi_pokus: Option<Instant>,
}

impl RiadenieTv {
    pub fn nove() -> RiadenieTv {
        RiadenieTv::default()
    }

    /// Obrazovka patrí Domovu.
    pub fn bezi(&self) -> bool {
        matches!(self.faza, FazaTv::Uvolnena | FazaTv::Bezi { .. } | FazaTv::Konci { .. })
    }

    /// Jeden krok: `smie` = `domov=ano`, TV krabička, meranie, skúšky, skúška prehrávania a hybrid sú za nami.
    pub fn krok(&mut self, smie: bool) -> (Krok, Vec<String>) {
        let mut h = Vec::new();
        let faza = std::mem::take(&mut self.faza);
        let (faza, krok) = match faza {
            FazaTv::Caka if !smie || self.dalsi_pokus.is_some_and(|t| Instant::now() < t) => {
                (FazaTv::Caka, Krok::Nic)
            }
            FazaTv::Caka => {
                h.push("TV (A8): domovská obrazovka – obrazovku preberá Domov".into());
                (FazaTv::Uvolnena, Krok::UvolniObrazovku)
            }
            FazaTv::Uvolnena => match spusti_tv() {
                Ok((riadky, vstup)) => (FazaTv::Bezi { riadky, vstup }, Krok::Nic),
                Err(e) => {
                    h.push(format!("TV (A8): Domov sa nespustil – {e}"));
                    (FazaTv::Vzdane, Krok::ObnovObrazovku)
                }
            },
            FazaTv::Bezi { riadky, vstup } => {
                let mut koniec = false;
                loop {
                    match riadky.try_recv() {
                        Ok(r) => h.push(format!("TV (A8): {r}")),
                        Err(mpsc::TryRecvError::Empty) => break,
                        Err(mpsc::TryRecvError::Disconnected) => {
                            koniec = true;
                            break;
                        }
                    }
                }
                if koniec {
                    (FazaTv::Konci { od: Instant::now() }, Krok::Nic)
                } else {
                    (FazaTv::Bezi { riadky, vstup }, Krok::Nic)
                }
            }
            FazaTv::Konci { od } if od.elapsed() < Duration::from_millis(500) => {
                (FazaTv::Konci { od }, Krok::Nic)
            }
            FazaTv::Konci { .. } => {
                self.pokusov += 1;
                if self.pokusov >= NAJVIAC_POKUSOV {
                    h.push(format!("TV (A8): Domov skončil {}× – ostáva stavová obrazovka", self.pokusov));
                    (FazaTv::Vzdane, Krok::ObnovObrazovku)
                } else {
                    h.push("TV (A8): Domov skončil – znova o 10 s".into());
                    self.dalsi_pokus = Some(Instant::now() + Duration::from_secs(10));
                    (FazaTv::Caka, Krok::ObnovObrazovku)
                }
            }
            FazaTv::Vzdane => (FazaTv::Vzdane, Krok::Nic),
        };
        self.faza = faza;
        (krok, h)
    }

    /// Tlačidlo ovládača televízora (CEC) pre Domov.
    pub fn tlacidlo_cec(&mut self, kod: u8) {
        self.posli(&format!("CEC {kod}"));
    }

    /// Kláves IR alebo klávesnice (`KEY_*`) pre Domov.
    pub fn klaves(&mut self, kod: u16) {
        self.posli(&format!("KLAVES {kod}"));
    }

    fn posli(&mut self, r: &str) {
        use std::io::Write;
        if let FazaTv::Bezi { vstup, .. } = &mut self.faza {
            let _ = writeln!(vstup, "{r}");
        }
    }
}

type Tv = (mpsc::Receiver<String>, std::process::ChildStdin);

fn spusti_tv() -> std::io::Result<Tv> {
    use std::io::BufRead;
    use std::process::{Command, Stdio};
    let mut dieta = Command::new("/proc/self/exe")
        .arg("--tv")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let vystup = dieta.stdout.take().ok_or_else(|| std::io::Error::other("bez výstupu"))?;
    let vstup = dieta.stdin.take().ok_or_else(|| std::io::Error::other("bez vstupu"))?;
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new().name("tv-vystup".into()).spawn(move || {
        for r in std::io::BufReader::new(vystup).lines().map_while(Result::ok) {
            if tx.send(r).is_err() {
                break;
            }
        }
    })?;
    Ok((rx, vstup))
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn miestny_cas_sec_a_selc() {
        // 29. 11. 2026 09:52 SEČ = 08:52 UTC (nedeľa)
        let (d, c) = miestny_cas(1_795_942_320);
        assert_eq!((d.rok, d.mesiac, d.den, d.den_v_tyzdni), (2026, 11, 29, 7));
        assert_eq!((c.hodina, c.minuta), (9, 52));
        // letný čas 2026: od 29. 3. 1:00 UTC do 25. 10. 1:00 UTC
        let (d, c) = miestny_cas(1_774_746_000); // 29. 3. 2026 1:00 UTC → 3:00 SELČ
        assert_eq!((d.mesiac, d.den, c.hodina), (3, 29, 3));
        let (_, c) = miestny_cas(1_774_745_999); // sekundu pred zmenou → 1:59 SEČ
        assert_eq!((c.hodina, c.minuta), (1, 59));
        let (d, c) = miestny_cas(1_792_890_000); // 25. 10. 2026 1:00 UTC → 2:00 SEČ
        assert_eq!((d.mesiac, d.den, c.hodina), (10, 25, 2));
        // prestupný deň a polnoc
        let (d, c) = miestny_cas(1_709_164_800 - 3600); // 29. 2. 2024 0:00 SEČ
        assert_eq!((d.rok, d.mesiac, d.den, c.hodina, c.minuta), (2024, 2, 29, 0, 0));
        for dni in [-1i64, 0, 1, 59, 365, 10_957, 20_786] {
            let (r, m, d) = datum_z_dni(dni);
            assert_eq!(dni_z_datumu(r, m, d), dni);
        }
    }

    #[test]
    fn riadky_prehravaca_s3_do_zaznamu() {
        assert!(riadok_prehravaca_do_zaznamu("FILM subor=s3 sirka=1920"));
        assert!(riadok_prehravaca_do_zaznamu("S3_PRIEBEH udalost=start poloha_ms=1000"));
        assert!(riadok_prehravaca_do_zaznamu("S3_NOVA_ADRESA poloha_ms=60000"));
        assert!(!riadok_prehravaca_do_zaznamu("S3_ADRESA https://s/x?sig=1"));
        assert!(!riadok_prehravaca_do_zaznamu("S3_ULOHA verzia=1 hls=0"));
        assert!(!riadok_prehravaca_do_zaznamu("FILM_CHYBA spojenie s https://s/x"));
    }

    #[test]
    fn vstup_klaves_r436() {
        // kláves ostáva kódom (pri písaní adresy znak), CEC je tlačidlo
        assert!(matches!(vstup_z_riadku("KLAVES 30"), Some(Vstup::Klaves(30))));
        assert!(matches!(vstup_z_riadku("CEC 33"), Some(Vstup::Tlacidlo(Tlacidlo::Cislo(1)))));
        assert!(vstup_z_riadku("KLAVES x").is_none() && vstup_z_riadku("INE 1").is_none());
    }

    #[test]
    fn jazyk_domova_z_nastavenia() {
        use orchidea_tv::texty::Jazyk;
        assert_eq!(jazyk_z_kodu(Some("sk")), Jazyk::Sk);
        assert_eq!(jazyk_z_kodu(Some(" EN ")), Jazyk::En);
        assert_eq!(jazyk_z_kodu(Some("de")), Jazyk::default());
        assert_eq!(jazyk_z_kodu(None), Jazyk::default());
    }

    #[test]
    fn tlacidla_pre_domov() {
        assert_eq!(tlacidlo_z_riadku("CEC 1"), Some(Tlacidlo::Hore));
        assert_eq!(tlacidlo_z_riadku("KLAVES 28"), Some(Tlacidlo::Ok));
        assert_eq!(tlacidlo_z_riadku("KLAVES x"), None);
        assert_eq!(tlacidlo_z_riadku("INE 1"), None);
        assert_eq!(kluc_domova(Tlacidlo::Hore), Some(Kluc::Hore));
        assert_eq!(kluc_domova(Tlacidlo::Ok), Some(Kluc::Ok));
        assert_eq!(kluc_domova(Tlacidlo::Ponuka), Some(Kluc::Ponuka));
        assert_eq!(kluc_domova(Tlacidlo::HlasitostHore), None);
    }

    #[test]
    fn abeceda_a_kraje() {
        let mut m =
            vec!["Žilina", "Chrudim", "Hronec", "Čadca", "Cerová", "Adamov", "Ábelová", "Ihľany", "Ďurkov"];
        m.sort_by_cached_key(|o| kluc_abecedy(o));
        assert_eq!(
            m,
            vec!["Ábelová", "Adamov", "Cerová", "Čadca", "Ďurkov", "Hronec", "Chrudim", "Ihľany", "Žilina"]
        );
        let data = "# hlavička\nCZ\tZlínský kraj\tZlín\t49.2\t17.7\nSK\tŽilinský kraj\tŽilina\t49.2\t18.7\n\
                    CZ\tJihomoravský kraj\tBrno\t49.2\t16.6\nCZ\tJihomoravský kraj\tAdamov\t49.3\t16.7\n";
        let k = kraje_obce_z(data, orchidea_tv::texty::Jazyk::Cestina);
        let mena: Vec<&str> = k.iter().map(|k| k.kraj.as_str()).collect();
        assert_eq!(mena, vec!["Jihomoravský kraj", "Zlínský kraj", "Žilinský kraj"]);
        assert_eq!(k[0].obce, vec!["Adamov", "Brno"]);
        let k = kraje_obce_z(data, orchidea_tv::texty::Jazyk::Slovencina);
        assert_eq!(k[0].kraj, "Žilinský kraj", "po slovensky najprv slovenské kraje");
    }

    #[test]
    fn zoznam_obci_v_programe() {
        let k = kraje_obce(orchidea_tv::texty::Jazyk::Cestina);
        assert_eq!(k.len(), 22, "8 krajov SK a 14 krajov CZ (s Prahou)");
        let obci: usize = k.iter().map(|k| k.obce.len()).sum();
        assert!((8_000..10_000).contains(&obci), "{obci} obcí");
        assert!(k.iter().any(|k| k.obce.iter().any(|o| o == "Praha")));
        let (lat, lon) = suradnice("Bratislavský kraj", "Bratislava")
            .or(suradnice("Bratislavský kraj", "Petržalka"))
            .unwrap();
        assert!((47.9..48.4).contains(&lat) && (16.9..17.3).contains(&lon));
    }

    #[test]
    fn filmy_v_priecinku() {
        let zaklad = if cfg!(target_family = "wasm") { PathBuf::from(".") } else { std::env::temp_dir() };
        let d = zaklad.join(format!("orchidea-tv-filmy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for m in ["b.MKV", "a.mp4", "c.txt", ".skryty.mkv", "z.ts"] {
            std::fs::write(d.join(m), b"x").unwrap();
        }
        let f: Vec<String> =
            filmy(&d).iter().map(|p| p.file_name().unwrap().to_string_lossy().into()).collect();
        assert_eq!(f, vec!["a.mp4", "b.MKV", "z.ts"]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
