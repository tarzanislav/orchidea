//! # H390 – ORCHIDEA Zápis obrazu – jednoduchý Zapisovač (MALÝ SADIČ)
//!
//! Vlastník 23. 12. 2026: „treba vyrobiť ešte jeden Zapisovač, ktorý nebude mať všetky tie zbytočné nastavenia, iba
//! zápis img súboru“. Vlastník si vo veľkom Zapisovači pripraví súkromný obraz pre konkrétneho človeka
//! (`…-pouzivatel.img`) a tomu dá len obraz a tento program – nech sa používatelia nezacyklia.
//!
//! - **Jeden zdroj, dva programy:** `orchidea-zapis.exe` je ten istý zdroj ako `sadic.exe` (druhý cieľ v Cargo.toml
//!   s tou istou `main.rs`); podľa mena cieľa ([`JE_TENTO_PROGRAM`]) otvorí len jednoduché okno. Zápis, poistky
//!   a overenie sú **to isté jadro** ako v Zapisovači – `platforma::vykonaj_presne` (main.rs): v zozname len SD karty
//!   a USB disky (disk so systémom nikdy), príprava kľúča (H371, H377), zápis s overením čítaním (BLAKE3), 2. oddiel
//!   cez zvyšok kľúča (H434: najviac 8 GiB, za ním nepridelené miesto pre budúci MEDIA) so súbormi zo zoznamu
//!   obrazu (H182) a s pamäťou Domova z obrazu (H340).
//! - **Obraz presne tak, ako je:** žiadne nastavenia z okna (SKLENIK.TXT, API-TOKENY.TXT, POLOHA.TXT ostanú z obrazu),
//!   žiadny kľúč domácnosti pre zberač, žiadny `_domov` z PC, žiadna záloha starej karty, žiadny zoznam zapísaných
//!   kariet. Na PC ostane len denník prípravy kľúča (H371, `%APPDATA%\ORCHIDEA`) – pre prípad chyby.
//! - **Len obraz ORCHIDEA OS** ([`rozober`]): iný súbor okno odmietne hneď pri výbere a jadro ešte raz pred zápisom
//!   ([`NIE_JE_ORCHIDEA`], kód 1 – disk sa ani neotvorí).
//! - **Okno** (`zapis_obrazu_okno.rs`, len Windows): 1 Obraz (Vybrať…), 2 USB kľúč alebo SD karta (Obnoviť), Zapísať,
//!   priebeh a stav; pred zápisom jedno potvrdenie s menom a veľkosťou disku. Jazyk podľa Windows (čeština,
//!   slovenčina, angličtina) – texty v [`KATALOG`] (tvar ako [`crate::texty`]); chyby jadra jednou vetou bez
//!   technických slov ([`vysvetli_chybu`]), podrobnosti pod ňou.
//! - **Príkazový riadok** (skripty, skúšky v CI): pozri [`POMOC`].

use crate::disk::{self, InfoDisku, Zbernica};
use crate::texty::{self, Jazyk};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Meno cieľa v Cargo.toml (súbor `orchidea-zapis.exe`).
pub const MENO_CIELA: &str = "orchidea-zapis";

/// Je toto zostavenie program Zápis obrazu? (Cargo nastaví `CARGO_BIN_NAME` podľa cieľa; skúšky bežia v cieli `sadic`.)
pub const JE_TENTO_PROGRAM: bool = match option_env!("CARGO_BIN_NAME") {
    Some(m) => rovnake(m, MENO_CIELA),
    None => false,
};

/// Zhoda dvoch textov v konštante (porovnanie `&str` v `const` zatiaľ nie je).
const fn rovnake(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// Chyba jadra pri inom obraze ako ORCHIDEA OS (`vykonaj_presne`, kód 1 – nič sa nezapísalo).
pub const NIE_JE_ORCHIDEA: &str = "nie je to obraz ORCHIDEA OS – nič sa nezapísalo (ORCHIDEA Zápis obrazu zapisuje \
                                   len obrazy ORCHIDEA OS)";

/// Pomoc príkazového riadka (príkazy po slovensky bez diakritiky – ako Zapisovač).
pub const POMOC: &str =
    "ORCHIDEA Zápis obrazu – jednoduchý Zapisovač (MALÝ SADIČ): hotový obraz ORCHIDEA OS na USB kľúč alebo SD kartu

  orchidea-zapis                                    okno (rovnaké ako dvojklik)
  orchidea-zapis zoznam                             disky, na ktoré sa smie zapisovať
  orchidea-zapis <obraz.img|.zip> <disk>            zapíše obraz presne tak, ako je, a overí ho čítaním

  --potvrdzujem <disk>   potvrdenie bez otázky (napr. v skriptoch)
  Obraz sa nemení: žiadne nastavenia, žiadna záloha; iný obraz ako ORCHIDEA OS sa nezapíše.
  <disk> = číslo disku z `orchidea-zapis zoznam`; disk so systémom počítača sa nikdy neponúkne.";

/// Pomoc po anglicky (iný jazyk systému ako čeština a slovenčina).
pub const POMOC_EN: &str = "ORCHIDEA Image Writer (Zápis obrazu) – a ready ORCHIDEA OS image onto a USB stick or SD card

  orchidea-zapis                                    window (same as double-click)
  orchidea-zapis zoznam                             drives that may be written to
  orchidea-zapis <image.img|.zip> <drive>           writes the image exactly as it is and verifies it by reading

  --potvrdzujem <drive>   confirmation without a question (e.g. in scripts)
  The image is not changed: no settings, no backup; an image other than ORCHIDEA OS is not written.
  <drive> = drive number from `orchidea-zapis zoznam`; the computer's system disk is never offered.";

/// Program Zápis obrazu: bez príkazu okno (Windows), inak príkazový riadok.
pub fn main() -> ExitCode {
    match spusti() {
        Ok(()) => ExitCode::SUCCESS,
        Err(crate::Chyba(kod, sprava)) => {
            eprintln!("ORCHIDEA Zápis obrazu: {sprava}");
            ExitCode::from(kod)
        }
    }
}

fn spusti() -> crate::Vysledok<()> {
    let a = crate::argumenty()?;
    let v: Vec<&str> = a.volne.iter().map(String::as_str).collect();
    match v.as_slice() {
        #[cfg(windows)]
        [] => std::process::exit(crate::zapis_obrazu_okno::spusti(a.dovol_virtualny)),
        ["zoznam"] => zoznam(a.dovol_virtualny),
        [cesta, d] if !cesta.starts_with('-') => zapis(cesta, crate::cislo_disku(d)?, &a),
        _ => {
            println!("{}", if texty::jazyk_systemu() == Jazyk::En { POMOC_EN } else { POMOC });
            Ok(())
        }
    }
}

/// Príkaz `orchidea-zapis <obraz> <disk>`: jadro Zapisovača bez úprav obrazu, potvrdenie ako `sadic zapis`.
#[cfg(windows)]
fn zapis(cesta: &str, cislo: u32, a: &crate::Argumenty) -> crate::Vysledok<()> {
    use crate::platforma;
    let mut chyba = None;
    let r = platforma::vykonaj_presne(
        cesta,
        cislo,
        a.dovol_virtualny,
        &mut platforma::potvrdenie_cli(a, &mut chyba),
        &mut platforma::priebeh_cli(),
        &std::sync::atomic::AtomicBool::new(false),
    );
    if let Some(e) = chyba {
        return Err(e);
    }
    let odtlacok = r?;
    println!("✅ zapísané a overené – odtlačok BLAKE3 {odtlacok}");
    for g in [&platforma::DRUHY_ODDIEL, &platforma::DOMOV_KARTY] {
        if let Some(riadok) = g.lock().ok().and_then(|g| g.clone()) {
            println!("{riadok}");
        }
    }
    println!("Kľúč môžete vytiahnuť a zasunúť do krabičky.");
    println!("{}", sklenik_karta::RADA_UMIESTNENIE);
    Ok(())
}

#[cfg(not(windows))]
fn zapis(_: &str, _: u32, _: &crate::Argumenty) -> crate::Vysledok<()> {
    Err(crate::Chyba(1, t(Jazyk::Sk, "zapis.len_windows").into()))
}

// ---- obraz ----

/// Druh vybraného súboru.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Druh {
    /// Obraz ORCHIDEA OS (`.img`).
    Orchidea,
    /// Obraz ORCHIDEA OS pre používateľa (`rezim=pouzivatel` v SKLENIK.TXT – H340).
    Pouzivatel,
    /// ZIP s obrazom `.img` – rozbalí sa a overí pri zápise (rozbalenie trvá).
    Zip,
}

/// Rozbor vybraného súboru: druh a veľkosť obrazu (pri ZIP-e rozbalená).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Obraz {
    pub druh: Druh,
    pub velkost: u64,
}

/// Prečo súbor nie je obraz na zápis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChybaObrazu {
    /// Súbor sa nedá otvoriť ani prečítať.
    Neotvori,
    /// Nie je to obraz ORCHIDEA OS (nemá oddiel FAT32 so SKLENIK.TXT).
    NieJeOrchidea,
    /// ZIP bez obrazu `.img`.
    ZipBezObrazu,
    /// Obraz ORCHIDEA OS s poškodeným zoznamom 2. oddielu (H182) – zápis by zlyhal.
    Poskodeny,
}

/// **Rozbor súboru pri výbere** (rýchly – číta len tabuľku oddielov, adresár FAT a zoznam 2. oddielu): obraz ORCHIDEA
/// OS, obraz pre používateľa, ZIP s obrazom, alebo dôvod, prečo sa nezapíše. Jadro zápisu to overí ešte raz.
pub fn rozober(cesta: &Path) -> Result<Obraz, ChybaObrazu> {
    let mut f = std::fs::File::open(cesta).map_err(|_| ChybaObrazu::Neotvori)?;
    let velkost = f.metadata().map_err(|_| ChybaObrazu::Neotvori)?.len();
    let mut znacka = [0u8; 4];
    let n = f.read(&mut znacka).map_err(|_| ChybaObrazu::Neotvori)?;
    if n == 4 && znacka == *b"PK\x03\x04" {
        let p = crate::zip::polozky(&mut f).map_err(|_| ChybaObrazu::ZipBezObrazu)?;
        let o = crate::zip::vyber_obraz(&p).ok_or(ChybaObrazu::ZipBezObrazu)?;
        return Ok(Obraz { druh: Druh::Zip, velkost: o.velkost });
    }
    if velkost == 0 || !velkost.is_multiple_of(sklenik_karta::SEKTOR) {
        return Err(ChybaObrazu::NieJeOrchidea);
    }
    let text = sklenik_karta::citaj_nastavenie(&mut f).map_err(|_| ChybaObrazu::NieJeOrchidea)?;
    if let Some(Err(_)) = crate::obraz_s2::rozpoznaj(&mut f) {
        return Err(ChybaObrazu::Poskodeny);
    }
    let druh =
        if sklenik_karta::rezim_pouzivatela_v_texte(&text) { Druh::Pouzivatel } else { Druh::Orchidea };
    Ok(Obraz { druh, velkost })
}

/// Riadok pod obrazom v okne: čo je vybrané, alebo prečo sa to nezapíše.
pub fn popis_obrazu(j: Jazyk, r: &Result<Obraz, ChybaObrazu>) -> String {
    match r {
        Ok(o) => {
            let v = disk::velkost(o.velkost);
            let k = match o.druh {
                Druh::Orchidea => "zapis.obraz.orchidea",
                Druh::Pouzivatel => "zapis.obraz.pouzivatel",
                Druh::Zip => "zapis.obraz.zip",
            };
            ts(j, k, &[("velkost", &v)])
        }
        Err(ChybaObrazu::Neotvori) => t(j, "zapis.obraz.neotvori").into(),
        Err(ChybaObrazu::NieJeOrchidea) => t(j, "zapis.obraz.nie_orchidea").into(),
        Err(ChybaObrazu::ZipBezObrazu) => t(j, "zapis.obraz.zip_bez_obrazu").into(),
        Err(ChybaObrazu::Poskodeny) => t(j, "zapis.obraz.poskodeny").into(),
    }
}

/// Miesta, kde okno pri štarte hľadá obraz: priečinok programu, aktuálny priečinok, Stiahnuté súbory.
pub fn miesta_hladania() -> Vec<PathBuf> {
    let mut miesta = Vec::new();
    if let Ok(p) = std::env::current_exe()
        && let Some(d) = p.parent()
    {
        miesta.push(d.to_path_buf());
    }
    if let Ok(d) = std::env::current_dir()
        && !miesta.contains(&d)
    {
        miesta.push(d);
    }
    if let Some(u) = std::env::var_os("USERPROFILE") {
        miesta.push(PathBuf::from(u).join("Downloads"));
    }
    miesta
}

/// Najviac toľko kandidátov sa pri štarte rozoberie (Stiahnuté súbory môžu byť veľké).
const NAJVIAC_KANDIDATOV: usize = 12;

/// **Obraz pri štarte okna:** v `miesta` (bez podpriečinkov) súbory `.img` a `.zip`, ktorých meno má
/// `pouzivatel`, `sklenik` alebo `orchidea`; prednosť má obraz pre používateľa (`…-pouzivatel.img` od vlastníka),
/// potom najnovší. Vráti prvý, ktorý je naozaj obraz na zápis ([`rozober`]).
pub fn najdi_obraz(miesta: &[PathBuf]) -> Option<PathBuf> {
    let mut kandidati: Vec<(bool, std::time::SystemTime, PathBuf)> = Vec::new();
    for m in miesta {
        for z in std::fs::read_dir(m).into_iter().flatten().flatten() {
            let meno = z.file_name().to_string_lossy().to_lowercase();
            let pripona = meno.ends_with(".img") || meno.ends_with(".zip");
            let pouzivatel = meno.contains("pouzivatel");
            if !pripona || !(pouzivatel || meno.contains("sklenik") || meno.contains("orchidea")) {
                continue;
            }
            let Ok(md) = z.metadata() else { continue };
            if md.is_file() {
                let cas = md.modified().unwrap_or(std::time::UNIX_EPOCH);
                kandidati.push((pouzivatel && meno.ends_with(".img"), cas, z.path()));
            }
        }
    }
    // obraz pre používateľa skôr, potom novší skôr
    kandidati.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    kandidati.into_iter().take(NAJVIAC_KANDIDATOV).map(|k| k.2).find(|p| rozober(p).is_ok())
}

// ---- disky a chyby ----

/// **Najväčší USB disk, ktorý sa hlási ako pevný** (nevymeniteľné médium), a Zápis obrazu ho ešte ponúkne: niektoré
/// rýchle USB kľúče sa tak hlásia (aj 256 GB). Väčší pevný USB disk je takmer iste zálohovací disk alebo SSD v puzdre
/// človeka, ktorý program dostal – ten sa neponúkne nikdy (Zapisovač vlastníka ho ponúka, Zápis obrazu nie).
pub const NAJVACSI_PEVNY: u64 = 300_000_000_000;

/// **Smie Zápis obrazu písať na tento disk?** Poistky Zapisovača ([`disk::posud`]: len SD karty a USB disky, disk so
/// systémom nikdy) a navyše žiadny veľký pevný USB disk ([`NAJVACSI_PEVNY`]). Platí v okne (zoznam) aj v jadre zápisu.
pub fn posud_kluca(d: &InfoDisku, dovol_virtualny: bool) -> Result<(), String> {
    disk::posud(d, dovol_virtualny)?;
    // karty (zbernica SD, MMC) sú vymeniteľné vždy; pevný veľký disk je len na zbernici USB
    if d.zbernica == Zbernica::Usb && !d.vymenitelny && d.velkost > NAJVACSI_PEVNY {
        return Err(format!(
            "pevný USB disk väčší ako {} (napr. zálohovací disk) – Zápis obrazu zapisuje len na USB kľúče a SD karty",
            disk::velkost(NAJVACSI_PEVNY)
        ));
    }
    Ok(())
}

/// **H418:** vymeniteľné médium väčšie ako toto dostane v zozname a v potvrdení upozornenie. Kľúč či karta
/// „256 GB“ má skutočne 246–257 GB (výrobcovia rátajú rôzne) – hranica s rezervou, aby bežný 256 GB kľúč upozornenie
/// nedostal; 512 GB a viac už áno (častejšie je to disk s dátami ako kľúč na obraz).
pub const VELKE_MEDIUM: u64 = 260_000_000_000;

/// **H418:** upozornenie pri médiu, ktoré Zápis obrazu ponúkne, ale môže to byť disk s dátami človeka.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Upozornenie {
    /// USB disk hlásený ako pevný (nevymeniteľné médium, do [`NAJVACSI_PEVNY`]) – môže to byť externý disk.
    PevnyUsb,
    /// Vymeniteľné médium nad [`VELKE_MEDIUM`].
    VelkeMedium,
}

/// Upozornenie pre médium (žiadne pri bežnom kľúči a karte; virtuálny disk skúšok nikdy).
pub fn upozornenie(d: &InfoDisku) -> Option<Upozornenie> {
    match druh_media(d) {
        DruhMedia::Virtualny => None,
        DruhMedia::UsbDisk => Some(Upozornenie::PevnyUsb),
        _ if d.velkost > VELKE_MEDIUM => Some(Upozornenie::VelkeMedium),
        _ => None,
    }
}

/// **H418 – ponuka diskov v okne** (čistá funkcia, overená skúškami bez okna).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ponuka {
    /// Disky, na ktoré smie Zápis obrazu písať ([`posud_kluca`]), v poradí čísel.
    pub disky: Vec<InfoDisku>,
    /// Predvybraný disk (index do `disky`): jediný vhodný disk, alebo ten, ktorý človek sám vybral predtým (ten istý
    /// disk – číslo, meno aj veľkosť). Pri viacerých diskoch bez výberu človeka **nič** – vyberie človek.
    pub vyber: Option<usize>,
    /// Kľúč textu ([`KATALOG`]) chyby, pre ktorú sa nič neponúka (`None` = bez chyby).
    pub chyba: Option<&'static str>,
}

/// **H418 – ponuka diskov:** `systemovy_zisteny` = podarilo sa zistiť, na ktorom disku je Windows; ak nie, nič sa
/// neponúkne (zlyhanie do bezpečia – inak by sa systémový disk nedal vylúčiť). `vybral_clovek` = disk, ktorý človek
/// v zozname sám vybral (po obnovení zoznamu ostane vybraný, len ak je to stále ten istý disk).
pub fn ponuka(
    vsetky: Vec<InfoDisku>,
    systemovy_zisteny: bool,
    dovol_virtualny: bool,
    vybral_clovek: Option<&InfoDisku>,
) -> Ponuka {
    if !systemovy_zisteny {
        return Ponuka { disky: Vec::new(), vyber: None, chyba: Some("zapis.chyba.system_neznamy") };
    }
    let mut disky: Vec<InfoDisku> =
        vsetky.into_iter().filter(|d| posud_kluca(d, dovol_virtualny).is_ok()).collect();
    disky.sort_by_key(|d| d.cislo);
    let ten_isty =
        |d: &InfoDisku, v: &InfoDisku| d.cislo == v.cislo && d.model == v.model && d.velkost == v.velkost;
    let vyber = match vybral_clovek.and_then(|v| disky.iter().position(|d| ten_isty(d, v))) {
        Some(i) => Some(i),
        None if disky.len() == 1 => Some(0),
        None => None,
    };
    Ponuka { disky, vyber, chyba: None }
}

/// Písmená jednotiek v zozname: „E:“, „E:, F:“; prázdne, ak Windows disku písmeno nedal.
pub fn text_pismen(pismena: &[char]) -> String {
    pismena.iter().map(|p| format!("{p}:")).collect::<Vec<_>>().join(", ")
}

/// **H418 – riadok zoznamu okna:** druh, veľkosť, písmeno jednotky (ak ho Windows dal), meno a krátke upozornenie
/// („USB kľúč 32.0 GB (E:) – SanDisk Ultra“, „USB disk 250.0 GB (F:) – Samsung T7 – ⚠ pevný disk“).
pub fn riadok_zoznamu(j: Jazyk, d: &InfoDisku, pismena: &[char]) -> String {
    let mut r = popis_s_pismenami(j, d, pismena);
    match upozornenie(d) {
        Some(Upozornenie::PevnyUsb) => r += &format!(" – {}", t(j, "zapis.upozornenie.pevny_kratko")),
        Some(Upozornenie::VelkeMedium) => r += &format!(" – {}", t(j, "zapis.upozornenie.velke_kratko")),
        None => {}
    }
    r
}

/// Príkaz `orchidea-zapis zoznam`: disky počítača a či na ne smie Zápis obrazu písať ([`posud_kluca`]).
#[cfg(windows)]
fn zoznam(dovol_virtualny: bool) -> crate::Vysledok<()> {
    // H418: systémový disk sa nedá zistiť – každý disk sa berie ako systémový (nič sa nesmie), povie sa prečo
    if !crate::windows::systemovy_disk_zisteny() {
        println!("⛔ {}", t(Jazyk::Sk, "zapis.chyba.system_neznamy"));
    }
    let pismena = crate::windows::pismena_diskov();
    for d in crate::windows::disky() {
        let verdikt = match posud_kluca(&d, dovol_virtualny) {
            Ok(()) => "✅ smie sa zapisovať".to_string(),
            Err(e) => format!("⛔ {e}"),
        };
        let p = pismena.get(&d.cislo).map_or(&[][..], Vec::as_slice);
        println!("disk {}: {}  {verdikt}", d.cislo, riadok_zoznamu(Jazyk::Sk, &d, p));
    }
    Ok(())
}

#[cfg(not(windows))]
fn zoznam(_: bool) -> crate::Vysledok<()> {
    Err(crate::Chyba(1, t(Jazyk::Sk, "zapis.len_windows").into()))
}

/// Druh média v zozname – tak, ako ho človek pozná.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhMedia {
    /// SD alebo microSD karta: zabudovaná čítačka (zbernica SD alebo MMC) alebo USB čítačka kariet (podľa mena).
    SdKarta,
    /// USB kľúč (vymeniteľné médium na USB).
    UsbKluc,
    /// USB disk hlásený ako pevný (do [`NAJVACSI_PEVNY`] – napr. rýchly kľúč).
    UsbDisk,
    /// Virtuálny disk (len skúšky).
    Virtualny,
}

/// Slová v mene zariadenia, podľa ktorých je USB zariadenie čítačka kariet („Generic- SD/MMC“, „USB3.0 CRW -SD“,
/// „Generic STORAGE DEVICE“ …), a slová kľúča („Generic Flash Disk“, „General UDisk“, „USB DISK 2.0“).
const SLOVA_KARTY: [&str; 9] =
    ["SD", "SDHC", "SDXC", "MICROSD", "MMC", "CARD", "READER", "CARDREADER", "CRW"];
const SLOVA_KLUCA: [&str; 4] = ["FLASH", "DISK", "UDISK", "DRIVE"];

/// Druh média podľa zbernice a mena: zabudovaná čítačka kariet má zbernicu SD (0x0C) alebo MMC (0x0D), USB čítačka
/// kariet je na zbernici USB – pozná sa podľa mena (len popis v zozname; o zápise rozhoduje [`posud_kluca`]).
pub fn druh_media(d: &InfoDisku) -> DruhMedia {
    let slova: Vec<String> = d
        .model
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_uppercase())
        .collect();
    let ma = |zoznam: &[&str]| slova.iter().any(|s| zoznam.contains(&s.as_str()));
    let ma_slovo = |x: &str| slova.iter().any(|s| s == x);
    let citacka = ma(&SLOVA_KARTY) || (!ma(&SLOVA_KLUCA) && ma_slovo("STORAGE") && ma_slovo("DEVICE"));
    match d.zbernica {
        Zbernica::Sd | Zbernica::Mmc => DruhMedia::SdKarta,
        Zbernica::Virtualna => DruhMedia::Virtualny,
        _ if citacka => DruhMedia::SdKarta,
        _ if d.vymenitelny => DruhMedia::UsbKluc,
        _ => DruhMedia::UsbDisk,
    }
}

/// Médium bez písmena jednotky: „SD karta 63.9 GB – Generic STORAGE DEVICE“, „USB kľúč 32.0 GB – SanDisk Ultra“.
pub fn popis_disku(j: Jazyk, d: &InfoDisku) -> String {
    popis_s_pismenami(j, d, &[])
}

/// Médium s písmenom jednotky (ak ho Windows dal): „USB kľúč 32.0 GB (E:) – SanDisk Ultra“.
pub fn popis_s_pismenami(j: Jazyk, d: &InfoDisku, pismena: &[char]) -> String {
    let druh = t(
        j,
        match druh_media(d) {
            DruhMedia::SdKarta => "zapis.druh.sd_karta",
            DruhMedia::UsbKluc => "zapis.druh.usb_kluc",
            DruhMedia::UsbDisk => "zapis.druh.usb_disk",
            DruhMedia::Virtualny => "zapis.druh.virtualny",
        },
    );
    let pismena = if pismena.is_empty() { String::new() } else { format!(" ({})", text_pismen(pismena)) };
    format!("{druh} {}{pismena} – {}", disk::velkost(d.velkost), d.model.trim())
}

/// Potvrdenie pred zápisom: druh, veľkosť, písmeno a meno média (na samostatnom riadku) a že sa všetko zmaže.
/// **H418:** pri pevnom USB disku a veľkom médiu je **na začiatku** výrazné upozornenie ([`upozornenie`]).
pub fn potvrdenie(j: Jazyk, d: &InfoDisku, pismena: &[char]) -> String {
    let zaklad = ts(j, "zapis.potvrd", &[("disk", &popis_s_pismenami(j, d, pismena))]);
    match upozornenie(d) {
        Some(Upozornenie::PevnyUsb) => format!("{}\n\n{zaklad}", t(j, "zapis.upozornenie.pevny")),
        Some(Upozornenie::VelkeMedium) => format!("{}\n\n{zaklad}", t(j, "zapis.upozornenie.velke")),
        None => zaklad,
    }
}

/// **Chyba jadra jednou vetou pre človeka** (okno): známe prípady vlastnou vetou bez technických slov a pod ňou
/// podrobnosti (preložené, ak ich katalóg Zapisovača pozná); hlášky kľúča H371/H377 (začínajú „Kľúč“) sú už
/// zrozumiteľné – len sa preložia.
pub fn vysvetli_chybu(j: Jazyk, e: &str) -> String {
    let prvy = e.lines().next().unwrap_or("").trim();
    if prvy.starts_with("Kľúč") {
        return texty::preloz(j, e);
    }
    let kluc = if e.contains(NIE_JE_ORCHIDEA) {
        // podrobnosti netreba – veta povie všetko
        return t(j, "zapis.chyba.nie_orchidea").into();
    } else if e.contains("väčší ako disk") || e.contains("väčšiu kartu") || e.contains("väčší kľúč")
    {
        "zapis.chyba.maly"
    } else if e.contains("medzitým zmenil") || e.contains("neexistuje (pozri") {
        "zapis.chyba.vymeneny"
    } else if prvy.starts_with("zrušené") {
        return t(j, "zapis.chyba.zrusene").into();
    } else if e.contains("OVERENIE ZLYHALO") {
        "zapis.chyba.overenie"
    } else if e.contains("KARTA NIE JE HOTOVÁ") {
        "zapis.chyba.nehotovy"
    } else {
        "zapis.chyba.ina"
    };
    format!("{}\n\n{}", t(j, kluc), ts(j, "zapis.podrobnosti", &[("text", &texty::preloz(j, e))]))
}

// ---- texty ----

/// Katalóg textov programu Zápis obrazu: kľúč, čeština, slovenčina, angličtina (tvar [`crate::texty`]; vlastný
/// katalóg – okno Zapisovača a jeho katalóg sa nemenia).
pub const KATALOG: &[(&str, &str, &str, &str)] = &[
    ("zapis.nazov", "ORCHIDEA Zápis obrazu", "ORCHIDEA Zápis obrazu", "ORCHIDEA Image Writer"),
    (
        "zapis.podtitul",
        "Hotový obraz ORCHIDEA OS na USB klíč nebo SD kartu",
        "Hotový obraz ORCHIDEA OS na USB kľúč alebo SD kartu",
        "A ready ORCHIDEA OS image onto a USB stick or SD card",
    ),
    ("zapis.krok_obraz", "1   Obraz", "1   Obraz", "1   Image"),
    (
        "zapis.krok_kluc",
        "2   USB klíč nebo SD karta",
        "2   USB kľúč alebo SD karta",
        "2   USB stick or SD card",
    ),
    ("zapis.druh.sd_karta", "SD karta", "SD karta", "SD card"),
    ("zapis.druh.usb_kluc", "USB klíč", "USB kľúč", "USB stick"),
    ("zapis.druh.usb_disk", "USB disk", "USB disk", "USB drive"),
    ("zapis.druh.virtualny", "Virtuální disk", "Virtuálny disk", "Virtual disk"),
    ("zapis.vybrat", "Vybrat…", "Vybrať…", "Choose…"),
    ("zapis.obnovit", "Obnovit", "Obnoviť", "Refresh"),
    ("zapis.zapisat", "Zapsat", "Zapísať", "Write"),
    ("zapis.zrusit", "Zrušit", "Zrušiť", "Cancel"),
    (
        "zapis.ziadny_obraz",
        "Obraz není vybraný – stiskněte Vybrat… (nebo ho sem přetáhněte myší).",
        "Obraz nie je vybraný – stlačte Vybrať… (alebo ho sem pretiahnite myšou).",
        "No image chosen – press Choose… (or drag it here with the mouse).",
    ),
    (
        "zapis.obraz.orchidea",
        "✓ Obraz ORCHIDEA OS · {velkost}",
        "✓ Obraz ORCHIDEA OS · {velkost}",
        "✓ ORCHIDEA OS image · {velkost}",
    ),
    (
        "zapis.obraz.pouzivatel",
        "✓ Obraz ORCHIDEA OS připravený pro vás · {velkost}",
        "✓ Obraz ORCHIDEA OS pripravený pre vás · {velkost}",
        "✓ ORCHIDEA OS image prepared for you · {velkost}",
    ),
    (
        "zapis.obraz.zip",
        "✓ ZIP s obrazem · {velkost} – zkontroluje se při zápisu",
        "✓ ZIP s obrazom · {velkost} – skontroluje sa pri zápise",
        "✓ ZIP with an image · {velkost} – checked when writing",
    ),
    (
        "zapis.obraz.nie_orchidea",
        "✗ Toto není obraz ORCHIDEA OS – vyberte soubor .img, který jste dostali.",
        "✗ Toto nie je obraz ORCHIDEA OS – vyberte súbor .img, ktorý ste dostali.",
        "✗ This is not an ORCHIDEA OS image – choose the .img file you were given.",
    ),
    (
        "zapis.obraz.neotvori",
        "✗ Soubor nejde otevřít – vyberte ho znovu.",
        "✗ Súbor sa nedá otvoriť – vyberte ho znova.",
        "✗ The file cannot be opened – choose it again.",
    ),
    (
        "zapis.obraz.zip_bez_obrazu",
        "✗ V tomto ZIP není obraz (.img) – vyberte soubor .img, který jste dostali.",
        "✗ V tomto ZIP-e nie je obraz (.img) – vyberte súbor .img, ktorý ste dostali.",
        "✗ This ZIP has no image (.img) in it – choose the .img file you were given.",
    ),
    (
        "zapis.obraz.poskodeny",
        "✗ Obraz je poškozený – požádejte o nový toho, kdo vám ho dal.",
        "✗ Obraz je poškodený – požiadajte o nový toho, kto vám ho dal.",
        "✗ The image is damaged – ask whoever gave it to you for a new one.",
    ),
    (
        "zapis.subor.obraz",
        "Obraz ORCHIDEA OS (*.img, *.zip)",
        "Obraz ORCHIDEA OS (*.img, *.zip)",
        "ORCHIDEA OS image (*.img, *.zip)",
    ),
    ("zapis.subor.vsetky", "Všechny soubory", "Všetky súbory", "All files"),
    (
        "zapis.subor.nadpis",
        "Vyberte obraz ORCHIDEA OS",
        "Vyberte obraz ORCHIDEA OS",
        "Choose an ORCHIDEA OS image",
    ),
    (
        "zapis.stav.vlozte",
        "Zasuňte USB klíč nebo SD kartu – seznam se obnoví sám (nebo stiskněte Obnovit).",
        "Zasuňte USB kľúč alebo SD kartu – zoznam sa obnoví sám (alebo stlačte Obnoviť).",
        "Insert a USB stick or SD card – the list refreshes by itself (or press Refresh).",
    ),
    (
        "zapis.stav.vyberte_obraz",
        "Vyberte obraz (1) a potom stiskněte Zapsat.",
        "Vyberte obraz (1) a potom stlačte Zapísať.",
        "Choose the image (1), then press Write.",
    ),
    // H418: viac vhodných diskov – nič nie je predvybrané, človek vyberie sám
    (
        "zapis.stav.vyberte_kluc",
        "Vyberte v seznamu (2) USB klíč nebo SD kartu, na kterou se má zapsat, a stiskněte Zapsat.",
        "Vyberte v zozname (2) USB kľúč alebo SD kartu, na ktorú sa má zapísať, a stlačte Zapísať.",
        "Choose in the list (2) the USB stick or SD card to write to, then press Write.",
    ),
    (
        "zapis.stav.pripravene",
        "Připraveno – stiskněte Zapsat.",
        "Pripravené – stlačte Zapísať.",
        "Ready – press Write.",
    ),
    ("zapis.stav.zaciatok", "Začíná se…", "Začína sa…", "Starting…"),
    (
        "zapis.priebeh",
        "{faza} {percent} % · {rychlost} MB/s · zbývá asi {zostava}",
        "{faza} {percent} % · {rychlost} MB/s · zostáva asi {zostava}",
        "{faza} {percent} % · {rychlost} MB/s · about {zostava} left",
    ),
    (
        "zapis.faza.priprava",
        "Příprava obrazu (rozbalení ZIP)…",
        "Príprava obrazu (rozbalenie ZIP-u)…",
        "Preparing the image (unpacking the ZIP)…",
    ),
    ("zapis.faza.zapis", "Zápis", "Zápis", "Writing"),
    ("zapis.faza.overenie", "Ověření", "Overenie", "Verifying"),
    ("zapis.faza.kopirovanie", "Dokončení", "Dokončenie", "Finishing"),
    ("zapis.faza.ina", "Práce", "Práca", "Working"),
    (
        "zapis.potvrd",
        "⚠ VŠECHNO, co je teď na tomto klíči nebo kartě, se nenávratně smaže:\n\n{disk}\n\nZapsat ORCHIDEA OS?",
        "⚠ VŠETKO, čo je teraz na tomto kľúči alebo karte, sa nenávratne zmaže:\n\n{disk}\n\nZapísať ORCHIDEA OS?",
        "⚠ EVERYTHING currently on this stick or card will be permanently erased:\n\n{disk}\n\nWrite ORCHIDEA OS?",
    ),
    (
        "zapis.hotovo",
        "✓ Hotovo – zapsáno a ověřeno. Klíč nebo kartu můžete vyjmout (další: vyměňte, Obnovit, Zapsat).",
        "✓ Hotovo – zapísané a overené. Kľúč alebo kartu môžete vybrať (ďalší: vymeňte, Obnoviť, Zapísať).",
        "✓ Done – written and verified. You can remove the stick or card (next one: swap, Refresh, Write).",
    ),
    (
        "zapis.hotovo.sprava",
        "Hotovo – zapsáno a ověřeno.\n\nKlíč nebo kartu můžete vyjmout a vložit do krabičky.\nDalší klíč nebo kartu: vyměňte, stiskněte Obnovit a Zapsat.",
        "Hotovo – zapísané a overené.\n\nKľúč alebo kartu môžete vybrať a vložiť do krabičky.\nĎalší kľúč alebo kartu: vymeňte, stlačte Obnoviť a Zapísať.",
        "Done – written and verified.\n\nYou can remove the stick or card and put it into the box.\nNext stick or card: swap it, press Refresh and Write.",
    ),
    (
        "zapis.chyba.nie_orchidea",
        "Toto není obraz ORCHIDEA OS – nic se nezapsalo. Vyberte soubor .img, který jste dostali.",
        "Toto nie je obraz ORCHIDEA OS – nič sa nezapísalo. Vyberte súbor .img, ktorý ste dostali.",
        "This is not an ORCHIDEA OS image – nothing was written. Choose the .img file you were given.",
    ),
    (
        "zapis.chyba.maly",
        "Klíč nebo karta je na tento obraz příliš malá – nic se nezapsalo. Použijte větší klíč nebo kartu.",
        "Kľúč alebo karta je na tento obraz príliš malá – nič sa nezapísalo. Použite väčší kľúč alebo kartu.",
        "The stick or card is too small for this image – nothing was written. Use a bigger stick or card.",
    ),
    (
        "zapis.chyba.vymeneny",
        "Klíč nebo karta se mezitím vytáhly nebo vyměnily – nic se nezapsalo. Stiskněte Obnovit a vyberte znovu.",
        "Kľúč alebo karta sa medzitým vytiahli alebo vymenili – nič sa nezapísalo. Stlačte Obnoviť a vyberte znova.",
        "The stick or card was pulled out or swapped in the meantime – nothing was written. Press Refresh and choose again.",
    ),
    (
        "zapis.chyba.overenie",
        "Po zápisu se nepodařilo ověřit, že je vše v pořádku – klíč nebo karta může být poškozená. Zapište znovu nebo použijte jiný klíč či kartu.",
        "Po zápise sa nepodarilo overiť, že je všetko v poriadku – kľúč alebo karta môže byť poškodená. Zapíšte znova alebo použite iný kľúč či kartu.",
        "After writing it could not be verified that everything is right – the stick or card may be damaged. Write again or use another stick or card.",
    ),
    (
        "zapis.chyba.nehotovy",
        "Zápis není hotový – zapište znovu.",
        "Zápis nie je hotový – zapíšte znova.",
        "Writing is not finished – write again.",
    ),
    (
        "zapis.chyba.zrusene",
        "Zrušeno – zápis není hotový, zapište znovu.",
        "Zrušené – zápis nie je hotový, zapíšte znova.",
        "Cancelled – writing is not finished, write again.",
    ),
    (
        "zapis.chyba.ina",
        "Zápis se nepodařil – není hotový. Zkuste to znovu; když se to opakuje, pošlete podrobnosti tomu, kdo vám obraz dal.",
        "Zápis sa nepodaril – nie je hotový. Skúste to znova; keď sa to opakuje, pošlite podrobnosti tomu, kto vám obraz dal.",
        "Writing failed – it is not finished. Try again; if it keeps happening, send the details to whoever gave you the image.",
    ),
    (
        "zapis.chyba.ziadny_kluc",
        "Zasuňte USB klíč nebo SD kartu a stiskněte Obnovit.",
        "Zasuňte USB kľúč alebo SD kartu a stlačte Obnoviť.",
        "Insert a USB stick or SD card and press Refresh.",
    ),
    (
        "zapis.chyba.vyberte_kluc",
        "Nejdřív vyberte v seznamu (2) USB klíč nebo SD kartu, na kterou se má zapsat.",
        "Najprv vyberte v zozname (2) USB kľúč alebo SD kartu, na ktorú sa má zapísať.",
        "First choose in the list (2) the USB stick or SD card to write to.",
    ),
    // H418: systémový disk sa nedá zistiť – zlyhanie do bezpečia (nič sa neponúkne)
    (
        "zapis.chyba.system_neznamy",
        "Nepodařilo se zjistit, na kterém disku je Windows – pro jistotu se nenabízí žádný disk. Zavřete program a spusťte ho znovu; když se to opakuje, restartujte počítač.",
        "Nepodarilo sa zistiť, na ktorom disku je Windows – pre istotu sa neponúka žiadny disk. Zatvorte program a spustite ho znova; keď sa to opakuje, reštartujte počítač.",
        "Could not find out which drive Windows is on – to be safe, no drive is offered. Close the program and start it again; if it keeps happening, restart the computer.",
    ),
    // H418: upozornenia v zozname (krátko) a v potvrdení pred zápisom (na začiatku)
    ("zapis.upozornenie.pevny_kratko", "POZOR: pevný disk", "POZOR: pevný disk", "CAUTION: fixed drive"),
    (
        "zapis.upozornenie.velke_kratko",
        "POZOR: víc než 256 GB",
        "POZOR: viac ako 256 GB",
        "CAUTION: over 256 GB",
    ),
    (
        "zapis.upozornenie.pevny",
        "⚠ POZOR: Toto je pevný USB disk, ne obyčejný klíč. Může to být externí nebo záložní disk s vašimi fotkami a dokumenty. Pokračujte jen tehdy, když víte jistě, že je to správný disk.",
        "⚠ POZOR: Toto je pevný USB disk, nie obyčajný kľúč. Môže to byť externý alebo zálohovací disk s vašimi fotkami a dokumentmi. Pokračujte, len ak viete určite, že je to správny disk.",
        "⚠ CAUTION: This is a fixed USB drive, not an ordinary stick. It may be an external or backup drive with your photos and documents. Continue only if you are sure it is the right drive.",
    ),
    (
        "zapis.upozornenie.velke",
        "⚠ POZOR: Tento klíč nebo karta má víc než 256 GB. Zkontrolujte, že to není disk s vašimi daty.",
        "⚠ POZOR: Tento kľúč alebo karta má viac ako 256 GB. Skontrolujte, že to nie je disk s vašimi údajmi.",
        "⚠ CAUTION: This stick or card is larger than 256 GB. Check that it is not a drive with your data.",
    ),
    (
        "zapis.chyba.ziadny_obraz",
        "Nejdřív vyberte obraz (Vybrat…).",
        "Najprv vyberte obraz (Vybrať…).",
        "First choose the image (Choose…).",
    ),
    ("zapis.podrobnosti", "Podrobnosti: {text}", "Podrobnosti: {text}", "Details: {text}"),
    (
        "zapis.zrusit_otazka",
        "Zrušit zápis? Klíč nebo karta pak nebude hotová – bude potřeba zapsat znovu.",
        "Zrušiť zápis? Kľúč alebo karta potom nebude hotová – bude treba zapísať znova.",
        "Cancel writing? The stick or card will then not be finished – it will have to be written again.",
    ),
    (
        "zapis.zavriet_otazka",
        "Zápis právě běží. Zrušit ho a zavřít okno? Zápis pak nebude hotový.",
        "Zápis práve beží. Zrušiť ho a zavrieť okno? Zápis potom nebude hotový.",
        "Writing is in progress. Cancel it and close the window? The writing will then not be finished.",
    ),
    ("zapis.nevytvorene", "okno nejde otevřít", "okno sa nedá otvoriť", "the window cannot be opened"),
    (
        "zapis.len_windows",
        "Zápis obrazu je zatím jen pro Windows 10 a 11.",
        "Zápis obrazu je zatiaľ len pre Windows 10 a 11.",
        "The Image Writer is for Windows 10 and 11 for now.",
    ),
];

/// Text pre kľúč `kluc` v jazyku `j`; chýbajúci kľúč = „?“ (skúška to nepustí do repozitára).
pub fn t(j: Jazyk, kluc: &str) -> &'static str {
    match KATALOG.iter().find(|(k, ..)| *k == kluc) {
        Some((_, cs, sk, en)) => match j {
            Jazyk::Cs => cs,
            Jazyk::Sk => sk,
            Jazyk::En => en,
        },
        None => {
            debug_assert!(false, "chýba kľúč textu {kluc}");
            "?"
        }
    }
}

/// Text s parametrami: `{meno}` sa nahradí hodnotou.
pub fn ts(j: Jazyk, kluc: &str, parametre: &[(&str, &str)]) -> String {
    let mut s = t(j, kluc).to_string();
    for (meno, hodnota) in parametre {
        s = s.replace(&format!("{{{meno}}}"), hodnota);
    }
    s
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn parametre(s: &str) -> Vec<String> {
        let mut v: Vec<String> =
            s.split('{').skip(1).filter_map(|p| p.split('}').next()).map(String::from).collect();
        v.sort();
        v
    }

    /// Cieľ skúšok je `sadic` (Cargo.toml: `orchidea-zapis` má `test = false`) – prepínač programu ho nesmie zmeniť.
    #[test]
    fn h390_meno_ciela() {
        assert!(!std::hint::black_box(JE_TENTO_PROGRAM), "skúšky bežia v cieli sadic");
        assert!(rovnake(MENO_CIELA, "orchidea-zapis"));
        assert!(!rovnake(MENO_CIELA, "orchidea-zapiS") && !rovnake("sadic", MENO_CIELA) && !rovnake("", "x"));
        assert!(rovnake("", ""));
        let toml = include_str!("../Cargo.toml");
        assert!(
            toml.contains(&format!("name = \"{MENO_CIELA}\"\npath = \"src/main.rs\"\ntest = false")),
            "{toml}"
        );
    }

    #[test]
    fn h390_katalog_je_uplny_a_parametre_sedia() {
        for (i, (k, cs, sk, en)) in KATALOG.iter().enumerate() {
            assert!(!cs.trim().is_empty() && !sk.trim().is_empty() && !en.trim().is_empty(), "{k}: prázdny");
            assert!(k.starts_with("zapis."), "{k}: prvý úsek zapis.");
            assert!(
                k.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_'),
                "{k}: kľúč len malé písmená bez diakritiky"
            );
            assert!(KATALOG[i + 1..].iter().all(|(d, ..)| d != k), "{k} dvakrát");
            assert!(
                parametre(cs) == parametre(sk) && parametre(cs) == parametre(en),
                "{k}: parametre sa líšia"
            );
        }
    }

    /// Každý kľúč `zapis.…` z kódu programu (okno aj tento modul) je v katalógu – aj keď sa okno na Linuxe neprekladá.
    #[test]
    fn h390_kazdy_kluc_z_kodu_je_v_katalogu() {
        let kod = [include_str!("zapis_obrazu_okno.rs"), include_str!("zapis_obrazu.rs")].concat();
        let mut pocet = 0;
        for (i, _) in kod.match_indices("\"zapis.") {
            let zvysok = &kod[i + 1..];
            let cast = &zvysok[..zvysok.find('"').unwrap_or(0)];
            let tvar = cast.len() > 6 && cast.chars().all(|c| c.is_ascii_lowercase() || c == '.' || c == '_');
            if tvar {
                pocet += 1;
                assert!(KATALOG.iter().any(|(k, ..)| *k == cast), "kľúč {cast} chýba v katalógu");
            }
        }
        assert!(pocet >= 60, "málo kľúčov: {pocet}");
        // a každý text katalógu sa niekde používa (okrem samotného katalógu)
        for (k, ..) in KATALOG {
            assert!(kod.matches(&format!("\"{k}\"")).count() >= 2, "{k} sa nikde nepoužíva");
        }
    }

    /// Hlavička okna sa kreslí vlastným písmom STONKA – každý znak nadpisu je v písme vo všetkých jazykoch.
    #[test]
    fn h390_hlavicka_ma_vsetky_znaky_v_pisme() {
        let p = orchidea_pismo::Pismo::stonka();
        for k in ["zapis.nazov", "zapis.podtitul"] {
            for j in Jazyk::VSETKY {
                for c in t(j, k).chars().filter(|c| !c.is_whitespace()) {
                    assert!(p.ma(c), "{k} {j:?}: „{c}“ (U+{:04X}) nie je v písme STONKA", c as u32);
                }
            }
        }
    }

    fn info(model: &str, velkost: u64, zbernica: Zbernica) -> InfoDisku {
        InfoDisku { cislo: 3, model: model.into(), velkost, zbernica, vymenitelny: true, systemovy: false }
    }

    /// Potvrdenie pred zápisom vo všetkých jazykoch menuje druh, veľkosť a meno média a hovorí, že sa zmaže VŠETKO.
    #[test]
    fn h390_potvrdenie_menuje_disk_velkost_a_vsetko() {
        let d = info("SanDisk Ultra ", 32_000_000_000, Zbernica::Usb);
        for (j, vsetko) in [(Jazyk::Cs, "VŠECHNO"), (Jazyk::Sk, "VŠETKO"), (Jazyk::En, "EVERYTHING")] {
            let p = potvrdenie(j, &d, &[]);
            assert!(p.starts_with('⚠') && p.contains(vsetko) && p.contains("ORCHIDEA OS"), "{j:?}: {p}");
            assert!(p.contains(&format!("\n\n{}\n\n", popis_disku(j, &d))), "{j:?}: {p}");
            assert!(p.contains("32.0 GB") && p.contains("SanDisk Ultra"), "{j:?}: {p}");
        }
        assert_eq!(popis_disku(Jazyk::Sk, &d), "USB kľúč 32.0 GB – SanDisk Ultra");
        assert_eq!(potvrdenie(Jazyk::Sk, &d, &[]).lines().nth(2), Some("USB kľúč 32.0 GB – SanDisk Ultra"));
        assert_eq!(
            popis_disku(Jazyk::En, &info("SD Card", 64_000_000_000, Zbernica::Sd)),
            "SD card 64.0 GB – SD Card"
        );
    }

    /// Druh média v zozname: karta v zabudovanej čítačke (SD, MMC) aj v USB čítačke (podľa mena), USB kľúč, pevný USB
    /// disk; meno kľúča so slovom DISK či FLASH nie je karta.
    #[test]
    fn h390_druh_media_karta_alebo_kluc() {
        let gb = 1_000_000_000;
        let d = |model: &str, zbernica, vymenitelny| InfoDisku {
            cislo: 4,
            model: model.into(),
            velkost: 64 * gb,
            zbernica,
            vymenitelny,
            systemovy: false,
        };
        for (model, zbernica, vym, druh) in [
            ("SDXC Card", Zbernica::Sd, true, DruhMedia::SdKarta),
            ("Realtek PCIE CardReader", Zbernica::Mmc, true, DruhMedia::SdKarta),
            ("Generic- SD/MMC", Zbernica::Usb, true, DruhMedia::SdKarta),
            ("Generic- USB3.0 CRW -SD", Zbernica::Usb, true, DruhMedia::SdKarta),
            ("Generic STORAGE DEVICE", Zbernica::Usb, true, DruhMedia::SdKarta),
            ("Mass Storage Device", Zbernica::Usb, true, DruhMedia::SdKarta),
            ("Generic Flash Disk", Zbernica::Usb, true, DruhMedia::UsbKluc),
            ("General UDisk", Zbernica::Usb, true, DruhMedia::UsbKluc),
            ("SanDisk Cruzer Blade", Zbernica::Usb, true, DruhMedia::UsbKluc),
            ("Kingston DataTraveler 3.0", Zbernica::Usb, true, DruhMedia::UsbKluc),
            ("SanDisk Extreme", Zbernica::Usb, false, DruhMedia::UsbDisk),
            ("Msft Virtual Disk", Zbernica::Virtualna, false, DruhMedia::Virtualny),
        ] {
            assert_eq!(druh_media(&d(model, zbernica, vym)), druh, "{model}");
        }
        assert_eq!(
            popis_disku(Jazyk::Sk, &d("Generic STORAGE DEVICE", Zbernica::Usb, true)),
            "SD karta 64.0 GB – Generic STORAGE DEVICE"
        );
        assert_eq!(
            popis_disku(Jazyk::Cs, &d("General UDisk", Zbernica::Usb, true)),
            "USB klíč 64.0 GB – General UDisk"
        );
    }

    /// Zoznam Zápisu obrazu: poistky Zapisovača a navyše nikdy veľký pevný USB disk (zálohovací disk človeka).
    #[test]
    fn h390_len_kluce_a_karty() {
        let gb = 1_000_000_000;
        let kluc = |velkost, zbernica, vymenitelny, systemovy| InfoDisku {
            cislo: 2,
            model: "x".into(),
            velkost,
            zbernica,
            vymenitelny,
            systemovy,
        };
        assert!(posud_kluca(&kluc(32 * gb, Zbernica::Usb, true, false), false).is_ok(), "USB kľúč");
        assert!(posud_kluca(&kluc(64 * gb, Zbernica::Sd, true, false), false).is_ok(), "SD karta");
        assert!(
            posud_kluca(&kluc(128 * gb, Zbernica::Mmc, true, false), false).is_ok(),
            "microSD v čítačke notebooku"
        );
        assert!(
            posud_kluca(&kluc(512 * gb, Zbernica::Sd, false, false), false).is_ok(),
            "veľká microSD (zbernica SD)"
        );
        assert!(
            posud_kluca(&kluc(256 * gb, Zbernica::Usb, false, false), false).is_ok(),
            "rýchly kľúč hlásený ako pevný"
        );
        assert!(
            posud_kluca(&kluc(320 * gb, Zbernica::Usb, false, false), false).is_err(),
            "pevný USB disk 320 GB"
        );
        assert!(
            posud_kluca(&kluc(2000 * gb, Zbernica::Usb, false, false), false).is_err(),
            "zálohovací disk"
        );
        assert!(
            posud_kluca(&kluc(512 * gb, Zbernica::Usb, true, false), false).is_ok(),
            "veľký vymeniteľný kľúč"
        );
        assert!(
            posud_kluca(&kluc(32 * gb, Zbernica::Usb, true, true), true).is_err(),
            "disk so systémom nikdy"
        );
        assert!(
            posud_kluca(&kluc(512 * gb, Zbernica::Nvme, false, false), true).is_err(),
            "vnútorný disk nikdy"
        );
        assert!(
            posud_kluca(&kluc(512 * gb, Zbernica::Sata, true, false), true).is_err(),
            "vnútorný SATA nikdy"
        );
        assert!(
            posud_kluca(&kluc(gb, Zbernica::Virtualna, false, false), false).is_err(),
            "VHD len pri skúške"
        );
        assert!(
            posud_kluca(&kluc(2 * gb, Zbernica::Virtualna, false, false), true).is_ok(),
            "VHD pri skúške"
        );
        let e = posud_kluca(&kluc(1000 * gb, Zbernica::Usb, false, false), false).unwrap_err();
        assert!(e.contains("300.0 GB") && e.contains("USB kľúče a SD karty"), "{e}");
    }

    fn disk_h418(cislo: u32, model: &str, velkost: u64, zbernica: Zbernica, vymenitelny: bool) -> InfoDisku {
        InfoDisku { cislo, model: model.into(), velkost, zbernica, vymenitelny, systemovy: false }
    }

    /// **H418 (audit Fable):** pri viacerých vhodných diskoch nič predvybraté; jeden disk predvybratý; výber človeka
    /// ostane po obnovení, len ak je to ten istý disk (číslo, meno, veľkosť); systémový disk nezistený = nič.
    #[test]
    fn h418_ponuka_diskov() {
        let gb = 1_000_000_000;
        let kluc = disk_h418(3, "SanDisk Ultra", 32 * gb, Zbernica::Usb, true);
        let karta = disk_h418(5, "Generic- SD/MMC", 64 * gb, Zbernica::Usb, true);
        let systemovy =
            InfoDisku { systemovy: true, ..disk_h418(0, "NVMe disk", 512 * gb, Zbernica::Nvme, false) };
        let zalohovy = disk_h418(4, "WD Elements", 2000 * gb, Zbernica::Usb, false);

        // jeden vhodný disk – predvybratý (systémový a zálohovací sa neponúknu)
        let p = ponuka(vec![systemovy.clone(), kluc.clone(), zalohovy.clone()], true, false, None);
        assert_eq!((p.disky.len(), p.vyber, p.chyba), (1, Some(0), None));
        assert_eq!(p.disky[0].cislo, 3);

        // dva vhodné disky – nič predvybraté
        let p = ponuka(vec![karta.clone(), systemovy.clone(), kluc.clone()], true, false, None);
        assert_eq!(p.disky.iter().map(|d| d.cislo).collect::<Vec<_>>(), [3, 5], "v poradí čísel");
        assert_eq!(p.vyber, None);

        // človek vybral kartu – po obnovení ostane vybratá
        let p = ponuka(vec![kluc.clone(), karta.clone()], true, false, Some(&karta));
        assert_eq!(p.vyber, Some(1));
        // karta vymenená za inú s tým istým číslom disku – výber neplatí
        let ina = disk_h418(5, "Generic- SD/MMC", 128 * gb, Zbernica::Usb, true);
        let p = ponuka(vec![kluc.clone(), ina], true, false, Some(&karta));
        assert_eq!(p.vyber, None);
        // vybratá karta vytiahnutá, ostal jeden kľúč – ten je predvybratý (jediný)
        let p = ponuka(vec![kluc.clone()], true, false, Some(&karta));
        assert_eq!(p.vyber, Some(0));

        // systémový disk sa nedá zistiť – nič, s dôvodom
        let p = ponuka(vec![kluc.clone(), karta.clone()], false, false, Some(&kluc));
        assert_eq!((p.disky.len(), p.vyber, p.chyba), (0, None, Some("zapis.chyba.system_neznamy")));
        for j in [Jazyk::Cs, Jazyk::Sk, Jazyk::En] {
            assert!(t(j, "zapis.chyba.system_neznamy").contains("Windows"));
        }

        // žiadny disk
        let p = ponuka(vec![systemovy], true, false, None);
        assert_eq!((p.disky.len(), p.vyber, p.chyba), (0, None, None));
    }

    /// **H418:** riadok zoznamu s písmenom jednotky a upozornením; potvrdenie s výrazným upozornením na začiatku.
    #[test]
    fn h418_pismena_a_upozornenia() {
        let gb = 1_000_000_000;
        let kluc = disk_h418(3, "SanDisk Ultra ", 32 * gb, Zbernica::Usb, true);
        assert_eq!(riadok_zoznamu(Jazyk::Sk, &kluc, &['E']), "USB kľúč 32.0 GB (E:) – SanDisk Ultra");
        assert_eq!(riadok_zoznamu(Jazyk::Cs, &kluc, &[]), "USB klíč 32.0 GB – SanDisk Ultra");
        assert_eq!(
            riadok_zoznamu(Jazyk::En, &kluc, &['E', 'F']),
            "USB stick 32.0 GB (E:, F:) – SanDisk Ultra"
        );
        assert_eq!(upozornenie(&kluc), None);
        let p = potvrdenie(Jazyk::Cs, &kluc, &['E']);
        assert!(
            p.starts_with("⚠ VŠECHNO") && p.contains("\n\nUSB klíč 32.0 GB (E:) – SanDisk Ultra\n\n"),
            "{p}"
        );

        // bežný „256 GB“ kľúč bez upozornenia, 512 GB s upozornením
        let k256 = disk_h418(3, "Kingston DataTraveler", 256_060_514_304, Zbernica::Usb, true);
        assert_eq!(upozornenie(&k256), None);
        let k512 = disk_h418(3, "Kingston DataTraveler", 512 * gb, Zbernica::Usb, true);
        assert_eq!(upozornenie(&k512), Some(Upozornenie::VelkeMedium));
        let karta512 = disk_h418(6, "SDXC Card", 512 * gb, Zbernica::Sd, true);
        assert_eq!(upozornenie(&karta512), Some(Upozornenie::VelkeMedium));
        assert!(riadok_zoznamu(Jazyk::Sk, &k512, &['G']).ends_with("– POZOR: viac ako 256 GB"));
        let p = potvrdenie(Jazyk::Sk, &k512, &['G']);
        assert!(
            p.starts_with("⚠ POZOR: Tento kľúč alebo karta má viac ako 256 GB") && p.contains("VŠETKO"),
            "{p}"
        );

        // pevný USB disk (do 300 GB) – ponúkne sa, ale s výrazným upozornením v zozname aj v potvrdení
        let pevny = disk_h418(4, "Samsung Portable SSD T7", 250 * gb, Zbernica::Usb, false);
        assert!(posud_kluca(&pevny, false).is_ok());
        assert_eq!(upozornenie(&pevny), Some(Upozornenie::PevnyUsb));
        assert_eq!(
            riadok_zoznamu(Jazyk::Cs, &pevny, &['F']),
            "USB disk 250.0 GB (F:) – Samsung Portable SSD T7 – POZOR: pevný disk"
        );
        for (j, slovo) in
            [(Jazyk::Cs, "pevný USB disk"), (Jazyk::Sk, "pevný USB disk"), (Jazyk::En, "fixed USB drive")]
        {
            let p = potvrdenie(j, &pevny, &['F']);
            assert!(p.starts_with('⚠') && p.lines().next().unwrap().contains(slovo), "{j:?}: {p}");
            assert!(p.contains("(F:)"), "{j:?}: {p}");
        }
        // virtuálny disk skúšok bez upozornenia
        assert_eq!(upozornenie(&disk_h418(9, "Msft Virtual Disk", 2 * gb, Zbernica::Virtualna, false)), None);
    }

    /// **H418:** čeština – „klíč nebo karta se vytáhly nebo vyměnily“ (podmet v množnom čísle, ženský a neživotný rod).
    #[test]
    fn h418_ceska_zhoda() {
        let v = t(Jazyk::Cs, "zapis.chyba.vymeneny");
        assert!(v.contains("vytáhly nebo vyměnily") && !v.contains("vytáhli"), "{v}");
    }

    /// Chyby jadra jednou vetou: známe prípady vlastnou vetou (a podrobnosti), hlášky kľúča H371/H377 preložené.
    #[test]
    fn h390_chyby_pre_cloveka() {
        let j = Jazyk::Sk;
        let nie = vysvetli_chybu(j, &format!("C:\\x\\film.img: {NIE_JE_ORCHIDEA}"));
        assert_eq!(nie, t(j, "zapis.chyba.nie_orchidea"));
        let maly = vysvetli_chybu(j, "obraz (64 MB) je väčší ako disk (40 MB)");
        assert!(
            maly.starts_with(t(j, "zapis.chyba.maly")) && maly.contains("Podrobnosti: obraz (64 MB)"),
            "{maly}"
        );
        let maly2 =
            vysvetli_chybu(j, "na disk sa nezapisuje: oddiely obrazu potrebujú väčšiu kartu (aspoň 1.1 GB)");
        assert!(maly2.starts_with(t(j, "zapis.chyba.maly")), "{maly2}");
        let maly3 =
            vysvetli_chybu(j, "na 2. oddiele kľúča by ostalo … – použite väčší kľúč (nič sa nezapísalo)");
        assert!(maly3.starts_with(t(j, "zapis.chyba.maly")), "{maly3}");
        assert!(
            vysvetli_chybu(j, "disk sa medzitým zmenil (vymenená karta?) – nič sa nezapísalo")
                .starts_with(t(j, "zapis.chyba.vymeneny"))
        );
        assert_eq!(
            vysvetli_chybu(j, "zrušené – karta nie je úplná, zapíšte ju znova"),
            t(j, "zapis.chyba.zrusene")
        );
        assert!(
            vysvetli_chybu(j, "OVERENIE ZLYHALO: na disku je iný obsah")
                .starts_with(t(j, "zapis.chyba.overenie"))
        );
        assert!(
            vysvetli_chybu(j, "KARTA NIE JE HOTOVÁ: 2. oddiel sa nezapísal – x")
                .starts_with(t(j, "zapis.chyba.nehotovy"))
        );
        assert!(vysvetli_chybu(j, "niečo iné").starts_with(t(j, "zapis.chyba.ina")));
        // H371/H377: hláška kľúča ostane celá (aj s riadkom denníka) a preloží sa
        let kluc = crate::priprava::ChybaKluca::Chraneny("x".into()).to_string();
        let s_dennikom = format!("{kluc}\nPodrobný denník zápisu: C:\\x\\zapisovac-dennik.txt");
        assert_eq!(vysvetli_chybu(Jazyk::Sk, &s_dennikom), s_dennikom);
        let en = vysvetli_chybu(Jazyk::En, &s_dennikom);
        assert_eq!(en, texty::preloz(Jazyk::En, &s_dennikom));
        assert!(!en.contains("Kľúč"), "{en}");
        // jadro naozaj hlási tieto texty
        let main = include_str!("main.rs");
        for x in [
            "je väčší ako disk",
            "medzitým zmenil",
            "zrušené – karta",
            "OVERENIE ZLYHALO",
            "KARTA NIE JE HOTOVÁ",
        ] {
            assert!(main.contains(x), "{x}");
        }
        assert!(main.contains("crate::zapis_obrazu::NIE_JE_ORCHIDEA"));
        assert!(include_str!("../../karta/src/lib.rs").contains("väčšiu kartu"));
        assert!(include_str!("obraz_pouzivatela.rs").contains("použite väčší kľúč"));
    }

    fn docasny(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("h390-{}-{meno}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Obraz pre používateľa (`rezim=pouzivatel`) v pamäti – ako „Pripraviť obraz pre používateľa“ (SKLENIK.TXT).
    fn obraz_pouzivatela() -> Vec<u8> {
        let mut o = sklenik_karta::skusobny_obraz(40);
        let n = sklenik_karta::Nastavenie { pouzivatel: true, ..Default::default() };
        let mut c = std::io::Cursor::new(&mut o);
        for z in sklenik_karta::zaplaty_nastavenia(&mut c, &n.text()).unwrap() {
            let p = z.posun as usize;
            c.get_mut()[p..p + z.data.len()].copy_from_slice(&z.data);
        }
        o
    }

    /// Rozbor pri výbere: obraz ORCHIDEA OS, obraz pre používateľa, ZIP s obrazom; iný súbor, prázdny ZIP a chýbajúci
    /// súbor sa odmietnu s vetou pre človeka.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h390_rozbor_obrazu() {
        let d = docasny("rozbor");
        let orchidea = d.join("sklenik.img");
        std::fs::write(&orchidea, sklenik_karta::skusobny_obraz(40)).unwrap();
        assert_eq!(rozober(&orchidea), Ok(Obraz { druh: Druh::Orchidea, velkost: 40 << 20 }));
        let pouz = d.join("kamarat-pouzivatel.img");
        std::fs::write(&pouz, obraz_pouzivatela()).unwrap();
        assert_eq!(rozober(&pouz).map(|o| o.druh), Ok(Druh::Pouzivatel));
        let o = sklenik_karta::skusobny_obraz(40);
        let zip = d.join("orchidea.zip");
        std::fs::write(&zip, crate::obraz_s2::skusky::zip_ulozeny(&[("x/sklenik.img", &o)])).unwrap();
        assert_eq!(rozober(&zip), Ok(Obraz { druh: Druh::Zip, velkost: 40 << 20 }));
        let prazdny_zip = d.join("iny.zip");
        std::fs::write(&prazdny_zip, crate::obraz_s2::skusky::zip_ulozeny(&[("a.txt", b"ahoj")])).unwrap();
        assert_eq!(rozober(&prazdny_zip), Err(ChybaObrazu::ZipBezObrazu));
        let cudzi = d.join("film.img");
        std::fs::write(&cudzi, vec![7u8; 1 << 20]).unwrap();
        assert_eq!(rozober(&cudzi), Err(ChybaObrazu::NieJeOrchidea));
        let neparny = d.join("neparny.img");
        std::fs::write(&neparny, &o[..1000]).unwrap();
        assert_eq!(rozober(&neparny), Err(ChybaObrazu::NieJeOrchidea));
        assert_eq!(rozober(&d.join("nie-je.img")), Err(ChybaObrazu::Neotvori));
        for j in Jazyk::VSETKY {
            assert!(popis_obrazu(j, &rozober(&pouz)).starts_with('✓'));
            assert!(popis_obrazu(j, &rozober(&cudzi)).starts_with('✗'));
            assert!(popis_obrazu(j, &rozober(&orchidea)).contains("42 MB"));
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Obraz pri štarte okna: prednosť má obraz pre používateľa, potom najnovší obraz ORCHIDEA OS; iný súbor s
    /// podobným menom sa preskočí.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h390_najde_obraz_pre_pouzivatela() {
        let (a, b) = (docasny("hladaj-a"), docasny("hladaj-b"));
        assert_eq!(najdi_obraz(&[a.clone(), b.clone()]), None);
        std::fs::write(a.join("sklenik-stary.img"), sklenik_karta::skusobny_obraz(40)).unwrap();
        std::fs::write(a.join("fotka.jpg"), b"x").unwrap();
        std::fs::write(a.join("iny.img"), sklenik_karta::skusobny_obraz(40)).unwrap();
        assert_eq!(najdi_obraz(&[a.clone(), b.clone()]), Some(a.join("sklenik-stary.img")));
        // novší obraz s menom „orchidea“ v druhom priečinku vyhrá
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(b.join("ORCHIDEA 23-12.img"), sklenik_karta::skusobny_obraz(40)).unwrap();
        assert_eq!(najdi_obraz(&[a.clone(), b.clone()]), Some(b.join("ORCHIDEA 23-12.img")));
        // obraz pre používateľa má prednosť aj starší; poškodený súbor s takým menom sa preskočí
        std::fs::write(a.join("kamarat-pouzivatel.img"), obraz_pouzivatela()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(b.join("zly-pouzivatel.img"), vec![1u8; 4096]).unwrap();
        assert_eq!(najdi_obraz(&[a.clone(), b.clone()]), Some(a.join("kamarat-pouzivatel.img")));
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
    }

    #[test]
    fn h390_pomoc_ma_te_iste_prikazy() {
        for p in [POMOC, POMOC_EN] {
            for x in ["orchidea-zapis zoznam", "orchidea-zapis <", "--potvrdzujem", "ORCHIDEA OS"] {
                assert!(p.contains(x), "{x}");
            }
        }
    }
}
