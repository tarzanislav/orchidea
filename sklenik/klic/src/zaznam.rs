//! Zápis samomerania na kartu a podrobná identifikácia hardvéru pre správu (R122). Len Linux.
//!
//! Karta je pripojená len na pár sekúnd: pripojí sa oddiel FAT, zapíšu sa súbory, každý sa hneď zapíše
//! na kartu (`fsync`), oddiel sa odpojí a jadro zapíše zvyšok.
//!
//! **H327: zapisuje sa len na spúšťací disk** ([`nosic_spustaciho`]) – disk s nastavením SKLENIK.TXT. Keď ho
//! systém nevidí (Odroid C4 so SD kartou, USB kľúč X96 sa odmlčal), nezapíše sa nič: záznamy idú zberaču po
//! sieti a čakajú vo fronte. Predtým sa zapisovalo na prvý disk s FAT, teda aj na cudzí USB kľúč s filmami
//! alebo do vnútornej pamäte krabičky.

use crate::samomeranie::{self, PRIECINOK, SPOLU, ZNACKA_NOSICA, ZNACKA_PORADIA};
use crate::sys;
use std::fs;
use std::io::Write;
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::time::{Duration, Instant};

/// Kam sa oddiel na chvíľu pripojí (v pamäti, `/run` je tmpfs).
const PRIPOJNY_BOD: &str = "/run/karta";

fn citaj(cesta: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(cesta)
        .ok()
        .map(|s| s.trim_matches(|c: char| c.is_whitespace() || c == '\0').to_string())
        .filter(|s| !s.is_empty())
}

fn hex(cesta: impl AsRef<Path>) -> Option<u32> {
    let s = citaj(cesta)?;
    u32::from_str_radix(s.trim_start_matches("0x"), 16).ok()
}

/// Meno ovládača zariadenia (cieľ odkazu `driver`).
fn ovladac(zariadenie: &Path) -> Option<String> {
    fs::read_link(zariadenie.join("driver")).ok()?.file_name().map(|n| n.to_string_lossy().to_string())
}

/// Oddiel FAT, na ktorý sa dá zapísať meranie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nosic {
    /// Oddiel, napr. `mmcblk0p1`.
    pub oddiel: String,
    /// Popis pre človeka: „SD karta“, „vstavaná eMMC“, „USB kľúč“.
    pub popis: String,
    /// Krátke označenie do mena súboru: SD, eMMC, USB.
    pub skratka: String,
}

/// Druh disku (popis, skratka).
///
/// **H327 – zatvorené pri neistote:** disk `mmcblk`, ktorého typ sa nedá prečítať alebo nie je `SD`, sa považuje
/// za vnútornú pamäť (skratka `eMMC`, popis obsahuje „eMMC“ – podľa oboch sa rozhodujú poistky zápisu). Predtým
/// bol každý neznámy typ „SD karta“ a zápis sa povolil; zásada znie: do vnútornej pamäte X96 sa nezapisuje.
pub fn druh_disku(disk: &str) -> (&'static str, &'static str) {
    druh_disku_v(Path::new("/sys"), disk)
}

/// [`druh_disku`] nad stromom `sys` (skúšky s vymysleným `/sys`).
fn druh_disku_v(sys: &Path, disk: &str) -> (&'static str, &'static str) {
    if disk.starts_with("mmcblk") {
        // jadro: MMC = vstavaná pamäť alebo modul eMMC, SD = karta SD; SDIO a SDcombo nie sú úložiská
        match citaj(sys.join("class/block").join(disk).join("device/type")).as_deref() {
            Some("SD") => ("SD karta", "SD"),
            Some("MMC") => ("vstavaná eMMC", "eMMC"),
            _ => ("pamäť neznámeho typu (berie sa ako vstavaná eMMC)", "eMMC"),
        }
    } else if disk.starts_with("sd") {
        ("USB kľúč", "USB")
    } else if disk.starts_with("nvme") {
        ("disk NVMe", "NVMe")
    } else {
        ("disk", "disk")
    }
}

/// R215/R221: disky, ktoré opakovane vracajú chybu vstupu/výstupu (poškodená alebo nekompatibilná karta) –
/// na chvíľu sa neskúšajú, aby každý pokus neznamenal sekundy obnovy radiča a teplo navyše.
///
/// R221 (X96 25. 11.): jediná chyba (USB kľúč pri prebúdzaní zo spánku) disk vyradila natrvalo a od 30. minúty
/// sa nič nezapísalo. Teraz: vyradí až 3. chyba za sebou, len na 10 minút, a každé úspešné čítanie počet zmaže.
static CHYBNE: std::sync::Mutex<std::collections::BTreeMap<String, (u32, Instant)>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());
const CHYB_NA_VYRADENIE: u32 = 3;
const VYRADENIE: Duration = Duration::from_secs(600);

/// Disk oddielu („mmcblk0p1“ → „mmcblk0“, „sda1“ → „sda“).
pub fn disk_oddielu(oddiel: &str) -> String {
    let bez = oddiel.trim_end_matches(|c: char| c.is_ascii_digit());
    match bez.strip_suffix('p') {
        Some(d) if d.ends_with(|c: char| c.is_ascii_digit()) => d.to_string(),
        _ => bez.to_string(),
    }
}

/// Je disk práve vyradený (opakované chyby čítania za posledných 10 minút)?
pub fn je_chybny(disk: &str) -> bool {
    CHYBNE
        .lock()
        .is_ok_and(|c| c.get(disk).is_some_and(|&(n, t)| n >= CHYB_NA_VYRADENIE && t.elapsed() < VYRADENIE))
}

/// Chyba vstupu/výstupu (EIO) na disku: započíta sa; vráti `true`, keď ho práve táto chyba vyradila.
pub fn oznac_ak_chybny(disk: &str, e: &std::io::Error) -> bool {
    if e.raw_os_error() != Some(5) {
        return false;
    }
    {
        let mut c = crate::posledna_sanca::zamkni(&CHYBNE);
        let z = c.entry(disk.to_string()).or_insert((0, Instant::now()));
        // po uplynutí vyradenia sa počíta odznova
        if z.0 >= CHYB_NA_VYRADENIE && z.1.elapsed() >= VYRADENIE {
            z.0 = 0;
        }
        z.0 += 1;
        z.1 = Instant::now();
        z.0 == CHYB_NA_VYRADENIE
    }
}

/// Úspešné čítanie – disk je v poriadku, chyby sa zabúdajú.
pub fn disk_v_poriadku(disk: &str) {
    {
        let mut c = crate::posledna_sanca::zamkni(&CHYBNE);
        c.remove(disk);
    }
}

/// Prvý sektor oddielu; pri chybe ešte raz po chvíli (USB kľúč sa prebúdza zo spánku).
pub fn citaj_prvy_sektor(f: &fs::File, disk: &str) -> std::io::Result<[u8; 512]> {
    let mut s = [0u8; 512];
    let r = f.read_exact_at(&mut s, 0).or_else(|_| {
        std::thread::sleep(Duration::from_millis(500));
        f.read_exact_at(&mut s, 0)
    });
    match r {
        Ok(()) => {
            disk_v_poriadku(disk);
            Ok(s)
        }
        Err(e) => {
            if oznac_ak_chybny(disk, &e) {
                crate::linux::hlas(&format!(
                    "úložisko {disk}: {CHYB_NA_VYRADENIE}× za sebou chyba čítania ({e}) – 10 min sa neskúša (R221)"
                ));
            }
            Err(e)
        }
    }
}

/// A17: je oddiel `oddiel` (napr. `mmcblk0p2`) FAT? Len číta prvý sektor.
pub fn je_fat_oddiel(oddiel: &str) -> bool {
    je_fat(oddiel)
}

fn je_fat(oddiel: &str) -> bool {
    je_fat_v(Path::new("/dev"), oddiel)
}

fn je_fat_v(dev: &Path, oddiel: &str) -> bool {
    sektor_fat_v(dev, oddiel).is_some()
}

/// Zavádzací sektor oddielu, ak je to FAT (a disk nie je dočasne vyradený).
fn sektor_fat_v(dev: &Path, oddiel: &str) -> Option<[u8; 512]> {
    let disk = disk_oddielu(oddiel);
    if je_chybny(&disk) {
        return None;
    }
    let f = fs::File::open(dev.join(oddiel)).ok()?;
    citaj_prvy_sektor(&f, &disk).ok().filter(|s| samomeranie::je_fat(s))
}

/// **H327 – totožnosť zväzku FAT:** číslo zväzku a menovka zo zavádzacieho sektora (fatgen103: FAT32 bajty 67–81,
/// FAT12/16 bajty 39–53). Počas behu sa nemenia (jadro si v sektore mení len bajt stavu „nečisto odpojené“).
type TotoznostZvazku = [u8; 15];

fn totoznost_zvazku(s: &[u8; 512]) -> TotoznostZvazku {
    let od = if &s[82..87] == b"FAT32" { 67 } else { 39 };
    let mut t = [0u8; 15];
    t.copy_from_slice(&s[od..od + 15]);
    t
}

/// Totožnosť spúšťacieho zväzku, ako ju videl prvý úspešný výber nosiča v tomto behu ([`nosic_spustaciho`]).
static SPUSTACI_ZVAZOK: std::sync::Mutex<Option<TotoznostZvazku>> = std::sync::Mutex::new(None);

/// Disk, pod ktorým je oddiel v strome zariadení (…/mmcblk0/mmcblk0p1 → `mmcblk0`).
fn disk_v_strome(zaznam_oddielu: &Path) -> Option<String> {
    fs::canonicalize(zaznam_oddielu)
        .ok()
        .and_then(|c| c.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()))
}

/// Prvé oddiely **všetkých** diskov so súborovým systémom FAT: najprv disk, z ktorého SKLENÍK štartoval, potom
/// USB kľúče, nakoniec ostatné.
///
/// **H327: zoznam je len na čítanie a hľadanie** (štartér hľadá kartu s `sklenik.txt`). Na zápis sa nepoužíva –
/// zapisuje sa len na [`nosic_spustaciho`]. Kto vezme „prvý nosič“ z tohto zoznamu a spúšťací disk práve
/// chýba, dostane cudzí USB kľúč alebo vnútornú pamäť (H326, riziko č. 1).
pub fn najdi_nosice(spustaci_disk: Option<&str>) -> Vec<Nosic> {
    najdi_nosice_v(Path::new("/sys"), Path::new("/dev"), spustaci_disk)
}

fn najdi_nosice_v(sys: &Path, dev: &Path, spustaci_disk: Option<&str>) -> Vec<Nosic> {
    let mut v: Vec<(u8, Nosic)> = Vec::new();
    for z in fs::read_dir(sys.join("class/block")).into_iter().flatten().flatten() {
        let oddiel = z.file_name().to_string_lossy().to_string();
        if citaj(z.path().join("partition")).as_deref() != Some("1") {
            continue;
        }
        let Some(disk) = disk_v_strome(&z.path()) else { continue };
        if ["zram", "loop", "ram", "mtd"].iter().any(|p| disk.starts_with(p)) || !je_fat_v(dev, &oddiel) {
            continue;
        }
        let (popis, skratka) = druh_disku_v(sys, &disk);
        let prednost = if Some(disk.as_str()) == spustaci_disk {
            0
        } else if disk.starts_with("sd") {
            1
        } else {
            2
        };
        v.push((prednost, Nosic { oddiel, popis: popis.into(), skratka: skratka.into() }));
    }
    v.sort_by(|a, b| (a.0, &a.1.oddiel).cmp(&(b.0, &b.1.oddiel)));
    v.into_iter().map(|x| x.1).collect()
}

/// **H327: jediný nosič, na ktorý správca systému zapisuje** – prvý oddiel FAT disku, z ktorého krabička
/// štartovala (`spustaci` = disk s nastavením SKLENIK.TXT, s `/dev/` alebo bez). **Inak nič:** keď spúšťací disk
/// nie je známy, práve chýba (USB kľúč sa odmlčal – R221), je dočasne vyradený alebo jeho prvý oddiel nie je
/// FAT, vráti `None` a zápis sa odloží alebo vynechá. Nikdy nevráti iný disk – cudzí USB kľúč ani vnútornú
/// pamäť TV krabičky.
///
/// Zatvorené pri neistote: disk `mmcblk`, ktorého typ sa nedá prečítať, sa odmietne, aj keby bol spúšťací.
/// Vstavaná pamäť známeho typu (`MMC`) prejde len ako spúšťací disk – Odroid štartuje z vymeniteľného modulu
/// eMMC a má na ňom nastavenie aj záznamy (R188); vnútorná pamäť X96 nastavenie SKLENIK.TXT nemá, takže
/// spúšťacím diskom nie je nikdy.
///
/// **Ten istý disk počas celého behu:** prvý úspešný výber si zapamätá číslo zväzku a menovku 1. oddielu. Keď sa
/// neskôr pod menom spúšťacieho disku ohlási iný zväzok (USB kľúč sa po resete zbernice prečísloval – H189 – a jeho
/// meno dostal cudzí kľúč), na ten sa nezapíše. Spúšťací USB kľúč pod novým menom sa nájde podľa tej istej
/// totožnosti, len keď je jediný ([`premenovany_kluc`]); inak `None`.
pub fn nosic_spustaciho(spustaci: Option<&str>) -> Option<Nosic> {
    nosic_spustaciho_v(Path::new("/sys"), Path::new("/dev"), spustaci, &SPUSTACI_ZVAZOK)
}

fn nosic_spustaciho_v(
    sys: &Path,
    dev: &Path,
    spustaci: Option<&str>,
    pamat: &std::sync::Mutex<Option<TotoznostZvazku>>,
) -> Option<Nosic> {
    let disk = spustaci?.trim_start_matches("/dev/");
    // meno disku je jedno slovo z `/sys/class/block` – nič s lomkou ani bodkami
    if disk.is_empty() || !disk.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    if ["zram", "loop", "ram", "mtd"].iter().any(|p| disk.starts_with(p)) {
        return None;
    }
    nosic_podla_mena(sys, dev, disk, pamat).or_else(|| premenovany_kluc(sys, dev, disk, pamat))
}

/// Prvý oddiel FAT disku `disk`, ak je to (stále) spúšťací zväzok – pozri [`nosic_spustaciho`].
fn nosic_podla_mena(
    sys: &Path,
    dev: &Path,
    disk: &str,
    pamat: &std::sync::Mutex<Option<TotoznostZvazku>>,
) -> Option<Nosic> {
    let oddiel = sklenik_korene::oddiel::meno_oddielu(disk, 1);
    let zaznam = sys.join("class/block").join(&oddiel);
    // oddiel musí byť prvý a musí ležať pod spúšťacím diskom (nie rovnako pomenovaný oddiel iného disku)
    if citaj(zaznam.join("partition")).as_deref() != Some("1")
        || disk_v_strome(&zaznam).as_deref() != Some(disk)
    {
        return None;
    }
    let (popis, skratka) = druh_disku_v(sys, disk);
    if disk.starts_with("mmcblk")
        && !matches!(
            citaj(sys.join("class/block").join(disk).join("device/type")).as_deref(),
            Some("SD" | "MMC")
        )
    {
        return None;
    }
    let sektor = sektor_fat_v(dev, &oddiel)?;
    let teraz = totoznost_zvazku(&sektor);
    {
        let mut p = crate::posledna_sanca::zamkni(pamat);
        match *p {
            None => *p = Some(teraz),
            Some(prva) if prva == teraz => {}
            Some(_) => {
                drop(p);
                static OHLASENE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
                if !OHLASENE.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    crate::linux::hlas(&format!(
                        "úložisko {disk}: pod menom spúšťacieho disku je iný zväzok než pri štarte – nezapisuje sa \
                         naň (H327)"
                    ));
                }
                return None;
            }
        }
    }
    Some(Nosic { oddiel, popis: popis.into(), skratka: skratka.into() })
}

/// **Spúšťací USB kľúč pod iným menom** (H189: po resete zbernice sa `sda` ohlási ako `sdb`): keď pod menom `disk`
/// spúšťací zväzok nie je, hľadá sa medzi USB diskmi (`sd…`) prvý oddiel FAT s totožnosťou zapamätanou pri štarte.
/// Vráti ho, len keď je **práve jeden** – pri dvoch (kľúč a jeho kópia H318) sa nevyberá. Karty a vnútorná pamäť
/// (`mmcblk…`) sa nepremenúvajú, preto sa tu nehľadajú; bez zapamätanej totožnosti sa nehľadá nič.
fn premenovany_kluc(
    sys: &Path,
    dev: &Path,
    disk: &str,
    pamat: &std::sync::Mutex<Option<TotoznostZvazku>>,
) -> Option<Nosic> {
    if !disk.starts_with("sd") {
        return None;
    }
    let hladana = (*crate::posledna_sanca::zamkni(pamat))?;
    let mut najdene: Vec<String> = Vec::new();
    for z in fs::read_dir(sys.join("class/block")).into_iter().flatten().flatten() {
        let oddiel = z.file_name().to_string_lossy().to_string();
        if citaj(z.path().join("partition")).as_deref() != Some("1") {
            continue;
        }
        let Some(iny) = disk_v_strome(&z.path()) else { continue };
        if !iny.starts_with("sd") || iny == disk {
            continue;
        }
        if sektor_fat_v(dev, &oddiel).is_some_and(|s| totoznost_zvazku(&s) == hladana) {
            najdene.push(oddiel);
        }
    }
    if najdene.len() != 1 {
        return None;
    }
    let oddiel = najdene.pop()?;
    static OHLASENE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !OHLASENE.swap(true, std::sync::atomic::Ordering::Relaxed) {
        crate::linux::hlas(&format!(
            "úložisko: spúšťací USB kľúč {disk} sa ohlásil pod iným menom ({oddiel}, rovnaký zväzok) – zapisuje sa \
             naň ďalej (H327)"
        ));
    }
    Some(Nosic { oddiel, popis: "USB kľúč".into(), skratka: "USB".into() })
}

/// Súbor na zápis: meno je `NN-<predpona><pripona>`; textové súbory sa pripájajú na koniec.
#[derive(Debug, Clone)]
pub struct Subor {
    pub pripona: String,
    pub obsah: Vec<u8>,
    /// Pripojiť aj do `SPOLU.TXT`.
    pub do_spolu: bool,
}

/// Výsledok zápisu.
#[derive(Debug, Clone)]
pub struct Zapisane {
    pub nosic: Nosic,
    pub poradie: u32,
    /// Zapísané súbory (meno, bajtov).
    pub subory: Vec<(String, usize)>,
    /// R247: pripojený text každého textového súboru (meno, bajty presne ako na karte) – pre zberač meraní.
    pub texty: Vec<(String, Vec<u8>)>,
}

/// Zapíše súbory do priečinka `MERANIA` na prvý nosič, na ktorý sa dá. `predosle` = (oddiel, poradie)
/// z predošlého zápisu – na ten istý nosič sa pokračuje pod rovnakým číslom. `zaver` dostane trvanie
/// zápisu a vráti posledný riadok správy (pripojí sa k prvému textovému súboru).
pub fn zapis(
    nosice: &[Nosic],
    predpona: &str,
    predosle: Option<&(String, u32)>,
    subory: &[Subor],
    zaver: &dyn Fn(Duration) -> String,
) -> Result<Zapisane, String> {
    let mut chyby = Vec::new();
    for n in nosice {
        let poradie = predosle.filter(|p| p.0 == n.oddiel).map(|p| p.1);
        match zapis_na(n, &format!("{predpona}-{}", n.skratka), poradie, subory, zaver) {
            Ok(z) => return Ok(z),
            Err(e) => chyby.push(format!("{} – {e}", n.oddiel)),
        }
    }
    Err(if chyby.is_empty() {
        // R221: povedz aj prečo – disk vyradený po chybách čítania vyzerá inak ako chýbajúci kľúč
        let vyradene: Vec<String> = CHYBNE
            .lock()
            .map(|c| c.iter().filter(|(_, (n, _))| *n >= CHYB_NA_VYRADENIE).map(|(d, _)| d.clone()).collect())
            .unwrap_or_default();
        if vyradene.is_empty() {
            "spúšťací disk (karta alebo USB kľúč s nastavením) nie je v systéme – na iný disk sa nezapisuje"
                .into()
        } else {
            format!(
                "spúšťací disk nie je dostupný – po chybách čítania dočasne vyradené: {}",
                vyradene.join(", ")
            )
        }
    } else {
        chyby.join("; ")
    })
}

fn zapis_na(
    n: &Nosic,
    predpona: &str,
    poradie: Option<u32>,
    subory: &[Subor],
    zaver: &dyn Fn(Duration) -> String,
) -> Result<Zapisane, String> {
    let zaciatok = Instant::now();
    let _ = fs::create_dir_all(PRIPOJNY_BOD);
    crate::kontrola_karty::pripoj_fat(
        &format!("/dev/{}", n.oddiel),
        PRIPOJNY_BOD,
        sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC | sys::MS_NOATIME,
    )
    .map_err(|e| format!("pripojenie: {e}"))?;
    let vysledok = (|| -> std::io::Result<Zapisane> {
        let priecinok = Path::new(PRIPOJNY_BOD).join(PRIECINOK);
        fs::create_dir_all(&priecinok)?;
        let poradie = match poradie {
            Some(p) => p,
            None => {
                let mena: Vec<String> = fs::read_dir(&priecinok)?
                    .flatten()
                    .map(|z| z.file_name().to_string_lossy().to_string())
                    .collect();
                samomeranie::dalsie_poradie(mena.iter().map(String::as_str))
            }
        };
        let mut zapisane = Vec::new();
        let mut texty: Vec<(String, Vec<u8>)> = Vec::new();
        for s in subory {
            let meno = format!("{poradie:02}-{predpona}{}", s.pripona);
            let textovy = s.pripona.ends_with(".txt");
            let obsah = if textovy {
                String::from_utf8_lossy(&s.obsah)
                    .replace(ZNACKA_PORADIA, &format!("{poradie:02}"))
                    .replace(ZNACKA_NOSICA, &format!("{} ({}), súbor {meno}", n.popis, n.oddiel))
                    .into_bytes()
            } else {
                s.obsah.clone()
            };
            let mut f = fs::OpenOptions::new()
                .create(true)
                .write(true)
                .append(textovy)
                .truncate(!textovy)
                .open(priecinok.join(&meno))?;
            f.write_all(&obsah)?;
            f.sync_all()?;
            if s.do_spolu {
                let mut f = fs::OpenOptions::new().create(true).append(true).open(priecinok.join(SPOLU))?;
                f.write_all(&obsah)?;
                f.sync_all()?;
            }
            if textovy {
                texty.push((meno.clone(), obsah.clone()));
            }
            zapisane.push((meno, obsah.len()));
        }
        // posledný riadok: ako dlho trval zápis (aby bolo vidieť, že meranie teplotu neovplyvnilo)
        if let Some(s) = subory.iter().find(|s| s.pripona.ends_with(".txt")) {
            let riadok = zaver(zaciatok.elapsed());
            let prvy = format!("{poradie:02}-{predpona}{}", s.pripona);
            if let Some(t) = texty.iter_mut().find(|t| t.0 == prvy) {
                t.1.extend_from_slice(riadok.as_bytes());
            }
            let mut ciele = vec![prvy];
            if s.do_spolu {
                ciele.push(SPOLU.into());
            }
            for c in ciele {
                let mut f = fs::OpenOptions::new().append(true).open(priecinok.join(c))?;
                f.write_all(riadok.as_bytes())?;
                f.sync_all()?;
            }
        }
        Ok(Zapisane { nosic: n.clone(), poradie, subory: zapisane, texty })
    })();
    // odpojenie zapíše aj adresáre a tabuľku FAT; aj keby zlyhalo, sync zapíše všetko
    let _ = sys::odpoj(PRIPOJNY_BOD);
    sys::zapis_vyrovnavacie();
    vysledok.map_err(|e| format!("zápis: {e}"))
}

/// Čo urobiť s poistkou.
#[derive(Debug, Clone, Copy)]
pub enum Poistka<'a> {
    /// Vytvoriť (prepísať) s týmto obsahom.
    Vytvor(&'a str),
    /// Zmazať.
    Zmaz,
}

/// Poistka na nosiči: súbor `meno` v priečinku `MERANIA` – vytvorí ho alebo zmaže; vráti, či tam bol predtým.
/// Vlastný bod pripojenia – zápis záznamu môže bežať súčasne (jadro zdieľa ten istý súborový systém,
/// odpojenie jedného bodu druhý neruší).
pub fn poistka(n: &Nosic, meno: &str, co: Poistka) -> Result<bool, String> {
    const BOD: &str = "/run/karta-poistka";
    let _ = fs::create_dir_all(BOD);
    crate::kontrola_karty::pripoj_fat(
        &format!("/dev/{}", n.oddiel),
        BOD,
        sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC | sys::MS_NOATIME,
    )
    .map_err(|e| format!("pripojenie: {e}"))?;
    let vysledok = (|| -> std::io::Result<bool> {
        let priecinok = Path::new(BOD).join(PRIECINOK);
        let cesta = priecinok.join(meno);
        let bola = cesta.exists();
        match co {
            Poistka::Vytvor(obsah) => {
                fs::create_dir_all(&priecinok)?;
                let mut f = fs::File::create(&cesta)?;
                f.write_all(obsah.as_bytes())?;
                f.sync_all()?;
            }
            Poistka::Zmaz if bola => fs::remove_file(&cesta)?,
            Poistka::Zmaz => {}
        }
        Ok(bola)
    })();
    let _ = sys::odpoj(BOD);
    sys::zapis_vyrovnavacie();
    vysledok.map_err(|e| format!("poistka: {e}"))
}

/// H187 (O3): krátka značka v priečinku `MERANIA` – prečíta ju (`novy` = None) alebo prepíše celú. Vlastný bod
/// pripojenia: meranie rýchlosti kľúča beží súčasne so skúškami, ktoré píšu poistky ([`poistka`]).
pub fn znacka_merani(n: &Nosic, meno: &str, novy: Option<&str>) -> Result<Option<String>, String> {
    const BOD: &str = "/run/karta-znacka";
    let _ = fs::create_dir_all(BOD);
    crate::kontrola_karty::pripoj_fat(
        &format!("/dev/{}", n.oddiel),
        BOD,
        sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC | sys::MS_NOATIME,
    )
    .map_err(|e| format!("pripojenie: {e}"))?;
    let vysledok = (|| -> std::io::Result<Option<String>> {
        let priecinok = Path::new(BOD).join(PRIECINOK);
        let cesta = priecinok.join(meno);
        let stary = fs::read_to_string(&cesta).ok();
        if let Some(t) = novy {
            fs::create_dir_all(&priecinok)?;
            let mut f = fs::File::create(&cesta)?;
            f.write_all(format!("{t}\r\n").as_bytes())?;
            f.sync_all()?;
        }
        Ok(stary)
    })();
    let _ = sys::odpoj(BOD);
    sys::zapis_vyrovnavacie();
    vysledok.map_err(|e| format!("{meno}: {e}"))
}

/// **H359:** oddiel nosiča `n` pripojený na zápis na vlastnom bode; `f` dostane koreň oddielu. Potom odpojenie a
/// zápis vyrovnávacích pamätí (volajúci drží zámky karty).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn na_oddiele<T>(n: &Nosic, f: impl FnOnce(&Path) -> Result<T, String>) -> Result<T, String> {
    const BOD: &str = "/run/karta-x96";
    let _ = fs::create_dir_all(BOD);
    crate::kontrola_karty::pripoj_fat(
        &format!("/dev/{}", n.oddiel),
        BOD,
        sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC | sys::MS_NOATIME,
    )
    .map_err(|e| format!("pripojenie: {e}"))?;
    let vysledok = f(Path::new(BOD));
    if sys::odpoj(BOD).is_err() {
        let _ = sys::odpoj_s(BOD, true);
    }
    sys::zapis_vyrovnavacie();
    vysledok
}

/// R199: súbor v priečinku `MERANIA` – prečíta ho (`append` = None) alebo k nemu pripíše riadok.
pub fn subor_merani(n: &Nosic, meno: &str, append: Option<&str>) -> Result<Option<String>, String> {
    const BOD: &str = "/run/karta-pokusy";
    let _ = fs::create_dir_all(BOD);
    crate::kontrola_karty::pripoj_fat(
        &format!("/dev/{}", n.oddiel),
        BOD,
        sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC | sys::MS_NOATIME,
    )
    .map_err(|e| format!("pripojenie: {e}"))?;
    let vysledok = (|| -> std::io::Result<Option<String>> {
        let priecinok = Path::new(BOD).join(PRIECINOK);
        let cesta = priecinok.join(meno);
        let stary = fs::read_to_string(&cesta).ok();
        if let Some(r) = append {
            fs::create_dir_all(&priecinok)?;
            let mut f = fs::OpenOptions::new().create(true).append(true).open(&cesta)?;
            f.write_all(format!("{r}\r\n").as_bytes())?;
            f.sync_all()?;
        }
        Ok(stary)
    })();
    let _ = sys::odpoj(BOD);
    sys::zapis_vyrovnavacie();
    vysledok.map_err(|e| format!("{meno}: {e}"))
}

/// R190: súbor v koreni oddielu nosiča (napr. `sklenik-obraz.txt` vedľa `config.txt`) – prečíta ho a ak sa
/// líši od `obsah`, prepíše ho. Vráti predošlý obsah (`None` – súbor nebol). Zapisuje sa len pri zmene.
pub fn subor_v_koreni(n: &Nosic, meno: &str, obsah: &str) -> Result<Option<String>, String> {
    uprav_v_koreni(n, meno, |_| obsah.to_string()).map(|(stary, _)| stary)
}

/// R198: súbor v koreni oddielu nosiča – nový obsah sa určí z doterajšieho (`None` – súbor nebol); zapíše
/// sa len pri zmene. Vráti (predošlý, nový) obsah.
pub fn uprav_v_koreni(
    n: &Nosic,
    meno: &str,
    uprav: impl FnOnce(Option<&str>) -> String,
) -> Result<(Option<String>, String), String> {
    const BOD: &str = "/run/karta-koren";
    let _ = fs::create_dir_all(BOD);
    crate::kontrola_karty::pripoj_fat(
        &format!("/dev/{}", n.oddiel),
        BOD,
        sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC | sys::MS_NOATIME,
    )
    .map_err(|e| format!("pripojenie: {e}"))?;
    let vysledok = (|| -> std::io::Result<(Option<String>, String)> {
        let cesta = Path::new(BOD).join(meno);
        let stary = fs::read_to_string(&cesta).ok();
        let obsah = uprav(stary.as_deref());
        if stary.as_deref() != Some(obsah.as_str()) {
            let mut f = fs::File::create(&cesta)?;
            f.write_all(obsah.as_bytes())?;
            f.sync_all()?;
        }
        Ok((stary, obsah))
    })();
    let _ = sys::odpoj(BOD);
    sys::zapis_vyrovnavacie();
    vysledok.map_err(|e| format!("{meno}: {e}"))
}

/// Sériové číslo dosky (RPi: popis hardvéru; Amlogic/Allwinner: SoC; inak /proc/cpuinfo).
pub fn seriove_cislo() -> Option<String> {
    citaj("/proc/device-tree/serial-number")
        .or_else(|| citaj("/sys/bus/soc/devices/soc0/serial_number"))
        .or_else(|| {
            citaj("/proc/cpuinfo")?
                .lines()
                .find(|r| r.starts_with("Serial"))
                .and_then(|r| r.split(':').nth(1))
                .map(|s| s.trim().to_string())
        })
        .filter(|s| s.chars().any(|c| c != '0'))
}

fn riadok(t: &mut String, text: impl AsRef<str>) {
    t.push_str("  ");
    t.push_str(text.as_ref());
    t.push_str(samomeranie::NL);
}

/// Identifikácia hardvéru: doska, čip, nosiče, sieť, USB, monitor, vstupy, snímače teploty.
pub fn identifikacia() -> String {
    let mut t = String::new();
    if let Some(c) = citaj("/proc/device-tree/compatible") {
        riadok(
            &mut t,
            format!("popis hardvéru (compatible): {}", c.split('\0').collect::<Vec<_>>().join(", ")),
        );
    }
    riadok(&mut t, format!("sériové číslo: {}", seriove_cislo().unwrap_or_else(|| "–".into())));
    let soc = Path::new("/sys/bus/soc/devices/soc0");
    if soc.exists() {
        let casti: Vec<String> = ["family", "machine", "soc_id", "revision"]
            .iter()
            .filter_map(|k| citaj(soc.join(k)).map(|v| format!("{k} {v}")))
            .collect();
        riadok(&mut t, format!("čip (SoC): {}", casti.join(" · ")));
    }
    if let Some(v) = citaj("/proc/device-tree/chosen/bootloader/version") {
        riadok(&mut t, format!("zavádzač EEPROM: {v}"));
    }
    // nosiče: celé disky (nie oddiely)
    let mut disky: Vec<String> = fs::read_dir("/sys/class/block")
        .into_iter()
        .flatten()
        .flatten()
        .map(|z| z.file_name().to_string_lossy().to_string())
        .filter(|m| {
            !["zram", "loop", "ram", "mtd"].iter().any(|p| m.starts_with(p))
                && !Path::new(&format!("/sys/class/block/{m}/partition")).exists()
        })
        .collect();
    disky.sort();
    for d in &disky {
        let z = Path::new("/sys/class/block").join(d);
        let bajtov = citaj(z.join("size")).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0) * 512;
        let mut popis = format!("{d}: {} – {:.1} GB", druh_disku(d).0, bajtov as f64 / 1e9);
        let dev = z.join("device");
        if d.starts_with("mmcblk") {
            let typ = citaj(dev.join("type")).unwrap_or_default();
            let manfid = hex(dev.join("manfid"));
            let vyrobca = manfid.and_then(|m| samomeranie::vyrobca_karty(&typ, m)).unwrap_or("?");
            popis += &format!(
                " · výrobca {vyrobca} ({}) · OEM {} · názov {} · vyrobená {} · rev. {} · sér. č. {}",
                manfid.map_or("?".into(), |m| format!("{m:#04x}")),
                citaj(dev.join("oemid")).unwrap_or_else(|| "?".into()),
                citaj(dev.join("name")).unwrap_or_else(|| "?".into()),
                citaj(dev.join("date")).unwrap_or_else(|| "?".into()),
                citaj(dev.join("hwrev")).unwrap_or_else(|| "?".into()),
                citaj(dev.join("serial")).unwrap_or_else(|| "?".into()),
            );
            if let Some(r) =
                citaj(dev.join("speed_class")).or_else(|| citaj(dev.join("ssr"))).filter(|s| s.len() < 20)
            {
                popis += &format!(" · trieda {r}");
            }
        } else {
            let casti: Vec<String> =
                ["vendor", "model", "rev"].iter().filter_map(|k| citaj(dev.join(k))).collect();
            if !casti.is_empty() {
                popis += &format!(" · {}", casti.join(" "));
            }
        }
        riadok(&mut t, popis);
    }
    // sieť
    let mut siete: Vec<_> =
        fs::read_dir("/sys/class/net").into_iter().flatten().flatten().map(|z| z.path()).collect();
    siete.sort();
    for p in siete.iter().filter(|p| p.join("device").exists()) {
        let meno = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        riadok(
            &mut t,
            format!(
                "sieť {meno}: ovládač {} · MAC {} · stav {} · rýchlosť {} Mb/s · duplex {}",
                ovladac(&p.join("device")).unwrap_or_else(|| "?".into()),
                citaj(p.join("address")).unwrap_or_else(|| "?".into()),
                citaj(p.join("operstate")).unwrap_or_else(|| "?".into()),
                citaj(p.join("speed")).unwrap_or_else(|| "–".into()),
                citaj(p.join("duplex")).unwrap_or_else(|| "–".into()),
            ),
        );
    }
    // USB: každé zariadenie s výrobcom, názvom, rýchlosťou a rozhraniami (a ich ovládačmi)
    let usb = Path::new("/sys/bus/usb/devices");
    let mut zariadenia: Vec<String> = fs::read_dir(usb)
        .into_iter()
        .flatten()
        .flatten()
        .map(|z| z.file_name().to_string_lossy().to_string())
        .filter(|m| !m.contains(':') && usb.join(m).join("idVendor").exists())
        .collect();
    zariadenia.sort();
    for m in &zariadenia {
        let z = usb.join(m);
        let vid = citaj(z.join("idVendor")).unwrap_or_default();
        let mut popis = format!(
            "USB {m}: {vid}:{} {} {} · {} Mb/s",
            citaj(z.join("idProduct")).unwrap_or_default(),
            citaj(z.join("manufacturer")).unwrap_or_default(),
            citaj(z.join("product")).unwrap_or_default(),
            citaj(z.join("speed")).unwrap_or_else(|| "?".into()),
        );
        if vid == "1d6b" {
            popis += " · koreňový rozbočovač";
        }
        let mut rozhrania: Vec<String> = fs::read_dir(&z)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|r| r.file_name().to_string_lossy().starts_with(&format!("{m}:")))
            .map(|r| {
                let p = r.path();
                let cislo = |k: &str| hex(p.join(k)).unwrap_or(0) as u8;
                format!(
                    "{} ({})",
                    samomeranie::rozhranie_usb(
                        cislo("bInterfaceClass"),
                        cislo("bInterfaceSubClass"),
                        cislo("bInterfaceProtocol")
                    ),
                    ovladac(&p).unwrap_or_else(|| "bez ovládača".into())
                )
            })
            .collect();
        rozhrania.sort();
        if !rozhrania.is_empty() {
            popis += &format!(" · rozhrania: {}", rozhrania.join(", "));
        }
        // R239: stav portov rozbočovača – či port zariadenie vôbec vidí (Odroid 27. 11.: USB kľúč sa neohlásil)
        let porty = porty_rozbocovaca(&z, m);
        if !porty.is_empty() {
            popis += &format!(" · porty: {}", porty.join(", "));
        }
        riadok(&mut t, popis);
    }
    // R256: stav portov priamo z radiča xHCI (debugfs, register PORTSC): napájanie, pripojenie, stav linky
    // (U0 = USB 3.0 beží, RxDetect = protistrana USB 3.0 nezistená, Polling/Compliance/Inactive = linka sa
    // nedohodla) a rýchlosť – rozlíši zlý kontakt, nezapojený pár USB 3.0 a zlyhané dohodnutie linky
    for r in portsc_xhci(Path::new("/sys/kernel/debug/usb/xhci")) {
        riadok(&mut t, r);
    }
    // monitor (EDID cez grafický ovládač; na RPi s firmvérovou obrazovkou EDID v jadre nie je)
    let mut monitor = false;
    for z in fs::read_dir("/sys/class/drm").into_iter().flatten().flatten() {
        let p = z.path();
        let Ok(edid) = fs::read(p.join("edid")) else { continue };
        if edid.is_empty() {
            continue;
        }
        monitor = true;
        let vystup = z.file_name().to_string_lossy().to_string();
        let rezim =
            fs::read_to_string(p.join("modes")).ok().and_then(|m| m.lines().next().map(str::to_string));
        match samomeranie::rozloz_edid(&edid) {
            Some(e) => riadok(
                &mut t,
                format!(
                    "monitor {vystup}: výrobca {} · kód {:04x} · {} · sér. č. {} · rok {} · najlepšie {} · jadro nastavilo {} · EDID {} B{}",
                    e.vyrobca,
                    e.kod_vyrobku,
                    e.nazov.as_deref().unwrap_or("bez názvu"),
                    e.seriove.as_deref().unwrap_or("–"),
                    e.rok,
                    e.rozlisenie.map_or("?".into(), |(w, h)| format!("{w}×{h}")),
                    rezim.as_deref().unwrap_or("?"),
                    edid.len(),
                    // R259: falošný monitor vlastníka (HDMI dummy plug, 27. 11. na RPi 3 B+) – merania bez skutočnej
                    // obrazovky sa v záznamoch nesmú pliesť so skutočným TV a monitorom
                    if je_falosny_monitor(&e.vyrobca, e.kod_vyrobku, e.nazov.as_deref()) {
                        " · FALOŠNÝ MONITOR (HDMI dummy plug)"
                    } else {
                        ""
                    }
                ),
            ),
            None => riadok(&mut t, format!("monitor {vystup}: popis EDID je poškodený ({} B)", edid.len())),
        }
        // R226: čo vie televízor prehrať cez HDMI (rozšírenie CTA-861) – pre prehrávač LÝRA
        if let Some(z) = samomeranie::rozloz_zvuk_edid(&edid) {
            riadok(&mut t, format!("zvuk monitora {vystup}: {}", z.popis()));
        }
    }
    if !monitor {
        let fb = citaj("/sys/class/graphics/fb0/virtual_size").unwrap_or_else(|| "–".into());
        let meno = citaj("/sys/class/graphics/fb0/name").unwrap_or_else(|| "–".into());
        riadok(
            &mut t,
            format!("obrazovka: {meno} {fb} (popis monitora EDID jadro nemá – obrazovku nastavil firmvér)"),
        );
    }
    // čipy siete na zbernici MDIO (adresa, ID čipu, ovládač) – TV krabičky majú často iný čip, ako udáva
    // výrobca; podľa toho sa nastaví popis hardvéru
    if let Ok(z) = std::fs::read_dir("/sys/bus/mdio_bus/devices") {
        let mut cipy: Vec<String> = z
            .flatten()
            .map(|d| {
                let cesta = d.path();
                let id = citaj(cesta.join("phy_id")).unwrap_or_else(|| "?".into());
                let ovladac = std::fs::read_link(cesta.join("driver"))
                    .ok()
                    .and_then(|c| c.file_name().map(|n| n.to_string_lossy().into_owned()))
                    .unwrap_or_else(|| "bez ovládača".into());
                format!("{} – ID {id}, {ovladac}", d.file_name().to_string_lossy())
            })
            .collect();
        cipy.sort();
        if cipy.is_empty() {
            riadok(&mut t, "čip siete (MDIO): jadro nenašlo žiadny");
        }
        for c in cipy {
            riadok(&mut t, format!("čip siete (MDIO): {c}"));
        }
    }
    // vstupné zariadenia podľa jadra
    if let Some(v) = citaj("/proc/bus/input/devices") {
        let mena: Vec<&str> = v
            .lines()
            .filter_map(|r| r.strip_prefix("N: Name=\"").and_then(|n| n.strip_suffix('"')))
            .collect();
        if !mena.is_empty() {
            riadok(&mut t, format!("vstupy: {}", mena.join(" · ")));
        }
    }
    let zony = snimace_teploty();
    if !zony.is_empty() {
        riadok(&mut t, format!("snímače teploty: {}", zony.join(" · ")));
    }
    t
}

/// Všetky snímače teploty (zóny jadra) s teplotou.
pub fn snimace_teploty() -> Vec<String> {
    let mut v: Vec<_> = fs::read_dir("/sys/class/thermal")
        .into_iter()
        .flatten()
        .flatten()
        .map(|z| z.path())
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("thermal_zone")))
        .collect();
    v.sort();
    v.iter()
        .map(|p| {
            let teplota = citaj(p.join("temp")).and_then(|s| s.parse::<f64>().ok()).map(|m| m / 1000.0);
            format!(
                "{} {}",
                citaj(p.join("type")).unwrap_or_else(|| "?".into()),
                teplota.map_or("?".into(), |t| format!("{t:.1} °C"))
            )
        })
        .collect()
}

/// Skutočný takt jadra 0 (MHz).
pub fn takt_mhz() -> Option<u32> {
    citaj("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq")?.parse::<u32>().ok().map(|k| k / 1000)
}

/// Stav systému: takty jadier, pamäť, jadro Linuxu a jeho príkazový riadok.
pub fn stav_systemu() -> String {
    let mut t = String::new();
    let mut takty = Vec::new();
    for j in 0..16 {
        let p = format!("/sys/devices/system/cpu/cpu{j}");
        if !Path::new(&p).exists() {
            break;
        }
        let zapnute = citaj(format!("{p}/online")).is_none_or(|s| s == "1");
        let takt = citaj(format!("{p}/cpufreq/scaling_cur_freq")).and_then(|s| s.parse::<u32>().ok());
        takty.push(match (zapnute, takt) {
            (false, _) => format!("cpu{j} vypnuté"),
            (true, Some(k)) => format!("cpu{j} {} MHz", k / 1000),
            (true, None) => format!("cpu{j} ?"),
        });
    }
    riadok(&mut t, format!("jadrá: {}", takty.join(" · ")));
    if let Some(g) = citaj("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor") {
        riadok(&mut t, format!("regulácia taktu: {g}"));
    }
    if let Some(m) = citaj("/proc/meminfo") {
        let hodnota = |k: &str| {
            m.lines()
                .find(|r| r.starts_with(k))
                .and_then(|r| r.split_whitespace().nth(1))
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0)
                / 1024
        };
        riadok(
            &mut t,
            format!(
                "pamäť: spolu {} MB · dostupná {} MB · voľná {} MB · odkladacia použitá {} MB",
                hodnota("MemTotal:"),
                hodnota("MemAvailable:"),
                hodnota("MemFree:"),
                hodnota("SwapTotal:").saturating_sub(hodnota("SwapFree:"))
            ),
        );
    }
    // R130 (prvý krok – len meranie): napätia regulátorov dosky, základ pre budúcu skúšku podvoltovania.
    // R243: `microvolts` je napätie, ktoré ovládač regulátora nastavil (pri pevných regulátoroch hodnota z popisu
    // hardvéru) – nie meranie. Odroid C4 27. 11. bežal z adaptéra 5 V (pod minimom 5,5 V) a riadok ukázal „12V 12.000 V“.
    let mut napatia: Vec<String> = fs::read_dir("/sys/class/regulator")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|z| {
            let p = z.path();
            let uv = citaj(p.join("microvolts"))?.parse::<f64>().ok()?;
            Some(format!("{} {:.3} V", citaj(p.join("name")).unwrap_or_else(|| "?".into()), uv / 1e6))
        })
        .collect();
    napatia.sort();
    if !napatia.is_empty() {
        riadok(
            &mut t,
            format!("napätia regulátorov (nastavené ovládačom, nie merané): {}", napatia.join(" · ")),
        );
    }
    // R193: skutočné takty a napätia grafického čipu Raspberry Pi zo schránky firmvéru
    if let Ok(s) = crate::vcio::Schranka::otvor() {
        riadok(&mut t, format!("VideoCore (R193): {}", s.popis()));
    }
    if let Some(v) = citaj("/proc/version") {
        riadok(&mut t, format!("jadro: {}", v.split_whitespace().take(3).collect::<Vec<_>>().join(" ")));
    }
    if let Some(c) = citaj("/proc/cmdline") {
        riadok(&mut t, format!("príkazový riadok jadra: {c}"));
    }
    if let Some(u) = citaj("/proc/loadavg") {
        riadok(
            &mut t,
            format!(
                "priemerná záťaž (1/5/15 min): {}",
                u.split_whitespace().take(3).collect::<Vec<_>>().join(" ")
            ),
        );
    }
    t
}

/// Čo má vlákno záznamu urobiť.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Uloha {
    /// Záznam danej minúty merania.
    Zaznam(u32),
    /// Opakovanie zápisu, ktorý sa predtým nepodaril (karta alebo kľúč neboli k dispozícii).
    Opakovanie,
}

/// Čo pripraví hlavná slučka (rýchlo, bez čakania) – zvyšok urobí vlákno s najnižšou prioritou.
#[derive(Debug)]
pub struct Priprava {
    /// Hlavička a údaje, ktoré treba odčítať presne v okamihu záznamu (teplota, obrazovka, strážca).
    pub text: String,
    /// Doplnok na koniec správy (hlásenia jadra, krivka teploty).
    pub dovetok: String,
    /// Obraz obrazovky na snímku (PNG sa stlačí až vo vlákne).
    pub platno: Option<orchidea_pismo::Platno>,
    /// Pridať identifikáciu hardvéru (na začiatku a na konci merania).
    pub identifikovat: bool,
    /// Disk, z ktorého SKLENÍK štartoval (napr. `mmcblk0`) – zapisuje sa len naň (H327).
    pub spustaci_disk: Option<String>,
    /// Meno súborov bez poradového čísla a nosiča.
    pub predpona: String,
}

#[derive(Debug)]
struct Vysledok {
    uloha: Uloha,
    zapis: Result<Zapisane, String>,
    /// Súbory, ktoré sa nepodarilo zapísať (pri chybe všetky – skúsia sa znova).
    nezapisane: Vec<Subor>,
}

/// Riadenie samomerania v hlavnej slučke KLÍČA (R122). Hlavná slučka len odčíta hodnoty, ktoré už má
/// (teplotu, výkon a vyťaženie zo strážcu); všetko ostatné robí jedno vlákno s najnižšou prioritou.
#[derive(Debug, Default)]
pub struct Riadenie {
    /// Začiatok merania: okamih a hodiny „beží“ (s).
    zaciatok: Option<(Instant, u64)>,
    /// Index ďalšieho míľnika (minúty záznamov – `MILNIKY_MIN`, pri tepelnom pokuse koniec každej fázy).
    dalsi: usize,
    /// Vlastné míľniky (R160 – tepelný pokus); prázdne = `MILNIKY_MIN`.
    milniky: Vec<u32>,
    zaznamy: Vec<(u32, bool)>,
    krivka: Vec<samomeranie::BodKrivky>,
    dalsi_bod_s: u64,
    fronta: Vec<Subor>,
    vlakno: Option<std::thread::JoinHandle<Vysledok>>,
    /// (oddiel, poradie) z posledného úspešného zápisu.
    predosle: Option<(String, u32)>,
    nosic: Option<String>,
    chyba: Option<String>,
    dalsi_pokus: Option<Instant>,
    /// R244: rýchla skúška – záverečný záznam čaká, kým dobehnú skúšky (najdlhšie `RYCHLA_NAJDLHSIE_MIN`).
    drzat_koniec: bool,
    skusky_bezia: bool,
    /// H67: skúšky odložené do nečinnosti alebo prerušené klávesom (Domov hneď) – záverečný záznam čaká bez stropu.
    skusky_odlozene: bool,
    /// H67: posledné spustenie skúšok (meranie pri nečinnosti) – od neho sa počíta strop `RYCHLA_NAJDLHSIE_MIN`.
    skusky_od: Option<Instant>,
}

/// R244: minúty záznamov rýchlej skúšky – pri štarte a záverečný (najskôr v 3. minúte, keď dobehnú skúšky).
pub const RYCHLE_MILNIKY: [u32; 2] = [0, 3];
/// R244: záverečný záznam rýchlej skúšky najneskôr v 15. minúte, aj keď niektorá skúška nedobehla.
pub const RYCHLA_NAJDLHSIE_MIN: u64 = 15;

impl Riadenie {
    /// R244: rýchla skúška – záznam pri štarte a záverečný hneď, ako dobehnú skúšky videa, zvuku a HEVC.
    pub fn rychla() -> Riadenie {
        Riadenie { milniky: RYCHLE_MILNIKY.to_vec(), drzat_koniec: true, ..Riadenie::default() }
    }

    /// R244: bežia ešte skúšky? (hlavná slučka to nastaví v každom kroku)
    pub fn skusky_bezia(&mut self, bezia: bool) {
        self.skusky_bezia = bezia;
    }

    /// H67: sú skúšky odložené do nečinnosti (alebo prerušené klávesom a čakajú na ďalšiu)? Záverečný záznam
    /// rýchlej skúšky potom čaká bez časového stropu – HOTOVÉ až s výsledkami skúšok.
    pub fn odlozene_skusky(&mut self, odlozene: bool) {
        self.skusky_odlozene = odlozene;
    }

    /// H67: skúšky sa (znova) spúšťajú pri nečinnosti – strop `RYCHLA_NAJDLHSIE_MIN` sa počíta od tejto chvíle.
    pub fn skusky_spustene(&mut self, od: Instant) {
        self.skusky_od = Some(od);
    }

    /// Meranie s vlastnými minútami záznamov (R160 – tepelný pokus).
    pub fn s_milnikmi(milniky: Vec<u32>) -> Riadenie {
        Riadenie { milniky, ..Riadenie::default() }
    }

    /// Minúty záznamov.
    pub fn milniky(&self) -> &[u32] {
        if self.milniky.is_empty() { &samomeranie::MILNIKY_MIN } else { &self.milniky }
    }

    /// Sekundy od začiatku merania.
    pub fn uplynulo_s(&self) -> Option<u64> {
        self.zaciatok.map(|z| z.0.elapsed().as_secs())
    }

    /// Začne meranie (raz). Vráti `true`, ak práve začalo.
    pub fn zacni(&mut self, bezi_s: u64) -> bool {
        if self.zaciatok.is_some() {
            return false;
        }
        self.zaciatok = Some((Instant::now(), bezi_s));
        true
    }

    /// Hodiny „beží“ (s) pri začiatku merania.
    pub fn zaciatok_s(&self) -> Option<u64> {
        self.zaciatok.map(|z| z.1)
    }

    /// Bod krivky teploty – raz za 30 s, len prvých 30 minút. Hodnoty sú z posledného kroku strážcu;
    /// navyše sa prečíta len takt (jeden malý súbor jadra).
    pub fn bod(
        &mut self,
        teplota: Option<f64>,
        vykon: f64,
        strop_mhz: u32,
        vytazenie: Option<f64>,
        okolie: Option<f64>,
    ) {
        let Some((z, _)) = self.zaciatok else { return };
        let s = z.elapsed().as_secs();
        let koniec = *self.milniky().last().unwrap_or(&30) as u64 * 60;
        if s < self.dalsi_bod_s || self.dalsi_bod_s > koniec {
            return;
        }
        self.krivka.push(samomeranie::BodKrivky {
            s,
            teplota,
            vykon,
            strop_mhz,
            takt_mhz: takt_mhz(),
            vytazenie,
            okolie,
        });
        self.dalsi_bod_s += samomeranie::KROK_KRIVKY_S;
    }

    pub fn krivka(&self) -> &[samomeranie::BodKrivky] {
        &self.krivka
    }

    /// Úloha, ktorá je na rade (ak práve nebeží iná).
    pub fn na_rade(&self) -> Option<Uloha> {
        let (z, _) = self.zaciatok?;
        if self.vlakno.is_some() {
            return None;
        }
        if let Some(&m) = self.milniky().get(self.dalsi) {
            let uplynulo = z.elapsed();
            // R244: záverečný záznam rýchlej skúšky počká na skúšky (najdlhšie RYCHLA_NAJDLHSIE_MIN); H67: na odložené
            // skúšky bez stropu, strop od ich posledného spustenia
            let od_skusok = self.skusky_od.map_or(uplynulo, |t| t.elapsed());
            let cakat = self.drzat_koniec
                && self.dalsi + 1 == self.milniky().len()
                && (self.skusky_odlozene
                    || (self.skusky_bezia && od_skusok < Duration::from_secs(RYCHLA_NAJDLHSIE_MIN * 60)));
            return (uplynulo >= Duration::from_secs(m as u64 * 60) && !cakat).then_some(Uloha::Zaznam(m));
        }
        (!self.fronta.is_empty() && self.dalsi_pokus.is_none_or(|t| Instant::now() >= t))
            .then_some(Uloha::Opakovanie)
    }

    /// Spustí úlohu vo vlákne s najnižšou prioritou.
    pub fn spusti(&mut self, uloha: Uloha, p: Priprava) {
        if let Uloha::Zaznam(_) = uloha {
            self.dalsi += 1;
        }
        let mut fronta = std::mem::take(&mut self.fronta);
        let predosle = self.predosle.clone();
        let nl = samomeranie::NL;
        self.vlakno = Some(std::thread::spawn(move || {
            // najnižšia priorita: stláčanie snímky a zápis nepredbehnú strážcu ani nič iné
            let _ = sys::nizka_priorita();
            let t = Instant::now();
            let mut subory = Vec::new();
            if let Uloha::Zaznam(m) = uloha {
                let mut text = p.text;
                // snímače a stav systému sa čítajú hneď – ešte pred stláčaním snímky
                text += &samomeranie::nadpis("SNÍMAČE TEPLOTY A SYSTÉM");
                text += &format!("  {}{nl}", snimace_teploty().join(" · "));
                text += &stav_systemu();
                if p.identifikovat {
                    text += &samomeranie::nadpis("IDENTIFIKÁCIA HARDVÉRU");
                    text += &identifikacia();
                }
                text += &p.dovetok;
                let png = p.platno.map(|pl| (pl.sirka, pl.vyska, pl.png()));
                text += &samomeranie::nadpis("SNÍMKA OBRAZOVKY");
                match &png {
                    Some((w, h, d)) => {
                        text += &format!(
                            "  {ZNACKA_PORADIA}-…-{m:02}min.png · {w}×{h} · {} kB{nl}",
                            d.len().div_ceil(1024)
                        )
                    }
                    None => text += &format!("  bez snímky{nl}"),
                }
                subory.push(Subor { pripona: ".txt".into(), obsah: text.into_bytes(), do_spolu: true });
                if let Some((_, _, d)) = png {
                    subory.push(Subor { pripona: format!("-{m:02}min.png"), obsah: d, do_spolu: false });
                }
            }
            let priprava = t.elapsed();
            // najprv to, čo sa predtým nepodarilo zapísať – správy zostanú v správnom poradí
            fronta.extend(subory);
            // H327: len spúšťací disk – keď chýba, správy ostanú vo fronte a zapíšu sa pri ďalšom zázname
            let nosice: Vec<Nosic> = nosic_spustaciho(p.spustaci_disk.as_deref()).into_iter().collect();
            let zaver = |zapis: Duration| {
                format!(
                    "  záznam trval: príprava a snímka {} ms · zápis na kartu {} ms · vlákno s najnižšou prioritou{nl}{nl}",
                    priprava.as_millis(),
                    zapis.as_millis()
                )
            };
            match zapis(&nosice, &p.predpona, predosle.as_ref(), &fronta, &zaver) {
                Ok(z) => Vysledok { uloha, zapis: Ok(z), nezapisane: Vec::new() },
                Err(e) => Vysledok { uloha, zapis: Err(e), nezapisane: fronta },
            }
        }));
    }

    /// Prevezme výsledok vlákna, ak skončilo. Vráti správu do denníka.
    pub fn dokonci(&mut self) -> Option<String> {
        if !self.vlakno.as_ref()?.is_finished() {
            return None;
        }
        let v = self.vlakno.take()?.join();
        let co = |u: Uloha| match u {
            Uloha::Zaznam(m) => format!("záznam {m}. minúty"),
            Uloha::Opakovanie => "opakovaný zápis".into(),
        };
        Some(match v {
            Ok(Vysledok { uloha, zapis: Ok(z), .. }) => {
                self.predosle = Some((z.nosic.oddiel.clone(), z.poradie));
                self.nosic = Some(z.nosic.popis.clone());
                self.chyba = None;
                self.dalsi_pokus = None;
                // čo sa predtým nepodarilo, je teraz zapísané
                for zaznam in &mut self.zaznamy {
                    zaznam.1 = true;
                }
                if let Uloha::Zaznam(m) = uloha {
                    self.zaznamy.push((m, true));
                }
                // R247: ten istý text aj zberaču meraní v miestnej sieti (vlastné vlákno, nečaká sa);
                // R253: po poslednom milníku nesie posledný text aj koniec merania (HOTOVÉ)
                let koniec = self.dalsi >= self.milniky().len();
                let n = z.texty.len();
                for (i, (meno, obsah)) in z.texty.iter().enumerate() {
                    crate::zber::zaznam(meno, obsah, koniec && i + 1 == n);
                }
                let subory: Vec<String> =
                    z.subory.iter().map(|(m, b)| format!("{m} ({} kB)", b.div_ceil(1024))).collect();
                format!(
                    "{} zapísaný na {} ({}): {}",
                    co(uloha),
                    z.nosic.popis,
                    z.nosic.oddiel,
                    subory.join(", ")
                )
            }
            Ok(Vysledok { uloha, zapis: Err(e), nezapisane }) => {
                self.fronta = nezapisane;
                if let Uloha::Zaznam(m) = uloha {
                    self.zaznamy.push((m, false));
                }
                self.chyba = Some(e.clone());
                self.dalsi_pokus = Some(Instant::now() + Duration::from_secs(60));
                format!("{} sa nepodarilo zapísať: {e} – skúsi sa znova", co(uloha))
            }
            Err(_) => {
                self.chyba = Some("vlákno záznamu zlyhalo".into());
                self.dalsi_pokus = Some(Instant::now() + Duration::from_secs(60));
                "vlákno záznamu zlyhalo".into()
            }
        })
    }

    /// Prvý záznam je vybavený (zapísaný alebo zlyhal) – pre skúšku v emulátore.
    pub fn prvy_vybaveny(&self) -> bool {
        !self.zaznamy.is_empty() || (self.zaciatok.is_some() && self.dalsi > 0 && self.vlakno.is_none())
    }

    /// Čo ukáže riadok „Meranie“.
    pub fn stav(&self) -> crate::obrazovka::Samomeranie {
        use crate::obrazovka::Samomeranie;
        let Some((_, s0)) = self.zaciatok else { return Samomeranie::Pripravuje };
        let poradie = self.predosle.as_ref().map(|p| p.1);
        let n = self.milniky().len();
        let vsetko = self.dalsi >= n && self.vlakno.is_none();
        match (vsetko, poradie) {
            (true, Some(p)) if self.fronta.is_empty() => {
                Samomeranie::Hotove { poradie: p, nosic: self.nosic.clone().unwrap_or_default() }
            }
            (true, _) => Samomeranie::Nezapisane(
                self.chyba.as_deref().unwrap_or("neznáma chyba").chars().take(60).collect(),
            ),
            _ => Samomeranie::Bezi {
                zaznamy: self.zaznamy.clone(),
                pri_s: s0 + self.milniky()[self.dalsi.min(n - 1)] as u64 * 60,
                poradie,
                milniky: self.milniky().to_vec(),
            },
        }
    }
}

/// R239: porty rozbočovača USB s ich stavom z jadra („not attached“, „configured“, „suspended“ …), napr. „1 not
/// attached“. Bez atribútu `state` (staršie jadro) len typ pripojenia.
fn porty_rozbocovaca(zariadenie: &Path, meno: &str) -> Vec<String> {
    let mut v = Vec::new();
    // R256: koreňový rozbočovač `usbN` má rozhranie `N-0:1.0` (porty `usbN-portM`), ostatné `meno:1.0`
    let predpona = match meno.strip_prefix("usb") {
        Some(n) if n.chars().all(|c| c.is_ascii_digit()) => format!("{n}-0:"),
        _ => format!("{meno}:"),
    };
    for r in fs::read_dir(zariadenie).into_iter().flatten().flatten() {
        if !r.file_name().to_string_lossy().starts_with(&predpona) {
            continue;
        }
        for p in fs::read_dir(r.path()).into_iter().flatten().flatten() {
            let nazov = p.file_name().to_string_lossy().into_owned();
            let Some((_, cislo)) = nazov.rsplit_once("-port") else { continue };
            let stav = fs::read_to_string(p.path().join("state"))
                .or_else(|_| fs::read_to_string(p.path().join("connect_type")))
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|_| "?".into());
            // R256: dvojica portu USB 2.0 a USB 3.0 toho istého konektora (X96 27. 11.: kľúč v modrom porte len
            // pri 480 Mb/s – je port USB 3.0 vôbec spárovaný s konektorom?)
            let dvojica = fs::read_link(p.path().join("peer"))
                .ok()
                .and_then(|c| c.file_name().map(|n| format!(" ↔ {}", n.to_string_lossy())))
                .unwrap_or_default();
            v.push((cislo.parse::<u32>().unwrap_or(0), format!("{cislo} {stav}{dvojica}")));
        }
    }
    v.sort();
    v.into_iter().map(|(_, s)| s).collect()
}

/// R259: známe falošné monitory (HDMI dummy plug) podľa popisu EDID. Vlastníkove (lapert.sk, 4K 60 Hz) sa hlásia
/// ako výrobca „BBC“, kód 0104, názov „HDP-V104“, sériové „demoset-1“, rok 2018.
pub fn je_falosny_monitor(vyrobca: &str, kod: u16, nazov: Option<&str>) -> bool {
    (vyrobca == "BBC" && kod == 0x0104) || nazov.is_some_and(|n| n.trim().eq_ignore_ascii_case("HDP-V104"))
}

/// R256: riadky „radič xHCI …: port NN – PORTSC“ zo stromu debugfs `usb/xhci/<radič>/ports/portNN/portsc`.
fn portsc_xhci(koren: &Path) -> Vec<String> {
    let mut v = Vec::new();
    let mut radice: Vec<_> = fs::read_dir(koren).into_iter().flatten().flatten().map(|z| z.path()).collect();
    radice.sort();
    for r in radice {
        let mut porty: Vec<_> =
            fs::read_dir(r.join("ports")).into_iter().flatten().flatten().map(|z| z.path()).collect();
        porty.sort();
        for p in porty {
            let Ok(stav) = fs::read_to_string(p.join("portsc")) else { continue };
            v.push(format!(
                "radič USB {} {}: {}",
                r.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
                p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
                stav.split_whitespace().collect::<Vec<_>>().join(" ")
            ));
        }
    }
    v
}

#[cfg(test)]
mod testy_r256 {
    use super::*;

    #[test]
    fn r259_falosny_monitor() {
        assert!(je_falosny_monitor("BBC", 0x0104, Some("HDP-V104")));
        assert!(je_falosny_monitor("XYZ", 1, Some("hdp-v104 ")));
        assert!(!je_falosny_monitor("SAM", 0x0285, Some("SyncMaster")));
    }

    #[test]
    fn r256_porty_korena_a_portsc() {
        let d = std::env::temp_dir().join(format!("sklenik-r256-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        // koreňový rozbočovač usb1 s dvojicou portu usb2-port1
        let rh = d.join("usb1").join("1-0:1.0");
        let p2 = rh.join("usb1-port2");
        fs::create_dir_all(&p2).unwrap();
        fs::write(p2.join("state"), "configured\n").unwrap();
        let p3 = d.join("usb2").join("2-0:1.0").join("usb2-port1");
        fs::create_dir_all(&p3).unwrap();
        std::os::unix::fs::symlink(&p3, p2.join("peer")).unwrap();
        let p1 = rh.join("usb1-port1");
        fs::create_dir_all(&p1).unwrap();
        fs::write(p1.join("state"), "not attached\n").unwrap();
        assert_eq!(
            porty_rozbocovaca(&d.join("usb1"), "usb1"),
            vec!["1 not attached".to_string(), "2 configured ↔ usb2-port1".to_string()]
        );
        // PORTSC z debugfs
        let x = d.join("xhci").join("xhci-hcd.0.auto").join("ports");
        for (port, text) in [
            ("port02", "Powered Not-connected Disabled Link:RxDetect PortSpeed:0 Change: Wake: WCE WOE\n"),
            ("port01", "Powered Connected Enabled Link:U0 PortSpeed:3 Change: Wake:\n"),
        ] {
            fs::create_dir_all(x.join(port)).unwrap();
            fs::write(x.join(port).join("portsc"), text).unwrap();
        }
        let r = portsc_xhci(&d.join("xhci"));
        assert_eq!(r.len(), 2);
        assert_eq!(
            r[0],
            "radič USB xhci-hcd.0.auto port01: Powered Connected Enabled Link:U0 PortSpeed:3 Change: Wake:"
        );
        assert!(r[1].contains("Link:RxDetect"));
        let _ = fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod testy_r221 {
    #[test]
    fn r239_porty_rozbocovaca() {
        let d = std::env::temp_dir().join(format!("sklenik-porty-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let hub = d.join("1-1");
        for (port, stav) in
            [("1-1-port2", "configured"), ("1-1-port1", "not attached"), ("1-1-port10", "suspended")]
        {
            let p = hub.join("1-1:1.0").join(port);
            fs::create_dir_all(&p).unwrap();
            fs::write(p.join("state"), format!("{stav}\n")).unwrap();
        }
        // bez atribútu state – typ pripojenia
        let p = hub.join("1-1:1.0").join("1-1-port3");
        fs::create_dir_all(&p).unwrap();
        fs::write(p.join("connect_type"), "unknown\n").unwrap();
        assert_eq!(
            porty_rozbocovaca(&hub, "1-1"),
            vec!["1 not attached", "2 configured", "3 unknown", "10 suspended"]
        );
        let _ = fs::remove_dir_all(&d);
    }

    use super::*;

    #[test]
    fn jedna_chyba_disk_nevyradi() {
        let eio = std::io::Error::from_raw_os_error(5);
        let d = "skuska-r221";
        assert!(!oznac_ak_chybny(d, &eio));
        assert!(!je_chybny(d), "jediná chyba (prebúdzanie USB) nesmie disk vyradiť");
        assert!(!oznac_ak_chybny(d, &eio));
        assert!(oznac_ak_chybny(d, &eio), "tretia chyba za sebou vyradí");
        assert!(je_chybny(d));
        disk_v_poriadku(d);
        assert!(!je_chybny(d), "úspešné čítanie vyradenie ruší");
        // iné chyby ako EIO (napr. disk chýba) sa nepočítajú
        let enoent = std::io::Error::from_raw_os_error(2);
        for _ in 0..5 {
            assert!(!oznac_ak_chybny(d, &enoent));
        }
        assert!(!je_chybny(d));
        assert_eq!(disk_oddielu("mmcblk0p1"), "mmcblk0");
        assert_eq!(disk_oddielu("sda1"), "sda");
    }
}

#[cfg(test)]
mod testy_r244 {
    use super::*;

    /// Rýchla skúška: záverečný záznam najskôr v 3. minúte, počká na skúšky, najneskôr v 15. minúte.
    #[test]
    fn r244_rychla_skuska_caka_na_skusky() {
        let teraz = Instant::now();
        let pred = |s: u64| teraz.checked_sub(Duration::from_secs(s));
        let (Some(t1), Some(t4), Some(t16)) = (pred(60), pred(4 * 60), pred(16 * 60)) else {
            return; // hodiny systému bežia kratšie ako 16 min – nedá sa nastaviť začiatok v minulosti
        };
        let mut r = Riadenie::rychla();
        assert_eq!(r.milniky(), &RYCHLE_MILNIKY);
        r.dalsi = 1; // záznam 0. minúty je hotový
        r.zaciatok = Some((t1, 10));
        assert!(r.na_rade().is_none(), "pred 3. minútou nie");
        r.zaciatok = Some((t4, 10));
        r.skusky_bezia(true);
        assert!(r.na_rade().is_none(), "skúšky ešte bežia – čaká");
        r.skusky_bezia(false);
        assert!(matches!(r.na_rade(), Some(Uloha::Zaznam(3))), "skúšky dobehli – záverečný záznam");
        r.zaciatok = Some((t16, 10));
        r.skusky_bezia(true);
        assert!(matches!(r.na_rade(), Some(Uloha::Zaznam(3))), "najneskôr v 15. minúte aj so skúškami");
        // 30-minútové samomeranie a pokus na skúšky nečakajú
        let mut d = Riadenie { dalsi: 3, zaciatok: Some((t16, 10)), ..Riadenie::default() };
        d.skusky_bezia(true);
        assert!(d.na_rade().is_none(), "30. minúta ešte nie je");
    }

    /// H67: skúšky odložené do nečinnosti (Domov hneď) – záverečný záznam čaká aj po 15. minúte; strop 15 min sa
    /// počíta od posledného spustenia skúšok pri nečinnosti.
    #[test]
    fn h67_zaverecny_zaznam_caka_na_odlozene_skusky() {
        let teraz = Instant::now();
        let pred = |s: u64| teraz.checked_sub(Duration::from_secs(s));
        let (Some(t2), Some(t16), Some(t120)) = (pred(2 * 60), pred(16 * 60), pred(120 * 60)) else {
            return; // hodiny systému bežia kratšie ako 2 h – nedá sa nastaviť začiatok v minulosti
        };
        let mut r = Riadenie::rychla();
        r.dalsi = 1;
        r.zaciatok = Some((t120, 600));
        r.odlozene_skusky(true);
        assert!(r.na_rade().is_none(), "skúšky odložené (kláves ich prerušil) – HOTOVÉ ešte nie, ani po 2 h");
        r.odlozene_skusky(false);
        r.skusky_bezia(true);
        r.skusky_spustene(t2);
        assert!(r.na_rade().is_none(), "skúšky bežia 2 min od nečinnosti – čaká (strop od ich spustenia)");
        r.skusky_spustene(t16);
        assert!(matches!(r.na_rade(), Some(Uloha::Zaznam(3))), "skúšky bežia 16 min – strop");
        r.skusky_bezia(false);
        r.skusky_spustene(t2);
        assert!(matches!(r.na_rade(), Some(Uloha::Zaznam(3))), "skúšky dobehli – záverečný záznam");
    }
}

/// H327: výber nosiča nad vymysleným stromom `/sys` a `/dev` – zapisuje sa len na spúšťací disk, inak nič.
#[cfg(test)]
mod testy_h327 {
    use super::*;
    use std::path::PathBuf;

    /// Vymyslený strom: `sys/devices/<disk>/<oddiel>`, odkazy v `sys/class/block` a „zariadenia“ v `dev`.
    struct Strom {
        koren: PathBuf,
        /// totožnosť spúšťacieho zväzku tohto stromu (v prevádzke jedna na beh)
        pamat: std::sync::Mutex<Option<TotoznostZvazku>>,
    }

    impl Strom {
        fn novy(meno: &str) -> Strom {
            static CISLO: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let n = CISLO.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let koren = std::env::temp_dir().join(format!("klic-h327-{meno}-{}-{n}", std::process::id()));
            let _ = fs::remove_dir_all(&koren);
            fs::create_dir_all(koren.join("sys/class/block")).unwrap();
            fs::create_dir_all(koren.join("dev")).unwrap();
            Strom { koren, pamat: std::sync::Mutex::new(None) }
        }

        fn sys(&self) -> PathBuf {
            self.koren.join("sys")
        }

        fn dev(&self) -> PathBuf {
            self.koren.join("dev")
        }

        /// Disk s prvým oddielom; `typ` = obsah `device/type` (karty), `fat` = zavádzací sektor FAT32 alebo nuly.
        fn disk(&self, disk: &str, typ: Option<&str>, fat: bool) -> String {
            let oddiel = sklenik_korene::oddiel::meno_oddielu(disk, 1);
            let d = self.sys().join("devices").join(disk);
            fs::create_dir_all(d.join(&oddiel)).unwrap();
            fs::create_dir_all(d.join("device")).unwrap();
            if let Some(t) = typ {
                fs::write(d.join("device/type"), format!("{t}\n")).unwrap();
            }
            fs::write(d.join(&oddiel).join("partition"), "1\n").unwrap();
            let trieda = self.sys().join("class/block");
            std::os::unix::fs::symlink(&d, trieda.join(disk)).unwrap();
            std::os::unix::fs::symlink(d.join(&oddiel), trieda.join(&oddiel)).unwrap();
            let mut sektor = [0u8; 512];
            if fat {
                sektor[82..87].copy_from_slice(b"FAT32");
                sektor[510] = 0x55;
                sektor[511] = 0xAA;
            }
            fs::write(self.dev().join(&oddiel), sektor).unwrap();
            oddiel
        }

        fn nosic(&self, spustaci: Option<&str>) -> Option<String> {
            nosic_spustaciho_v(&self.sys(), &self.dev(), spustaci, &self.pamat).map(|n| n.oddiel)
        }

        fn vsetky(&self, spustaci: Option<&str>) -> Vec<String> {
            najdi_nosice_v(&self.sys(), &self.dev(), spustaci).into_iter().map(|n| n.oddiel).collect()
        }
    }

    impl Drop for Strom {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.koren);
        }
    }

    /// Spúšťací disk chýba (USB kľúč 02 sa odmlčal – R221): v systéme ostal cudzí USB kľúč s filmami a vnútorná
    /// pamäť s oddielom FAT. Starý výber („prvý nosič“) by vrátil cudzí kľúč; nový nevráti nič.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h327_bez_spustacieho_disku_nic() {
        let s = Strom::novy("bez");
        s.disk("sdb", None, true);
        s.disk("mmcblk2", Some("MMC"), true);
        // starý zoznam: cudzí kľúč prvý, vnútorná pamäť druhá – presne riziko č. 1 z mapy H326
        assert_eq!(s.vsetky(Some("sda")), ["sdb1", "mmcblk2p1"]);
        assert_eq!(s.nosic(Some("sda")), None, "spúšťací sda chýba – na iný disk sa nezapisuje");
        assert_eq!(s.nosic(Some("/dev/sda")), None);
        assert_eq!(s.nosic(None), None, "neznámy spúšťací disk – nič");
        assert_eq!(s.nosic(Some("")), None);
        assert_eq!(s.nosic(Some("../dev/sdb")), None);
        assert_eq!(s.nosic(Some("loop0")), None);
    }

    /// Vnútorná pamäť (eMMC) s oddielom FAT vedľa spúšťacej karty alebo kľúča: nikdy sa nevyberie namiesto nich.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h327_emmc_s_fat_sa_nevyberie() {
        let s = Strom::novy("emmc");
        s.disk("mmcblk2", Some("MMC"), true);
        s.disk("mmcblk1", Some("SD"), true);
        assert_eq!(s.nosic(Some("mmcblk1")).as_deref(), Some("mmcblk1p1"));
        assert_eq!(s.nosic(Some("/dev/mmcblk1")).as_deref(), Some("mmcblk1p1"));
        // karta bez FAT na prvom oddiele: nič – nie eMMC
        let s = Strom::novy("emmc2");
        s.disk("mmcblk2", Some("MMC"), true);
        s.disk("mmcblk1", Some("SD"), false);
        assert_eq!(s.nosic(Some("mmcblk1")), None);
        // typ pamäte sa nedá prečítať: berie sa ako vnútorná pamäť a nezapisuje sa na ňu, ani keby bola spúšťacia
        let s = Strom::novy("emmc3");
        s.disk("mmcblk0", None, true);
        s.disk("mmcblk3", Some("SDIO"), true);
        assert_eq!(s.nosic(Some("mmcblk0")), None);
        assert_eq!(s.nosic(Some("mmcblk3")), None);
        assert_eq!(druh_disku_v(&s.sys(), "mmcblk0").1, "eMMC");
        assert_eq!(druh_disku_v(&s.sys(), "mmcblk3").1, "eMMC");
        assert_eq!(druh_disku_v(&s.sys(), "mmcblk9").1, "eMMC", "disk, ktorý v /sys nie je");
        assert!(druh_disku_v(&s.sys(), "mmcblk0").0.contains("eMMC"), "kontrola karty rozhoduje podľa textu");
        // Odroid štartuje z modulu eMMC (R188): spúšťací disk známeho typu MMC je náš
        let s = Strom::novy("emmc4");
        s.disk("mmcblk0", Some("MMC"), true);
        assert_eq!(s.nosic(Some("mmcblk0")).as_deref(), Some("mmcblk0p1"));
        assert_eq!(druh_disku_v(&s.sys(), "mmcblk0"), ("vstavaná eMMC", "eMMC"));
    }

    /// Krabička 02 štartuje z USB kľúča `sda`; vedľa je cudzí kľúč `sdb` a vnútorná pamäť.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h327_usb_kluc_len_spustaci() {
        let s = Strom::novy("usb");
        s.disk("sda", None, true);
        s.disk("sdb", None, true);
        s.disk("mmcblk2", Some("MMC"), true);
        assert_eq!(s.nosic(Some("sda")).as_deref(), Some("sda1"));
        assert_eq!(s.nosic(Some("/dev/sda")).as_deref(), Some("sda1"));
        let n = nosic_spustaciho_v(&s.sys(), &s.dev(), Some("sda"), &s.pamat).unwrap();
        assert_eq!((n.popis.as_str(), n.skratka.as_str()), ("USB kľúč", "USB"));
        // cudzí kľúč sdb má iné číslo zväzku než náš (v prevádzke vždy – rovnaké majú len kópie tej istej karty)
        let nas = fs::read(s.dev().join("sda1")).unwrap();
        let mut cudzi = nas.clone();
        cudzi[67..71].copy_from_slice(&0xC0DE_0001u32.to_le_bytes());
        fs::write(s.dev().join("sdb1"), &cudzi).unwrap();
        assert_eq!(s.nosic(Some("sda")).as_deref(), Some("sda1"));
        // meno sda dostal cudzí kľúč a náš nikde nie je: nič
        fs::write(s.dev().join("sda1"), &cudzi).unwrap();
        assert_eq!(s.nosic(Some("sda")), None, "iný zväzok pod menom spúšťacieho disku");
        // kľúč sa po resete zbernice ohlásil ako sdb (H189) – jediný USB disk s naším zväzkom: zapisuje sa naň
        fs::write(s.dev().join("sdb1"), &nas).unwrap();
        assert_eq!(s.nosic(Some("sda")).as_deref(), Some("sdb1"));
        // bajt stavu „nečisto odpojené“ (FAT32: 65) totožnosť nemení
        let mut spinavy = nas.clone();
        spinavy[65] |= 1;
        fs::write(s.dev().join("sdb1"), &spinavy).unwrap();
        assert_eq!(s.nosic(Some("sda")).as_deref(), Some("sdb1"));
        // dva USB disky s naším zväzkom (kľúč a jeho kópia H318): nevyberá sa
        s.disk("sdc", None, true);
        assert_eq!(s.nosic(Some("sda")), None, "dva rovnaké zväzky – nevie sa, ktorý je spúšťací");
        fs::write(s.dev().join("sdc1"), &cudzi).unwrap();
        assert_eq!(s.nosic(Some("sda")).as_deref(), Some("sdb1"));
        // vnútorná pamäť s rovnakým zväzkom sa nehľadá nikdy; karta sa nepremenúva
        fs::write(s.dev().join("sdb1"), &cudzi).unwrap();
        fs::write(s.dev().join("mmcblk2p1"), &nas).unwrap();
        assert_eq!(s.nosic(Some("sda")), None);
        // náš kľúč je späť pod pôvodným menom
        fs::write(s.dev().join("sda1"), &nas).unwrap();
        assert_eq!(s.nosic(Some("sda")).as_deref(), Some("sda1"));
        // bez zapamätanej totožnosti (prvý výber ešte nebol) sa pod iným menom nehľadá nič
        let s = Strom::novy("usb3");
        s.disk("sdb", None, true);
        assert_eq!(s.nosic(Some("sda")), None);
        // oddiel s rovnakým menom, ktorý nie je pod spúšťacím diskom (odkaz vedie inam), sa odmietne
        let s = Strom::novy("usb2");
        s.disk("sdb", None, true);
        let cudzi = s.sys().join("devices/sdb/sdb1");
        std::os::unix::fs::symlink(&cudzi, s.sys().join("class/block/sda1")).unwrap();
        fs::write(s.dev().join("sda1"), fs::read(s.dev().join("sdb1")).unwrap()).unwrap();
        assert_eq!(s.nosic(Some("sda")), None);
        // karta SD ako spúšťací disk a neznámy druh mena
        assert_eq!(druh_disku_v(&s.sys(), "sda"), ("USB kľúč", "USB"));
        assert_eq!(druh_disku_v(&s.sys(), "nvme0n1").1, "NVMe");
    }
}
