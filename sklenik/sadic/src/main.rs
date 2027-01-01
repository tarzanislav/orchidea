//! # ORCHIDEA Zapisovač (SADIČ) – zápis kariet ORCHIDEA OS
//!
//! Zapíše obraz na SD kartu alebo USB disk, overí ho spätným čítaním (odtlačok BLAKE3), pripraví
//! nastavenie zariadenia (meno, Wi-Fi, jazyk) a vie kartu zálohovať a obnoviť. Ponúkne len vymeniteľné
//! disky a nikdy disk s operačným systémom počítača. Spustený dvojklikom otvorí jednoduché okno
//! (obraz → karta → nastavenie → Zapísať); obraz vezme aj priamo zo stiahnutého súboru ZIP.
//!
//! Rozšírený režim (tlačidlo „Rozšírené…“ alebo príkazy nižšie): napálenie ISO a obrazov iných
//! systémov (Linux, Windows …) s rozborom a kontrolným súčtom, čisté formátovanie (FAT32, exFAT; MBR
//! alebo GPT, zarovnanie podľa pamäte flash) a kontrola falošnej kapacity a rýchlosti – všetko vlastným
//! kódom, bez cudzích programov.

#![deny(unsafe_code)]

#[cfg_attr(not(windows), allow(dead_code))]
mod ciel;
#[cfg_attr(not(windows), allow(dead_code))]
mod disk;
/// H165: meno a ikona dlaždíc S2 a S3 z priečinka meraní (`_domov` vedľa Zapisovača) na kartu – pamäť `DOMOV/`.
#[cfg_attr(not(windows), allow(dead_code))]
mod domov_karta;
#[cfg_attr(not(windows), allow(dead_code))]
mod exfat;
#[cfg_attr(not(windows), allow(dead_code))]
mod ext;
#[cfg_attr(not(windows), allow(dead_code))]
mod f2fs;
#[cfg_attr(not(windows), allow(dead_code))]
mod fat32;
#[cfg_attr(not(windows), allow(dead_code))]
mod formatuj;
#[cfg_attr(not(windows), allow(dead_code))]
mod hfsplus;
/// „Pripraviť hybrid“ – súkromné doplnky a HYBRID.TXT na kartu jedným kliknutím (vlastník 30. 11. 2026).
#[cfg_attr(not(windows), allow(dead_code))]
mod hybrid_karta;
#[cfg_attr(not(windows), allow(dead_code))]
mod iso;
/// H339: kľúč u používateľa – adresa servera S3 a obec pre počasie (`POLOHA.TXT`) z okna „Zápis karty“.
#[cfg_attr(not(windows), allow(dead_code))]
mod kluc_hlaseni;
#[cfg_attr(not(windows), allow(dead_code))]
mod kluc_pouzivatela;
#[cfg_attr(not(windows), allow(dead_code))]
mod kontrola;
/// H182: nastavenia krabičky z PC na jednom mieste (`%LOCALAPPDATA%\ORCHIDEA\Zapisovac`, šifrované DPAPI).
#[cfg_attr(not(windows), allow(dead_code))]
mod nastavenia_pc;
/// H69: karta „Nastavenie krabičky (Setup)“ – API tokeny a ďalšie nastavenia na kartu alebo cez sieť (JSON API H68).
#[cfg_attr(not(windows), allow(dead_code))]
mod nastavenie_krabicky;
#[cfg_attr(not(windows), allow(dead_code))]
mod ntfs;
/// H340: „Pripraviť obraz pre používateľa“ – `rezim=pouzivatel`, IPTV a S3 do 1. oddielu súboru obrazu.
#[cfg_attr(not(windows), allow(dead_code))]
mod obraz_pouzivatela;
/// H182: obrazy „so S2“ a „bez S2“ s druhým oddielom (`zostav-obraz`, tlačidlo Zostaviť obrazy) a ich zápis na kartu.
#[cfg_attr(not(windows), allow(dead_code))]
mod obraz_s2;
#[cfg_attr(not(windows), allow(dead_code))]
mod oddiely;
#[cfg(windows)]
mod okno;
/// H447: IPTV, S3, obec a jazyk z predošlého obrazu u používateľa pri novom obraze z CI (nič sa nevypisuje znova).
#[cfg_attr(not(windows), allow(dead_code))]
mod predosly_obraz;
/// H384: súkromné údaje zo zberača (zoznamy, krajiny, šetriče) do obrazu pre používateľa.
#[cfg_attr(not(windows), allow(dead_code))]
mod pribalenie;
// H508: podpis vydavateľa pri obraze karty
mod podpis_obrazu;
/// H371: príprava kľúča pred zápisom (atribúty, zväzky, rozloženie) a obnova spojenia počas zápisu.
#[cfg_attr(not(windows), allow(dead_code))]
mod priprava;
#[cfg_attr(not(windows), allow(dead_code))]
mod rozbal;
#[cfg_attr(not(windows), allow(dead_code))]
mod sha256;
#[cfg_attr(not(windows), allow(dead_code))]
mod subory;
#[cfg_attr(not(windows), allow(dead_code))]
mod texty;
#[cfg_attr(not(windows), allow(dead_code))]
mod udf;
#[cfg(windows)]
mod windows;
#[cfg_attr(not(windows), allow(dead_code))]
mod xfs;
/// H263: „Zachovať nastavenia“ – údaje 2. oddielu starej karty na PC a späť na novú kartu
#[cfg_attr(not(windows), allow(dead_code))]
mod zachovaj;
/// H390: **ORCHIDEA Zápis obrazu** (`orchidea-zapis.exe`) – druhý program z tých istých zdrojov.
#[cfg_attr(not(windows), allow(dead_code))]
mod zapis_obrazu;
/// H390: okno programu Zápis obrazu (obraz → kľúč → Zapísať).
#[cfg(windows)]
mod zapis_obrazu_okno;
#[cfg_attr(not(windows), allow(dead_code))]
mod zip;

use ciel::Ciel as _;
use sklenik_karta as obraz;
use sklenik_karta::Nastavenie;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::process::ExitCode;

const POMOC: &str = "ORCHIDEA Zapisovač (SADIČ) – zápis kariet ORCHIDEA OS, formátovanie a ISO

  sadic zoznam                                   disky, na ktoré sa smie zapisovať
  sadic                                          okno (rovnaké ako dvojklik)
  sadic zapis <obraz.img|.zip> <disk> [nast.]    zapíše obraz a overí ho (aj priamo zo ZIP)
  sadic over <obraz.img> <disk> [nastavenie]     len overí, či je na disku obraz
  sadic zaloha <disk> <súbor.img>                uloží celý disk do súboru
  sadic obnov <súbor.img> <disk>                 vráti zálohu na disk
  sadic priprav <obraz.img> [nastavenie]         zapíše nastavenie priamo do súboru obrazu
  sadic skrat-obraz <obraz.img>                  skráti obraz za posledný použitý klaster (voľné sa nezapisujú)
  sadic skusobny-obraz <súbor.img> [MB] [skrateny]  malý obraz na skúšky (skrateny = len použitá časť oddielu)
  sadic zostav-obraz <obraz.zip|.img> [so-s2|bez-s2] [hybrid=…]  obrazy .img s 2. oddielom do OBRAZY (so S2, bez S2)

  NASTAVENIE KRABIČKY (na TV: Nastavenia → API tokeny → Zadať z telefónu alebo PC)
  sadic krabicka hladaj [adresa…]                nájde krabičky v domácej sieti (aj na zadanej adrese)
  sadic krabicka nacitaj <adresa> <kód z TV>     čo krabička dovolí nastaviť (len mená polí, bez hodnôt)
  sadic krabicka uloz <adresa> <kód z TV>        uloží riadky id=hodnota zo štandardného vstupu (napr. tmdb=…)
  sadic nastavenia-pc uloz|zobraz|zmaz           nastavenia krabičky na tomto PC (šifrované DPAPI, len Windows;
                                                 uloz zlúči riadky id=hodnota so zapamätanými, id= pole zmaže)
  sadic zapis <obraz> <disk> [nast.] nastavenia-pc   zapíše kartu aj s nimi (API-TOKENY.TXT na 1. oddiel)

  ROZŠÍRENÉ
  sadic skumaj <obraz.iso|.img> [subory] [sha256|sucet=…]  rozbor: druh, systém, štart BIOS/UEFI
  sadic napal <obraz.iso|.img|.zip> <disk> [mbr|gpt] [sucet=…]  napáli ISO (Linux, Windows …) a overí ho
  sadic formatuj <disk> [voľby]                  čisté formátovanie karty alebo USB disku
  sadic formatuj-obraz <súbor.img> <MB> [voľby]  naformátovaný obraz disku (aj na skúšky)
  sadic napal-obraz <obraz.iso> <súbor.img> <MB> [mbr|gpt] [exfat]  ISO „napálené“ do súboru obrazu
  sadic skontroluj <disk> [uplne]                falošná kapacita, chybné miesta, rýchlosť; potom naformátuje

  nastavenie: meno=… wifi=… wifi_heslo=… jazyk=… meranie=ano/nie rola=zberac   (heslo sa neukladá, len kľúč WPA)
  zápis karty: údaje starej karty sa predvolene zachovajú (záloha v %APPDATA%\\ORCHIDEA\\ZALOHA-KARIET a späť);
               zachovat=nie  bez zachovania · zachovat-z=<priečinok zálohy>  údaje z tejto zálohy
               prvy-oddiel=1gib  záložné rozloženie: prvý oddiel 1 GiB namiesto 4 GiB (ten istý obraz)
  voľby formátovania: auto|fat32|exfat  mbr|gpt  menovka=…  klaster=32K  uplne (vynuluje celý disk)
  sucet=…   kontrolný súčet SHA-256 zo stránky distribúcie – pred napálením sa overí
  --potvrdzujem <disk>   potvrdenie bez otázky (napr. v skriptoch)";

/// H97: pomoc po anglicky – `sadic --help` (a každý neznámy príkaz) podľa jazyka systému: čeština a slovenčina
/// [`POMOC`], ostatné jazyky táto. Príkazy a voľby sú tie isté (po slovensky bez diakritiky).
const POMOC_EN: &str = "ORCHIDEA Writer (Zapisovač, SADIČ) – writes ORCHIDEA OS cards, formats drives, burns ISO images

  sadic zoznam                                   drives that may be written to
  sadic                                          window (same as double-click)
  sadic zapis <image.img|.zip> <drive> [sett.]   writes the image and verifies it (also straight from a ZIP)
  sadic over <image.img> <drive> [settings]      only verifies that the image is on the drive
  sadic zaloha <drive> <file.img>                saves the whole drive to a file (backup)
  sadic obnov <file.img> <drive>                 writes a backup back to the drive (restore)
  sadic priprav <image.img> [settings]           writes the settings straight into the image file
  sadic skrat-obraz <image.img>                  shortens the image after the last used cluster
  sadic skusobny-obraz <file.img> [MB] [skrateny]  small image for tests (skrateny = only the used part)
  sadic zostav-obraz <image.zip|.img> [so-s2|bez-s2] [hybrid=…]  .img images with the 2nd partition into OBRAZY (with/without S2)

  BOX SETTINGS (on the TV: Settings → API tokens → Enter from phone or PC)
  sadic krabicka hladaj [address…]               finds boxes on the home network (also at a given address)
  sadic krabicka nacitaj <address> <TV code>     what the box allows to set (field names only, no values)
  sadic krabicka uloz <address> <TV code>        saves id=value lines from standard input (e.g. tmdb=…)
  sadic nastavenia-pc uloz|zobraz|zmaz           box settings on this PC (encrypted with DPAPI, Windows only;
                                                 uloz merges id=value lines with the remembered ones, id= clears)
  sadic zapis <image> <drive> [sett.] nastavenia-pc  writes the card with them (API-TOKENY.TXT on the 1st partition)

  ADVANCED
  sadic skumaj <image.iso|.img> [subory] [sha256|sucet=…]  analysis: kind, system, BIOS/UEFI boot
  sadic napal <image.iso|.img|.zip> <drive> [mbr|gpt] [sucet=…]  burns an ISO (Linux, Windows …) and verifies it
  sadic formatuj <drive> [options]               clean format of a card or USB drive
  sadic formatuj-obraz <file.img> <MB> [options] formatted disk image (also for tests)
  sadic napal-obraz <image.iso> <file.img> <MB> [mbr|gpt] [exfat]  ISO “burned” into an image file
  sadic skontroluj <drive> [uplne]               fake capacity, bad spots, speed; then formats

  settings: meno=… wifi=… wifi_heslo=… jazyk=cs|sk|en meranie=ano/nie rola=zberac   (password not stored, only the WPA key)
  card writing: the old card's data are kept by default (backup in %APPDATA%\\ORCHIDEA\\ZALOHA-KARIET and back);
               zachovat=nie  do not keep · zachovat-z=<backup folder>  data from this backup
               prvy-oddiel=1gib  fallback layout: 1st partition 1 GiB instead of 4 GiB (the same image)
  format options: auto|fat32|exfat  mbr|gpt  menovka=… (label)  klaster=32K  uplne (zeroes the whole drive)
  sucet=…   SHA-256 checksum from the distribution's website – verified before burning
  --potvrdzujem <drive>   confirmation without a question (e.g. in scripts)
  <drive> = drive number from `sadic zoznam`; the computer's system disk is never offered";

/// Pomoc v jazyku systému (H97): angličtina pre iný jazyk ako čeština a slovenčina.
fn pomoc(j: texty::Jazyk) -> &'static str {
    if j == texty::Jazyk::En { POMOC_EN } else { POMOC }
}

/// Chyba s návratovým kódom: 1 = chyba, 2 = zápis odmietnutý poistkou.
struct Chyba(u8, String);

impl<E: std::fmt::Display> From<E> for Chyba {
    fn from(e: E) -> Chyba {
        Chyba(1, e.to_string())
    }
}

type Vysledok<T> = Result<T, Chyba>;

struct Argumenty {
    volne: Vec<String>,
    potvrdenie: Option<String>,
    dovol_virtualny: bool,
}

fn argumenty() -> Vysledok<Argumenty> {
    let mut a = Argumenty { volne: Vec::new(), potvrdenie: None, dovol_virtualny: false };
    let mut it = std::env::args().skip(1);
    while let Some(x) = it.next() {
        match x.as_str() {
            "--potvrdzujem" => {
                a.potvrdenie = Some(it.next().ok_or(Chyba(1, "--potvrdzujem potrebuje číslo disku".into()))?)
            }
            "--dovol-virtualny" => {
                if std::env::var("SADIC_SKUSKA").as_deref() != Ok("1") {
                    return Err(Chyba(2, "--dovol-virtualny je len pre skúšky (SADIC_SKUSKA=1)".into()));
                }
                a.dovol_virtualny = true;
            }
            _ => a.volne.push(x),
        }
    }
    Ok(a)
}

fn cislo_disku(s: &str) -> Vysledok<u32> {
    s.parse().map_err(|_| Chyba(1, format!("„{s}“ nie je číslo disku (pozri `sadic zoznam`)")))
}

fn nastavenie(zvysok: &[String]) -> Vysledok<Nastavenie> {
    Nastavenie::z_argumentov(zvysok.iter().map(String::as_str)).map_err(|e| Chyba(1, e))
}

fn main() -> ExitCode {
    // H390: ten istý zdroj zostavený ako `orchidea-zapis` (Cargo.toml) je program Zápis obrazu
    if zapis_obrazu::JE_TENTO_PROGRAM {
        return zapis_obrazu::main();
    }
    match spusti() {
        Ok(()) => ExitCode::SUCCESS,
        Err(Chyba(kod, sprava)) => {
            eprintln!("ORCHIDEA Zapisovač: {sprava}");
            ExitCode::from(kod)
        }
    }
}

fn spusti() -> Vysledok<()> {
    let a = argumenty()?;
    let v: Vec<&str> = a.volne.iter().map(String::as_str).collect();
    match v.as_slice() {
        ["skusobny-obraz", cesta, zvysok @ ..] => {
            let skrateny = zvysok.contains(&"skrateny");
            let mb = zvysok
                .iter()
                .find(|s| **s != "skrateny")
                .map_or(Ok(64), |s| s.parse::<u64>())
                .map_err(|_| Chyba(1, "veľkosť v MB".into()))?;
            // A19: skrátený obraz – oddiel po `mb` MiB, v súbore len použitá časť (ako obraz karty z CI)
            let o = if skrateny {
                obraz::skusobny_obraz_skrateny(2048, mb.max(40) * 2048 - 2048, 1)
            } else {
                obraz::skusobny_obraz(mb.max(40))
            };
            File::create(cesta)?.write_all(&o)?;
            println!(
                "skúšobný obraz {cesta} ({mb} MB{})",
                if skrateny { format!(", skrátený na {} MB", o.len() >> 20) } else { String::new() }
            );
            Ok(())
        }
        ["skrat-obraz", cesta] => skrat_obraz(cesta),
        ["zostav-obraz", cesta, zvysok @ ..] => zostav_obraz(cesta, zvysok),
        ["nastavenia-pc", prikaz] => prikaz_nastavenia_pc(prikaz),
        ["krabicka", "hladaj", dalsie @ ..] => krabicka_hladaj(dalsie),
        ["krabicka", "nacitaj", adresa, kod] => krabicka_nacitaj(adresa, kod),
        ["krabicka", "uloz", adresa, kod] => krabicka_uloz(adresa, kod),
        // bez príkazu (dvojklik): okno
        #[cfg(windows)]
        [] => std::process::exit(okno::spusti(a.dovol_virtualny)),
        ["priprav", cesta, ..] => priprav(cesta, &nastavenie(&a.volne[2..])?),
        ["zoznam"] => platforma::zoznam(a.dovol_virtualny),
        ["zapis", cesta, d, ..] => {
            // H182: `nastavenia-pc` = nastavenia krabičky zapamätané na tomto PC na kartu (Wi-Fi do SKLENIK.TXT)
            let s_pc = a.volne[3..].iter().any(|x| x == "nastavenia-pc");
            let volby: Vec<String> = a.volne[3..].iter().filter(|x| *x != "nastavenia-pc").cloned().collect();
            // H263: zachovat=ano|nie, zachovat-z=<priečinok zálohy>, prvy-oddiel=4gib|1gib
            let (vz, mut volby) = zachovaj::VolbyZapisu::z_volieb(&volby).map_err(|e| Chyba(1, e))?;
            let tokeny = if s_pc { nastavenia_z_pc(&mut volby)? } else { None };
            platforma::zapis_s(cesta, cislo_disku(d)?, &nastavenie(&volby)?, &a, true, tokeny, vz)
        }
        ["obnov", cesta, d] => platforma::zapis(cesta, cislo_disku(d)?, &Nastavenie::default(), &a, true),
        ["over", cesta, d, ..] => {
            platforma::zapis(cesta, cislo_disku(d)?, &nastavenie(&a.volne[3..])?, &a, false)
        }
        ["zaloha", d, cesta] => platforma::zaloha(cislo_disku(d)?, cesta, &a),
        ["skumaj", cesta, zvysok @ ..] => skumaj(cesta, zvysok),
        ["formatuj-obraz", cesta, mb, zvysok @ ..] => formatuj_obraz(cesta, mb, zvysok),
        ["napal-obraz", iso, cesta, mb, zvysok @ ..] => napal_obraz(iso, cesta, mb, zvysok),
        ["formatuj", d, zvysok @ ..] => {
            let f = formatuj::Formatovanie::z_argumentov(zvysok.iter().copied()).map_err(|e| Chyba(1, e))?;
            platforma::formatuj(cislo_disku(d)?, &f, &a)
        }
        ["napal", cesta, d, zvysok @ ..] => {
            let schema = if zvysok.contains(&"gpt") { oddiely::Schema::Gpt } else { oddiely::Schema::Mbr };
            platforma::napal(cesta, cislo_disku(d)?, &sucet(zvysok)?, schema, &a)
        }
        ["skontroluj", d, zvysok @ ..] => {
            platforma::skontroluj(cislo_disku(d)?, zvysok.contains(&"uplne"), &a)
        }
        _ => {
            println!("{}", pomoc(texty::jazyk_systemu()));
            Ok(())
        }
    }
}

/// H182: `sadic zostav-obraz <obraz> [so-s2|bez-s2] [hybrid=<zip>] [ciel=<priečinok>] [doplnky=<priečinok>]
/// [merania=<priečinok s _domov>]` – predvolene oba obrazy; priečinky predvolene vedľa Zapisovača (`OBRAZY`,
/// `DOPLNKY`, `_domov`). Vypíše len počty a veľkosti (nikdy mená balíkov).
fn zostav_obraz(cesta: &str, zvysok: &[&str]) -> Vysledok<()> {
    let volba = |k: &str| zvysok.iter().find_map(|a| a.strip_prefix(k)).map(std::path::PathBuf::from);
    let vedla = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(std::path::Path::to_path_buf))
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let ciel = volba("ciel=").unwrap_or_else(|| vedla.join(obraz_s2::PRIECINOK));
    let doplnky = volba("doplnky=").unwrap_or_else(|| vedla.join(hybrid_karta::DOPLNKY));
    // H389: priečinok meraní sám (vedľa Zapisovača, inak podľa zberača) – ako okno
    let merania = volba("merania=").or_else(pribalenie::priecinok_merani).unwrap_or_else(|| vedla.clone());
    let domov = domov_karta::DomovZPc::z_adresara(&merania);
    let obraz = std::path::Path::new(cesta);
    // ZIP karty s hybridom: zadaný, alebo samotný obraz, alebo najnovší vedľa Zapisovača / v Stiahnutých súboroch
    let hybrid = volba("hybrid=").or_else(|| {
        if obraz_s2::je_zip_s_hybridom(obraz) {
            return None;
        }
        let mut miesta = vec![vedla.clone()];
        miesta.extend(obraz.parent().map(std::path::Path::to_path_buf));
        miesta.extend(std::env::var_os("USERPROFILE").map(|u| std::path::PathBuf::from(u).join("Downloads")));
        obraz_s2::najdi_zip_s_hybridom(&miesta)
    });
    let varianty: Vec<obraz_s2::Variant> = match (zvysok.contains(&"so-s2"), zvysok.contains(&"bez-s2")) {
        (true, false) => vec![obraz_s2::Variant::SoS2],
        (false, true) => vec![obraz_s2::Variant::BezS2],
        _ => vec![obraz_s2::Variant::SoS2, obraz_s2::Variant::BezS2],
    };
    let teraz = oddiely::teraz() as i64;
    let stare = obraz_s2::riadok_starych(&ciel);
    if !stare.is_empty() {
        println!("{stare}");
    }
    let mut chyby = Vec::new();
    for v in varianty {
        let z = obraz_s2::Ziadost {
            obraz,
            hybrid: hybrid.as_deref(),
            variant: v,
            doplnky: &doplnky,
            domov: domov.as_ref(),
            ciel: &ciel,
            unix_s: teraz,
        };
        let mut p = Priebeh::novy("zostavenie", 1);
        let r = obraz_s2::zostav(
            &z,
            &mut |h, n| {
                p.celkom = n;
                p.krok(h)
            },
            &std::sync::atomic::AtomicBool::new(false),
        );
        match r {
            Ok(o) => println!("✅ {}", o.popis()),
            Err(e) => {
                println!("❌ obraz {}: {e}", v.text());
                chyby.push(v.text());
            }
        }
    }
    println!("{}", domov.as_ref().map_or_else(domov_karta::bez_priecinka, domov_karta::DomovZPc::popis));
    if chyby.is_empty() {
        println!(
            "Obraz zapíšte Zapisovačom (okno: Vybrať → obraz z priečinka {}), 2. oddiel sa roztiahne na celú kartu.",
            obraz_s2::PRIECINOK
        );
        Ok(())
    } else {
        Err(Chyba(1, format!("nezostavené: {}", chyby.join(", "))))
    }
}

/// H182: `sadic nastavenia-pc uloz|zobraz|zmaz` – nastavenia krabičky na tomto PC (šifrované DPAPI). `uloz` číta riadky
/// `id=hodnota` zo štandardného vstupu (hodnoty nie v argumentoch – história príkazov); vypisujú sa len mená polí.
fn prikaz_nastavenia_pc(prikaz: &str) -> Vysledok<()> {
    use nastavenie_krabicky::{Hodnoty, POLIA};
    match prikaz {
        "uloz" => {
            let mut vstup = String::new();
            std::io::stdin().read_to_string(&mut vstup)?;
            // H188 d7: zlúči so zapamätanými (prázdne `id=` pole zmaže)
            let mut h: Hodnoty = nastavenia_pc::nacitaj().map_err(|e| Chyba(1, e))?.unwrap_or_default();
            for r in vstup.lines().map(str::trim).filter(|r| !r.is_empty() && !r.starts_with('#')) {
                let (k, v) =
                    r.split_once('=').ok_or_else(|| Chyba(1, "riadok bez = (tvar id=hodnota)".into()))?;
                let p = POLIA
                    .iter()
                    .find(|p| p.id == k.trim())
                    .ok_or_else(|| Chyba(1, format!("neznáme pole „{}“", k.trim())))?;
                h.nastav(p.id, v.trim());
            }
            let polia = nastavenia_pc::uloz(&h).map_err(|e| Chyba(1, e))?;
            println!("uložené na tomto PC (šifrované DPAPI): {}", polia.join(", "));
            Ok(())
        }
        "zobraz" => {
            match nastavenia_pc::nacitaj().map_err(|e| Chyba(1, e))? {
                Some(h) => println!("zapamätané polia (bez hodnôt): {}", nastavenia_pc::mena(&h).join(", ")),
                None => println!("na tomto PC nie sú zapamätané nastavenia krabičky"),
            }
            Ok(())
        }
        "zmaz" => {
            let bolo = nastavenia_pc::zmaz().map_err(|e| Chyba(1, e))?;
            println!("{}", if bolo { "zapamätané nastavenia zmazané" } else { "nebolo čo zmazať" });
            Ok(())
        }
        _ => Err(Chyba(1, "nastavenia-pc uloz | zobraz | zmaz".into())),
    }
}

/// H182: nastavenia z PC pre `zapis … nastavenia-pc` – Wi-Fi do volieb (`SKLENIK.TXT`, ak nie je zadaná), ostatné
/// ako text `API-TOKENY.TXT`. Bez zapamätaných nastavení chyba (nič sa nezapíše).
fn nastavenia_z_pc(volby: &mut Vec<String>) -> Vysledok<Option<String>> {
    let h = nastavenia_pc::nacitaj().map_err(|e| Chyba(1, e))?.ok_or_else(|| {
        Chyba(1, "na tomto PC nie sú zapamätané nastavenia krabičky (sadic nastavenia-pc uloz)".into())
    })?;
    if !volby.iter().any(|v| v.starts_with("wifi="))
        && let Some(w) = h.hodnota("wifi")
    {
        volby.push(format!("wifi={w}"));
        if let Some(p) = h.hodnota("wifi_heslo") {
            volby.push(format!("wifi_heslo={p}"));
        }
    }
    nastavenia_pc::text_na_kartu(&h).map_err(|e| Chyba(1, e.into()))
}

/// H69: krabičky v domácej sieti (objavenie UDP ako karta Setup v okne).
fn krabicka_hladaj(dalsie: &[&str]) -> Vysledok<()> {
    let ciele = nastavenie_krabicky::ciele_objavenia(dalsie);
    let najdene = nastavenie_krabicky::najdi_krabicky(&ciele, std::time::Duration::from_millis(1500))?;
    if najdene.is_empty() {
        println!("žiadna krabička sa neozvala – je na TV otvorená obrazovka Zadať z telefónu alebo PC?");
    }
    for k in najdene {
        println!("{}", k.popis());
    }
    Ok(())
}

/// H69: formulár krabičky (GET /api/nastavenia) – len mená polí a či sú zadané, nikdy hodnoty ani masky.
fn krabicka_nacitaj(adresa: &str, kod: &str) -> Vysledok<()> {
    use nastavenie_krabicky::{ChybaApi, Jazyk, adresa_z_textu, nacitaj, text_chyby};
    let a = adresa_z_textu(adresa).ok_or_else(|| Chyba(1, text_chyby(Jazyk::Sk, &ChybaApi::MimoSiete)))?;
    let f = nacitaj(a, kod).map_err(|e| Chyba(1, text_chyby(Jazyk::Sk, &e)))?;
    println!("krabička „{}“ – kód platí ešte {} min", f.krabicka, f.plati_s.div_ceil(60));
    for p in &f.polia {
        println!("  {} ({}) – {}", p.nazov, p.id, if p.zadane { "zadané" } else { "nezadané" });
    }
    Ok(())
}

/// H69: uloží do krabičky riadky `id=hodnota` zo štandardného vstupu (hodnoty nie v argumentoch – história
/// príkazov); vypíše len správy krabičky a mená vynechaných polí, nikdy hodnoty.
fn krabicka_uloz(adresa: &str, kod: &str) -> Vysledok<()> {
    use nastavenie_krabicky::{
        ChybaApi, Hodnoty, Jazyk, POLIA, adresa_z_textu, mimo_krabicky, nacitaj, text_chyby, uloz,
    };
    let a = adresa_z_textu(adresa).ok_or_else(|| Chyba(1, text_chyby(Jazyk::Sk, &ChybaApi::MimoSiete)))?;
    let mut vstup = String::new();
    std::io::stdin().read_to_string(&mut vstup)?;
    let mut h = Hodnoty::default();
    for r in vstup.lines().map(str::trim).filter(|r| !r.is_empty() && !r.starts_with('#')) {
        let (k, v) = r.split_once('=').ok_or_else(|| Chyba(1, "riadok bez = (tvar id=hodnota)".into()))?;
        let p = POLIA
            .iter()
            .find(|p| p.id == k.trim())
            .ok_or_else(|| Chyba(1, format!("neznáme pole „{}“", k.trim())))?;
        h.nastav(p.id, v.trim());
    }
    let f = nacitaj(a, kod).map_err(|e| Chyba(1, text_chyby(Jazyk::Sk, &e)))?;
    let mimo = mimo_krabicky(&h, &f);
    if !mimo.is_empty() {
        println!("krabička zatiaľ nevie (vynechané): {}", mimo.join(", "));
    }
    let u = uloz(a, kod, &h, &f).map_err(|e| Chyba(1, text_chyby(Jazyk::Sk, &e)))?;
    for s in &u.spravy {
        println!("{s}");
    }
    if u.ulozene {
        println!("uložené v krabičke „{}“", f.krabicka);
        Ok(())
    } else {
        Err(Chyba(1, "krabička zmeny neprijala".into()))
    }
}

/// Voľba `sucet=…` (SHA-256 zo stránky distribúcie).
fn sucet(zvysok: &[&str]) -> Vysledok<Option<String>> {
    match zvysok.iter().find_map(|a| a.strip_prefix("sucet=")) {
        Some(t) => Ok(Some(sha256::najdi_sucet(t).ok_or(Chyba(1, format!("„{t}“ nie je súčet SHA-256")))?)),
        None => Ok(None),
    }
}

/// SHA-256 súboru s priebehom.
fn sha256_suboru(cesta: &str, priebeh: &mut dyn FnMut(u64, u64)) -> Vysledok<String> {
    let mut f = File::open(cesta)?;
    let dlzka = f.metadata()?.len();
    let mut h = sha256::Sha256::novy();
    let mut buf = vec![0u8; 1 << 20];
    let mut hotovo = 0;
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.pridaj(&buf[..n]);
        hotovo += n as u64;
        priebeh(hotovo, dlzka);
    }
    Ok(sha256::hex(&h.dokonci()))
}

/// Overí súbor proti súčtu zo stránky distribúcie.
fn over_sucet(cesta: &str, ocakavany: &str) -> Vysledok<()> {
    let mut p = Priebeh::novy("kontrolný súčet", 1);
    let s = sha256_suboru(cesta, &mut |h, n| {
        p.celkom = n;
        p.krok(h)
    })?;
    if s != ocakavany {
        return Err(Chyba(
            1,
            format!(
                "SÚČET NESEDÍ: súbor je poškodený alebo iný (SHA-256 {s}, očakávaný {ocakavany}) – stiahnite ho znova"
            ),
        ));
    }
    println!("✅ kontrolný súčet SHA-256 sedí");
    Ok(())
}

/// Rozbor obrazu (funguje na každom systéme).
fn skumaj(cesta: &str, zvysok: &[&str]) -> Vysledok<()> {
    let (cesta_obrazu, docasny) = zip::priprav_obraz(std::path::Path::new(cesta))?;
    let r = iso::rozober(&mut File::open(&cesta_obrazu)?)?;
    println!("{}", r.suhrn());
    if zvysok.contains(&"subory") {
        print!("{}", r.zoznam());
    }
    if let Some(o) = sucet(zvysok)? {
        over_sucet(cesta, &o)?;
    } else if zvysok.contains(&"sha256") {
        println!("SHA-256 {}", sha256_suboru(cesta, &mut |_, _| {})?);
    }
    if docasny {
        let _ = std::fs::remove_file(cesta_obrazu);
    }
    Ok(())
}

/// Vytvorí naformátovaný obraz disku (funguje na každom systéme).
fn formatuj_obraz(cesta: &str, mb: &str, zvysok: &[&str]) -> Vysledok<()> {
    let mb: u64 = mb.parse().map_err(|_| Chyba(1, "veľkosť v MB".into()))?;
    let mut volby = zvysok.to_vec();
    let sektor = if let Some(i) = volby.iter().position(|a| *a == "sektor=4096") {
        volby.remove(i);
        4096
    } else {
        512
    };
    let f = formatuj::Formatovanie::z_argumentov(volby.into_iter()).map_err(|e| Chyba(1, e))?;
    let mut c = ciel::Subor::novy(cesta, mb << 20, sektor)?;
    let z = formatuj::formatuj(&mut c, &f, &mut |_, _, _| {}, &std::sync::atomic::AtomicBool::new(false))
        .map_err(|e| Chyba(1, e))?;
    println!("✅ {cesta}: {}", z.text());
    Ok(())
}

/// Napáli ISO do súboru obrazu disku (funguje na každom systéme; aj na skúšky režimu súborov).
fn napal_obraz(iso_cesta: &str, cesta: &str, mb: &str, zvysok: &[&str]) -> Vysledok<()> {
    let mb: u64 = mb.parse().map_err(|_| Chyba(1, "veľkosť v MB".into()))?;
    let schema = if zvysok.contains(&"gpt") { oddiely::Schema::Gpt } else { oddiely::Schema::Mbr };
    let mut f = File::open(iso_cesta)?;
    let r = iso::rozober(&mut f)?;
    println!("{}", r.suhrn());
    let mut c = ciel::Subor::novy(cesta, mb << 20, 512)?;
    let zrus = std::sync::atomic::AtomicBool::new(false);
    match r.druh() {
        iso::Druh::HybridneIso | iso::Druh::ObrazDisku => {
            if r.velkost > mb << 20 {
                return Err(Chyba(2, "obraz je väčší ako cieľ".into()));
            }
            let mut buf = vec![0u8; ciel::KUS];
            f.seek(SeekFrom::Start(0))?;
            let mut p = 0;
            while p < r.velkost {
                let n = (ciel::KUS as u64).min(r.velkost - p) as usize;
                f.read_exact(&mut buf[..n])?;
                c.zapis(p, &buf[..n])?;
                p += n as u64;
            }
            println!("✅ {cesta}: zapísané bit po bite");
        }
        iso::Druh::Nezname => return Err(Chyba(1, "nie je to obraz disku ani ISO".into())),
        _ => {
            let druhy =
                if zvysok.contains(&"exfat") { formatuj::System::ExFat } else { formatuj::System::Ntfs };
            let n = rozbal::napal_subory(&mut c, &mut f, &r, schema, druhy, &mut |_, _, _| {}, &zrus)
                .map_err(|e| Chyba(1, e))?;
            println!("✅ {cesta}: {}", n.text());
        }
    }
    Ok(())
}

/// Zapíše nastavenie priamo do súboru obrazu (funguje na každom systéme).
fn priprav(cesta: &str, n: &Nastavenie) -> Vysledok<()> {
    let mut f = std::fs::OpenOptions::new().read(true).write(true).open(cesta)?;
    if !n.je_prazdne() {
        for z in obraz::zaplaty_nastavenia(&mut f, &n.text()).map_err(|e| Chyba(1, e))? {
            f.seek(SeekFrom::Start(z.posun))?;
            f.write_all(&z.data)?;
        }
    }
    println!("{}", obraz::citaj_nastavenie(&mut f).map_err(|e| Chyba(1, e))?);
    Ok(())
}

/// A19: skráti obraz ORCHIDEA OS za posledný použitý klaster prvého oddielu (zaokrúhlené na 4 MiB). Prvý
/// oddiel nových kariet má 1 GiB (H263: 4 GiB), väčšinou voľných klastrov – tie netreba nosiť v obraze ani zapisovať na
/// kartu (obsah voľného klastra súborový systém FAT nečíta). Robí to CI hneď po zostavení obrazu; funguje na
/// každom systéme.
fn skrat_obraz(cesta: &str) -> Vysledok<()> {
    let mut f = std::fs::OpenOptions::new().read(true).write(true).open(cesta)?;
    // len obraz ORCHIDEA OS (so SKLENIK.TXT) – iný obraz sa nemení
    obraz::citaj_nastavenie(&mut f).map_err(|e| Chyba(1, format!("{cesta}: {e}")))?;
    let pred = f.metadata()?.len();
    let r = obraz::rozmery(&mut f).map_err(|e| Chyba(1, e))?;
    r.over_subor(pred).map_err(|e| Chyba(1, e))?;
    let po = r.dlzka_skrateneho().min(pred);
    f.set_len(po)?;
    f.sync_all()?;
    println!(
        "{cesta}: {} MiB → {} MiB (použitá časť prvého oddielu po {:.1} MiB, oddiely po {} MiB)",
        pred.div_ceil(1 << 20),
        po.div_ceil(1 << 20),
        r.koniec_udajov as f64 / (1 << 20) as f64,
        r.koniec_oddielov.div_ceil(1 << 20)
    );
    Ok(())
}

/// A19: poistka pred zápisom obrazu ORCHIDEA OS. Obraz s prvým oddielom 1 GiB je skrátený za posledným
/// použitým klastrom: súbor (`dlzka` bajtov) musí niesť všetky použité klastre (inak chyba 1 – neúplný obraz)
/// a disk (`disk` bajtov) musí uniesť celé oddiely podľa tabuľky MBR (inak chyba 2 – nič sa nezapíše). Starý
/// obraz (256 MiB, celý) prejde rovnako ako doteraz.
#[cfg_attr(not(windows), allow(dead_code))]
fn over_rozmery(f: &mut (impl Read + Seek), dlzka: u64, disk: u64) -> Vysledok<obraz::Rozmery> {
    let r = obraz::rozmery(f).map_err(|e| Chyba(1, e))?;
    r.over_subor(dlzka).map_err(|e| Chyba(1, e))?;
    r.over_disk(disk).map_err(|e| Chyba(2, format!("na disk sa nezapisuje: {e}")))?;
    Ok(r)
}

/// Fáza práce SADIČA (pre ukazovateľ priebehu).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Faza {
    Rozbalenie,
    Zapis,
    Overenie,
    Citanie,
    Sucet,
    Mazanie,
    Formatovanie,
    SkuskaZapis,
    SkuskaCitanie,
    /// R278: súbory zo ZIP-u karty (napr. hybridný obraz) na druhý oddiel.
    Kopirovanie,
    /// H263: údaje starej karty na PC („Zachovať nastavenia“).
    Zalohovanie,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Faza {
    pub fn popis(self) -> &'static str {
        match self {
            Faza::Rozbalenie => "príprava obrazu",
            Faza::Zapis => "zápis",
            Faza::Overenie => "overenie",
            Faza::Citanie => "čítanie obrazu",
            Faza::Sucet => "kontrolný súčet",
            Faza::Mazanie => "vymazanie",
            Faza::Formatovanie => "formátovanie",
            Faza::SkuskaZapis => "skúšobný zápis",
            Faza::SkuskaCitanie => "kontrola čítaním",
            Faza::Kopirovanie => "kopírovanie na druhý oddiel",
            Faza::Zalohovanie => "záloha údajov karty na PC",
        }
    }
}

/// Čo sa má urobiť: obraz (aj ZIP), disk, nastavenie zariadenia.
#[derive(Debug)]
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Uloha<'a> {
    pub obraz: &'a str,
    pub disk: u32,
    pub nastavenie: &'a Nastavenie,
    pub dovol_virtualny: bool,
    pub zapisovat: bool,
    /// H263: „Zachovať nastavenia“ (predvolene áno) – údaje 2. oddielu starej karty na PC a späť.
    pub zachovat: crate::zachovaj::Zachovat,
    /// H263: záložné rozloženie – prvý oddiel s týmto počtom sektorov (1 GiB, A19) namiesto 4 GiB z obrazu.
    pub prvy_sektorov: Option<u64>,
}

/// H263: obraz so záplatami ako `Read + Seek` (rozmery a tabuľka oddielov tak, ako sa zapíšu na kartu).
#[cfg_attr(not(windows), allow(dead_code))]
struct SoZaplatami<'a> {
    f: &'a mut File,
    zaplaty: &'a [obraz::Zaplata],
    poz: u64,
}

impl Read for SoZaplatami<'_> {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        self.f.seek(SeekFrom::Start(self.poz))?;
        let n = self.f.read(b)?;
        obraz::uplatni(self.zaplaty, self.poz, &mut b[..n]);
        self.poz += n as u64;
        Ok(n)
    }
}

impl Seek for SoZaplatami<'_> {
    fn seek(&mut self, p: SeekFrom) -> std::io::Result<u64> {
        self.poz = match p {
            SeekFrom::Start(n) => n,
            SeekFrom::Current(d) => self.poz.saturating_add_signed(d),
            SeekFrom::End(d) => self.f.seek(SeekFrom::End(d))?,
        };
        Ok(self.poz)
    }
}

/// Načíta kus obrazu so záplatami.
#[cfg_attr(not(windows), allow(dead_code))]
fn kus_obrazu(f: &mut File, zaplaty: &[obraz::Zaplata], posun: u64, kus: &mut [u8]) -> Vysledok<()> {
    f.seek(SeekFrom::Start(posun))?;
    f.read_exact(kus)?;
    obraz::uplatni(zaplaty, posun, kus);
    Ok(())
}

/// Ukazovateľ priebehu – vypíše sa najviac raz za dve sekundy.
#[cfg_attr(not(windows), allow(dead_code))]
struct Priebeh {
    start: std::time::Instant,
    posledny: std::time::Instant,
    celkom: u64,
    co: &'static str,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Priebeh {
    fn novy(co: &'static str, celkom: u64) -> Priebeh {
        let t = std::time::Instant::now();
        Priebeh { start: t, posledny: t, celkom, co }
    }

    fn krok(&mut self, hotovo: u64) {
        if self.posledny.elapsed().as_secs() >= 2 || hotovo == self.celkom {
            let s = self.start.elapsed().as_secs_f64().max(0.001);
            println!(
                "  {} {:5.1} %  ({:.1} MB/s)",
                self.co,
                100.0 * hotovo as f64 / self.celkom.max(1) as f64,
                hotovo as f64 / 1e6 / s
            );
            self.posledny = std::time::Instant::now();
        }
    }
}

#[cfg(windows)]
mod platforma {
    use super::*;
    use crate::disk::{self, InfoDisku};
    use crate::windows::{self, Disk, KUS};
    use orchidea_jadro::Hasovac;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// Dočasný obraz rozbalený zo ZIP sa po práci zmaže.
    struct Upratanie(Option<std::path::PathBuf>);

    impl Drop for Upratanie {
        fn drop(&mut self) {
            if let Some(p) = &self.0 {
                let _ = std::fs::remove_file(p);
            }
        }
    }

    /// Chyba otvorenia disku: zrozumiteľná hláška kľúča (H371) ostane, ako je; iná dostane radu „spustite ako správca“.
    fn chyba_otvorenia(cislo: u32, e: std::io::Error) -> Chyba {
        if crate::priprava::je_chyba_kluca(&e) {
            Chyba(1, s_dennikom(e.to_string()))
        } else {
            Chyba(1, format!("disk {cislo}: {e} (spustite ako správca)"))
        }
    }

    /// H371: chyba prípravy kľúča – zrozumiteľná hláška ostane, iná dostane úvod.
    fn chyba_pripravy(e: std::io::Error) -> Chyba {
        if crate::priprava::je_chyba_kluca(&e) {
            Chyba(1, e.to_string())
        } else {
            Chyba(1, format!("kľúč sa nedá pripraviť na zápis: {e}"))
        }
    }

    /// H371: k chybe druhý riadok s cestou k denníku prípravy a zápisu kľúča (ak už nie je).
    fn s_dennikom(e: String) -> String {
        match windows::cesta_dennika() {
            Some(p) if p.exists() && !e.contains("Podrobný denník zápisu:") => {
                format!("{e}\nPodrobný denník zápisu: {}", p.display())
            }
            _ => e,
        }
    }

    /// Disky, na ktoré sa smie zapisovať (pre okno).
    pub fn povolene_disky(dovol_virtualny: bool) -> Vec<InfoDisku> {
        windows::disky().into_iter().filter(|d| disk::posud(d, dovol_virtualny).is_ok()).collect()
    }

    pub fn zoznam(dovol_virtualny: bool) -> Vysledok<()> {
        for d in windows::disky() {
            let verdikt = match disk::posud(&d, dovol_virtualny) {
                Ok(()) => "✅ smie sa zapisovať".to_string(),
                Err(e) => format!("⛔ {e}"),
            };
            println!(
                "disk {}: {} – {}, {}  {verdikt}",
                d.cislo,
                d.model,
                disk::velkost(d.velkost),
                d.zbernica.popis()
            );
        }
        Ok(())
    }

    fn povolene(cislo: u32, dovol_virtualny: bool) -> Vysledok<InfoDisku> {
        let d = windows::disky()
            .into_iter()
            .find(|d| d.cislo == cislo)
            .ok_or(Chyba(1, format!("disk {cislo} neexistuje (pozri `sadic zoznam`)")))?;
        disk::posud(&d, dovol_virtualny)
            .map_err(|e| Chyba(2, format!("na disk {cislo} sa nezapisuje: {e}")))?;
        Ok(d)
    }

    fn potvrd(d: &InfoDisku, a: &Argumenty) -> Vysledok<()> {
        println!(
            "\nCIEĽ: disk {} – {}, {}, {}",
            d.cislo,
            d.model,
            disk::velkost(d.velkost),
            d.zbernica.popis()
        );
        println!("VŠETKY DÁTA NA TOMTO DISKU SA PREPÍŠU.");
        let odpoved = match &a.potvrdenie {
            Some(p) => p.clone(),
            None => {
                print!("Na potvrdenie napíšte číslo disku ({}): ", d.cislo);
                std::io::stdout().flush()?;
                let mut s = String::new();
                std::io::stdin().read_line(&mut s)?;
                s.trim().to_string()
            }
        };
        if odpoved != d.cislo.to_string() {
            return Err(Chyba(2, "nepotvrdené – nič sa nezapísalo".into()));
        }
        Ok(())
    }

    /// Zápis (alebo len overenie) obrazu na disk – spoločné jadro pre príkazy aj okno.
    /// `potvrd` dostane cieľový disk a rozhodne, či sa smie zapisovať; `priebeh` dostáva (fáza, hotovo,
    /// celkom); `zrus` preruší prácu medzi kusmi. Vráti odtlačok BLAKE3 zapísaného obrazu.
    pub fn vykonaj(
        u: &Uloha,
        potvrd: &mut dyn FnMut(&InfoDisku) -> bool,
        priebeh: &mut dyn FnMut(Faza, u64, u64),
        zrus: &AtomicBool,
    ) -> Vysledok<String> {
        vykonaj_s(u, None, potvrd, priebeh, zrus)
    }

    /// Ako [`vykonaj`]; H182: `tokeny` = text `API-TOKENY.TXT` (nastavenia z PC) – po overení obrazu sa zapíše priamo
    /// na 1. oddiel karty (pred tým, ako ju Windows pripojí) a skontroluje čítaním. Hodnoty nikam inam nejdú.
    pub fn vykonaj_s(
        u: &Uloha,
        tokeny: Option<&str>,
        potvrd: &mut dyn FnMut(&InfoDisku) -> bool,
        priebeh: &mut dyn FnMut(Faza, u64, u64),
        zrus: &AtomicBool,
    ) -> Vysledok<String> {
        vykonaj_jadro(u, tokeny, false, potvrd, priebeh, zrus)
    }

    /// **H390 – ORCHIDEA Zápis obrazu:** zápis obrazu ORCHIDEA OS **presne tak, ako je** – bez nastavení (SKLENIK.TXT,
    /// API-TOKENY.TXT a POLOHA.TXT ostanú z obrazu), bez kľúča domácnosti pre zberač, bez `_domov` vedľa programu
    /// (balík dlaždice len z obrazu), bez zálohy starej karty a bez zoznamu zapísaných kariet na PC. Poistky, príprava
    /// kľúča (H371, H377), overenie čítaním a 2. oddiel (súbory zo zoznamu obrazu, pamäť Domova) – to isté jadro ako
    /// Zapisovač. Iný obraz ako ORCHIDEA OS sa nezapíše (chyba 1 skôr, než sa disk otvorí).
    pub fn vykonaj_presne(
        obraz: &str,
        disk: u32,
        dovol_virtualny: bool,
        potvrd: &mut dyn FnMut(&InfoDisku) -> bool,
        priebeh: &mut dyn FnMut(Faza, u64, u64),
        zrus: &AtomicBool,
    ) -> Vysledok<String> {
        let u = Uloha {
            obraz,
            disk,
            nastavenie: &Nastavenie::default(),
            dovol_virtualny,
            zapisovat: true,
            zachovat: crate::zachovaj::Zachovat::Nie,
            prvy_sektorov: None,
        };
        vykonaj_jadro(&u, None, true, potvrd, priebeh, zrus)
    }

    /// Spoločné jadro [`vykonaj_s`] a [`vykonaj_presne`] (`presne` = obraz bez akejkoľvek úpravy, H390).
    fn vykonaj_jadro(
        u: &Uloha,
        tokeny: Option<&str>,
        presne: bool,
        potvrd: &mut dyn FnMut(&InfoDisku) -> bool,
        priebeh: &mut dyn FnMut(Faza, u64, u64),
        zrus: &AtomicBool,
    ) -> Vysledok<String> {
        priebeh(Faza::Rozbalenie, 0, 1);
        let (cesta, docasny) = zip::priprav_obraz(std::path::Path::new(u.obraz))
            .map_err(|e| Chyba(1, format!("{}: {e}", u.obraz)))?;
        let _upratanie = Upratanie(docasny.then(|| cesta.clone()));
        let mut f = File::open(&cesta)?;
        let dlzka = f.metadata()?.len();
        if dlzka == 0 || dlzka % obraz::SEKTOR != 0 {
            return Err(Chyba(1, format!("{} nie je obraz disku (dĺžka {dlzka} B)", u.obraz)));
        }
        // R247: kľúč domácnosti pre zberač meraní (LOVEC ZBERAČ) – na každú kartu ORCHIDEA OS (obraz so
        // SKLENIK.TXT); pri prvom zápise vznikne. Overenie bez zápisu ho použije, len ak už je.
        let mut nastavenie = u.nastavenie.clone();
        let text_obrazu = obraz::citaj_nastavenie(&mut f).ok();
        let orchidea = text_obrazu.is_some();
        // H390: Zápis obrazu zapisuje len obraz ORCHIDEA OS (napálenie iných systémov je v Zapisovači)
        if presne && !orchidea {
            return Err(Chyba(1, format!("{}: {}", u.obraz, crate::zapis_obrazu::NIE_JE_ORCHIDEA)));
        }
        // H508: podpis vydavateľa a obsah presne toho súboru, z ktorého sa zapisuje; neplatný = disk sa ani neotvorí
        let podpis = (u.zapisovat && orchidea)
            .then(|| {
                crate::podpis_obrazu::over_subor(std::path::Path::new(u.obraz), &cesta, &mut |h, n| {
                    priebeh(Faza::Sucet, h, n)
                })
            })
            .transpose()
            .map_err(|e| Chyba(1, e))?;
        if let Ok(mut g) = PODPIS_OBRAZU.lock() {
            *g = podpis;
        }
        // H340: obraz u používateľa („Pripraviť obraz pre používateľa“) – `rezim=pouzivatel` ostane aj po zápise
        // (SKLENIK.TXT sa prepíše z nastavenia okna) a kľúč domácnosti pre zberač sa nepridá
        crate::obraz_pouzivatela::prenes_rezim(&mut nastavenie, text_obrazu.as_deref());
        // H501: relé hlásení z počítača vlastníka (`KLUCE\rele.txt`) – na kartu pre používateľa
        let kluce_na_pc =
            crate::kluc_hlaseni::priecinok_na_pc().filter(|_| u.zapisovat && orchidea && !presne);
        let rele = crate::kluc_hlaseni::rele_na_kartu(kluce_na_pc.as_deref(), || {
            let mut n = [0u8; sklenik_korene::hlasenia::rele::NAHODA_TEMY_B];
            windows::nahodne(&mut n).ok().map(|()| n)
        });
        nastavenie.hlasenia_rele2 = rele.clone().unwrap_or_default().filter(|_| nastavenie.pouzivatel);
        // H182: obraz so zoznamom 2. oddielu (`zostav-obraz`) – zapíše sa a overí len prvý oddiel so zmazaným záznamom
        // druhého; druhý vytvorí Zapisovač cez celú kartu a súbory doň skopíruje zo súboru obrazu (CRC-32)
        let s_druhym = if orchidea {
            crate::obraz_s2::rozpoznaj(&mut f)
                .transpose()
                .map_err(|e| Chyba(1, format!("{}: {e}", u.obraz)))?
        } else {
            None
        };
        let dlzka = s_druhym.as_ref().map_or(dlzka, |o| o.dlzka_prveho);
        // zdroj súborov 2. oddielu: rozbalený obraz so zoznamom (aj zo ZIP-u – H188 d9), inak zadaný súbor (ZIP s HYBRID/)
        let zdroj_druheho =
            if s_druhym.is_some() { cesta.clone() } else { std::path::PathBuf::from(u.obraz) };
        // H165: meno a ikona dlaždíc S2 a S3 z priečinka meraní (`_domov`, len čítanie) – na čerstvý 2. oddiel tým
        // istým zápisom ako hybridný obraz
        // H389: obraz u používateľa – balík z obrazu (len S3) má prednosť pred priečinkom meraní; S2 z priečinka
        // meraní sa na kľúč pre používateľa nikdy nezapíše
        // H390: Zápis obrazu – nikdy nič z PC, balík dlaždice len z obrazu
        let domov = if u.zapisovat && orchidea {
            if presne {
                crate::obraz_pouzivatela::domov_z_obrazu(&mut f)
            } else {
                crate::obraz_pouzivatela::domov_na_zapis(
                    nastavenie.pouzivatel,
                    || crate::obraz_pouzivatela::domov_z_obrazu(&mut f),
                    crate::domov_karta::DomovZPc::vedla_programu,
                )
            }
        } else {
            None
        };
        if orchidea && !presne && nastavenie.zberac.is_none() && !nastavenie.pouzivatel {
            nastavenie.zberac = kluc_domacnosti(u.zapisovat);
        }
        // H390: Zápis obrazu – SKLENIK.TXT presne z obrazu (žiadne záplaty nastavenia)
        let mut zaplaty = if presne || nastavenie.je_prazdne() {
            Vec::new()
        } else {
            obraz::zaplaty_nastavenia(&mut f, &nastavenie.text()).map_err(|e| Chyba(1, e))?
        };
        if let Some(o) = &s_druhym {
            zaplaty.push(o.zaplata_mbr.clone());
        }
        // H263: záložné rozloženie – prvý oddiel 1 GiB z obrazu 4 GiB (kratší oddiel a FAT32, nič sa nepresúva)
        if let Some(n) = u.prvy_sektorov.filter(|_| orchidea) {
            zaplaty.extend(
                obraz::zaplaty_prveho_oddielu(&mut f, n)
                    .map_err(|e| Chyba(1, format!("{}: {e}", u.obraz)))?,
            );
        }
        let d = povolene(u.disk, u.dovol_virtualny)?;
        // H390: Zápis obrazu navyše nikdy na veľký pevný USB disk (zálohovací disk človeka, ktorý program dostal)
        if presne {
            crate::zapis_obrazu::posud_kluca(&d, u.dovol_virtualny)
                .map_err(|e| Chyba(2, format!("na disk {} sa nezapisuje: {e}", u.disk)))?;
        }
        if dlzka > d.velkost {
            return Err(Chyba(
                2,
                format!("obraz ({}) je väčší ako disk ({})", disk::velkost(dlzka), disk::velkost(d.velkost)),
            ));
        }
        // A19: obraz karty s prvým oddielom 1 GiB je skrátený (voľné klastre sa nezapisujú) – súbor musí byť
        // úplný a karta musí uniesť celý oddiel; zapíše sa a overí presne súbor obrazu ako doteraz
        // H263: rozmery obrazu so záplatami (záložné rozloženie 1 GiB)
        if orchidea {
            over_rozmery(&mut SoZaplatami { f: &mut f, zaplaty: &zaplaty, poz: 0 }, dlzka, d.velkost)?;
        }
        let koniec_prveho =
            crate::obraz_s2::koniec_prveho(&mut SoZaplatami { f: &mut f, zaplaty: &zaplaty, poz: 0 })
                .unwrap_or(0);
        // H182 (H188 D3a): zdroj má súbory na 2. oddiel (S2, pamäť Domova) – karta ho musí uniesť, inak sa nič nezapíše
        if u.zapisovat && orchidea && zip::zdroj_druheho(&zdroj_druheho).0 > 0 {
            crate::obraz_s2::over_miesto_karty(koniec_prveho, d.velkost).map_err(|e| Chyba(2, e))?;
        }
        // H357: obraz u používateľa – na 2. oddiele kľúča musí ostať miesto na 2 sady jadra (aktualizácie H262)
        // a rezervu; inak sa nič nezapíše
        if u.zapisovat && orchidea && nastavenie.pouzivatel {
            let obsah: u64 = zip::subory_zdroja_druheho(&zdroj_druheho).iter().map(|(_, n)| n).sum();
            crate::obraz_pouzivatela::over_miesto_kluca(koniec_prveho, d.velkost, obsah)
                .map_err(|e| Chyba(2, e))?;
        }
        if u.zapisovat && !potvrd(&d) {
            return Err(Chyba(2, "nepotvrdené – nič sa nezapísalo".into()));
        }
        let mut zariadenie = Disk::otvor(u.disk, u.zapisovat).map_err(|e| chyba_otvorenia(u.disk, e))?;
        if zariadenie.info != d {
            return Err(Chyba(2, "disk sa medzitým zmenil (vymenená karta?) – nič sa nezapísalo".into()));
        }
        for g in [&ZACHOVANIE, &KLUC_HLASENI] {
            if let Ok(mut g) = g.lock() {
                *g = None;
            }
        }
        // H263: Zachovať nastavenia – údaje 2. oddielu starej karty na PC skôr, než sa čokoľvek zmení (aj pred
        // zrušením tabuľky oddielov); nestačí miesto alebo sa nedajú prečítať → nič sa nezačne
        let zaloha = if u.zapisovat && orchidea {
            zachovaj_pred_zapisom(
                u,
                &d,
                &mut zariadenie,
                &mut f,
                &zaplaty,
                koniec_prveho,
                &zdroj_druheho,
                priebeh,
            )?
        } else {
            None
        };
        let aj_sklenik = u.nastavenie.meno.is_none() && u.nastavenie.wifi.is_none();
        // H499: kľúč hlásení krabičky – zo starej karty alebo nový (karta pre používateľa); na počítači je skôr ako na
        // karte. Zápis obrazu (H390) nechá na počítači len obraz – kľúč si vytvorí krabička.
        let stara = zaloha.as_ref().map(|z| &z.0);
        let pouzivatel = crate::kluc_hlaseni::bude_pouzivatel(stara, aj_sklenik, nastavenie.pouzivatel);
        let kluc_hlaseni = if u.zapisovat && orchidea && !presne {
            crate::kluc_hlaseni::pre_zapis(stara, pouzivatel, kluce_na_pc.as_deref(), || {
                let mut n = [0u8; sklenik_korene::hlasenia::kluc::NAHODA_B];
                windows::nahodne(&mut n).ok().map(|()| n)
            })
        } else {
            Default::default()
        };
        let mut zvysok = || -> Vysledok<String> {
            // H371: kľúč sa pripraví sám (zväzky, atribúty, rozloženie MBR/GPT, začiatok a koniec disku) – až po
            // zálohe údajov starej karty; chyba tu už nesie poznámku o zálohe na PC
            if u.zapisovat {
                zariadenie.priprav_na_zapis().map_err(chyba_pripravy)?;
            }
            let zrusene = || Chyba(1, "zrušené – karta nie je úplná, zapíšte ju znova".into());
            let mut kus = vec![0u8; KUS];
            // odtlačok každého kusu – pri chybe povie, kde na karte je problém
            let mut kusy = Vec::new();
            let mut h = Hasovac::novy();
            let faza = if u.zapisovat { Faza::Zapis } else { Faza::Citanie };
            // 14. 12. (02 X96 Max Plus, USB kľúč): prvý sektor (tabuľka oddielov) sa zapíše až po overení
            // zvyšku obrazu – dovtedy je na karte prázdny sektor a Windows na nej nevidí žiaden oddiel, nič
            // nepripojí a nič do nej nezapíše (System Volume Information na konci obrazu → „OVERENIE ZLYHALO …
            // 184 MB“). Pri overení sa namiesto neho počíta pôvodný; potom sa zapíše a overí samostatne.
            let sektor = (zariadenie.sektor as usize).clamp(512, KUS);
            let mut prvy_sektor: Option<Vec<u8>> = None;
            let mut posun = 0;
            while posun < dlzka {
                if zrus.load(Ordering::Relaxed) {
                    return Err(zrusene());
                }
                let n = KUS.min((dlzka - posun) as usize);
                kus_obrazu(&mut f, &zaplaty, posun, &mut kus[..n])?;
                h.pridaj(&kus[..n]);
                kusy.push(Hasovac::novy().pridaj(&kus[..n]).dokonci());
                if u.zapisovat {
                    if posun == 0 && n >= sektor {
                        prvy_sektor = Some(kus[..sektor].to_vec());
                        kus[..sektor].fill(0);
                        zariadenie.zapis(0, &kus[..n])?;
                    } else {
                        zariadenie.zapis(posun, &kus[..n])?;
                    }
                }
                posun += n as u64;
                priebeh(faza, posun, dlzka);
            }
            if u.zapisovat {
                zariadenie.dokonci()?;
            }
            let ocakavany = h.dokonci();
            let mut h2 = Hasovac::novy();
            let mut posun = 0;
            let mut prva_chyba = None;
            for ocakavany_kus in &kusy {
                if zrus.load(Ordering::Relaxed) {
                    return Err(zrusene());
                }
                let n = KUS.min((dlzka - posun) as usize);
                zariadenie.citaj(posun, &mut kus[..n])?;
                if posun == 0
                    && let Some(p) = &prvy_sektor
                {
                    // na karte je zatiaľ prázdny sektor – musí byť prázdny, overuje sa voči pôvodnému
                    if kus[..sektor].iter().any(|&b| b != 0) && prva_chyba.is_none() {
                        prva_chyba = Some(0);
                    }
                    kus[..sektor].copy_from_slice(p);
                }
                h2.pridaj(&kus[..n]);
                if prva_chyba.is_none() && Hasovac::novy().pridaj(&kus[..n]).dokonci() != *ocakavany_kus {
                    prva_chyba = Some(posun);
                }
                posun += n as u64;
                priebeh(Faza::Overenie, posun, dlzka);
            }
            let mut skutocny = h2.dokonci();
            // H513 (1. 1. 2027, vlastník: „už tretíkrát chyba“ – `SKLENIK.TXT: Access is denied`): súbory na 1. oddiel
            // (nastavenia z PC H182, SKLENIK.TXT starej karty H263) ešte **pred** tabuľkou oddielov – kým na karte nie
            // je, Windows 1. oddiel nepripojí a zápis naň neodmietne
            let mut riadok_tokenov = None;
            let mut vratene_prvy = None;
            if let Some(p) = prvy_sektor.as_deref().filter(|_| orchidea && skutocny == ocakavany) {
                riadok_tokenov = tokeny.map(|t| tokeny_na_kartu(&mut zariadenie, p, t));
                vratene_prvy = zaloha.as_ref().map(|(z, _)| {
                    crate::zachovaj::vrat_prvy(
                        &mut DiskPrudom { d: &mut zariadenie, poz: 0, sektor0: p },
                        z,
                        aj_sklenik,
                        tokeny.is_none(),
                        rele.as_ref().ok().and_then(Option::as_ref),
                        oddiely::teraz() as i64,
                    )
                });
                zariadenie.dokonci()?;
            }
            // prvý sektor až teraz – a len keď zvyšok sedí (inak ostane karta bez tabuľky oddielov)
            if let Some(p) = &prvy_sektor
                && skutocny == ocakavany
            {
                zariadenie.zapis(0, p)?;
                zariadenie.dokonci()?;
                let mut spat = vec![0u8; sektor];
                zariadenie.citaj(0, &mut spat)?;
                if spat != *p {
                    prva_chyba = Some(0);
                    skutocny = Hasovac::novy().pridaj(&spat).dokonci();
                }
            }
            // R274: na karte ORCHIDEA OS druhý oddiel FAT32 „ORCHIDEA“ cez zvyšok karty (hybridný obraz, merania servera)
            // – až po úspešnom overení obrazu a pred tým, ako Windows znovu prečíta tabuľku oddielov
            // R278: ZIP karty môže niesť aj súbory pre druhý oddiel (priečinok HYBRID/ – hybridný obraz); zapíšu sa a
            // skontrolujú ešte pred záznamom oddielu v tabuľke – kartu s hybridom vlastník zapíše jedným zápisom
            // H263: tým istým zápisom aj údaje starej karty zo zálohy na PC
            let (druhy, domov_riadok, chyba_druheho, vratenych) =
                match (u.zapisovat && orchidea && skutocny == ocakavany).then(|| {
                    druhy_oddiel(
                        &mut zariadenie,
                        &d,
                        &zdroj_druheho,
                        domov.as_ref(),
                        zaloha.as_ref().map(|z| &z.0),
                        &kluc_hlaseni,
                        priebeh,
                    )
                }) {
                    Some((t, r, c, n)) => (Some(t), Some(r), c, n),
                    None => (None, None, None, None),
                };
            if let Ok(mut g) = DRUHY_ODDIEL.lock() {
                *g = druhy.clone();
            }
            if let Ok(mut g) = DOMOV_KARTY.lock() {
                *g = domov_riadok.clone();
            }
            if let Ok(mut g) = NASTAVENIA_KARTY.lock() {
                *g = riadok_tokenov;
            }
            // H263: krok 4 – SKLENIK.TXT (v okne nie je meno ani Wi-Fi) a API-TOKENY.TXT (nie nové z PC) zo starej karty
            let mut chyba_prveho = None;
            if let (Some((z, koren)), Some(n), Some(r)) = (&zaloha, vratenych, vratene_prvy)
                && chyba_druheho.is_none()
            {
                match r {
                    Ok(v) => {
                        let t = crate::zachovaj::popis(z, n, &v);
                        crate::zachovaj::oznac_hotovo(koren, z, &t);
                        if let Ok(mut g) = ZACHOVANIE.lock() {
                            *g = Some(t);
                        }
                    }
                    Err(e) => chyba_prveho = Some(e),
                }
            }
            if u.zapisovat {
                zariadenie.ohlas_nove_oddiely();
            }
            if skutocny != ocakavany {
                let kde = prva_chyba
                    .map_or(String::new(), |o| format!(" – prvý rozdiel v oblasti {} MB", o / 1_000_000));
                return Err(Chyba(
                    1,
                    format!(
                        "OVERENIE ZLYHALO: na disku je iný obsah{kde} (karta môže byť poškodená alebo môže mať falošnú kapacitu)"
                    ),
                ));
            }
            // H182 (H188 D3b): súbory na 2. oddiel (S2, pamäť Domova) sa nezapísali – záznam oddielu sa nezapísal, karta
            // nie je hotová (chyba, nie „Hotovo“)
            if let Some(e) = chyba_druheho {
                let znova = if e.contains("zapíšte znova") {
                    String::new()
                } else {
                    " – kartu zapíšte znova".into()
                };
                return Err(Chyba(1, format!("KARTA NIE JE HOTOVÁ: 2. oddiel sa nezapísal – {e}{znova}")));
            }
            if let Some(e) = chyba_prveho {
                return Err(Chyba(1, format!("KARTA NIE JE HOTOVÁ: údaje starej karty na 1. oddiel – {e}")));
            }
            // H390: Zápis obrazu nenecháva na PC nič (zoznam zapísaných kariet je pre zberač vlastníka)
            if u.zapisovat && orchidea && !presne {
                zapis_do_zoznamu(
                    u,
                    &d,
                    &nastavenie,
                    &ocakavany.to_string(),
                    druhy.as_deref(),
                    domov_riadok.as_deref(),
                );
            }
            Ok(ocakavany.to_string())
        };
        let r = zvysok();
        if let (Ok(_), Some(v), Ok(mut g)) = (
            &r,
            crate::kluc_hlaseni::veta_rele(pouzivatel && u.zapisovat, kluce_na_pc.is_some(), &rele),
            KLUC_HLASENI.lock(),
        ) {
            *g = Some(g.take().map_or(v.clone(), |k| format!("{k}\n{v}")));
        }
        // H371: pri chybe zápisu cesta k denníku prípravy a zápisu kľúča (len na tomto PC)
        let r = match r {
            Err(Chyba(k, e)) if u.zapisovat => Err(Chyba(k, s_dennikom(e))),
            r => r,
        };
        // H263: zlyhanie po zálohe – záloha ostáva na PC a Zapisovač povie presne kde
        match (r, &zaloha) {
            (Err(Chyba(k, e)), Some((z, _))) => {
                Err(Chyba(k, format!("{e}\n{}", crate::zachovaj::text_ostala(&z.priecinok))))
            }
            (r, _) => r,
        }
    }

    /// H263: posledné zachovanie údajov karty (riadok pre okno a výstup; bez mien súborov).
    pub static ZACHOVANIE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
    /// H499: čo sa stalo s kľúčom hlásení krabičky (veta bez kľúča) – [`crate::kluc_hlaseni`].
    pub static KLUC_HLASENI: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

    /// **H263 – kroky 1 a 2 „Zachovať nastavenia“:** na karte je náš 2. oddiel → zoznam, kontrola miesta na PC a na
    /// novej karte, záloha na PC (overená odtlačkom). Karta bez 2. oddielu → nedokončená záloha toho istého disku
    /// (predošlý zápis zlyhal), inak nič. Vráti zálohu a priečinok záloh; chyba = nič sa nezapísalo.
    #[allow(clippy::too_many_arguments)]
    fn zachovaj_pred_zapisom(
        u: &Uloha,
        d: &InfoDisku,
        zariadenie: &mut Disk,
        f: &mut File,
        zaplaty: &[obraz::Zaplata],
        koniec_prveho: u64,
        zdroj_druheho: &std::path::Path,
        priebeh: &mut dyn FnMut(Faza, u64, u64),
    ) -> Vysledok<Option<(crate::zachovaj::Zaloha, std::path::PathBuf)>> {
        use crate::zachovaj::{self as zch, Zachovat};
        if u.zachovat == Zachovat::Nie {
            return Ok(None);
        }
        // obraz s vlastným 2. oddielom v tabuľke (napr. celá záloha disku) – druhý oddiel nevytvára Zapisovač
        if oddiel_obrazu_2(f, zaplaty) {
            return Ok(None);
        }
        let koren = zch::priecinok_zaloh().ok_or(Chyba(
            1,
            "chýba premenná APPDATA – záloha údajov karty sa nedá urobiť; nič sa nezapísalo".into(),
        ))?;
        let zo_zdroja = zip::subory_zdroja_druheho(zdroj_druheho);
        let zdroj: Vec<u64> = zo_zdroja.iter().map(|s| s.1).collect();
        let nacitaj = |dir: &std::path::Path| {
            let z = zch::nacitaj(dir)
                .map_err(|e| Chyba(1, format!("záloha údajov karty: {e} – nič sa nezapísalo")))?;
            let dlzky: Vec<u64> = z.subory.iter().map(|s| s.dlzka).collect();
            zch::over_miesto_karty(&dlzky, &zdroj, koniec_prveho, d.velkost).map_err(|e| Chyba(2, e))?;
            Ok::<_, Chyba>(Some((z, koren.clone())))
        };
        let mut p = DiskPrudom { d: zariadenie, poz: 0, sektor0: &[] };
        let plan = match &u.zachovat {
            Zachovat::Zo(dir) => return nacitaj(dir),
            Zachovat::Nie => return Ok(None),
            Zachovat::Ano => zch::zisti(&mut p).map_err(|e| {
                Chyba(
                    1,
                    format!(
                        concat!(
                            "údaje 2. oddielu starej karty sa nedajú prečítať: ",
                            "{} – nič sa nezapísalo (kartu možno zapísať bez zachovania: zrušte „Zachovať nastavenia“)"
                        ),
                        e
                    ),
                )
            })?,
        };
        let Some(mut plan) = plan else {
            // karta bez 2. oddielu: nedokončená záloha toho istého disku (predošlý zápis zlyhal)?
            return match zch::nedokoncena(&koren, &d.model, d.velkost) {
                Some(dir) => nacitaj(&dir),
                None => Ok(None),
            };
        };
        // H513: karta po nepodarenom zápise (2. oddiel už má, SKLENIK.TXT ešte prázdny) – nastavenia z prvej zálohy
        if let Some(stara) = zch::nedokoncena(&koren, &d.model, d.velkost).and_then(|p| zch::nacitaj(&p).ok())
        {
            plan.nastavenia_z(&stara);
        }
        // súbory, ktoré prinesie nový zdroj (hybrid zo ZIP-u), sa nezálohujú
        plan.bez_novych(&zo_zdroja.iter().map(|s| s.0.as_str()).collect::<Vec<_>>());
        std::fs::create_dir_all(&koren)
            .map_err(|e| Chyba(1, format!("{}: {e} – nič sa nezapísalo", koren.display())))?;
        zch::over_miesto_pc(&plan, windows::volne_miesto(&koren), &koren).map_err(|e| Chyba(2, e))?;
        let dlzky: Vec<u64> = plan.zachovat.iter().map(|s| s.dlzka).collect();
        zch::over_miesto_karty(&dlzky, &zdroj, koniec_prveho, d.velkost).map_err(|e| Chyba(2, e))?;
        let z = zch::zalohuj(&mut p, &plan, &koren, oddiely::teraz(), &mut |h, n| {
            priebeh(Faza::Zalohovanie, h, n)
        })
        .map_err(|e| Chyba(1, format!("záloha údajov karty na PC zlyhala: {e} – nič sa nezapísalo")))?;
        let _ = zch::zapamataj_nedokoncenu(&koren, &z, &d.model, d.velkost);
        Ok(Some((z, koren)))
    }

    /// Má obraz (so záplatami) v tabuľke oddielov aj 2. oddiel (celá záloha disku a pod.)?
    fn oddiel_obrazu_2(f: &mut File, zaplaty: &[obraz::Zaplata]) -> bool {
        use sklenik_korene::oddiel;
        oddiel::citaj_sektor(&mut SoZaplatami { f, zaplaty, poz: 0 }, 0)
            .ok()
            .and_then(|m| oddiel::zaznamy(&m))
            .is_some_and(|z| z[1].dlzka != 0)
    }

    /// R278: výsledok druhého oddielu posledného zápisu (pre okno Zapisovača).
    pub static DRUHY_ODDIEL: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
    /// H508: podpis vydavateľa naposledy zapisovaného obrazu (`None` = nie je to obraz ORCHIDEA OS).
    pub static PODPIS_OBRAZU: std::sync::Mutex<Option<crate::podpis_obrazu::Podpis>> =
        std::sync::Mutex::new(None);
    /// H165: riadok o mene a ikone S2/S3 z priečinka meraní posledného zápisu (pre okno) – bez mien a obsahu.
    pub static DOMOV_KARTY: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
    /// H182: riadok o nastaveniach z PC (API-TOKENY.TXT) posledného zápisu – len áno/nie, nikdy hodnoty.
    pub static NASTAVENIA_KARTY: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

    /// H182: `API-TOKENY.TXT` priamo na 1. oddiel zapísanej karty (KORENE `zapis_do_korena` – disk po sektoroch,
    /// kontrola čítaním). Vráti riadok bez hodnôt.
    fn tokeny_na_kartu(zariadenie: &mut Disk, sektor0: &[u8], t: &str) -> String {
        use sklenik_korene::oddiel;
        let mut p = DiskPrudom { d: zariadenie, poz: 0, sektor0 };
        let zaklad = oddiel::citaj_sektor(&mut p, 0)
            .ok()
            .and_then(|m| oddiel::zaznamy(&m))
            .map(|z| u64::from(z[0].zaciatok) * oddiel::SEKTOR);
        let r = match zaklad {
            Some(z) => oddiel::zapis_do_korena(
                &mut p,
                z,
                crate::nastavenie_krabicky::SUBOR_TOKENOV,
                Some(t.as_bytes()),
                oddiely::teraz() as i64,
            ),
            None => Err("karta nemá tabuľku oddielov".into()),
        };
        let _ = p.d.dokonci();
        match r {
            Ok(_) => "nastavenia z PC: API-TOKENY.TXT na karte (skontrolované čítaním) – krabička ich prevezme pri \
                      štarte"
                .into(),
            Err(e) => format!("nastavenia z PC NEZAPÍSANÉ – {e}"),
        }
    }

    /// Disk Windows ako `Read + Write + Seek` pre spoločný kód druhého oddielu (KORENE) – zápisy a čítania sú po
    /// celých sektoroch (512 B), poloha sa len pamätá.
    struct DiskPrudom<'a> {
        d: &'a mut Disk,
        poz: u64,
        /// H513: začiatok obrazu (tabuľka oddielov), kým na karte ešte nie je; prázdne = čo je na karte
        sektor0: &'a [u8],
    }

    impl std::io::Read for DiskPrudom<'_> {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            self.d.citaj(self.poz, b)?;
            if let Some(z) = self.sektor0.get(self.poz as usize..).filter(|z| !z.is_empty()) {
                let n = z.len().min(b.len());
                b[..n].copy_from_slice(&z[..n]);
            }
            self.poz += b.len() as u64;
            Ok(b.len())
        }
    }

    impl std::io::Write for DiskPrudom<'_> {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            if !b.len().is_multiple_of(512) {
                return Err(std::io::Error::other("zápis nie je po celých sektoroch"));
            }
            self.d.zapis(self.poz, b)?;
            self.poz += b.len() as u64;
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl std::io::Seek for DiskPrudom<'_> {
        fn seek(&mut self, p: std::io::SeekFrom) -> std::io::Result<u64> {
            match p {
                std::io::SeekFrom::Start(n) => self.poz = n,
                _ => return Err(std::io::Error::other("len od začiatku")),
            }
            Ok(self.poz)
        }
    }

    /// R274 + R278: druhý oddiel FAT32 `ORCHIDEA` za prvým oddielom karty a naň `HYBRID/` zo ZIP-u
    /// ([`zip::druhy_oddiel_s_hybridom`] – spoločný kód so skúškou v CI). Vráti popis do zoznamu zapísaných kariet
    /// a do okna; chyba nezhodí zápis karty (obraz je už zapísaný a overený). H165: tým istým zápisom aj pamäť
    /// `_domov` (meno a ikona dlaždíc S2 a S3 – [`crate::domov_karta`]); druhý riadok = výsledok pre ňu.
    /// H182: tretia hodnota = chyba, pre ktorú karta nie je hotová ([`zip::DruhyOddiel::chyba`]).
    fn druhy_oddiel(
        zariadenie: &mut Disk,
        d: &InfoDisku,
        obraz: &std::path::Path,
        domov: Option<&crate::domov_karta::DomovZPc>,
        zaloha: Option<&crate::zachovaj::Zaloha>,
        kluc: &crate::kluc_hlaseni::NaKartu,
        priebeh: &mut dyn FnMut(Faza, u64, u64),
    ) -> (String, String, Option<String>, Option<usize>) {
        use crate::domov_karta as dk;
        use sklenik_korene::oddiel;
        let ohlas_kluc = |zapisane: bool| {
            if let Ok(mut g) = KLUC_HLASENI.lock() {
                *g = kluc.veta(zapisane);
            }
        };
        if zariadenie.sektor != 512 {
            let t = format!("druhý oddiel nie – sektor {} B", zariadenie.sektor);
            let r = dk::riadok_zapisu_obrazu(domov, Err(t.as_str()), None);
            let c = (zip::zdroj_druheho(obraz).0 > 0 || zaloha.is_some()).then(|| t.clone());
            ohlas_kluc(false);
            return (t, r, c, None);
        }
        let (mut dalsie, chyba_domova) = match dk::subory_pre_obraz(domov) {
            Ok(v) => (v, None),
            Err(e) => (Vec::new(), Some(e)),
        };
        dalsie.extend(kluc.subor());
        let cislo = oddiely::teraz() as u32;
        let mut p = DiskPrudom { d: zariadenie, poz: 0, sektor0: &[] };
        let v = zip::druhy_oddiel_s_hybridom(
            &mut p,
            d.velkost / oddiel::SEKTOR,
            cislo,
            obraz,
            &dalsie,
            zaloha,
            oddiely::teraz() as i64,
            &mut |h, n| priebeh(Faza::Kopirovanie, h, n),
            &mut |p| p.d.dokonci(),
        );
        if let Some((_, tajny)) = dalsie.iter_mut().find(|s| crate::kluc_hlaseni::je_kluc(&s.0)) {
            sklenik_korene::hlasenia::kluc::vymaz_text(tajny);
        }
        ohlas_kluc(matches!(v.dalsie, Some(Ok(_))));
        // H182 (H188 D3): chyba, pre ktorú karta nie je hotová, a či je S2 na karte – pred rozobratím výsledku
        let (chyba, z_obrazu, s2) = (v.chyba(), v.z_obrazu, v.s2);
        let vratenych = v.zachovane.as_ref().and_then(|r| r.as_ref().ok().copied());
        let vysledok_domova = chyba_domova.map(Err).or(v.dalsie);
        let domov_riadok = dk::riadok_zapisu_obrazu(
            domov,
            v.oddiel.as_ref().map(|_| ()).map_err(String::as_str),
            vysledok_domova.as_ref(),
        );
        let mut t = match v.oddiel {
            Ok(z) => format!("druhý oddiel ORCHIDEA {}", disk::velkost(u64::from(z.dlzka) * oddiel::SEKTOR)),
            Err(e) => format!("druhý oddiel nie – {e}"),
        };
        // H182: obraz so S2 / bez S2 – súbory zo zoznamu obrazu (pri S2 s hybridným obrazom)
        let co = if z_obrazu { "súbory z obrazu" } else { "hybridný obraz" };
        match v.hybrid {
            None => {}
            Some(Ok((n, b))) => {
                t += &format!(
                    " · {co}: {n} {} na druhom oddiele, {}, skontrolované čítaním",
                    if n == 1 { "súbor" } else { "súbory" },
                    disk::velkost(b)
                )
            }
            Some(Err(e)) if z_obrazu => t += &format!(" · SÚBORY Z OBRAZU SA NESKOPÍROVALI – {e}"),
            Some(Err(e)) => t += &format!(" · HYBRIDNÝ OBRAZ SA NESKOPÍROVAL – {e}"),
        }
        // H182 (H188 D3c): pri obraze so zoznamom jasne, či je S2 na karte
        if z_obrazu && chyba.is_none() {
            t += if s2 {
                " · S2 na karte: áno (dlaždica na Domove)"
            } else {
                " · S2 na karte: nie (obraz bez S2)"
            };
        }
        // H263: údaje starej karty (len počet a veľkosť)
        if let (Some(z), Some(n)) = (zaloha, vratenych) {
            t += &format!(" · údaje starej karty: {n} súborov zo zálohy, skontrolované odtlačkom");
            let _ = z;
        }
        (t, domov_riadok, chyba, vratenych)
    }

    /// R247: kľúč domácnosti (zberač meraní) – uložený, alebo pri zápise nový zo systémového generátora.
    fn kluc_domacnosti(vytvor: bool) -> Option<[u8; 32]> {
        if let Some(k) = sklenik_korene::zber::nacitaj_kluc() {
            return Some(k);
        }
        if !vytvor {
            return None;
        }
        let mut k = [0u8; 32];
        windows::nahodne(&mut k).ok()?;
        sklenik_korene::zber::uloz_kluc_ak_chyba(&k).ok()
    }

    /// R247: zoznam zapísaných kariet (`%APPDATA%\ORCHIDEA\zapisane.txt`) – zberač a relácia A z neho vedia,
    /// čo je na ktorej karte (obraz, meno, odtlačok), aj keď sa krabička ešte neozvala.
    /// H165: aj riadok o mene a ikone S2/S3 z priečinka meraní (len áno/nie, rozmer ikony, odtlačok 8 znakov).
    fn zapis_do_zoznamu(
        u: &Uloha,
        d: &InfoDisku,
        n: &Nastavenie,
        odtlacok: &str,
        druhy: Option<&str>,
        domov: Option<&str>,
    ) {
        let Some(p) = sklenik_korene::zber::priecinok_nastavenia() else { return };
        let _ = std::fs::create_dir_all(&p);
        let cas = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|t| t.as_secs())
            .unwrap_or(0);
        let obraz = std::path::Path::new(u.obraz).file_name().map(|m| m.to_string_lossy().to_string());
        let riadok = format!(
            "cas_unix={cas} · disk {} ({}, {}, {}) · obraz {} · meno {} · zberac {} · odtlacok {odtlacok}{}{}\r\n",
            u.disk,
            d.model,
            d.zbernica.popis(),
            disk::velkost(d.velkost),
            obraz.unwrap_or_default(),
            n.meno.as_deref().unwrap_or("–"),
            if n.zberac.is_some() { "áno" } else { "nie" },
            druhy.map(|t| format!(" · {t}")).unwrap_or_default(),
            domov.map(|t| format!(" · {}", crate::domov_karta::do_zoznamu(t))).unwrap_or_default(),
        );
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p.join("zapisane.txt"))
        {
            let _ = f.write_all(riadok.as_bytes());
        }
    }

    /// Príkaz `zapis` / `over` / `obnov` v príkazovom riadku.
    /// H263: `obnov` (celá záloha disku) a `over` – bez zachovania údajov karty.
    pub fn zapis(cesta: &str, cislo: u32, n: &Nastavenie, a: &Argumenty, zapisovat: bool) -> Vysledok<()> {
        let volby =
            crate::zachovaj::VolbyZapisu { zachovat: crate::zachovaj::Zachovat::Nie, prvy_sektorov: None };
        zapis_s(cesta, cislo, n, a, zapisovat, None, volby)
    }

    /// Ako [`zapis`]; H182: `tokeny` = nastavenia z PC (`API-TOKENY.TXT`) na 1. oddiel. H263: `volby` – zachovať
    /// údaje karty, záložné rozloženie 1 GiB.
    pub fn zapis_s(
        cesta: &str,
        cislo: u32,
        n: &Nastavenie,
        a: &Argumenty,
        zapisovat: bool,
        tokeny: Option<String>,
        volby: crate::zachovaj::VolbyZapisu,
    ) -> Vysledok<()> {
        let u = Uloha {
            obraz: cesta,
            disk: cislo,
            nastavenie: n,
            dovol_virtualny: a.dovol_virtualny,
            zapisovat,
            zachovat: volby.zachovat,
            prvy_sektorov: volby.prvy_sektorov,
        };
        let mut chyba_potvrdenia = None;
        let mut potvrdenie = |d: &InfoDisku| match potvrd(d, a) {
            Ok(()) => true,
            Err(e) => {
                chyba_potvrdenia = Some(e);
                false
            }
        };
        let mut p: Option<(Faza, Priebeh)> = None;
        let mut priebeh = |f: Faza, hotovo: u64, celkom: u64| {
            if f == Faza::Rozbalenie {
                return;
            }
            if p.as_ref().is_none_or(|(g, _)| *g != f) {
                p = Some((f, Priebeh::novy(f.popis(), celkom)));
            }
            if let Some((_, q)) = p.as_mut() {
                q.krok(hotovo);
            }
        };
        let vysledok =
            vykonaj_s(&u, tokeny.as_deref(), &mut potvrdenie, &mut priebeh, &AtomicBool::new(false));
        if let Some(e) = chyba_potvrdenia {
            return Err(e);
        }
        let odtlacok = vysledok?;
        println!(
            "✅ {} a overené – odtlačok BLAKE3 {odtlacok}",
            if zapisovat { "zapísané" } else { "zhoda" }
        );
        if let Some(t) = DOMOV_KARTY.lock().ok().and_then(|g| g.clone()).filter(|_| zapisovat) {
            println!("{t}");
        }
        if let Some(p) = PODPIS_OBRAZU.lock().ok().and_then(|g| g.clone()).filter(|_| zapisovat) {
            println!("{}", p.riadok());
        }
        if let Some(t) = DRUHY_ODDIEL.lock().ok().and_then(|g| g.clone()).filter(|_| zapisovat) {
            println!("{t}");
        }
        for g in [&ZACHOVANIE, &KLUC_HLASENI] {
            if let Some(t) = g.lock().ok().and_then(|g| g.clone()).filter(|_| zapisovat) {
                println!("{t}");
            }
        }
        let nastavenia = NASTAVENIA_KARTY.lock().ok().and_then(|g| g.clone()).filter(|_| zapisovat);
        if let Some(t) = &nastavenia {
            println!("{t}");
        }
        // H182 (H188 d6): nastavenia z PC chcené, ale nie sú na karte → chyba (návratový kód 1)
        if zapisovat && tokeny.is_some() && !nastavenia.as_deref().is_some_and(|t| !t.contains("NEZAPÍSANÉ"))
        {
            return Err(Chyba(
                1,
                "nastavenia z PC (API-TOKENY.TXT) na karte NIE SÚ – obraz nie je ORCHIDEA OS alebo zápis zlyhal; \
                 použite kartu Nastavenie krabičky (Setup)"
                    .into(),
            ));
        }
        if zapisovat {
            println!("Kartu môžete vybrať a vložiť do Raspberry Pi.");
            println!("{}", sklenik_karta::RADA_UMIESTNENIE);
        }
        Ok(())
    }

    pub fn zaloha(cislo: u32, cesta: &str, a: &Argumenty) -> Vysledok<()> {
        let d = povolene(cislo, a.dovol_virtualny)?;
        let mut zariadenie = Disk::otvor(cislo, false).map_err(|e| chyba_otvorenia(cislo, e))?;
        let mut f = File::create(cesta)?;
        let mut kus = vec![0u8; KUS];
        let mut h = Hasovac::novy();
        let mut p = Priebeh::novy("záloha", d.velkost);
        let mut posun = 0;
        while posun < d.velkost {
            let n = KUS.min((d.velkost - posun) as usize);
            zariadenie.citaj(posun, &mut kus[..n])?;
            h.pridaj(&kus[..n]);
            f.write_all(&kus[..n])?;
            posun += n as u64;
            p.krok(posun);
        }
        f.sync_all()?;
        println!("✅ záloha {cesta} ({}) – odtlačok BLAKE3 {}", disk::velkost(d.velkost), h.dokonci());
        Ok(())
    }

    /// Priebeh v príkazovom riadku pre ľubovoľné fázy (H390: aj Zápis obrazu).
    pub fn priebeh_cli() -> impl FnMut(Faza, u64, u64) {
        let mut p: Option<(Faza, Priebeh)> = None;
        move |f: Faza, hotovo: u64, celkom: u64| {
            if f == Faza::Rozbalenie {
                return;
            }
            if p.as_ref().is_none_or(|(g, _)| *g != f) {
                p = Some((f, Priebeh::novy(f.popis(), celkom)));
            }
            if let Some((_, q)) = p.as_mut() {
                q.celkom = celkom;
                q.krok(hotovo);
            }
        }
    }

    /// Otvorí povolený disk na zápis, ak `potvrd` súhlasí (pre okno aj príkazy).
    fn otvor_s_potvrdenim(
        cislo: u32,
        dovol_virtualny: bool,
        potvrd: &mut dyn FnMut(&InfoDisku) -> bool,
    ) -> Vysledok<Disk> {
        let d = povolene(cislo, dovol_virtualny)?;
        if !potvrd(&d) {
            return Err(Chyba(2, "nepotvrdené – nič sa nezapísalo".into()));
        }
        let mut z = Disk::otvor(cislo, true).map_err(|e| chyba_otvorenia(cislo, e))?;
        if z.info != d {
            return Err(Chyba(2, "disk sa medzitým zmenil (vymenená karta?) – nič sa nezapísalo".into()));
        }
        z.priprav_na_zapis().map_err(|e| Chyba(1, s_dennikom(chyba_pripravy(e).1)))?;
        Ok(z)
    }

    /// Jadro formátovania pre okno aj príkazy.
    pub fn formatuj_jadro(
        cislo: u32,
        f: &crate::formatuj::Formatovanie,
        dovol_virtualny: bool,
        potvrd: &mut dyn FnMut(&InfoDisku) -> bool,
        priebeh: &mut dyn FnMut(Faza, u64, u64),
        zrus: &AtomicBool,
    ) -> Vysledok<String> {
        let mut z = otvor_s_potvrdenim(cislo, dovol_virtualny, potvrd)?;
        let vysledok = crate::formatuj::formatuj(&mut z, f, priebeh, zrus);
        z.ohlas_nove_oddiely();
        Ok(vysledok.map_err(|e| Chyba(1, e))?.text())
    }

    /// Jadro kontroly: kontrola, potom naformátovanie (falošné médium na skutočnú kapacitu).
    /// Ak médium nie je v poriadku, vráti chybu s kódom 3 a celým výsledkom.
    pub fn skontroluj_jadro(
        cislo: u32,
        uplne: bool,
        dovol_virtualny: bool,
        potvrd: &mut dyn FnMut(&InfoDisku) -> bool,
        priebeh: &mut dyn FnMut(Faza, u64, u64),
        zrus: &AtomicBool,
    ) -> Vysledok<String> {
        let mut z = otvor_s_potvrdenim(cislo, dovol_virtualny, potvrd)?;
        let v = crate::kontrola::skontroluj(&mut z, uplne, priebeh, zrus)?;
        let f = crate::formatuj::Formatovanie::default();
        let s = if v.falosna() {
            let mut o = crate::kontrola::Obmedzeny { c: &mut z, velkost: v.skutocna };
            crate::formatuj::formatuj(&mut o, &f, priebeh, zrus)
        } else {
            crate::formatuj::formatuj(&mut z, &f, priebeh, zrus)
        };
        z.ohlas_nove_oddiely();
        let text = format!(
            "{}\n{}",
            v.text(),
            match s {
                Ok(s) => format!("Naformátované: {}", s.text()),
                Err(e) => format!("Formátovanie po kontrole zlyhalo: {e}"),
            }
        );
        if v.falosna() || !v.v_poriadku() {
            return Err(Chyba(3, text));
        }
        Ok(text)
    }

    /// Potvrdenie disku v príkazovom riadku (H390: aj Zápis obrazu) – chyba potvrdenia do `chyba`.
    pub fn potvrdenie_cli<'a>(
        a: &'a Argumenty,
        chyba: &'a mut Option<Chyba>,
    ) -> impl FnMut(&InfoDisku) -> bool + 'a {
        move |d: &InfoDisku| match potvrd(d, a) {
            Ok(()) => true,
            Err(e) => {
                *chyba = Some(e);
                false
            }
        }
    }

    /// Príkaz `formatuj`.
    pub fn formatuj(cislo: u32, f: &crate::formatuj::Formatovanie, a: &Argumenty) -> Vysledok<()> {
        let mut chyba = None;
        let vysledok = formatuj_jadro(
            cislo,
            f,
            a.dovol_virtualny,
            &mut potvrdenie_cli(a, &mut chyba),
            &mut priebeh_cli(),
            &AtomicBool::new(false),
        );
        if let Some(e) = chyba {
            return Err(e);
        }
        println!("✅ naformátované: {}", vysledok?);
        Ok(())
    }

    /// Spoločné jadro napálenia pre príkazy aj okno: kontrolný súčet, rozbor, potom zápis bit po bite
    /// (hybridné ISO, obrazy diskov) alebo rozbalenie súborov (ISO Windows a iné) – vždy s overením.
    #[allow(clippy::too_many_arguments)]
    pub fn napal_jadro(
        cesta: &str,
        cislo: u32,
        schema: crate::oddiely::Schema,
        sucet: Option<&str>,
        dovol_virtualny: bool,
        potvrd: &mut dyn FnMut(&InfoDisku) -> bool,
        priebeh: &mut dyn FnMut(Faza, u64, u64),
        zrus: &AtomicBool,
    ) -> Vysledok<String> {
        if let Some(o) = sucet {
            let s = sha256_suboru(cesta, &mut |h, n| priebeh(Faza::Sucet, h, n))?;
            if s != o {
                return Err(Chyba(
                    1,
                    format!(
                        "SÚČET NESEDÍ: súbor je poškodený alebo iný (SHA-256 {s}) – stiahnite ho znova; nič sa nezapísalo"
                    ),
                ));
            }
        }
        priebeh(Faza::Rozbalenie, 0, 1);
        let (obraz, docasny) =
            zip::priprav_obraz(std::path::Path::new(cesta)).map_err(|e| Chyba(1, format!("{cesta}: {e}")))?;
        let _upratanie = Upratanie(docasny.then(|| obraz.clone()));
        let r = crate::iso::rozober(&mut File::open(&obraz)?)?;
        match r.druh() {
            crate::iso::Druh::ObrazDisku | crate::iso::Druh::HybridneIso => {
                let cesta_obrazu = obraz.display().to_string();
                let u = Uloha {
                    obraz: &cesta_obrazu,
                    disk: cislo,
                    nastavenie: &Nastavenie::default(),
                    dovol_virtualny,
                    zapisovat: true,
                    zachovat: crate::zachovaj::Zachovat::Ano,
                    prvy_sektorov: None,
                };
                let h = vykonaj(&u, potvrd, priebeh, zrus)?;
                Ok(format!("napálené bit po bite a overené – odtlačok BLAKE3 {h}"))
            }
            crate::iso::Druh::Nezname => Err(Chyba(1, format!("{cesta}: nie je to obraz disku ani ISO"))),
            _ => {
                let mut z = otvor_s_potvrdenim(cislo, dovol_virtualny, potvrd)?;
                let n = crate::rozbal::napal_subory(
                    &mut z,
                    &mut File::open(&obraz)?,
                    &r,
                    schema,
                    crate::formatuj::System::Ntfs,
                    priebeh,
                    zrus,
                );
                z.ohlas_nove_oddiely();
                Ok(n.map_err(|e| Chyba(1, e))?.text())
            }
        }
    }

    /// Príkaz `napal`.
    pub fn napal(
        cesta: &str,
        cislo: u32,
        sucet: &Option<String>,
        schema: crate::oddiely::Schema,
        a: &Argumenty,
    ) -> Vysledok<()> {
        let (obraz, docasny) =
            zip::priprav_obraz(std::path::Path::new(cesta)).map_err(|e| Chyba(1, format!("{cesta}: {e}")))?;
        let r = crate::iso::rozober(&mut File::open(&obraz)?)?;
        if docasny {
            let _ = std::fs::remove_file(&obraz);
        }
        println!("{}", r.suhrn());
        let mut chyba_potvrdenia = None;
        let vysledok = napal_jadro(
            cesta,
            cislo,
            schema,
            sucet.as_deref(),
            a.dovol_virtualny,
            &mut potvrdenie_cli(a, &mut chyba_potvrdenia),
            &mut priebeh_cli(),
            &AtomicBool::new(false),
        );
        if let Some(e) = chyba_potvrdenia {
            return Err(e);
        }
        println!("✅ {}", vysledok?);
        Ok(())
    }

    /// Príkaz `skontroluj`.
    pub fn skontroluj(cislo: u32, uplne: bool, a: &Argumenty) -> Vysledok<()> {
        let mut chyba = None;
        let vysledok = skontroluj_jadro(
            cislo,
            uplne,
            a.dovol_virtualny,
            &mut potvrdenie_cli(a, &mut chyba),
            &mut priebeh_cli(),
            &AtomicBool::new(false),
        );
        if let Some(e) = chyba {
            return Err(e);
        }
        match vysledok {
            Ok(t) => {
                println!("{t}");
                Ok(())
            }
            Err(Chyba(3, t)) => {
                println!("{t}");
                Err(Chyba(3, "médium nie je v poriadku – pozri výsledok vyššie".into()))
            }
            Err(e) => Err(e),
        }
    }
}

#[cfg(not(windows))]
mod platforma {
    use super::*;

    fn zatial() -> Chyba {
        Chyba(
            1,
            "zápis na disky je zatiaľ len pre Windows 11 (Linux a macOS pribudnú); `priprav`, `skumaj` a \
             `formatuj-obraz` fungujú všade"
                .into(),
        )
    }

    pub fn zoznam(_: bool) -> Vysledok<()> {
        Err(zatial())
    }

    pub fn zapis(_: &str, _: u32, _: &Nastavenie, _: &Argumenty, _: bool) -> Vysledok<()> {
        Err(zatial())
    }

    pub fn zapis_s(
        _: &str,
        _: u32,
        _: &Nastavenie,
        _: &Argumenty,
        _: bool,
        _: Option<String>,
        _: crate::zachovaj::VolbyZapisu,
    ) -> Vysledok<()> {
        Err(zatial())
    }

    pub fn zaloha(_: u32, _: &str, _: &Argumenty) -> Vysledok<()> {
        Err(zatial())
    }

    pub fn formatuj(_: u32, _: &crate::formatuj::Formatovanie, _: &Argumenty) -> Vysledok<()> {
        Err(zatial())
    }

    pub fn napal(
        _: &str,
        _: u32,
        _: &Option<String>,
        _: crate::oddiely::Schema,
        _: &Argumenty,
    ) -> Vysledok<()> {
        Err(zatial())
    }

    pub fn skontroluj(_: u32, _: bool, _: &Argumenty) -> Vysledok<()> {
        Err(zatial())
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::io::Cursor;

    /// H69: príkaz `krabicka nacitaj` – adresa mimo domácej siete sa odmietne bez spojenia.
    #[test]
    fn h69_krabicka_nacitaj_len_domaca_siet() {
        let e = krabicka_nacitaj("8.8.8.8", "123456").err().map(|c| c.1).unwrap_or_default();
        assert!(e.contains("domácej siete"), "{e}");
    }

    /// H97: pomoc po anglicky má tie isté príkazy ako slovenská (príkazy sa neprekladajú).
    #[test]
    fn h97_pomoc_po_anglicky_ma_vsetky_prikazy() {
        assert_eq!(pomoc(texty::Jazyk::Sk), POMOC);
        assert_eq!(pomoc(texty::Jazyk::Cs), POMOC);
        assert_eq!(pomoc(texty::Jazyk::En), POMOC_EN);
        let prikazy = |t: &str| -> Vec<String> {
            t.lines()
                .filter_map(|r| r.trim().strip_prefix("sadic "))
                .map(|r| r.split("  ").next().unwrap_or(""))
                .map(|r| {
                    r.split_whitespace()
                        .take_while(|s| !s.starts_with(['<', '[']))
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .collect()
        };
        assert_eq!(prikazy(POMOC), prikazy(POMOC_EN));
        assert!(prikazy(POMOC).len() >= 18);
        for volba in [
            "meno=",
            "wifi=",
            "wifi_heslo=",
            "jazyk=",
            "rola=zberac",
            "menovka=",
            "klaster=",
            "sucet=",
            "--potvrdzujem",
        ] {
            assert!(POMOC.contains(volba) && POMOC_EN.contains(volba), "{volba}");
        }
    }

    /// A19: obraz karty z CI (prvý oddiel 1 GiB od 4 MiB, klaster 4 KiB) – CI ho skráti za posledný použitý
    /// klaster; Zapisovač zapíše presne súbor a odmietne neúplný obraz (chyba 1) aj malú kartu (chyba 2).
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn a19_skratenie_obrazu_a_poistky_zapisu() {
        // obraz ako po mkfs.vfat a sfdisk: oddiel 1 GiB, v súbore aj kus voľnej časti (nuly)
        let mut o = obraz::skusobny_obraz_skrateny(8192, 2_097_152, 8);
        o.resize(40 << 20, 0);
        let cesta = std::env::temp_dir().join(format!("sadic-a19-{}.img", std::process::id()));
        let c = cesta.to_str().unwrap();
        std::fs::write(&cesta, &o).unwrap();
        skrat_obraz(c).map_err(|e| e.1).unwrap();
        let kratky = std::fs::read(&cesta).unwrap();
        assert_eq!(kratky.len(), 8 << 20, "použitá časť (~6 MiB) zaokrúhlená na 4 MiB");
        assert_eq!(kratky[..], o[..8 << 20], "skrátenie nemení ani bajt");
        skrat_obraz(c).map_err(|e| e.1).unwrap();
        assert_eq!(std::fs::metadata(&cesta).unwrap().len(), 8 << 20, "druhé skrátenie nič nemení");
        // poistky zápisu
        let dlzka = kratky.len() as u64;
        let r = over_rozmery(&mut Cursor::new(&kratky), dlzka, 64_000_000_000).map_err(|e| e.1).unwrap();
        assert_eq!(r.koniec_oddielov, 1028 << 20);
        let mala = over_rozmery(&mut Cursor::new(&kratky), dlzka, 1 << 30).err().map(|e| (e.0, e.1));
        assert!(mala.as_ref().is_some_and(|(k, t)| *k == 2 && t.contains("väčšiu kartu")), "{mala:?}");
        let k = r.koniec_udajov as usize - 512;
        let neuplny =
            over_rozmery(&mut Cursor::new(&kratky[..k]), k as u64, 64_000_000_000).err().map(|e| e.0);
        assert_eq!(neuplny, Some(1), "súbor bez posledného použitého sektora");
        let bez_fat = over_rozmery(&mut Cursor::new(&kratky[..5 << 20]), 5 << 20, 64_000_000_000);
        assert_eq!(bez_fat.err().map(|e| e.0), Some(1), "súbor bez celej tabuľky FAT");
        // starý obraz (oddiel po koniec súboru) prejde ako doteraz
        let stary = obraz::skusobny_obraz(64);
        assert!(over_rozmery(&mut Cursor::new(&stary), 64 << 20, 64 << 20).is_ok());
        // iný obraz ako ORCHIDEA OS sa neskracuje
        std::fs::write(&cesta, vec![0u8; 1 << 20]).unwrap();
        assert!(skrat_obraz(c).is_err());
        assert_eq!(std::fs::metadata(&cesta).unwrap().len(), 1 << 20);
        let _ = std::fs::remove_file(&cesta);
    }
}
