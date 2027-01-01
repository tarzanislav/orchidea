//! **H97 – lokalizácia ORCHIDEA Zapisovača**: jazyk okna (čeština, slovenčina, angličtina) a katalóg textov.
//!
//! - **Jazyk** je [`Jazyk`] z balíka `orchidea-lokalizacia` (R9). Pri prvom spustení sa zistí z jazyka Windows
//!   ([`z_langid`]: čeština, slovenčina, inak angličtina – rovnako ako H69 pre kartu Setup); na Linuxe z premenných
//!   `LC_ALL`, `LC_MESSAGES`, `LANG` (pomoc príkazového riadka). Voľbu v okne si Zapisovač zapamätá v súbore
//!   [`SUBOR_VOLBY`] v priečinku nastavení ORCHIDEA (`%APPDATA%\ORCHIDEA`, tam kde už je `zapisane.txt`) –
//!   riadok `jazyk=cs|sk|en`; ostatné riadky súboru ostanú.
//! - **Katalóg** má tvar ako `tv/src/texty.rs` (R9): kľúč, čeština, slovenčina, angličtina; [`text`] a s parametrami
//!   [`text_s`] (`{meno}` sa nahradí hodnotou). Okno nepíše texty napevno, len kľúče; skúška overí, že každý kľúč
//!   z `okno.rs` je v katalógu a každý text má všetky tri jazyky s rovnakými parametrami.
//! - Texty jadra (chyby, ktoré okno len zobrazí) sú po slovensky; tie, ktoré sú v katalógu pod `jadro.*`, preloží
//!   [`preloz`] (presná zhoda so slovenským textom), ostatné ostanú po slovensky.
//!
//! Názvy ORCHIDEA a Zapisovač sa neprekladajú; v angličtine „ORCHIDEA Writer“ (tak ho už volala karta Setup H69).

#![allow(unsafe_code)]

pub use orchidea_lokalizacia::Jazyk;
use std::path::{Path, PathBuf};

/// Súbor s voľbami Zapisovača v priečinku nastavení ORCHIDEA.
pub const SUBOR_VOLBY: &str = "zapisovac.txt";

/// Jazyk z kódu jazyka Windows (primárny jazyk LANGID, dolných 10 bitov): 0x05 čeština, 0x1B slovenčina, inak
/// angličtina (aj 0x09 angličtina a každý iný jazyk – napr. nemčina, poľština, maďarčina).
pub fn z_langid(langid: u16) -> Jazyk {
    match langid & 0x3FF {
        0x05 => Jazyk::Cs,
        0x1B => Jazyk::Sk,
        _ => Jazyk::En,
    }
}

/// Jazyk z premennej prostredia v tvare POSIX (`sk_SK.UTF-8`, `cs_CZ`, `en_GB.UTF-8`, `C`); iný = angličtina.
#[cfg_attr(windows, allow(dead_code))]
pub fn z_locale(hodnota: &str) -> Jazyk {
    let bez_kodovania = hodnota.split(['.', '@']).next().unwrap_or("");
    Jazyk::z_kodu(bez_kodovania).unwrap_or(Jazyk::En)
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
}

/// Jazyk systému: Windows – jazyk zobrazenia používateľa; inde `LC_ALL`, `LC_MESSAGES`, `LANG` (prvá neprázdna).
pub fn jazyk_systemu() -> Jazyk {
    #[cfg(windows)]
    {
        // SAFETY: funkcia bez parametrov, len vráti číslo jazyka.
        z_langid(unsafe { GetUserDefaultUILanguage() })
    }
    #[cfg(not(windows))]
    {
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .filter_map(|p| std::env::var(p).ok())
            .find(|v| !v.trim().is_empty())
            .map_or(Jazyk::En, |v| z_locale(&v))
    }
}

/// Cesta k súboru volieb (`%APPDATA%\ORCHIDEA\zapisovac.txt`; skúšky ju presmerujú cez `ORCHIDEA_NASTAVENIE`).
pub fn cesta_volby() -> Option<PathBuf> {
    sklenik_korene::zber::priecinok_nastavenia().map(|p| p.join(SUBOR_VOLBY))
}

/// Jazyk z textu súboru volieb (riadok `jazyk=…`; neznámy kód = žiadny).
pub fn jazyk_z_volieb(t: &str) -> Option<Jazyk> {
    t.lines()
        .filter_map(|r| r.trim().split_once('='))
        .find(|(k, _)| k.trim() == "jazyk")
        .and_then(|(_, v)| Jazyk::z_kodu(v))
}

/// Text súboru volieb s jazykom `j`: riadok `jazyk=` sa nahradí (alebo pridá), ostatné riadky ostanú.
pub fn volby_s_jazykom(povodny: &str, j: Jazyk) -> String {
    let mut riadky: Vec<String> = povodny
        .lines()
        .filter(|r| r.trim().split_once('=').is_none_or(|(k, _)| k.trim() != "jazyk"))
        .filter(|r| !r.trim().is_empty())
        .map(String::from)
        .collect();
    riadky.push(format!("jazyk={}", j.kod()));
    riadky.join("\r\n") + "\r\n"
}

/// Uložená voľba jazyka v súbore `cesta` (žiadny súbor alebo neznámy kód = žiadna).
pub fn nacitaj_jazyk(cesta: &Path) -> Option<Jazyk> {
    jazyk_z_volieb(&std::fs::read_to_string(cesta).ok()?)
}

/// Uloží voľbu jazyka do súboru `cesta` (vytvorí priečinok; ostatné voľby v súbore ostanú).
pub fn uloz_jazyk(cesta: &Path, j: Jazyk) -> std::io::Result<()> {
    if let Some(d) = cesta.parent() {
        std::fs::create_dir_all(d)?;
    }
    let povodny = std::fs::read_to_string(cesta).unwrap_or_default();
    std::fs::write(cesta, volby_s_jazykom(&povodny, j))
}

/// Jazyk okna: uložená voľba, inak jazyk systému.
pub fn jazyk_okna() -> Jazyk {
    cesta_volby().and_then(|c| nacitaj_jazyk(&c)).unwrap_or_else(jazyk_systemu)
}

/// Text v jazyku z trojice (čeština, slovenčina, angličtina) – tvar textov karty Setup (H69).
pub trait Trojica {
    fn t(self, t: [&'static str; 3]) -> &'static str;
}

impl Trojica for Jazyk {
    fn t(self, t: [&'static str; 3]) -> &'static str {
        match self {
            Jazyk::Cs => t[0],
            Jazyk::Sk => t[1],
            Jazyk::En => t[2],
        }
    }
}

/// Katalóg: kľúč, čeština, slovenčina, angličtina.
const KATALOG: &[(&str, &str, &str, &str)] = &[
    // --- názov a hlavička ---
    ("okno.nazov", "ORCHIDEA Zapisovač", "ORCHIDEA Zapisovač", "ORCHIDEA Writer"),
    ("okno.heslo", "Chladný systém", "Chladný systém", "Runs cool"),
    (
        "okno.podtitul",
        "Karta ORCHIDEA OS – Raspberry Pi, Odroid, TV krabičky",
        "Karta ORCHIDEA OS – Raspberry Pi, Odroid, TV krabičky",
        "ORCHIDEA OS card – Raspberry Pi, Odroid, TV boxes",
    ),
    (
        "okno.podtitul_rozsirene",
        "Rozšířené: volby zápisu, ISO, formátování a kontrola karet",
        "Rozšírené: voľby zápisu, ISO, formátovanie a kontrola kariet",
        "Advanced: write options, ISO, formatting and card check",
    ),
    (
        "okno.podtitul_setup",
        "Nastavení krabičky – na kartu nebo přes domácí síť",
        "Nastavenie krabičky – na kartu alebo cez domácu sieť",
        "Box setup – on the card or over the home network",
    ),
    (
        "okno.titulok",
        "ORCHIDEA Zapisovač – karta ORCHIDEA OS",
        "ORCHIDEA Zapisovač – karta ORCHIDEA OS",
        "ORCHIDEA Writer – ORCHIDEA OS card",
    ),
    (
        "okno.titulok_rozsirene",
        "ORCHIDEA Zapisovač – rozšířené: ISO, formátování, kontrola",
        "ORCHIDEA Zapisovač – rozšírené: ISO, formátovanie, kontrola",
        "ORCHIDEA Writer – advanced: ISO, formatting, check",
    ),
    (
        "okno.titulok_setup",
        "ORCHIDEA Zapisovač – nastavení krabičky (Setup)",
        "ORCHIDEA Zapisovač – nastavenie krabičky (Setup)",
        "ORCHIDEA Writer – box setup",
    ),
    (
        "okno.nevytvorene",
        "okno se nepodařilo vytvořit",
        "okno sa nepodarilo vytvoriť",
        "the window could not be created",
    ),
    // --- záložky ---
    ("okno.zalozka.zapis", "Zápis karty", "Zápis karty", "Write card"),
    (
        "okno.zalozka.setup",
        "Nastavení krabičky (Setup)",
        "Nastavenie krabičky (Setup)",
        "Box settings (Setup)",
    ),
    // --- jednoduchý režim ---
    ("okno.krok.obraz", "1   Obraz", "1   Obraz", "1   Image"),
    ("okno.krok.karta", "2   Karta", "2   Karta", "2   Card"),
    (
        "okno.krok.nastavenie",
        "3   Nastavení zařízení (nepovinné)",
        "3   Nastavenie zariadenia (nepovinné)",
        "3   Device settings (optional)",
    ),
    ("okno.meno", "Jméno", "Meno", "Name"),
    // H370: sieť a heslo Wi-Fi v jednom riadku (miesto pre IPTV)
    ("okno.wifi", "Wi-Fi a heslo", "Wi-Fi a heslo", "Wi-Fi, password"),
    ("okno.heslo_wifi", "Heslo Wi-Fi", "Heslo Wi-Fi", "Wi-Fi password"),
    ("okno.jazyk", "Jazyk", "Jazyk", "Language"),
    // H339: kľúč u používateľa – adresa servera S3 a obec pre počasie (nepovinné)
    ("okno.s3", "Server S3", "Server S3", "S3 server"),
    ("okno.obec", "Obec – počasí", "Obec – počasie", "Town – weather"),
    // H370: IPTV na hlavnej záložke (to isté nastavenie ako na karte Setup) a nápoveda pod obcou
    ("okno.iptv", "IPTV – server", "IPTV – server", "IPTV server"),
    ("okno.iptv_prihlasenie", "Jméno a heslo", "Meno a heslo", "User, password"),
    (
        "okno.napoveda.iptv_adresa",
        "adresa serveru Xtream nebo seznamu M3U (nepovinné)",
        "adresa servera Xtream alebo zoznamu M3U (nepovinné)",
        "Xtream server or M3U list address (optional)",
    ),
    ("okno.napoveda.iptv_meno", "uživatel (jen Xtream)", "používateľ (len Xtream)", "user (Xtream only)"),
    ("okno.napoveda.iptv_heslo", "heslo (jen Xtream)", "heslo (len Xtream)", "password (Xtream only)"),
    (
        "okno.obec_nevyplnena",
        "nevyplněno – krabička se zeptá při prvním startu",
        "nevyplnené – krabička sa opýta pri prvom štarte",
        "left empty – the box asks at first start",
    ),
    (
        "okno.napoveda.s3",
        "adresa serveru S3, např. https://server:8096 (nepovinné)",
        "adresa servera S3, napr. https://server:8096 (nepovinné)",
        "S3 server address, e.g. https://server:8096 (optional)",
    ),
    (
        "okno.napoveda.obec",
        "hledat obec: napište část jména (nepovinné)",
        "hľadať obec: napíšte časť mena (nepovinné)",
        "find town: type part of the name (optional)",
    ),
    ("okno.kluc.s3", "adresa serveru S3", "adresa servera S3", "S3 server address"),
    ("okno.kluc.obec", "obec pro počasí", "obec pre počasie", "town for the weather"),
    (
        "okno.potvrd.obec",
        "Obec pro počasí: {obec} – po zápisu do souboru POLOHA.TXT",
        "Obec pre počasie: {obec} – po zápise do súboru POLOHA.TXT",
        "Town for the weather: {obec} – after writing, into the file POLOHA.TXT",
    ),
    (
        "okno.chyba.obec",
        "Obec pro počasí: {chyba}.",
        "Obec pre počasie: {chyba}.",
        "Town for the weather: {chyba}.",
    ),
    ("okno.vybrat", "Vybrat…", "Vybrať…", "Choose…"),
    ("okno.obnovit", "Obnovit", "Obnoviť", "Refresh"),
    (
        "okno.napoveda.meno",
        "např. dilna-1 (nepovinné)",
        "napr. dielna-1 (nepovinné)",
        "e.g. workshop-1 (optional)",
    ),
    ("okno.napoveda.wifi", "název sítě (nepovinné)", "názov siete (nepovinné)", "network name (optional)"),
    (
        "okno.napoveda.heslo",
        "heslo sítě – na kartu se neuloží",
        "heslo siete – na kartu sa neuloží",
        "network password – not stored on the card",
    ),
    ("okno.zberac", "Server sběrače měření", "Server zberača meraní", "Measurement server"),
    // H263: zachovať nastavenia pri prepísaní karty; záložné rozloženie prvého oddielu 1 GiB
    ("okno.zachovat", "Zachovat nastavení karty", "Zachovať nastavenia karty", "Keep the card's settings"),
    // H357, H364: obraz pre používateľa – krabička sa pri prvom štarte opýta na hlásenia chýb (súhlas sa dáva na
    // krabičke, nie tu); H389: v okne „Pre používateľa“, predvolene zaškrtnuté (krabička sa raz opýta, H364)
    (
        "okno.hlasenia_von",
        "Při prvním startu se zeptat na hlášení chyb",
        "Pri prvom štarte sa opýtať na hlásenia chýb",
        "Ask about error reports at first start",
    ),
    (
        "okno.pribalit",
        "Přibalit údaje z PC (seznamy, země, spořiče, pozadí filmů) – soukromý obraz",
        "Pribaliť údaje z PC (zoznamy, krajiny, šetriče, pozadia filmov) – súkromný obraz",
        "Include data from this PC (lists, countries, screensavers, movie backdrops) – private image",
    ),
    ("okno.prvy_1gib", "1. oddíl jen 1 GiB", "1. oddiel len 1 GiB", "1st partition 1 GiB only"),
    ("okno.zapisat", "Zapsat", "Zapísať", "Write"),
    ("okno.hybrid", "Připravit hybrid", "Pripraviť hybrid", "Prepare hybrid"),
    (
        "okno.pata",
        "Nabízejí se jen SD karty a USB disky – nikdy systémový disk počítače.",
        "Ponúkajú sa len SD karty a USB disky – disk so systémom počítača nikdy.",
        "Only SD cards and USB drives are offered – never the system disk.",
    ),
    ("okno.rozsirene", "Rozšířené…", "Rozšírené…", "Advanced…"),
    ("okno.jednoduche", "◂ Jednoduché", "◂ Jednoduché", "◂ Simple"),
    ("okno.zrusit", "Zrušit", "Zrušiť", "Cancel"),
    (
        "okno.ziadny_obraz",
        "(žádný obraz – stiskněte Vybrat…)",
        "(žiadny obraz – stlačte Vybrať…)",
        "(no image – press Choose…)",
    ),
    // --- rozšírený režim ---
    ("okno.krok.uloha", "1   Úloha", "1   Úloha", "1   Task"),
    (
        "okno.krok.obraz_iso",
        "2   Obraz (ISO, .img, .zip)",
        "2   Obraz (ISO, .img, .zip)",
        "2   Image (ISO, .img, .zip)",
    ),
    ("okno.krok.co_sa_stane", "2   Co se stane", "2   Čo sa stane", "2   What will happen"),
    ("okno.krok.disk", "3   Disk", "3   Disk", "3   Drive"),
    ("okno.krok.moznosti", "4   Možnosti", "4   Možnosti", "4   Options"),
    // H389: meno, Wi-Fi, server zberača, zachovanie, 1 GiB, hybrid a zostavenie obrazov – z hlavnej záložky sem
    (
        "okno.uloha.zapis",
        "Zapsat obraz ORCHIDEA OS – další volby (jméno, Wi-Fi, server sběrače, hybrid, obrazy)",
        "Zapísať obraz ORCHIDEA OS – ďalšie voľby (meno, Wi-Fi, server zberača, hybrid, obrazy)",
        "Write an ORCHIDEA OS image – more options (name, Wi-Fi, measurement server, hybrid, images)",
    ),
    ("okno.krok.obraz_zapis", "2   Obraz ORCHIDEA OS", "2   Obraz ORCHIDEA OS", "2   ORCHIDEA OS image"),
    ("okno.krok.karta_3", "3   Karta", "3   Karta", "3   Card"),
    (
        "okno.uloha.napal",
        "Vypálit ISO nebo obraz disku (Linux, Windows, jiné systémy)",
        "Napáliť ISO alebo obraz disku (Linux, Windows, iné systémy)",
        "Burn an ISO or disk image (Linux, Windows, other systems)",
    ),
    (
        "okno.uloha.format",
        "Naformátovat kartu nebo USB disk (čisté formátování)",
        "Formátovať kartu alebo USB disk (čisté formátovanie)",
        "Format a card or USB drive (clean format)",
    ),
    (
        "okno.uloha.kontrola",
        "Zkontrolovat kartu (falešná kapacita, chyby, rychlost)",
        "Skontrolovať kartu (falošná kapacita, chyby, rýchlosť)",
        "Check a card (fake capacity, errors, speed)",
    ),
    ("okno.tlacidlo.napal", "Vypálit", "Napáliť", "Burn"),
    ("okno.tlacidlo.format", "Formátovat", "Formátovať", "Format"),
    ("okno.tlacidlo.kontrola", "Zkontrolovat", "Skontrolovať", "Check"),
    ("okno.tabulka", "Tabulka", "Tabuľka", "Partitions"),
    ("okno.system", "Systém", "Systém", "File system"),
    ("okno.menovka", "Jmenovka", "Menovka", "Label"),
    ("okno.schema.mbr", "MBR (BIOS i UEFI)", "MBR (BIOS aj UEFI)", "MBR (BIOS and UEFI)"),
    ("okno.schema.gpt", "GPT (UEFI)", "GPT (UEFI)", "GPT (UEFI)"),
    ("okno.napoveda.menovka", "např. FOTKY (nepovinné)", "napr. FOTKY (nepovinné)", "e.g. PHOTOS (optional)"),
    (
        "okno.napoveda.sucet",
        "kontrolní součet ze stránky distribuce (nepovinné)",
        "kontrolný súčet zo stránky distribúcie (nepovinné)",
        "checksum from the distribution's website (optional)",
    ),
    ("okno.uplne_vymazanie", "Úplné vymazání (pomalé)", "Úplné vymazanie (pomalé)", "Full erase (slow)"),
    (
        "okno.uplna_kontrola",
        "Úplná kontrola celého povrchu (dlouho – celý disk se zapíše a přečte)",
        "Úplná kontrola celého povrchu (dlho – celý disk sa zapíše a prečíta)",
        "Full surface check (slow – the whole drive is written and read)",
    ),
    (
        "okno.popis.format",
        "Smaže vše včetně starých tabulek oddílů a stop po ISO a vytvoří jeden oddíl zarovnaný podle paměti flash \
         (jako SD Formatter). Automaticky: do 32 GB FAT32, větší exFAT.",
        "Vymaže všetko vrátane starých tabuliek a stôp po ISO a vytvorí jeden oddiel zarovnaný podľa pamäte flash \
         (ako SD Formatter). Automaticky: do 32 GB FAT32, väčšie exFAT.",
        "Erases everything, including old partition tables and ISO leftovers, and creates one partition aligned to \
         the flash memory (like SD Formatter). Automatic: FAT32 up to 32 GB, exFAT for larger.",
    ),
    (
        "okno.popis.kontrola",
        "Zapíše jedinečné bloky po celé kapacitě a přečte je zpět – odhalí falešnou kapacitu a vadná místa a změří \
         zápis a čtení. Potom disk naformátuje (falešný jen na skutečnou kapacitu).",
        "Zapíše jedinečné bloky po celej kapacite a prečíta ich späť – odhalí falošnú kapacitu a chybné miesta a \
         zmeria zápis a čítanie. Potom disk naformátuje (falošný len na skutočnú kapacitu).",
        "Writes unique blocks across the whole capacity and reads them back – reveals fake capacity and bad spots \
         and measures write and read speed. Then formats the drive (a fake one only to its real capacity).",
    ),
    (
        "okno.rozbor.zip",
        "Obraz v souboru ZIP – před zápisem se rozbalí a rozebere.",
        "Obraz v súbore ZIP – pred zápisom sa rozbalí a rozoberie.",
        "Image inside a ZIP file – it is unpacked and analysed before writing.",
    ),
    (
        "okno.rozbor.uvod",
        "Linux (Ubuntu, Debian, Fedora …) i Windows. Hybridní ISO se zapíše bit po bitu, ostatní se rozbalí na \
         FAT32 a startují přes UEFI. Soubor můžete přetáhnout myší.",
        "Linux (Ubuntu, Debian, Fedora …) aj Windows. Hybridné ISO sa zapíše bit po bite, ostatné sa rozbalia na \
         FAT32 a štartujú cez UEFI. Súbor môžete pretiahnuť myšou.",
        "Linux (Ubuntu, Debian, Fedora …) and Windows. A hybrid ISO is written bit by bit, others are unpacked to \
         FAT32 and boot via UEFI. You can also drag the file here with the mouse.",
    ),
    ("okno.rozbor.start", "start {start}", "štart {start}", "boot {start}"),
    (
        "okno.rozbor.nad_4gb",
        "soubory nad 4 GB půjdou na druhý oddíl exFAT",
        "súbory nad 4 GB pôjdu na druhý oddiel exFAT",
        "files over 4 GB go to a second exFAT partition",
    ),
    (
        "okno.rozbor.bez_uefi",
        "⚠ ISO nemá start přes UEFI – z USB se nespustí.",
        "⚠ ISO nemá štart cez UEFI – z USB sa nespustí.",
        "⚠ The ISO has no UEFI boot – it will not start from USB.",
    ),
    // druh obrazu a spôsob zápisu (iso::Druh – v okne preložené, príkazový riadok po slovensky)
    ("okno.druh.obraz_disku", "obraz disku", "obraz disku", "disk image"),
    ("okno.druh.hybridne_iso", "hybridní ISO", "hybridné ISO", "hybrid ISO"),
    ("okno.druh.windows_iso", "instalační ISO Windows", "inštalačné ISO Windows", "Windows installation ISO"),
    (
        "okno.druh.iso_na_rozbalenie",
        "ISO bez tabulky oddílů",
        "ISO bez tabuľky oddielov",
        "ISO without a partition table",
    ),
    ("okno.druh.nezname", "neznámý obsah", "neznámy obsah", "unknown content"),
    (
        "okno.odporucanie.obraz_disku",
        "zapíše se bit po bitu a ověří",
        "zapíše sa bit po bite a overí",
        "written bit by bit and verified",
    ),
    (
        "okno.odporucanie.hybridne_iso",
        "zapíše se bit po bitu (jako dd) a ověří – startuje z USB i z karty",
        "zapíše sa bit po bite (ako dd) a overí – štartuje z USB aj karty",
        "written bit by bit (like dd) and verified – boots from USB and from a card",
    ),
    (
        "okno.odporucanie.windows_iso",
        "soubory se rozbalí na FAT32 (start přes UEFI)",
        "súbory sa rozbalia na FAT32 (štart cez UEFI)",
        "files are unpacked to FAT32 (UEFI boot)",
    ),
    (
        "okno.odporucanie.iso_na_rozbalenie",
        "soubory se rozbalí na FAT32 (start přes UEFI, pokud ho ISO má)",
        "súbory sa rozbalia na FAT32 (štart cez UEFI, ak ho ISO má)",
        "files are unpacked to FAT32 (UEFI boot, if the ISO has it)",
    ),
    (
        "okno.odporucanie.nezname",
        "není to obraz disku ani ISO",
        "nie je to obraz disku ani ISO",
        "this is neither a disk image nor an ISO",
    ),
    // zbernica disku v zozname
    ("okno.zbernica.sd", "SD karta", "SD karta", "SD card"),
    ("okno.zbernica.virtualna", "virtuální disk", "virtuálny disk", "virtual disk"),
    ("okno.zbernica.nvme", "NVMe (vnitřní)", "NVMe (vnútorný)", "NVMe (internal)"),
    ("okno.zbernica.sata", "SATA (vnitřní)", "SATA (vnútorný)", "SATA (internal)"),
    ("okno.zbernica.ina", "jiná sběrnice ({kod})", "iná zbernica ({kod})", "other bus ({kod})"),
    // súborové systémy v ponuke formátovania (len slová, ktoré sa prekladajú)
    ("okno.fs.automaticky", "Automaticky", "Automaticky", "Automatic"),
    (
        "okno.fs.udf",
        "UDF (Windows, macOS i Linux)",
        "UDF (Windows, macOS aj Linux)",
        "UDF (Windows, macOS and Linux)",
    ),
    (
        "okno.fs.f2fs",
        "F2FS (Linux, paměti flash)",
        "F2FS (Linux, pamäte flash)",
        "F2FS (Linux, flash memory)",
    ),
    ("okno.fs.xfs", "XFS (Linux, velké disky)", "XFS (Linux, veľké disky)", "XFS (Linux, large drives)"),
    // --- stav pod tlačidlom ---
    (
        "okno.stav.vlozte_kartu",
        "Vložte SD kartu nebo USB disk – seznam se obnoví sám.",
        "Vložte SD kartu alebo USB disk – zoznam sa obnoví sám.",
        "Insert an SD card or USB drive – the list refreshes by itself.",
    ),
    (
        "okno.stav.vyberte_iso",
        "Vyberte ISO nebo obraz disku (nebo ho sem přetáhněte myší).",
        "Vyberte ISO alebo obraz disku (alebo ho sem pretiahnite myšou).",
        "Choose an ISO or disk image (or drag it here with the mouse).",
    ),
    (
        "okno.stav.pripravene_rozsirene",
        "Připraveno. Zkontrolujte disk a možnosti.",
        "Pripravené. Skontrolujte disk a možnosti.",
        "Ready. Check the drive and the options.",
    ),
    (
        "okno.stav.vyberte_obraz",
        "Vyberte obraz ORCHIDEA OS (soubor .img nebo stažený .zip).",
        "Vyberte obraz ORCHIDEA OS (súbor .img alebo stiahnutý .zip).",
        "Choose the ORCHIDEA OS image (an .img file or the downloaded .zip).",
    ),
    (
        "okno.stav.pripravene",
        "Připraveno. Zkontrolujte kartu a stiskněte Zapsat.",
        "Pripravené. Skontrolujte kartu a stlačte Zapísať.",
        "Ready. Check the card and press Write.",
    ),
    ("okno.stav.zaciatok", "Začínám…", "Začínam…", "Starting…"),
    (
        "okno.stav.hybrid",
        "Připravuji hybrid – kopíruji soukromé doplňky na kartu…",
        "Pripravujem hybrid – kopírujem súkromné doplnky na kartu…",
        "Preparing the hybrid – copying private add-ons to the card…",
    ),
    // --- priebeh ---
    ("okno.faza.rozbalenie", "Připravuji obraz…", "Pripravujem obraz…", "Preparing the image…"),
    (
        "okno.faza.rozbalenie_zip",
        "Připravuji obraz (rozbaluji ZIP)…",
        "Pripravujem obraz (rozbaľujem ZIP)…",
        "Preparing the image (unpacking the ZIP)…",
    ),
    ("okno.faza.zapis", "Zapisuji…", "Zapisujem…", "Writing…"),
    ("okno.faza.overenie", "Ověřuji…", "Overujem…", "Verifying…"),
    ("okno.faza.sucet", "Kontrolní součet SHA-256…", "Kontrolný súčet SHA-256…", "SHA-256 checksum…"),
    ("okno.faza.mazanie", "Mažu disk…", "Mažem disk…", "Erasing the drive…"),
    ("okno.faza.formatovanie", "Formátuji…", "Formátujem…", "Formatting…"),
    ("okno.faza.skuska_zapis", "Zkušební zápis…", "Skúšobný zápis…", "Test write…"),
    ("okno.faza.skuska_citanie", "Kontrola čtením…", "Kontrola čítaním…", "Read check…"),
    (
        "okno.faza.zalohovanie",
        "Zálohuji data karty na PC…",
        "Zálohujem údaje karty na PC…",
        "Backing up the card's data to the PC…",
    ),
    (
        "okno.faza.kopirovanie",
        "Kopíruji hybridní obraz na druhý oddíl…",
        "Kopírujem hybridný obraz na druhý oddiel…",
        "Copying the hybrid image to the second partition…",
    ),
    (
        "okno.priebeh",
        "{faza} {percent} %  ·  {rychlost} MB/s  ·  zbývá {zostava}",
        "{faza} {percent} %  ·  {rychlost} MB/s  ·  zostáva {zostava}",
        "{faza} {percent} %  ·  {rychlost} MB/s  ·  {zostava} left",
    ),
    // --- chyby pred zápisom ---
    (
        "okno.chyba.najprv_obraz",
        "Nejdřív vyberte obraz ORCHIDEA OS (tlačítko Vybrat…).",
        "Najprv vyberte obraz ORCHIDEA OS (tlačidlo Vybrať…).",
        "First choose the ORCHIDEA OS image (button Choose…).",
    ),
    (
        "okno.chyba.vlozte_disk",
        "Vložte SD kartu nebo USB disk a vyberte ho v seznamu.",
        "Vložte SD kartu alebo USB disk a vyberte ho v zozname.",
        "Insert an SD card or USB drive and choose it in the list.",
    ),
    (
        "okno.chyba.najprv_iso",
        "Nejdřív vyberte ISO nebo obraz disku (tlačítko Vybrat…).",
        "Najprv vyberte ISO alebo obraz disku (tlačidlo Vybrať…).",
        "First choose an ISO or disk image (button Choose…).",
    ),
    (
        "okno.chyba.sucet",
        "Kontrolní součet SHA-256 má 64 znaků 0–9 a a–f (zkopírujte ho ze stránky distribuce).",
        "Kontrolný súčet SHA-256 má 64 znakov 0–9 a a–f (skopírujte ho zo stránky distribúcie).",
        "The SHA-256 checksum has 64 characters 0–9 and a–f (copy it from the distribution's website).",
    ),
    (
        "okno.chyba.setup",
        "Nastavení krabičky (Setup): {chyba}.",
        "Nastavenie krabičky (Setup): {chyba}.",
        "Box settings (Setup): {chyba}.",
    ),
    ("okno.chyba.nastavenie", "Nastavení: {chyba}", "Nastavenie: {chyba}", "Settings: {chyba}"),
    // --- potvrdenie pred zápisom (VAROVANIE: všetko na disku sa zmaže) ---
    (
        "okno.potvrd.zapis",
        "Na kartu „{disk}“ se zapíše ORCHIDEA OS.",
        "Na kartu „{disk}“ sa zapíše ORCHIDEA OS.",
        "ORCHIDEA OS will be written to the card “{disk}”.",
    ),
    (
        "okno.potvrd.zmaze_kartu",
        "⚠ VŠECHNO, co je teď na kartě „{disk}“, se nenávratně smaže.",
        "⚠ VŠETKO, čo je teraz na karte „{disk}“, sa nenávratne zmaže.",
        "⚠ EVERYTHING currently on the card “{disk}” will be permanently erased.",
    ),
    (
        "okno.potvrd.zmaze_disk",
        "⚠ VŠECHNO, co je teď na disku „{disk}“, se nenávratně smaže.",
        "⚠ VŠETKO, čo je teraz na disku „{disk}“, sa nenávratne zmaže.",
        "⚠ EVERYTHING currently on the drive “{disk}” will be permanently erased.",
    ),
    ("okno.potvrd.meno", "Jméno zařízení: {meno}", "Meno zariadenia: {meno}", "Device name: {meno}"),
    (
        "okno.potvrd.upravene",
        "(upraveno z „{povodne}“)",
        "(upravené z „{povodne}“)",
        "(adjusted from “{povodne}”)",
    ),
    (
        "okno.podpis.platny",
        "Podpis vydavatele: platný (verze {co})",
        "Podpis vydavateľa: platný (verzia {co})",
        "Publisher's signature: valid (version {co})",
    ),
    (
        "okno.podpis.chyba",
        "Podpis vydavatele: chybí – u obrazu upraveného na tomto PC je to v pořádku, u staženého ověřte, odkud je",
        "Podpis vydavateľa: chýba – pri obraze upravenom na tomto PC je to v poriadku, pri stiahnutom overte, odkiaľ je",
        "Publisher's signature: missing – fine for an image modified on this PC; for a downloaded one, check where it \
         comes from",
    ),
    (
        "okno.podpis.neplatny",
        "Podpis vydavatele: neplatný – obraz se nezapíše ({co})",
        "Podpis vydavateľa: neplatný – obraz sa nezapíše ({co})",
        "Publisher's signature: invalid – the image will not be written ({co})",
    ),
    (
        "jadro.podpis_neplatny",
        "podpis vydavatele: neplatný – obraz se nepoužil ({dovod})",
        "podpis vydavateľa: neplatný – obraz sa nepoužil ({dovod})",
        "publisher's signature: invalid – the image was not used ({dovod})",
    ),
    ("okno.potvrd.wifi", "Wi-Fi: {wifi}", "Wi-Fi: {wifi}", "Wi-Fi: {wifi}"),
    ("okno.potvrd.jazyk", "Jazyk zařízení: {jazyk}", "Jazyk zariadenia: {jazyk}", "Device language: {jazyk}"),
    (
        "okno.potvrd.rola",
        "Role: server sběrače měření (zařízení neměří, sbírá měření krabiček)",
        "Rola: server zberača meraní (zariadenie nemeria, zbiera merania krabičiek)",
        "Role: measurement collector server (the device does not measure, it collects the boxes' measurements)",
    ),
    (
        "okno.potvrd.setup",
        "Nastavení krabičky (Setup): {polia} – po zápisu do souboru API-TOKENY.TXT",
        "Nastavenie krabičky (Setup): {polia} – po zápise do súboru API-TOKENY.TXT",
        "Box settings (Setup): {polia} – after writing, into the file API-TOKENY.TXT",
    ),
    ("okno.potvrd.pokracovat", "Pokračovat?", "Pokračovať?", "Continue?"),
    (
        "okno.potvrd.zachovat",
        "Nastavení a data krabičky z karty (2. oddíl, SKLENIK.TXT, API-TOKENY.TXT) se zachovají: Zapisovač je \
         nejprve zálohuje na PC a po zápisu vrátí na kartu.",
        "Nastavenia a údaje krabičky z karty (2. oddiel, SKLENIK.TXT, API-TOKENY.TXT) sa zachovajú: Zapisovač ich \
         najprv zálohuje na PC a po zápise vráti na kartu.",
        "The box's settings and data on the card (2nd partition, SKLENIK.TXT, API-TOKENY.TXT) are kept: the Writer \
         first backs them up to the PC and puts them back on the card after writing.",
    ),
    (
        "okno.potvrd.nezachovat",
        "Nastavení a data krabičky z karty se NEZACHOVAJÍ.",
        "Nastavenia a údaje krabičky z karty sa NEZACHOVAJÚ.",
        "The box's settings and data on the card are NOT kept.",
    ),
    (
        "okno.potvrd.prvy_1gib",
        "Záložní rozložení: 1. oddíl 1 GiB (jako karty od 4. 12.) místo 4 GiB.",
        "Záložné rozloženie: 1. oddiel 1 GiB (ako karty od 4. 12.) namiesto 4 GiB.",
        "Fallback layout: 1st partition 1 GiB (like the cards from 4 Dec) instead of 4 GiB.",
    ),
    (
        "okno.potvrd.napal",
        "Na disk „{disk}“ se vypálí:",
        "Na disk „{disk}“ sa napáli:",
        "This will be burned to the drive “{disk}”:",
    ),
    ("okno.potvrd.obraz_v_zip", "obraz v ZIP", "obraz v ZIP", "image in a ZIP"),
    ("okno.potvrd.rozbali_sa", "rozbalí se a zapíše", "rozbalí sa a zapíše", "unpacked and written"),
    (
        "okno.potvrd.najprv_sucet",
        "(nejdřív se ověří kontrolní součet SHA-256)",
        "(najprv sa overí kontrolný súčet SHA-256)",
        "(the SHA-256 checksum is verified first)",
    ),
    (
        "okno.potvrd.format",
        "Disk „{disk}“ se naformátuje:",
        "Disk „{disk}“ sa naformátuje:",
        "The drive “{disk}” will be formatted:",
    ),
    (
        "okno.potvrd.tabulka",
        "{system}, tabulka {schema}",
        "{system}, tabuľka {schema}",
        "{system}, {schema} partition table",
    ),
    ("okno.potvrd.menovka", "jmenovka „{menovka}“", "menovka „{menovka}“", "label “{menovka}”"),
    (
        "okno.potvrd.uplne",
        "Úplné vymazání: celý disk se přepíše nulami (potrvá déle).",
        "Úplné vymazanie: celý disk sa prepíše nulami (potrvá dlhšie).",
        "Full erase: the whole drive is overwritten with zeros (takes longer).",
    ),
    (
        "okno.potvrd.kontrola",
        "Kontrola zapíše zkušební data na disk „{disk}“ a potom disk naformátuje (falešný jen na skutečnou \
         kapacitu).",
        "Kontrola zapíše skúšobné údaje na disk „{disk}“ a potom disk naformátuje (falošný len na skutočnú \
         kapacitu).",
        "The check writes test data to the drive “{disk}” and then formats it (a fake one only to its real \
         capacity).",
    ),
    (
        "okno.potvrd.uplna_kontrola",
        "Úplná kontrola zapíše a přečte celý povrch – u velkých karet i hodinu.",
        "Úplná kontrola zapíše a prečíta celý povrch – pri veľkých kartách aj hodinu.",
        "A full check writes and reads the whole surface – up to an hour for large cards.",
    ),
    // --- zrušenie a zatvorenie ---
    (
        "okno.zrusit_zapis",
        "Zrušit zápis? Karta zůstane neúplná – bude ji potřeba zapsat znovu.",
        "Zrušiť zápis? Karta zostane neúplná – bude ju treba zapísať znova.",
        "Cancel writing? The card will be left incomplete – it will have to be written again.",
    ),
    (
        "okno.zavriet_pocas_zapisu",
        "Zápis probíhá. Zavřít a zápis zrušit? Karta zůstane neúplná.",
        "Zápis prebieha. Zavrieť a zápis zrušiť? Karta zostane neúplná.",
        "Writing is in progress. Close and cancel writing? The card will be left incomplete.",
    ),
    // --- výsledok ---
    ("okno.hotovo", "Hotovo.", "Hotovo.", "Done."),
    ("okno.chyba", "chyba", "chyba", "error"),
    ("okno.neznamy_vysledok", "✗ Neznámý výsledek.", "✗ Neznámy výsledok.", "✗ Unknown result."),
    (
        "okno.hotovo.ale",
        "⚠ Karta je zapsaná a ověřená, ale {co}",
        "⚠ Karta je zapísaná a overená, ale {co}",
        "⚠ The card is written and verified, but {co}",
    ),
    (
        "okno.hotovo.hybrid",
        "✓ Hotovo – karta i hybridní obraz jsou zapsané a ověřené. ({druhy})",
        "✓ Hotovo – karta aj hybridný obraz sú zapísané a overené. ({druhy})",
        "✓ Done – the card and the hybrid image are written and verified. ({druhy})",
    ),
    (
        "okno.hotovo.karta",
        "✓ Hotovo – karta je zapsaná a ověřená. Můžete ji vyjmout a vložit do Raspberry Pi.",
        "✓ Hotovo – karta je zapísaná a overená. Môžete ju vybrať a vložiť do Raspberry Pi.",
        "✓ Done – the card is written and verified. You can remove it and put it into the Raspberry Pi.",
    ),
    (
        "okno.hotovo.sprava",
        "Hotovo – karta je zapsaná a ověřená.",
        "Hotovo – karta je zapísaná a overená.",
        "Done – the card is written and verified.",
    ),
    (
        "okno.hotovo.vybrat",
        "Můžete ji vyjmout a vložit do Raspberry Pi.",
        "Môžete ju vybrať a vložiť do Raspberry Pi.",
        "You can remove it and put it into the Raspberry Pi.",
    ),
    (
        "okno.hotovo.pockat_na_setup",
        "Nastavení ze záložky Nastavení krabičky se zapisují na kartu – kartu vyjměte, až okno ukáže „✓ Nastavení \
         jsou na kartě“.",
        "Nastavenia zo záložky Nastavenie krabičky sa zapisujú na kartu – kartu vyberte, až keď okno ukáže \
         „✓ Nastavenia sú na karte“.",
        "The settings from the Box settings tab are being written to the card – remove the card only when the \
         window shows “✓ Settings are on the card”.",
    ),
    (
        "okno.rada_umiestnenie",
        "Aby zařízení zůstalo chladné: postavte ho svisle, ne nad radiátor a aspoň 10 cm od zdrojů tepla (radiátor, \
         slunce, jiná zařízení); kovová krabička chladí lépe než plastová.",
        "Aby zariadenie zostalo chladné: postavte ho zvislo, nie nad radiátor a aspoň 10 cm od zdrojov tepla \
         (radiátor, slnko, iné zariadenia); kovová krabička chladí lepšie než plastová.",
        "To keep the device cool: stand it upright, not above a radiator, and at least 10 cm away from heat sources \
         (radiator, sun, other devices); a metal box cools better than a plastic one.",
    ),
    // --- výber súboru ---
    (
        "okno.subor.obraz",
        "Obraz ORCHIDEA OS (*.img, *.zip)",
        "Obraz ORCHIDEA OS (*.img, *.zip)",
        "ORCHIDEA OS image (*.img, *.zip)",
    ),
    (
        "okno.subor.iso",
        "ISO a obrazy disků (*.iso, *.img, *.zip)",
        "ISO a obrazy diskov (*.iso, *.img, *.zip)",
        "ISO and disk images (*.iso, *.img, *.zip)",
    ),
    ("okno.subor.vsetky", "Všechny soubory", "Všetky súbory", "All files"),
    (
        "okno.subor.nadpis_obraz",
        "Vyberte obraz ORCHIDEA OS",
        "Vyberte obraz ORCHIDEA OS",
        "Choose the ORCHIDEA OS image",
    ),
    (
        "okno.subor.nadpis_iso",
        "Vyberte ISO nebo obraz disku",
        "Vyberte ISO alebo obraz disku",
        "Choose an ISO or disk image",
    ),
    // --- karta Nastavenie krabičky (Setup, H69) – texty okna ---
    ("okno.setup.sposob", "1   Způsob", "1   Spôsob", "1   Method"),
    ("okno.setup.co_nastavit", "3   Co nastavit", "3   Čo nastaviť", "3   What to set"),
    (
        "okno.setup.sposob_karta",
        "Na kartu při zápisu – krabička si nastavení převezme při prvním startu",
        "Na kartu pri zápise – krabička si nastavenia prevezme pri prvom štarte",
        "On the card when writing – the box takes the settings over at first start",
    ),
    (
        "okno.setup.sposob_siet",
        "Přes síť do zapnuté krabičky – s kódem z televizoru",
        "Cez sieť do zapnutej krabičky – s kódom z televízora",
        "Over the network to a running box – with the code from the TV",
    ),
    ("okno.setup.hladat", "Hledat", "Hľadať", "Search"),
    ("okno.setup.nacitat_z_krabicky", "Načíst z krabičky", "Načítať z krabičky", "Load from the box"),
    ("okno.setup.ukazat_hesla", "Zobrazit hesla", "Ukázať heslá", "Show passwords"),
    // H182: nastavenia krabičky zapamätané na tomto PC (DPAPI) a obrazy so S2 / bez S2
    ("okno.setup.zapamatat", "Zapamatovat na tomto PC", "Zapamätať na tomto PC", "Remember on this PC"),
    (
        "okno.setup.zapamatane",
        "Zapamatováno na tomto PC (šifrovaně): {polia}.",
        "Zapamätané na tomto PC (šifrované): {polia}.",
        "Remembered on this PC (encrypted): {polia}.",
    ),
    (
        "okno.setup.zabudnute",
        "Zapamatovaná nastavení na tomto PC jsou smazaná.",
        "Zapamätané nastavenia na tomto PC sú zmazané.",
        "The settings remembered on this PC are deleted.",
    ),
    (
        "okno.setup.zapamatane_nacitane",
        "Načtena zapamatovaná nastavení z tohoto PC: {polia}. Při zápisu karty půjdou na kartu.",
        "Načítané zapamätané nastavenia z tohto PC: {polia}. Pri zápise karty pôjdu na kartu.",
        "Loaded the settings remembered on this PC: {polia}. They go to the card when it is written.",
    ),
    ("okno.obrazy", "Sestavit obrazy", "Zostaviť obrazy", "Build images"),
    // H340: obraz pre používateľa
    ("okno.pouzivatel", "Pro uživatele", "Pre používateľa", "For a user"),
    // H389: okno „Pre používateľa“ – otázka na hlásenia chýb a pribalenie údajov z PC (voľba S2 až po Vianociach)
    (
        "okno.volby.nadpis",
        "Pro uživatele – volby obrazu",
        "Pre používateľa – voľby obrazu",
        "For a user – image options",
    ),
    (
        "okno.volby.text",
        "Zapisovač z vybraného obrazu připraví nový soubor:\n{obraz}\n\nDo obrazu: {polia}; dlaždice na Domově: \
         {dlazdica}; jazyk krabičky: {jazyk}; obec pro počasí: {obec}. Obraz u uživatele: bez sběrače a měření, Hýfa \
         jen sleduje; spořič po 5 min, vypnutí obrazu po 2 h.\n\n⚠ V obrazu bude heslo IPTV – je to soukromý soubor: \
         nesdílejte ho veřejně, dejte ho jen tomu, pro koho je.",
        "Zapisovač z vybraného obrazu pripraví nový súbor:\n{obraz}\n\nDo obrazu: {polia}; dlaždica na Domove: \
         {dlazdica}; jazyk krabičky: {jazyk}; obec pre počasie: {obec}. Obraz u používateľa: bez zberača a meraní, Hýfa \
         len sleduje; šetrič po 5 min, vypnutie obrazu po 2 h.\n\n⚠ V obraze bude heslo IPTV – je to súkromný súbor: \
         nezdieľajte ho verejne, dajte ho len tomu, pre koho je.",
        "The Writer prepares a new file from the selected image:\n{obraz}\n\nInto the image: {polia}; tile on Home: \
         {dlazdica}; box language: {jazyk}; town for the weather: {obec}. Image for a user: no collector or \
         measurements, Hýfa only watches; screen saver after 5 min, picture off after 2 h.\n\n⚠ The image will contain \
         the IPTV password – it is a private file: do not share it publicly, give it only to the person it is for.",
    ),
    ("okno.volby.pripravit", "Připravit obraz", "Pripraviť obraz", "Prepare image"),
    (
        "okno.volby.dlazdica_s3",
        "S3 – jméno a ikona z _domov\\S3",
        "S3 – meno a ikona z _domov\\S3",
        "S3 – name and icon from _domov\\S3",
    ),
    (
        "okno.volby.dlazdica_kinovna",
        "S3 – předvolená Kinovna (ve složce měření není _domov\\S3)",
        "S3 – predvolená Kinovna (v priečinku meraní nie je _domov\\S3)",
        "S3 – default Kinovna (no _domov\\S3 in the measurement folder)",
    ),
    // H389: priečinok meraní sa hľadá sám – v okne len odkiaľ (nikdy cesta)
    (
        "okno.merania.vedla",
        "Složka měření: vedle Zapisovače",
        "Priečinok meraní: vedľa Zapisovača",
        "Measurement folder: next to the Writer",
    ),
    (
        "okno.merania.zberac",
        "Složka měření: podle sběrače",
        "Priečinok meraní: podľa zberača",
        "Measurement folder: from the collector",
    ),
    (
        "okno.merania.nie",
        "Složka měření: nenašla se",
        "Priečinok meraní: nenašiel sa",
        "Measurement folder: not found",
    ),
    // H389: po zápise kľúča pre používateľa – čo ďalej
    (
        "okno.hotovo.dalsi_kluc",
        "Hotovo. Další klíč: vyměňte klíč, Obnovit, vyberte ho a Zapsat (Pro uživatele už není potřeba).",
        "Hotovo. Ďalší kľúč: vymeňte kľúč, Obnoviť, vyberte ho a Zapísať (Pre používateľa už netreba).",
        "Done. Next key: swap the key, Refresh, select it and Write (For a user is no longer needed).",
    ),
    ("okno.pouzivatel.nic", "nic", "nič", "nothing"),
    // H370: obec v obraze pre používateľa a IPTV už zadané v obraze
    (
        "okno.pouzivatel.obec_nie",
        "žádná (krabička se zeptá při prvním startu)",
        "žiadna (krabička sa opýta pri prvom štarte)",
        "none (the box asks at first start)",
    ),
    (
        "okno.napoveda.iptv_v_obraze",
        "zadáno v obrazu – prázdné = beze změny",
        "zadané v obraze – prázdne = bez zmeny",
        "set in the image – empty = unchanged",
    ),
    // H377: heslo IPTV v obraze sa nikdy neukazuje – len viditeľné potvrdenie, že tam je
    ("okno.napoveda.iptv_heslo_v_obraze", "●●●●●● (v obrazu)", "●●●●●● (v obraze)", "●●●●●● (in the image)"),
    // H447: IPTV a S3 z predošlého obrazu u používateľa pri novom obraze z CI – heslo len potvrdenie, nikdy hodnota
    (
        "okno.napoveda.iptv_heslo_z_predosleho",
        "●●●●●● (z předchozího obrazu)",
        "●●●●●● (z predošlého obrazu)",
        "●●●●●● (from the previous image)",
    ),
    (
        "okno.predosly.prevzate",
        "IPTV, S3, obec a jazyk převzaty z předchozího obrazu: {subor}",
        "IPTV, S3, obec a jazyk prevzaté z predošlého obrazu: {subor}",
        "IPTV, S3, town and language taken from the previous image: {subor}",
    ),
    (
        "okno.pouzivatel.chybajuce",
        "⚠ CHYBÍ: {polia} – u kamaráda se krabička zeptá na adresu S3 a IPTV nebude. Doplňte je, nebo pokračujte \
         jen pokud je to záměr.\n\n",
        "⚠ CHÝBA: {polia} – u kamaráta sa krabička opýta adresu S3 a IPTV nebude. Doplňte ich, alebo pokračujte \
         len ak je to zámer.\n\n",
        "⚠ MISSING: {polia} – at your friend's the box will ask for the S3 address and there will be no IPTV. Fill \
         them in, or continue only if this is intended.\n\n",
    ),
    ("okno.pouzivatel.chyba_s3", "adresa serveru S3", "adresa servera S3", "S3 server address"),
    ("okno.pouzivatel.chyba_iptv", "IPTV", "IPTV", "IPTV"),
    (
        "okno.kluc.suhrn",
        "Na klíči je: jazyk {jazyk} · S3 {s3} · IPTV {iptv} · obec {obec} · ikona S3 {ikona}",
        "Na kľúči je: jazyk {jazyk} · S3 {s3} · IPTV {iptv} · obec {obec} · ikona S3 {ikona}",
        "On the key: language {jazyk} · S3 {s3} · IPTV {iptv} · town {obec} · S3 icon {ikona}",
    ),
    ("okno.kluc.ano", "ano", "áno", "yes"),
    ("okno.kluc.nie", "ne", "nie", "no"),
    (
        "okno.pouzivatel.pripravujem",
        "Připravuji obraz pro uživatele…",
        "Pripravujem obraz pre používateľa…",
        "Preparing the image for a user…",
    ),
    (
        "okno.pouzivatel.hotovo",
        "✓ Obraz pro uživatele je připravený a zkontrolovaný:",
        "✓ Obraz pre používateľa je pripravený a skontrolovaný:",
        "✓ The image for a user is prepared and checked:",
    ),
    (
        "okno.pouzivatel.chyba",
        "⚠ Obraz pro uživatele se nepřipravil:",
        "⚠ Obraz pre používateľa sa nepripravil:",
        "⚠ The image for a user was not prepared:",
    ),
    (
        "okno.pouzivatel.ako_zapisat",
        "Tento obraz je už vybraný a jeho nastavení (jazyk, obec, S3, IPTV) jsou v okně; otázka na hlášení chyb je \
         v obrazu. Vložte klíč, vyberte ho v seznamu a stiskněte Zapsat – „Pro uživatele“ už není \
         potřeba. Co v okně nezměníte, zůstane z obrazu. Soubor je soukromý (heslo IPTV).",
        "Tento obraz je už vybraný a jeho nastavenia (jazyk, obec, S3, IPTV) sú v okne; otázka na hlásenia chýb je \
         v obraze. Vložte kľúč, vyberte ho v zozname a stlačte Zapísať – „Pre používateľa“ už \
         netreba. Čo v okne nezmeníte, ostane z obrazu. Súbor je súkromný (heslo IPTV).",
        "This image is already selected and its settings (language, town, S3, IPTV) are in the window; the error \
         reports question is in the image. Insert the key, pick it in the list and press Write – \
         “For a user” is no longer needed. What you do not change in the window stays from the image. The file is \
         private (IPTV password).",
    ),
    (
        "okno.obrazy.stare",
        "Ve složce OBRAZY je {pocet} starších obrazů ({gb} GB). Zapisovač je nemaže – pokud je nepotřebujete, smažte \
         je sami.",
        "V priečinku OBRAZY je {pocet} starších obrazov ({gb} GB). Zapisovač ich nemaže – ak ich nepotrebujete, \
         zmažte ich sami.",
        "The OBRAZY folder has {pocet} older images ({gb} GB). The Writer does not delete them – if you do not need \
         them, delete them yourself.",
    ),
    (
        "okno.zrusit_obrazy",
        "Zrušit sestavování obrazů? Rozpracovaný obraz se smaže, karta se nemění.",
        "Zrušiť zostavovanie obrazov? Rozpracovaný obraz sa zmaže, karta sa nemení.",
        "Cancel building the images? The unfinished image is deleted, no card is changed.",
    ),
    (
        "okno.hotovo.s2_ano",
        "✓ Hotovo – karta je zapsaná a ověřená. S2 na kartě: ano (dlaždice na Domově).",
        "✓ Hotovo – karta je zapísaná a overená. S2 na karte: áno (dlaždica na Domove).",
        "✓ Done – the card is written and verified. S2 on the card: yes (tile on Home).",
    ),
    (
        "okno.hotovo.s2_nie",
        "✓ Hotovo – karta je zapsaná a ověřená. S2 na kartě: ne (obraz bez S2).",
        "✓ Hotovo – karta je zapísaná a overená. S2 na karte: nie (obraz bez S2).",
        "✓ Done – the card is written and verified. S2 on the card: no (image without S2).",
    ),
    (
        "okno.obrazy.potvrd",
        "Zapisovač z vybraného obrazu ORCHIDEA sestaví dva soubory .img s 2. oddílem – „so S2“ (dlaždice S2 na Domově: \
         hybrid s nejnovějším soukromým doplňkem ze složky DOPLNKY) a „bez S2“ – do složky:\n{priecinok}\n\nJméno a ikona S2/S3 ze složky měření \
         (_domov). Oba obrazy začínají Domovem. Tokeny ani hesla v obrazu nebudou. Trvá to několik minut. Pokračovat?",
        "Zapisovač z vybraného obrazu ORCHIDEA zostaví dva súbory .img s 2. oddielom – „so S2“ (dlaždica S2 na Domove: \
         hybrid s najnovším súkromným doplnkom z priečinka DOPLNKY) a „bez S2“ – do priečinka:\n{priecinok}\n\nMeno a ikona S2/S3 z priečinka \
         meraní (_domov). Oba obrazy začínajú Domovom. Tokeny ani heslá v obraze nebudú. Trvá to niekoľko minút. Pokračovať?",
        "The Writer builds two .img files with a 2nd partition from the selected ORCHIDEA image – “so S2” (S2 tile on \
         Home: hybrid with the newest private add-on from the DOPLNKY folder) and “bez S2” – into the folder:\n{priecinok}\n\nName and \
         icon of S2/S3 from the measurements folder (_domov). Both images start with Home. No tokens or passwords go \
         into the image. It takes a few minutes. Continue?",
    ),
    (
        "okno.obrazy.zostavujem",
        "Sestavuji obrazy so S2 a bez S2…",
        "Zostavujem obrazy so S2 a bez S2…",
        "Building the images so S2 and bez S2…",
    ),
    (
        "okno.obrazy.priebeh",
        "Sestavuji obraz {variant} – {percent} %",
        "Zostavujem obraz {variant} – {percent} %",
        "Building the image {variant} – {percent} %",
    ),
    (
        "okno.obrazy.hotovo",
        "✓ Obrazy jsou sestavené a zkontrolované.",
        "✓ Obrazy sú zostavené a skontrolované.",
        "✓ The images are built and checked.",
    ),
    (
        "okno.obrazy.chyba",
        "⚠ Některý obraz se nesestavil:",
        "⚠ Niektorý obraz sa nezostavil:",
        "⚠ An image was not built:",
    ),
    (
        "okno.obrazy.ako_zapisat",
        "Kartu zapíšete tlačítkem Vybrat → obraz ze složky OBRAZY → Zapsat; 2. oddíl se roztáhne na celou kartu. \
         Nastavení krabičky ze záložky Nastavení krabičky jdou na kartu při zápisu.",
        "Kartu zapíšete tlačidlom Vybrať → obraz z priečinka OBRAZY → Zapísať; 2. oddiel sa roztiahne na celú kartu. \
         Nastavenia krabičky zo záložky Nastavenie krabičky idú na kartu pri zápise.",
        "Write the card with Choose → an image from the OBRAZY folder → Write; the 2nd partition grows to the whole \
         card. Box settings from the Box settings tab go to the card when it is written.",
    ),
    ("okno.setup.kod_z_tv", "kód z TV", "kód z TV", "code from TV"),
    (
        "okno.setup.krabicka_domacej_sieti",
        "2   Krabička v domácí síti",
        "2   Krabička v domácej sieti",
        "2   Box on the home network",
    ),
    ("okno.setup.karta_orchidea", "2   Karta ORCHIDEA", "2   Karta ORCHIDEA", "2   ORCHIDEA card"),
    (
        "okno.setup.vyplnene_nastavenia_zapisu_kartu",
        "Vyplněná nastavení se zapíší na kartu spolu s obrazem (záložka Zápis karty → Zapsat). \
                 Kartu, která už je zapsaná, doplníte tlačítkem dole. Krabička si nastavení převezme při startu.",
        "Vyplnené nastavenia sa zapíšu na kartu spolu s obrazom (záložka Zápis karty → Zapísať). \
                 Kartu, ktorá už je zapísaná, doplníte tlačidlom dolu. Krabička si nastavenia prevezme pri štarte.",
        "Filled-in settings are written to the card together with the image (tab Write card → Write). \
                 A card that is already written can be completed with the button below.",
    ),
    (
        "okno.setup.nastavenia_api_tokeny_zadat",
        "Na TV: Nastavení → API tokeny → Zadat z telefonu nebo PC. Pak Hledat a opište kód.",
        "Na TV: Nastavenia → API tokeny → Zadať z telefónu alebo PC. Potom Hľadať a opíšte kód.",
        "On the TV: Settings → API tokens → Enter from phone or PC. Then Search and type the code.",
    ),
    ("okno.setup.ulozit_do_krabicky", "Uložit do krabičky", "Uložiť do krabičky", "Save to the box"),
    (
        "okno.setup.ulozit_vlozenu_kartu_orchidea",
        "Uložit na vloženou kartu ORCHIDEA",
        "Uložiť na vloženú kartu ORCHIDEA",
        "Save to the inserted card",
    ),
    (
        "okno.setup.na_kartu_nejde_pouzite_siet",
        "Na kartu zatím nejde – použijte Přes síť.",
        "Na kartu zatiaľ nejde – použite Cez sieť.",
        "Not possible on the card yet – use Over the network.",
    ),
    (
        "okno.setup.plati_od_dalsieho_startu",
        "Platí od dalšího startu krabičky.",
        "Platí od ďalšieho štartu krabičky.",
        "Applies from the next start of the box.",
    ),
    ("okno.setup.na_kartu_nejde", "na kartu zatím nejde", "na kartu zatiaľ nejde", "not on the card yet"),
    (
        "okno.setup.tato_krabicka_to_zatial",
        "tato krabička to zatím neumí",
        "táto krabička to zatiaľ nevie",
        "this box cannot set it yet",
    ),
    (
        "okno.setup.najprv_nacitajte_krabicky",
        "nejdřív načtěte z krabičky",
        "najprv načítajte z krabičky",
        "load from the box first",
    ),
    ("okno.setup.zadane", "zadáno", "zadané", "set"),
    ("okno.setup.prazdne_bez_zmeny", "prázdné = beze změny", "prázdne = bez zmeny", "empty = no change"),
    (
        "okno.setup.hladam_krabicky_domacej_sieti",
        "Hledám krabičky v domácí síti…",
        "Hľadám krabičky v domácej sieti…",
        "Looking for boxes on the home network…",
    ),
    (
        "okno.setup.vyberte_krabicku_hladat_alebo",
        "Vyberte krabičku (Hledat) nebo napište adresu z TV, např. 192.168.1.23.",
        "Vyberte krabičku (Hľadať) alebo napíšte adresu z TV, napr. 192.168.1.23.",
        "Choose a box (Search) or type the address from the TV, e.g. 192.168.1.23.",
    ),
    (
        "okno.setup.opiste_miestny_kod_televizora",
        "Opište 6místný kód z televizoru.",
        "Opíšte 6-miestny kód z televízora.",
        "Type the 6-digit code from the TV.",
    ),
    ("okno.setup.nacitavam", "Načítám…", "Načítavam…", "Loading…"),
    (
        "okno.setup.nic_nie_vyplnene_vyplnte",
        "Nic není vyplněno – vyplňte aspoň jedno pole.",
        "Nič nie je vyplnené – vyplňte aspoň jedno pole.",
        "Nothing is filled in – fill in at least one field.",
    ),
    (
        "okno.setup.karta_orchidea_nenasla_subor",
        "Karta ORCHIDEA nenalezena (soubor SKLENIK.TXT). Vložte zapsanou kartu – nebo kartu zapište na \
                 záložce Zápis karty: tokeny se zapíší hned po zápisu.",
        "Karta ORCHIDEA sa nenašla (súbor SKLENIK.TXT). Vložte zapísanú kartu – alebo kartu zapíšte na \
                 záložke Zápis karty: tokeny sa zapíšu hneď po zápise.",
        "No ORCHIDEA card found (file SKLENIK.TXT). Insert a written card – or write the card on the tab \
                 Write card: the tokens are written right after it.",
    ),
    ("okno.setup.na_karte", "Na kartě", "Na karte", "On the card"),
    (
        "okno.setup.prevezme_a_prepise",
        "krabička si je při startu převezme a soubor přepíše bez tokenů.",
        "krabička si ich pri štarte prevezme a súbor prepíše bez tokenov.",
        "the box takes them over at start and overwrites the file without tokens.",
    ),
    ("okno.setup.na_kartu_neslo", "Na kartu nešlo:", "Na kartu nešlo:", "Not on the card:"),
    (
        "okno.setup.vlozenych_viac_kariet_orchidea",
        "Vloženo je více karet ORCHIDEA – nechte v počítači jen jednu.",
        "Vložených je viac kariet ORCHIDEA – nechajte v počítači len jednu.",
        "More than one ORCHIDEA card is inserted – leave only one.",
    ),
    (
        "okno.setup.najprv_nacitajte_nastavenia_krabicky",
        "Nejdřív načtěte nastavení z krabičky (krok 2).",
        "Najprv načítajte nastavenia z krabičky (krok 2).",
        "Load the settings from the box first (step 2).",
    ),
    (
        "okno.setup.nic_ste_nevyplnili",
        "Nic jste nevyplnili.",
        "Nič ste nevyplnili.",
        "You did not fill in anything.",
    ),
    (
        "okno.setup.ukladam_krabicka_overuje_kluce",
        "Ukládám – krabička ověřuje klíče…",
        "Ukladám – krabička overuje kľúče…",
        "Saving – the box is checking the keys…",
    ),
    (
        "okno.setup.ziadna_krabicka_neozvala_otvorena",
        "Žádná krabička se neozvala. Je na TV otevřená obrazovka Zadat z telefonu nebo PC? Adresu z TV \
                             můžete napsat i sem.",
        "Žiadna krabička sa neozvala. Je na TV otvorená obrazovka Zadať z telefónu alebo PC? Adresu z \
                             TV môžete napísať aj sem.",
        "No box answered. Is the screen Enter from phone or PC open on the TV? You can also type \
                             the address from the TV here.",
    ),
    ("okno.setup.najdene_krabicky", "Nalezené krabičky:", "Nájdené krabičky:", "Boxes found:"),
    (
        "okno.setup.vyberte_krabicku_opiste_kod",
        "Vyberte krabičku, opište kód z TV a stiskněte Načíst.",
        "Vyberte krabičku, opíšte kód z TV a stlačte Načítať.",
        "Choose the box, type the code from the TV and press Load.",
    ),
    ("okno.setup.siet_nejde", "Síť nejde", "Sieť nejde", "Network error"),
    ("okno.setup.nacitane_z_krabicky", "Načteno z krabičky", "Načítané z krabičky", "Loaded from the box"),
    ("okno.setup.kod_plati_este", "kód platí ještě", "kód platí ešte", "code valid for"),
    (
        "okno.setup.vyplnte_polia_stlacte_ulozit",
        "Vyplňte pole a stiskněte Uložit do krabičky. Prázdné pole = beze změny.",
        "Vyplňte polia a stlačte Uložiť do krabičky. Prázdne pole = bez zmeny.",
        "Fill in the fields and press Save to the box. Empty field = no change.",
    ),
    ("okno.setup.ulozene_v_krabicke", "Uloženo v krabičce.", "Uložené v krabičke.", "Saved in the box."),
    (
        "okno.setup.krabicka_zatial_nevie",
        "Krabička zatím neumí:",
        "Krabička zatiaľ nevie:",
        "The box cannot set yet:",
    ),
    (
        "okno.setup.nastavenia_su_karte",
        "Nastavení jsou na kartě",
        "Nastavenia sú na karte",
        "Settings are on the card",
    ),
    (
        "okno.setup.prevezme_pri_starte",
        "krabička si je při startu převezme.",
        "krabička si ich pri štarte prevezme.",
        "the box takes them over at start.",
    ),
    (
        "okno.setup.nastavenia_kartu_nezapisali_karta",
        "⚠ Nastavení se na kartu nezapsala (karta není připojená nebo je jich víc) – záložka Nastavení \
                 krabičky → Uložit na vloženou kartu.",
        "⚠ Nastavenia sa na kartu nezapísali (karta nie je pripojená alebo je ich viac) – záložka \
                 Nastavenie krabičky → Uložiť na vloženú kartu.",
        "⚠ The settings were not written (card not mounted or more cards) – tab Box settings (Setup) → \
                 Save to the inserted card.",
    ),
    // --- texty jadra, ktoré okno zobrazí (presná zhoda so slovenským textom – [`preloz`]) ---
    // H339: adresa servera S3 a obec pre počasie (kluc_pouzivatela.rs)
    (
        "jadro.s3.prazdna",
        "adresa serveru S3 je prázdná",
        "adresa servera S3 je prázdna",
        "the S3 server address is empty",
    ),
    (
        "jadro.s3.znaky",
        "adresa serveru S3 smí mít jen písmena, číslice a znaky bez mezer",
        "adresa servera S3 smie mať len písmená, číslice a znaky bez medzier",
        "the S3 server address may only contain letters, digits and characters without spaces",
    ),
    (
        "jadro.s3.schema",
        "adresa serveru S3 musí začínat http:// nebo https://",
        "adresa servera S3 musí začínať http:// alebo https://",
        "the S3 server address must start with http:// or https://",
    ),
    (
        "jadro.s3.dlha",
        "adresa serveru S3 je příliš dlouhá",
        "adresa servera S3 je pridlhá",
        "the S3 server address is too long",
    ),
    (
        "jadro.s3.otazka",
        "adresa serveru S3 nesmí mít dotaz ani kotvu (? #)",
        "adresa servera S3 nesmie mať otázku ani kotvu (? #)",
        "the S3 server address must not have a query or fragment (? #)",
    ),
    (
        "jadro.s3.heslo",
        "adresa serveru S3 nesmí obsahovat jméno ani heslo",
        "adresa servera S3 nesmie obsahovať meno ani heslo",
        "the S3 server address must not contain a user name or password",
    ),
    (
        "jadro.s3.hostitel",
        "adresa serveru S3 nemá jméno ani adresu počítače",
        "adresa servera S3 nemá meno ani adresu počítača",
        "the S3 server address has no computer name or address",
    ),
    (
        "jadro.s3.meno",
        "jméno počítače v adrese serveru S3 není správné",
        "meno počítača v adrese servera S3 nie je správne",
        "the computer name in the S3 server address is not valid",
    ),
    (
        "jadro.s3.port",
        "port v adrese serveru S3 není správný (1–65535)",
        "port v adrese servera S3 nie je správny (1–65535)",
        "the port in the S3 server address is not valid (1–65535)",
    ),
    (
        "jadro.obec.nenajdena",
        "obec není v seznamu obcí",
        "obec nie je v zozname obcí",
        "the town is not in the list of towns",
    ),
    (
        "jadro.obec.viac",
        "obec je ve více krajích – vyberte ji v nabídce",
        "obec je vo viacerých krajoch – vyberte ju v ponuke",
        "the town is in several regions – pick it in the list",
    ),
    (
        "jadro.tokeny.sledovanie",
        "pro službu sledování je potřeba adresa i token",
        "pre službu sledovania treba adresu aj token",
        "the tracking service needs both the address and the token",
    ),
    (
        "jadro.tokeny.zalomenie",
        "hodnota obsahuje zalomení řádku",
        "hodnota má zalomenie riadka",
        "the value contains a line break",
    ),
    (
        "jadro.nepotvrdene",
        "nepotvrzeno – nic se nezapsalo",
        "nepotvrdené – nič sa nezapísalo",
        "not confirmed – nothing was written",
    ),
    (
        "jadro.disk_sa_zmenil",
        "disk se mezitím změnil (vyměněná karta?) – nic se nezapsalo",
        "disk sa medzitým zmenil (vymenená karta?) – nič sa nezapísalo",
        "the drive changed in the meantime (card swapped?) – nothing was written",
    ),
    (
        "jadro.zrusene",
        "zrušeno – karta není úplná, zapište ji znovu",
        "zrušené – karta nie je úplná, zapíšte ju znova",
        "cancelled – the card is incomplete, write it again",
    ),
    // nastavenie zariadenia (balík karty) – chyby z polí Meno, Wi-Fi a heslo
    (
        "jadro.meno_zariadenia",
        "jméno zařízení: 1 až 32 znaků a–z, 0–9 a pomlčka (ne na začátku ani na konci)",
        "meno zariadenia: 1 až 32 znakov a–z, 0–9 a pomlčka (nie na začiatku ani na konci)",
        "device name: 1 to 32 characters a–z, 0–9 and hyphen (not at the start or the end)",
    ),
    (
        "jadro.nazov_wifi",
        "název Wi-Fi: 1 až 32 bajtů, bez nových řádků",
        "názov Wi-Fi: 1 až 32 bajtov, bez nových riadkov",
        "Wi-Fi name: 1 to 32 bytes, no line breaks",
    ),
    (
        "jadro.heslo_bez_wifi",
        "heslo Wi-Fi bez názvu sítě",
        "heslo Wi-Fi bez názvu siete",
        "Wi-Fi password without a network name",
    ),
    (
        "jadro.heslo_wifi",
        "heslo Wi-Fi (WPA2): 8 až 63 znaků ASCII",
        "heslo Wi-Fi (WPA2): 8 až 63 znakov ASCII",
        "Wi-Fi password (WPA2): 8 to 63 ASCII characters",
    ),
    // vzory s {parametrami}: hodnota parametra sa preloží tiež (vnorený text jadra)
    (
        "jadro.overenie_zlyhalo",
        "OVĚŘENÍ SELHALO: na disku je jiný obsah{kde} (karta může být poškozená nebo může mít falešnou kapacitu)",
        "OVERENIE ZLYHALO: na disku je iný obsah{kde} (karta môže byť poškodená alebo môže mať falošnú kapacitu)",
        "VERIFICATION FAILED: the drive has different content{kde} (the card may be damaged or have a fake capacity)",
    ),
    (
        "jadro.prvy_rozdiel",
        " – první rozdíl v oblasti {mb} MB",
        " – prvý rozdiel v oblasti {mb} MB",
        " – first difference around {mb} MB",
    ),
    (
        "jadro.sucet_nesedi",
        "SOUČET NESEDÍ: soubor je poškozený nebo jiný (SHA-256 {sucet}) – stáhněte ho znovu; nic se nezapsalo",
        "SÚČET NESEDÍ: súbor je poškodený alebo iný (SHA-256 {sucet}) – stiahnite ho znova; nič sa nezapísalo",
        "CHECKSUM MISMATCH: the file is damaged or different (SHA-256 {sucet}) – download it again; nothing was \
         written",
    ),
    (
        "jadro.nezapisuje_sa",
        "na disk se nezapisuje: {chyba}",
        "na disk sa nezapisuje: {chyba}",
        "nothing is written to the drive: {chyba}",
    ),
    (
        "jadro.mala_karta",
        "oddíly obrazu sahají po {obraz} MiB, disk má jen {disk} MiB – je potřeba větší karta",
        "oddiely obrazu siahajú po {obraz} MiB, disk má len {disk} MiB – treba väčšiu kartu",
        "the image partitions reach {obraz} MiB, the drive has only {disk} MiB – a larger card is needed",
    ),
    // H263: zachovanie údajov starej karty
    (
        "jadro.zachovane",
        "zachována data staré karty: souborů {n} ({velkost}), na 1. oddíl {prvy} – zkontrolováno otiskem; záloha na \
         PC: {kde}",
        "zachované údaje starej karty: súborov {n} ({velkost}), na 1. oddiel {prvy} – skontrolované odtlačkom; záloha \
         na PC: {kde}",
        "old card data kept: {n} files ({velkost}), to the 1st partition {prvy} – checked by fingerprint; backup on \
         the PC: {kde}",
    ),
    // H501: vlastné relé hlásení na karte (`kluc_hlaseni`)
    (
        "jadro.rele_hlaseni.je",
        "hlavní cesta hlášení (relé) je na kartě nastavena",
        "hlavná cesta hlásení (relé) je na karte nastavená",
        "the main report route (relay) is set on the card",
    ),
    (
        "jadro.rele_hlaseni.chyba_subor",
        "hlavní cestu hlášení (relé) jsem na kartu nedoplnil – ve složce KLUCE chybí rele.txt",
        "hlavnú cestu hlásení (relé) som na kartu nedoplnil – v priečinku KLUCE chýba rele.txt",
        "the main report route (relay) was not added to the card – rele.txt is missing in the KLUCE folder",
    ),
    (
        "jadro.rele_hlaseni.nie_je",
        "hlavní cesta hlášení (relé) není nastavena – {e}",
        "hlavná cesta hlásení (relé) nie je nastavená – {e}",
        "the main report route (relay) is not set – {e}",
    ),
    // H499: kľúč hlásení krabičky (`kluc_hlaseni`)
    (
        "jadro.kluc_hlaseni.ostal_neulozil",
        "klíč hlášení krabičky {p}: zůstal na kartě, do počítače se neuložil – {e}",
        "kľúč hlásení krabičky {p}: ostal na karte, na počítač sa neuložil – {e}",
        "report key of box {p}: kept on the card, not saved to the PC – {e}",
    ),
    (
        "jadro.kluc_hlaseni.ostal",
        "klíč hlášení krabičky {p}: zůstal na kartě, je i na tomto počítači",
        "kľúč hlásení krabičky {p}: ostal na karte, je aj na tomto počítači",
        "report key of box {p}: kept on the card, also on this PC",
    ),
    (
        "jadro.kluc_hlaseni.ostal_bez_pc",
        "klíč hlášení krabičky {p}: zůstal na kartě (sběrač měření na tomto počítači není)",
        "kľúč hlásení krabičky {p}: ostal na karte (zberač meraní na tomto počítači nie je)",
        "report key of box {p}: kept on the card (there is no measurement collector on this PC)",
    ),
    (
        "jadro.kluc_hlaseni.novy_po_poskodenom",
        "klíč hlášení krabičky {p}: nový (na staré kartě byl poškozený), na kartě i na tomto počítači",
        "kľúč hlásení krabičky {p}: nový (na starej karte bol poškodený), na karte aj na tomto počítači",
        "report key of box {p}: new (the one on the old card was damaged), on the card and on this PC",
    ),
    (
        "jadro.kluc_hlaseni.novy",
        "klíč hlášení krabičky {p}: nový, na kartě i na tomto počítači",
        "kľúč hlásení krabičky {p}: nový, na karte aj na tomto počítači",
        "report key of box {p}: new, on the card and on this PC",
    ),
    (
        "jadro.kluc_hlaseni.vlastny_po_poskodenom",
        "klíč hlášení na staré kartě byl poškozený: krabička si vytvoří vlastní, když na ní někdo zapne hlášení",
        "kľúč hlásení na starej karte bol poškodený: krabička si vytvorí vlastný, keď na nej niekto zapne hlásenia",
        "the report key on the old card was damaged: the box makes its own when somebody turns reports on",
    ),
    (
        "jadro.kluc_hlaseni.vlastny",
        "klíč hlášení: krabička si vytvoří vlastní, když na ní někdo zapne hlášení",
        "kľúč hlásení: krabička si vytvorí vlastný, keď na nej niekto zapne hlásenia",
        "report key: the box makes its own when somebody turns reports on",
    ),
    (
        "jadro.kluc_hlaseni.nepripravil",
        "klíč hlášení se nepřipravil ({e}) – krabička si vytvoří vlastní",
        "kľúč hlásení sa nepripravil ({e}) – krabička si vytvorí vlastný",
        "the report key was not prepared ({e}) – the box makes its own",
    ),
    (
        "jadro.kluc_hlaseni.nezapisal",
        "klíč hlášení se na kartu nezapsal",
        "kľúč hlásení sa na kartu nezapísal",
        "the report key was not written to the card",
    ),
    (
        "jadro.zachovat.ostala",
        "Záloha dat staré karty zůstala na PC: {kde} – kartu zapište znovu (Zapisovač zálohu použije sám; příkaz: \
         sadic zapis <obraz> <disk> zachovat-z={kde2})",
        "Záloha údajov starej karty ostala na PC: {kde} – kartu zapíšte znova (Zapisovač zálohu použije sám; príkaz: \
         sadic zapis <obraz> <disk> zachovat-z={kde2})",
        "The old card's data backup stayed on the PC: {kde} – write the card again (the Writer uses the backup by \
         itself; command: sadic zapis <image> <drive> zachovat-z={kde2})",
    ),
    (
        "jadro.zachovat.appdata",
        "chybí proměnná APPDATA – zálohu dat karty nelze udělat; nic se nezapsalo",
        "chýba premenná APPDATA – záloha údajov karty sa nedá urobiť; nič sa nezapísalo",
        "the APPDATA variable is missing – the card data backup cannot be made; nothing was written",
    ),
    (
        "jadro.zachovat.miesto_pc",
        "na disku PC není místo na zálohu dat karty: je potřeba {treba} MB, volných je {volne} MB ({kde}) – uvolněte \
         místo nebo vypněte „Zachovat nastavení“ – nic se nezapsalo",
        "na disku PC nie je miesto na zálohu údajov karty: treba {treba} MB, voľných je {volne} MB ({kde}) – \
         uvoľnite miesto alebo vypnite „Zachovať nastavenia“ – nič sa nezapísalo",
        "there is no room on the PC disk for the card data backup: {treba} MB needed, {volne} MB free ({kde}) – free \
         up space or turn off “Keep the card's settings” – nothing was written",
    ),
    (
        "jadro.zachovat.bez_druheho",
        "na nové kartě nebude 2. oddíl (karta {karta}, první oddíl obrazu po {prvy}) – data staré karty ({udaje}) by \
         se neměla kam vrátit; použijte kartu aspoň 8 GB – nic se nezapsalo",
        "na novej karte nebude 2. oddiel (karta {karta}, prvý oddiel obrazu po {prvy}) – údaje starej karty \
         ({udaje}) by sa nemali kam vrátiť; použite kartu aspoň 8 GB – nič sa nezapísalo",
        "the new card will have no 2nd partition (card {karta}, the image's first partition up to {prvy}) – the old \
         card's data ({udaje}) would have nowhere to go back; use a card of at least 8 GB – nothing was written",
    ),
    (
        "jadro.zachovat.nezmestia",
        "data staré karty ({udaje}) a nového obrazu se na 2. oddíl nové karty ({oddiel}) nevejdou – použijte větší \
         kartu nebo vypněte „Zachovat nastavení“ – nic se nezapsalo",
        "údaje starej karty ({udaje}) a nového obrazu sa na 2. oddiel novej karty ({oddiel}) nezmestia – použite \
         väčšiu kartu alebo vypnite „Zachovať nastavenia“ – nič sa nezapísalo",
        "the old card's data ({udaje}) and the new image do not fit on the new card's 2nd partition ({oddiel}) – use \
         a larger card or turn off “Keep the card's settings” – nothing was written",
    ),
    (
        "jadro.zachovat.zaloha_zlyhala",
        "záloha dat karty na PC selhala: {chyba} – nic se nezapsalo",
        "záloha údajov karty na PC zlyhala: {chyba} – nič sa nezapísalo",
        "backing up the card's data to the PC failed: {chyba} – nothing was written",
    ),
    (
        "jadro.zachovat.necitatelne",
        "data 2. oddílu staré karty nelze přečíst: {chyba} – nic se nezapsalo (kartu lze zapsat bez zachování: \
         zrušte „Zachovat nastavení“)",
        "údaje 2. oddielu starej karty sa nedajú prečítať: {chyba} – nič sa nezapísalo (kartu možno zapísať bez \
         zachovania: zrušte „Zachovať nastavenia“)",
        "the old card's 2nd partition data cannot be read: {chyba} – nothing was written (the card can be written \
         without keeping: untick “Keep the card's settings”)",
    ),
    (
        "jadro.neuplny_obraz",
        "obraz je neúplný: má {ma} MiB, data prvního oddílu sahají po {po} MiB – stáhněte ho znovu",
        "obraz je neúplný: má {ma} MiB, údaje prvého oddielu siahajú po {po} MiB – stiahnite ho znova",
        "the image is incomplete: it has {ma} MiB, the first partition's data reach {po} MiB – download it again",
    ),
    (
        "jadro.obraz_vacsi",
        "obraz ({obraz}) je větší než disk ({disk})",
        "obraz ({obraz}) je väčší ako disk ({disk})",
        "the image ({obraz}) is larger than the drive ({disk})",
    ),
    (
        "jadro.spravca",
        "disk {disk}: {chyba} (spusťte jako správce)",
        "disk {disk}: {chyba} (spustite ako správca)",
        "drive {disk}: {chyba} (run as administrator)",
    ),
    (
        "jadro.nie_je_obraz",
        "{subor} není obraz disku (délka {dlzka} B)",
        "{subor} nie je obraz disku (dĺžka {dlzka} B)",
        "{subor} is not a disk image (length {dlzka} B)",
    ),
    // H371: príprava kľúča a výpadok počas zápisu (texty z `priprava.rs` – ChybaKluca)
    (
        "jadro.kluc.odpojil",
        "Klíč se během zápisu odpojil od počítače nebo přestal odpovídat – zasuňte ho přímo do PC (zadní port, bez \
         rozbočovače) nebo použijte jiný klíč a zapište ho znovu (podrobnosti: {p})",
        "Kľúč sa počas zápisu odpojil od počítača alebo prestal odpovedať – zasuňte ho priamo do PC (zadný port, bez \
         rozbočovača) alebo použite iný kľúč a zapíšte ho znova (podrobnosti: {p})",
        "The USB drive disconnected from the computer or stopped responding during writing – plug it directly into \
         the PC (a rear port, no hub) or use another drive, and write it again (details: {p})",
    ),
    // H377: kľúč je v zozname diskov, ale neodpovedá ani po čakaní a prebudení (nie „odpojil sa“)
    (
        "jadro.kluc.neodpoveda",
        "Klíč je připojený, ale neodpovídá. Vytáhněte ho, počkejte 10 sekund a zasuňte přímo do zadního portu PC. \
         Pokud to nepomůže, použijte jiný klíč. (podrobnosti: {p})",
        "Kľúč je pripojený, ale neodpovedá. Vytiahnite ho, počkajte 10 sekúnd a zasuňte priamo do zadného portu PC. \
         Ak to nepomôže, použite iný kľúč. (podrobnosti: {p})",
        "The USB drive is connected but not responding. Unplug it, wait 10 seconds and plug it directly into a rear \
         port of the PC. If that does not help, use another drive. (details: {p})",
    ),
    (
        "jadro.kluc.chraneny",
        "Klíč je chráněný proti zápisu – posuňte přepínač ochrany na kartě nebo klíči, nebo použijte jiný klíč; nic \
         se nezapsalo (podrobnosti: {p})",
        "Kľúč je chránený proti zápisu – posuňte prepínač ochrany na karte alebo kľúči, alebo použite iný kľúč; nič \
         sa nezapísalo (podrobnosti: {p})",
        "The drive is write-protected – slide the protection switch on the card or drive, or use another drive; \
         nothing was written (details: {p})",
    ),
    (
        "jadro.kluc.drzany",
        "Klíč nelze připravit – Windows ho drží (např. zamčený BitLocker nebo otevřené okno či program s klíčem); \
         zavřete je, vytáhněte a znovu zasuňte klíč a zapište ho znovu (podrobnosti: {p})",
        "Kľúč sa nedá pripraviť – Windows ho drží (napr. zamknutý BitLocker alebo otvorené okno či program s \
         kľúčom); zatvorte ich, vytiahnite a znova zasuňte kľúč a zapíšte ho znova (podrobnosti: {p})",
        "The drive cannot be prepared – Windows is holding it (e.g. a locked BitLocker drive or an open window or \
         program using it); close them, unplug and replug the drive and write it again (details: {p})",
    ),
    (
        "jadro.kluc.priprava",
        "klíč nelze připravit k zápisu: {chyba}",
        "kľúč sa nedá pripraviť na zápis: {chyba}",
        "the drive cannot be prepared for writing: {chyba}",
    ),
    (
        "jadro.kluc.dennik",
        "Podrobný deník zápisu: {kde}",
        "Podrobný denník zápisu: {kde}",
        "Detailed write log: {kde}",
    ),
    // výsledky rozšíreného režimu (napálenie, formátovanie, kontrola karty) – po riadkoch
    (
        "jadro.napalene",
        "vypáleno bit po bitu a ověřeno – otisk BLAKE3 {odtlacok}",
        "napálené bit po bite a overené – odtlačok BLAKE3 {odtlacok}",
        "burned bit by bit and verified – BLAKE3 fingerprint {odtlacok}",
    ),
    (
        "jadro.rozbalene",
        "Rozbaleno: {pocet} ({velkost}) na {oddiely}, tabulka {schema}. Start přes UEFI (nabídka startu bývá na \
         F12, F11, F8 nebo Esc).",
        "Rozbalené: {pocet} ({velkost}) na {oddiely}, tabuľka {schema}. Štart cez UEFI (ponuka štartu býva na F12, \
         F11, F8 alebo Esc).",
        "Unpacked: {pocet} ({velkost}) to {oddiely}, partition table {schema}. Boots via UEFI (the boot menu is \
         usually on F12, F11, F8 or Esc).",
    ),
    (
        "jadro.naformatovane",
        "Naformátováno: {zhrnutie}",
        "Naformátované: {zhrnutie}",
        "Formatted: {zhrnutie}",
    ),
    (
        "jadro.format_zhrnutie",
        "{system} na celém disku ({velkost}), tabulka {schema}, cluster {klaster}, zarovnání {mib} MiB{menovka}",
        "{system} na celom disku ({velkost}), tabuľka {schema}, klaster {klaster}, zarovnanie {mib} MiB{menovka}",
        "{system} on the whole drive ({velkost}), {schema} partition table, cluster {klaster}, alignment {mib} MiB{menovka}",
    ),
    (
        "jadro.format_po_kontrole",
        "Formátování po kontrole selhalo: {chyba}",
        "Formátovanie po kontrole zlyhalo: {chyba}",
        "Formatting after the check failed: {chyba}",
    ),
    (
        "jadro.falosna_kapacita",
        "⚠ FALEŠNÁ KAPACITA: hlásí {hlasena}, ale spolehlivě uloží jen {skutocna}.",
        "⚠ FALOŠNÁ KAPACITA: hlási {hlasena}, ale spoľahlivo uloží len {skutocna}.",
        "⚠ FAKE CAPACITY: it reports {hlasena}, but reliably stores only {skutocna}.",
    ),
    (
        "jadro.chybne_miesta",
        "⚠ Médium má vadná místa ({chybnych} z {skusanych} zkoušených bloků).",
        "⚠ Médium má chybné miesta ({chybnych} z {skusanych} skúšaných blokov).",
        "⚠ The medium has bad spots ({chybnych} of {skusanych} tested blocks).",
    ),
    (
        "jadro.kapacita_ok",
        "✓ Kapacita {kapacita} je skutečná, bez chyb ({skusanych} zkoušených míst).",
        "✓ Kapacita {kapacita} je skutočná, bez chýb ({skusanych} skúšaných miest).",
        "✓ The capacity {kapacita} is real, no errors ({skusanych} spots tested).",
    ),
    (
        "jadro.rychlost",
        "Zápis {zapis} MB/s, čtení {citanie} MB/s – {trieda}.",
        "Zápis {zapis} MB/s, čítanie {citanie} MB/s – {trieda}.",
        "Write {zapis} MB/s, read {citanie} MB/s – {trieda}.",
    ),
    (
        "jadro.radic_klame",
        "{bloky} bloků se přečetlo z jiného místa – řadič lže o velikosti.",
        "{bloky} blokov sa prečítalo z iného miesta – radič klame o veľkosti.",
        "{bloky} blocks were read from a different place – the controller lies about the size.",
    ),
    // časti vnútri iných textov (len ako hodnota parametra – samostatný riadok sa nimi neprekladá)
    (
        "jadro.vnorene.triede",
        "odpovídá třídě {trieda}",
        "zodpovedá triede {trieda}",
        "matches class {trieda}",
    ),
    (
        "jadro.vnorene.pomalsie",
        "pomalejší než třída C4 – pro systém nevhodné",
        "pomalšie ako trieda C4 – na systém nevhodné",
        "slower than class C4 – not suitable for the system",
    ),
    (
        "jadro.vnorene.skusobne_exfat",
        "{schema} – s exFAT je to zatím zkušební",
        "{schema} – s exFAT je to zatiaľ skúšobné",
        "{schema} – with exFAT this is still experimental",
    ),
    ("jadro.vnorene.menovka", ", jmenovka „{menovka}“", ", menovka „{menovka}“", ", label “{menovka}”"),
    ("jadro.vnorene.suborov", "{n} souborů", "{n} súborov", "{n} files"),
    ("jadro.vnorene.subory", "{n} soubory", "{n} súbory", "{n} files"),
    ("jadro.vnorene.subor", "{n} soubor", "{n} súbor", "{n} file"),
    (
        "jadro.vnorene.dva_oddiely",
        "FAT32 + {system} (soubory nad 4 GB)",
        "FAT32 + {system} (súbory nad 4 GB)",
        "FAT32 + {system} (files over 4 GB)",
    ),
];

/// Text pre kľúč `kluc` v jazyku `j`; chýbajúci kľúč = „?“ (skúška to nepustí do repozitára).
pub fn text(j: Jazyk, kluc: &str) -> &'static str {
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
pub fn text_s(j: Jazyk, kluc: &str, parametre: &[(&str, &str)]) -> String {
    let mut s = text(j, kluc).to_string();
    for (meno, hodnota) in parametre {
        s = s.replace(&format!("{{{meno}}}"), hodnota);
    }
    s
}

/// Preklad slovenského textu jadra (chyba, ktorú okno len zobrazí) podľa katalógu (`jadro.*`): presná zhoda
/// so slovenským textom alebo so vzorom s `{parametrami}` (hodnoty parametrov sa prekladajú tiež – vnorená chyba);
/// iný text ostane, ako je (po slovensky).
pub fn preloz(j: Jazyk, sk_text: &str) -> String {
    if j == Jazyk::Sk {
        return sk_text.to_string();
    }
    // viacriadkový výsledok (napr. kontrola karty) po riadkoch
    sk_text.split('\n').map(|r| preloz_do_hlbky(j, r, 3, false)).collect::<Vec<_>>().join("\n")
}

/// Preklad jedného riadka; `vnorene` = hodnota parametra iného textu (smú sa použiť aj vzory `jadro.vnorene.*`).
fn preloz_do_hlbky(j: Jazyk, sk_text: &str, hlbka: u8, vnorene: bool) -> String {
    if hlbka == 0 || sk_text.is_empty() {
        return sk_text.to_string();
    }
    let vzory = KATALOG
        .iter()
        .filter(|(k, ..)| k.starts_with("jadro.") && (vnorene || !k.starts_with("jadro.vnorene.")));
    for &(k, _, sk, _) in vzory {
        if let Some(hodnoty) = zhoda_vzoru(sk, sk_text) {
            let prelozene: Vec<(&str, String)> =
                hodnoty.into_iter().map(|(p, h)| (p, preloz_do_hlbky(j, h, hlbka - 1, true))).collect();
            let parametre: Vec<(&str, &str)> = prelozene.iter().map(|(p, h)| (*p, h.as_str())).collect();
            return text_s(j, k, &parametre);
        }
    }
    sk_text.to_string()
}

/// Zhoda textu so vzorom `…{meno}…`: hodnoty parametrov (meno, text) alebo `None`. Bez parametrov = presná
/// zhoda; parameter siaha po najbližší ďalší pevný text (posledný po koniec textu).
fn zhoda_vzoru<'a, 'v>(vzor: &'v str, text: &'a str) -> Option<Vec<(&'v str, &'a str)>> {
    let mut pevne = Vec::new();
    let mut mena = Vec::new();
    let mut zvysok = vzor;
    while let Some(i) = zvysok.find('{') {
        let k = i + zvysok[i..].find('}')?;
        pevne.push(&zvysok[..i]);
        mena.push(&zvysok[i + 1..k]);
        zvysok = &zvysok[k + 1..];
    }
    pevne.push(zvysok);
    let mut t = text.strip_prefix(pevne[0])?;
    let mut hodnoty = Vec::new();
    for (i, meno) in mena.iter().enumerate() {
        let dalsi = pevne[i + 1];
        let koniec = if i + 1 == mena.len() {
            t.strip_suffix(dalsi)?.len()
        } else if dalsi.is_empty() {
            return None;
        } else {
            t.find(dalsi)?
        };
        hodnoty.push((*meno, &t[..koniec]));
        t = &t[koniec + dalsi.len()..];
    }
    t.is_empty().then_some(hodnoty)
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Parametre `{meno}` v texte (zoradené).
    fn parametre(s: &str) -> Vec<String> {
        let mut v: Vec<String> =
            s.split('{').skip(1).filter_map(|p| p.split('}').next()).map(String::from).collect();
        v.sort();
        v
    }

    #[test]
    fn katalog_je_uplny_a_parametre_sedia() {
        for (i, (k, cs, sk, en)) in KATALOG.iter().enumerate() {
            assert!(
                !cs.trim().is_empty() && !sk.trim().is_empty() && !en.trim().is_empty(),
                "{k}: prázdny text"
            );
            assert!(
                k.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_'),
                "{k}: kľúč len malé písmená bez diakritiky"
            );
            assert!(k.starts_with("okno.") || k.starts_with("jadro."), "{k}: prvý úsek okno. alebo jadro.");
            assert!(KATALOG[i + 1..].iter().all(|(d, ..)| d != k), "{k} dvakrát");
            assert!(
                parametre(cs) == parametre(sk) && parametre(cs) == parametre(en),
                "{k}: parametre sa líšia"
            );
            // zátvorky parametrov sú spárované (žiadne „{“ bez „}“)
            for t in [cs, sk, en] {
                assert_eq!(t.matches('{').count(), t.matches('}').count(), "{k}: nespárované {{}} v „{t}“");
            }
        }
    }

    /// Každý kľúč napísaný v kóde okna (reťazec v tvare kľúča `okno.…`) je v katalógu.
    #[test]
    fn kazdy_kluc_z_okna_je_v_katalogu() {
        let mut pocet = 0;
        for cast in include_str!("okno.rs").split('"').skip(1).step_by(2) {
            let kluc_tvar = cast.starts_with("okno.")
                && cast.len() > 5
                && cast.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_');
            if kluc_tvar {
                pocet += 1;
                assert!(KATALOG.iter().any(|(k, ..)| *k == cast), "kľúč {cast} chýba v katalógu");
            }
        }
        assert!(pocet >= 80, "málo kľúčov v okno.rs: {pocet}");
    }

    /// Varovania pred zápisom na disk sú vo všetkých jazykoch jasné: menujú disk a hovoria, že sa zmaže všetko.
    #[test]
    fn varovania_pred_zmazanim_menuju_disk_a_vsetko() {
        for k in ["okno.potvrd.zmaze_kartu", "okno.potvrd.zmaze_disk"] {
            for (j, vsetko) in [(Jazyk::Cs, "VŠECHNO"), (Jazyk::Sk, "VŠETKO"), (Jazyk::En, "EVERYTHING")] {
                let t = text_s(j, k, &[("disk", "SanDisk 32 GB")]);
                assert!(
                    t.contains("SanDisk 32 GB") && t.contains(vsetko) && t.starts_with('⚠'),
                    "{k} {j:?}: {t}"
                );
            }
        }
        for k in ["okno.potvrd.zapis", "okno.potvrd.napal", "okno.potvrd.format", "okno.potvrd.kontrola"] {
            for j in Jazyk::VSETKY {
                assert!(text_s(j, k, &[("disk", "X")]).contains('X'), "{k} {j:?}: chýba disk");
            }
        }
    }

    #[test]
    fn text_s_parametrami_a_chybajuci_kluc() {
        assert_eq!(
            text_s(Jazyk::En, "okno.potvrd.tabulka", &[("system", "exFAT"), ("schema", "GPT")]),
            "exFAT, GPT partition table"
        );
        assert_eq!(text_s(Jazyk::Sk, "okno.zbernica.ina", &[("kod", "7")]), "iná zbernica (7)");
        assert_eq!(text(Jazyk::Cs, "okno.zapisat"), "Zapsat");
        assert_eq!(text(Jazyk::En, "okno.nazov"), "ORCHIDEA Writer");
    }

    /// Hlavička okna sa kreslí vlastným písmom STONKA – každý znak nadpisov je v písme vo všetkých jazykoch.
    #[test]
    fn hlavicka_ma_vsetky_znaky_v_pisme() {
        let p = orchidea_pismo::Pismo::stonka();
        for k in
            ["okno.nazov", "okno.heslo", "okno.podtitul", "okno.podtitul_rozsirene", "okno.podtitul_setup"]
        {
            for j in Jazyk::VSETKY {
                for c in text(j, k).chars().filter(|c| !c.is_whitespace()) {
                    assert!(p.ma(c), "{k} {j:?}: „{c}“ (U+{:04X}) nie je v písme STONKA", c as u32);
                }
            }
        }
    }

    /// Slovenská rada o umiestnení je tá istá ako v balíku karty (zapisuje ju aj krabička).
    #[test]
    fn rada_umiestnenia_sedi_s_kartou() {
        assert_eq!(text(Jazyk::Sk, "okno.rada_umiestnenie"), sklenik_karta::RADA_UMIESTNENIE);
    }

    /// Každý slovenský text jadra v katalógu je naozaj v zdrojoch jadra (zmena textu v jadre = zmena tu): text bez
    /// parametrov celý v úvodzovkách, vzor s parametrami po pevných častiach.
    #[test]
    fn texty_jadra_su_v_zdrojoch() {
        let zdroje = [
            include_str!("main.rs"),
            include_str!("nastavenie_krabicky.rs"),
            include_str!("kluc_pouzivatela.rs"),
            include_str!("../../karta/src/lib.rs"),
            include_str!("rozbal.rs"),
            include_str!("kontrola.rs"),
            include_str!("formatuj.rs"),
            include_str!("zachovaj.rs"),
            include_str!("priprava.rs"),
            include_str!("kluc_hlaseni.rs"),
            include_str!("podpis_obrazu.rs"),
        ];
        for (k, _, sk, _) in KATALOG.iter().filter(|(k, ..)| k.starts_with("jadro.")) {
            if !sk.contains('{') {
                assert!(
                    zdroje.iter().any(|z| z.contains(&format!("\"{sk}\""))),
                    "{k}: „{sk}“ nie je v jadre"
                );
                continue;
            }
            let pevne: Vec<&str> =
                sk.split(['{', '}']).step_by(2).filter(|c| c.trim().chars().count() >= 3).collect();
            assert!(!pevne.is_empty(), "{k}: vzor bez pevného textu");
            for c in pevne.into_iter().map(str::trim) {
                assert!(zdroje.iter().any(|z| z.contains(c)), "{k}: časť „{c}“ nie je v jadre");
            }
        }
    }

    #[test]
    fn preklad_textov_jadra() {
        let e = "pre službu sledovania treba adresu aj token";
        assert_eq!(preloz(Jazyk::Sk, e), e);
        assert_eq!(preloz(Jazyk::En, e), "the tracking service needs both the address and the token");
        assert_eq!(preloz(Jazyk::Cs, "iný text"), "iný text");
        // vzory s parametrami, aj vnorené
        assert_eq!(
            preloz(
                Jazyk::En,
                "OVERENIE ZLYHALO: na disku je iný obsah – prvý rozdiel v oblasti 512 MB (karta môže byť poškodená alebo môže mať falošnú kapacitu)"
            ),
            "VERIFICATION FAILED: the drive has different content – first difference around 512 MB (the card may be damaged or have a fake capacity)"
        );
        assert_eq!(
            preloz(
                Jazyk::Cs,
                "OVERENIE ZLYHALO: na disku je iný obsah (karta môže byť poškodená alebo môže mať falošnú kapacitu)"
            ),
            "OVĚŘENÍ SELHALO: na disku je jiný obsah (karta může být poškozená nebo může mít falešnou kapacitu)"
        );
        assert_eq!(
            preloz(
                Jazyk::En,
                "na disk sa nezapisuje: oddiely obrazu siahajú po 1028 MiB, disk má len 950 MiB – treba väčšiu kartu"
            ),
            "nothing is written to the drive: the image partitions reach 1028 MiB, the drive has only 950 MiB – a larger card is needed"
        );
        assert_eq!(
            preloz(Jazyk::En, "disk 3: Prístup bol odmietnutý. (os error 5) (spustite ako správca)"),
            "drive 3: Prístup bol odmietnutý. (os error 5) (run as administrator)"
        );
        assert_eq!(preloz(Jazyk::Sk, "disk 3: x (spustite ako správca)"), "disk 3: x (spustite ako správca)");
        // H371: hlášky kľúča z `priprava.rs` – presne ako v katalógu, kód Windows len v podrobnostiach
        let p = "zápis na 0 MiB od začiatku disku: chyba Windows 21 – x";
        let odpojil = crate::priprava::ChybaKluca::Odpojil(p.into()).to_string();
        assert_eq!(preloz(Jazyk::Sk, &odpojil), odpojil);
        let en =
            preloz(Jazyk::En, &format!("{odpojil}\nPodrobný denník zápisu: C:\\x\\zapisovac-dennik.txt"));
        assert!(en.starts_with("The USB drive disconnected from the computer"), "{en}");
        assert!(
            en.contains(&format!("(details: {p})"))
                && en.ends_with("Detailed write log: C:\\x\\zapisovac-dennik.txt"),
            "{en}"
        );
        // H377: pripojený, ale neodpovedá – vlastná hláška vo všetkých jazykoch (nie „odpojil sa“)
        let neodpoveda = crate::priprava::ChybaKluca::Neodpoveda(p.into()).to_string();
        assert!(neodpoveda.starts_with("Kľúč je pripojený, ale neodpovedá. Vytiahnite ho"), "{neodpoveda}");
        let en = preloz(Jazyk::En, &neodpoveda);
        assert!(
            en.starts_with("The USB drive is connected but not responding.")
                && en.ends_with(&format!("(details: {p})")),
            "{en}"
        );
        for (ch, cs) in [
            (crate::priprava::ChybaKluca::Odpojil(p.into()), "Klíč se během zápisu odpojil"),
            (crate::priprava::ChybaKluca::Neodpoveda(p.into()), "Klíč je připojený, ale neodpovídá."),
            (crate::priprava::ChybaKluca::Chraneny(p.into()), "Klíč je chráněný proti zápisu"),
            (crate::priprava::ChybaKluca::Drzany(p.into()), "Klíč nelze připravit"),
        ] {
            let t = preloz(Jazyk::Cs, &ch.to_string());
            assert!(t.starts_with(cs) && t.ends_with(&format!("(podrobnosti: {p})")), "{t}");
        }
        assert_eq!(
            preloz(Jazyk::En, "kľúč sa nedá pripraviť na zápis: vynulovanie rozloženia: x"),
            "the drive cannot be prepared for writing: vynulovanie rozloženia: x"
        );
        // presná zhoda: dlhší text s tým istým začiatkom sa neprekladá
        assert_eq!(preloz(Jazyk::En, "nepotvrdené – nič sa nezapísalo!"), "nepotvrdené – nič sa nezapísalo!");
        // skutočné chyby nastavenia zariadenia z balíka karty (krátke heslo, heslo bez siete)
        let chyba =
            |a: &[&str]| sklenik_karta::Nastavenie::z_argumentov(a.iter().copied()).err().unwrap_or_default();
        assert_eq!(
            preloz(Jazyk::En, &chyba(&["wifi=Domov", "wifi_heslo=kratke"])),
            "Wi-Fi password (WPA2): 8 to 63 ASCII characters"
        );
        assert_eq!(preloz(Jazyk::Cs, &chyba(&["wifi_heslo=dlhsieheslo"])), "heslo Wi-Fi bez názvu sítě");
        // výsledky rozšíreného režimu po riadkoch, vnorené časti len ako hodnoty parametrov
        assert_eq!(
            preloz(
                Jazyk::En,
                "✓ Kapacita 32 GB je skutočná, bez chýb (1024 skúšaných miest).\nZápis 12.5 MB/s, čítanie 40.1 MB/s – \
                 zodpovedá triede C10 / U1 (≥ 10 MB/s).\nNaformátované: exFAT na celom disku (32 GB), tabuľka MBR, \
                 klaster 128 KB, zarovnanie 4 MiB, menovka „FOTKY“"
            ),
            "✓ The capacity 32 GB is real, no errors (1024 spots tested).\nWrite 12.5 MB/s, read 40.1 MB/s – matches \
             class C10 / U1 (≥ 10 MB/s).\nFormatted: exFAT on the whole drive (32 GB), MBR partition table, cluster \
             128 KB, alignment 4 MiB, label “FOTKY”"
        );
        assert_eq!(
            preloz(
                Jazyk::Cs,
                "Rozbalené: 5 súborov (4,7 GB) na FAT32 + exFAT (súbory nad 4 GB), tabuľka GPT – s exFAT je to zatiaľ \
                 skúšobné. Štart cez UEFI (ponuka štartu býva na F12, F11, F8 alebo Esc)."
            ),
            "Rozbaleno: 5 souborů (4,7 GB) na FAT32 + exFAT (soubory nad 4 GB), tabulka GPT – s exFAT je to zatím \
             zkušební. Start přes UEFI (nabídka startu bývá na F12, F11, F8 nebo Esc)."
        );
        assert_eq!(
            preloz(Jazyk::En, "Vyberte súbor"),
            "Vyberte súbor",
            "vnorený vzor „{{n}} súbor“ nie na celý riadok"
        );
        assert_eq!(zhoda_vzoru("a{x}b{y}", "a1b2"), Some(vec![("x", "1"), ("y", "2")]));
        assert_eq!(zhoda_vzoru("a{x}b", "a1c"), None);
        // texty jadra sú presne tie, ktoré vracia nastavenie krabičky
        let mut h = crate::nastavenie_krabicky::Hodnoty::default();
        h.nastav("sledovanie_adresa", "http://192.168.1.2:8080");
        assert_eq!(crate::nastavenie_krabicky::text_tokenov(&h), Err(e));
    }

    #[test]
    fn vyber_jazyka_podla_windows() {
        assert_eq!(z_langid(0x041B), Jazyk::Sk, "slovenčina (Slovensko)");
        assert_eq!(z_langid(0x0405), Jazyk::Cs, "čeština (Česko)");
        assert_eq!(z_langid(0x0409), Jazyk::En, "angličtina (USA)");
        assert_eq!(z_langid(0x0809), Jazyk::En, "angličtina (Spojené kráľovstvo)");
        assert_eq!(z_langid(0x0407), Jazyk::En, "nemčina → angličtina");
        assert_eq!(z_langid(0x0415), Jazyk::En, "poľština → angličtina");
        assert_eq!(z_langid(0x040E), Jazyk::En, "maďarčina → angličtina");
        assert_eq!(z_langid(0x1B), Jazyk::Sk);
        assert_eq!(z_langid(0x05), Jazyk::Cs);
        assert_eq!(z_locale("sk_SK.UTF-8"), Jazyk::Sk);
        assert_eq!(z_locale("cs_CZ"), Jazyk::Cs);
        assert_eq!(z_locale("en_GB.UTF-8"), Jazyk::En);
        assert_eq!(z_locale("de_DE.UTF-8"), Jazyk::En);
        assert_eq!(z_locale("C"), Jazyk::En);
        assert_eq!(z_locale("sk_SK@euro"), Jazyk::Sk);
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn ulozenie_volby_jazyka() {
        assert_eq!(jazyk_z_volieb("jazyk=cs\r\n"), Some(Jazyk::Cs));
        assert_eq!(jazyk_z_volieb("# poznámka\njazyk = EN \n"), Some(Jazyk::En));
        assert_eq!(jazyk_z_volieb("jazyk=de\n"), None);
        assert_eq!(jazyk_z_volieb(""), None);
        // ostatné riadky ostanú, jazyk sa nahradí
        let t = volby_s_jazykom("ine=1\r\njazyk=sk\r\n", Jazyk::En);
        assert_eq!(t, "ine=1\r\njazyk=en\r\n");
        assert_eq!(volby_s_jazykom("", Jazyk::Cs), "jazyk=cs\r\n");
        // súbor: uloženie a načítanie, prepísanie voľby
        let d = std::env::temp_dir().join(format!("h97-zapisovac-{}", std::process::id()));
        let c = d.join("ORCHIDEA").join(SUBOR_VOLBY);
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(nacitaj_jazyk(&c), None, "bez súboru žiadna voľba");
        uloz_jazyk(&c, Jazyk::Cs).unwrap();
        assert_eq!(nacitaj_jazyk(&c), Some(Jazyk::Cs));
        uloz_jazyk(&c, Jazyk::En).unwrap();
        assert_eq!(nacitaj_jazyk(&c), Some(Jazyk::En));
        assert_eq!(std::fs::read_to_string(&c).unwrap().matches("jazyk=").count(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Trojice údajov karty Setup (sekcie a polia v nastavenie_krabicky.rs) majú všetky tri jazyky neprázdne.
    #[test]
    fn trojice_karty_setup_su_uplne() {
        use crate::nastavenie_krabicky::{POLIA, SEKCIE};
        for s in &SEKCIE {
            for t in s.nazov.iter().chain(&s.popis) {
                assert!(!t.trim().is_empty(), "sekcia {}: prázdny text", s.id);
            }
        }
        for p in &POLIA {
            for t in p.nazov.iter().chain(&p.napoveda) {
                assert!(!t.trim().is_empty(), "pole {}: prázdny text", p.id);
            }
        }
    }

    #[test]
    fn trojica_textov_setup() {
        let t = ["cs", "sk", "en"];
        assert_eq!([Jazyk::Cs.t(t), Jazyk::Sk.t(t), Jazyk::En.t(t)], t);
    }
}
