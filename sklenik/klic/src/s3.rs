//! **S3** – strana správcu systému (KLÍČ) pre vlastný klient domáceho mediálneho servera S3 (vlákno F, fáza S3-6;
//! rozhodnutia R429+). Podklad: súkromný dokument projektu `claude/lyra-s3.md`. **Meno aplikácie, adresu servera ani
//! prihlasovacie údaje nikde nepíšeme – len „S3“;** do zberača a záznamov ide najviac „S3: spárované áno/nie“.
//!
//! - **R429 úložisko na karte** – adresa servera a tokeny zariadenia ([`lyra_s3::Tokeny`]) v priečinku `S3/` na
//!   druhom oddiele FAT32 spúšťacieho disku, inak na prvom (ako R420; X96 = USB kľúč, vnútorná pamäť nikdy).
//!   Oddiel sa pripojí **len na čas čítania alebo zápisu** a len pre root (`uid=0`, `fmask=0177`, `dmask=0077`).
//!   FAT nemá práva ani premenovanie odolné voči výpadku (prepis cieľa sú dve zmeny adresára), preto **dva sloty**
//!   `meno-1` a `meno-2` s poradovým číslom a CRC-32: zápis ide do staršieho slotu, potom `fsync` súboru aj
//!   priečinka; čítanie vezme platný slot s vyšším číslom. Výpadok počas zápisu nechá predošlý obsah celý, nikdy
//!   pol zápisu. Zmazanie = značka „prázdne“ s vyšším číslom v oboch slotoch (staré tokeny sa neobjavia znova).
//!   Šifrovanie nie – kľúč z verejného kódu by bol len zdanie; zmiernenie: odhlásenie zariadenia na serveri.
//!   **Fakt protokolu:** ak krabička zhasne medzi odpoveďou na obnovu tokenov a dokončeným zápisom, ostanú staré
//!   tokeny a server zariadenie odhlási → nové párovanie kódom (zriedkavé, nedá sa obísť).
//! - **R430 profil schopností podľa dosky** ([`profil`]) – server S3 video neprekóduje, preto profil hlási len to,
//!   čo krabička naozaj prehrá: **tabuľka overených** podľa triedy dosky (čip z `orchidea-zariadenie`) – náš
//!   softvérový HEVC (vlákno B, limity #20 7374411633) a hardvérový H.264 (prehrávač A6) – a hardvér H.264 len
//!   vtedy, keď ho dekodér V4L2 naozaj ponúkne (`sklenik_v4l2::najdi`), najviac do jeho rozmerov. 4K nikde, HDR
//!   a Dolby Vision nie (tone mapping zatiaľ nie je), hardvérový HEVC a VP9 na S905X3 nie (neoverené). Zvuk: naše
//!   dekodéry (AC-3, FLAC, MP3, MP2, Opus) – AAC prekóduje server, kým nebude vlastný dekodér AAC; priechod
//!   zatiaľ nie. Každý riadok má zdroj: zmerané alebo hypotéza (súhrn do záznamu).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use lyra_s3::typy::{rozober_json, tokeny_json, tokeny_z_json};
use lyra_s3::{Tokeny, UlozenieTokenov};

use crate::sys;

/// Priečinok S3 na oddiele karty.
pub const PRIECINOK_NA_NOSICI: &str = "S3";
/// Kam KLÍČ oddiel na chvíľu pripojí.
const BOD_PRIPOJENIA: &str = "/run/sklenik/s3";
/// Voľby FAT: len root číta a píše (súbory 0600, priečinky 0700), zápis bez odkladu (`flush`).
const VOLBY_FAT_S3: &str = "flush,utf8,uid=0,gid=0,fmask=0177,dmask=0077";
/// Slot: značka, poradové číslo (u64), dĺžka údajov (u32), údaje, CRC-32 všetkého pred ním (u32); všetko LE.
const ZNACKA_SLOTU: &[u8; 4] = b"OS3\x01";
const HLAVICKA_SLOTU: usize = 4 + 8 + 4;
/// Najväčší obsah slotu – tokeny majú stovky bajtov, adresa servera desiatky.
const NAJVIAC_UDAJOV: usize = 64 * 1024;
/// Mená uložených položiek.
const TOKENY: &str = "tokeny";
const SERVER: &str = "server";
/// Najdlhšia adresa servera.
const NAJDLHSIA_ADRESA: usize = 200;

// ---------------------------------------------------------------------------------------------------------------
// R429: dva sloty s poradovým číslom a CRC-32
// ---------------------------------------------------------------------------------------------------------------

/// Kontrolný súčet CRC-32 (ISO 3309 – ten istý ako v PNG; `orchidea-pismo`).
fn crc32(d: &[u8]) -> u32 {
    orchidea_pismo::png::crc32(d)
}

/// Obsah slotu na zápis: hlavička, údaje, CRC-32.
fn zakoduj_slot(poradie: u64, udaje: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(HLAVICKA_SLOTU + udaje.len() + 4);
    v.extend_from_slice(ZNACKA_SLOTU);
    v.extend_from_slice(&poradie.to_le_bytes());
    v.extend_from_slice(&(udaje.len() as u32).to_le_bytes());
    v.extend_from_slice(udaje);
    let c = crc32(&v);
    v.extend_from_slice(&c.to_le_bytes());
    v
}

/// Platný slot → (poradové číslo, údaje); poškodený, neúplný alebo cudzí → `None`.
fn rozober_slot(d: &[u8]) -> Option<(u64, Vec<u8>)> {
    if d.len() < HLAVICKA_SLOTU + 4 || &d[..4] != ZNACKA_SLOTU {
        return None;
    }
    let poradie = u64::from_le_bytes(d[4..12].try_into().ok()?);
    let dlzka = u32::from_le_bytes(d[12..16].try_into().ok()?) as usize;
    if dlzka > NAJVIAC_UDAJOV || d.len() != HLAVICKA_SLOTU + dlzka + 4 {
        return None;
    }
    let (obsah, c) = d.split_at(HLAVICKA_SLOTU + dlzka);
    (crc32(obsah) == u32::from_le_bytes(c.try_into().ok()?))
        .then(|| (poradie, obsah[HLAVICKA_SLOTU..].to_vec()))
}

fn cesta_slotu(priecinok: &Path, meno: &str, i: u8) -> PathBuf {
    priecinok.join(format!("{meno}-{i}"))
}

/// Oba sloty: (číslo slotu, poradie, údaje) platných.
fn sloty(priecinok: &Path, meno: &str) -> io::Result<Vec<(u8, u64, Vec<u8>)>> {
    let mut v = Vec::new();
    for i in [1u8, 2] {
        let mut d = Vec::new();
        match File::open(cesta_slotu(priecinok, meno, i)) {
            Ok(f) => {
                f.take((HLAVICKA_SLOTU + NAJVIAC_UDAJOV + 4 + 1) as u64).read_to_end(&mut d)?;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        }
        if let Some((p, u)) = rozober_slot(&d) {
            v.push((i, p, u));
        }
    }
    Ok(v)
}

/// Platný obsah s vyšším poradovým číslom; `None` = nič, prázdne (zmazané) alebo oba sloty poškodené.
pub fn citaj_slot(priecinok: &Path, meno: &str) -> io::Result<Option<Vec<u8>>> {
    Ok(sloty(priecinok, meno)?.into_iter().max_by_key(|s| s.1).map(|s| s.2).filter(|u| !u.is_empty()))
}

/// Zapíše obsah do staršieho (alebo neplatného) slotu s poradovým číslom o 1 vyšším než najvyššie platné, `fsync`
/// súboru aj priečinka. Vráti nové poradové číslo.
pub fn zapis_slot(priecinok: &Path, meno: &str, udaje: &[u8]) -> io::Result<u64> {
    if udaje.len() > NAJVIAC_UDAJOV {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "priveľa údajov pre slot S3"));
    }
    let platne = sloty(priecinok, meno)?;
    let najnovsi = platne.iter().max_by_key(|s| s.1);
    let poradie = najnovsi.map_or(1, |s| s.1 + 1);
    // do slotu, ktorý NIE je najnovší platný (pri výpadku ostane najnovší celý)
    let ciel = match najnovsi {
        Some((1, ..)) => 2,
        _ => 1,
    };
    let mut f = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(cesta_slotu(priecinok, meno, ciel))?;
    f.write_all(&zakoduj_slot(poradie, udaje))?;
    f.sync_all()?;
    drop(f);
    // nové meno súboru (prvý zápis) musí prežiť výpadok – priečinok tiež; FAT/vfat to vie
    if let Ok(d) = File::open(priecinok) {
        let _ = d.sync_all();
    }
    Ok(poradie)
}

/// Zmaže obsah: značka „prázdne“ do oboch slotov (najprv starší, potom druhý), aby sa starý obsah neobjavil ani po
/// výpadku medzi zápismi.
pub fn zmaz_slot(priecinok: &Path, meno: &str) -> io::Result<()> {
    if sloty(priecinok, meno)?.is_empty() {
        return Ok(());
    }
    zapis_slot(priecinok, meno, &[])?;
    zapis_slot(priecinok, meno, &[])?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------
// R429: miesto na karte – pripojenie len na čas práce
// ---------------------------------------------------------------------------------------------------------------

/// Kde je priečinok S3: na krabičke oddiel karty pripojený len na čas práce, v skúškach obyčajný priečinok.
pub trait MiestoS3 {
    /// Pripraví priečinok S3 (pripojí oddiel, vytvorí `S3/`); pripojenie trvá, kým žije [`Otvorene`].
    fn otvor(&self) -> io::Result<Otvorene>;
}

/// Otvorený priečinok S3; pri zániku sa oddiel odpojí (jadro pritom zapíše všetko) a pustí sa zámok zápisu karty.
pub struct Otvorene {
    priecinok: PathBuf,
    bod: Option<String>,
    _zamok: Option<std::sync::MutexGuard<'static, ()>>,
}

impl Otvorene {
    pub fn priecinok(&self) -> &Path {
        &self.priecinok
    }
}

impl Drop for Otvorene {
    fn drop(&mut self) {
        if let Some(b) = &self.bod {
            let _ = sys::odpoj(b);
        }
    }
}

impl std::fmt::Debug for Otvorene {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Otvorene(pripojené: {})", self.bod.is_some())
    }
}

/// Obyčajný priečinok (skúšky, počítač).
#[derive(Debug, Clone)]
#[cfg_attr(not(test), allow(dead_code))] // použije ho zapojenie do Domova (S3-6 d)
pub struct Priecinok(pub PathBuf);

impl MiestoS3 for Priecinok {
    fn otvor(&self) -> io::Result<Otvorene> {
        fs::DirBuilder::new().recursive(true).mode(0o700).create(&self.0)?;
        Ok(Otvorene { priecinok: self.0.clone(), bod: None, _zamok: None })
    }
}

/// Oddiel karty: zoznam oddielov FAT v poradí (druhý FAT32, … , prvý). Použije sa oddiel, na ktorom už `S3/` je,
/// inak prvý, ktorý sa dá pripojiť.
#[derive(Debug, Clone)]
pub struct OddielKarty {
    pub oddiely: Vec<String>,
}

impl OddielKarty {
    /// Oddiely spúšťacieho disku (`mmcblk0`, `sda` …) v poradí R420.
    #[allow(dead_code)] // použije ho zapojenie do Domova (S3-6 d)
    pub fn spustacieho_disku(disk: &str) -> io::Result<OddielKarty> {
        let prvy = crate::zaznam::najdi_nosice(Some(disk))
            .into_iter()
            .find(|x| x.oddiel.starts_with(disk))
            .ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "prvý oddiel FAT spúšťacieho disku nie je")
        })?;
        Ok(OddielKarty {
            oddiely: crate::hybrid::oddiely_pre_hybrid(disk, &prvy).into_iter().map(|(o, _)| o).collect(),
        })
    }

    fn pripoj(oddiel: &str) -> io::Result<()> {
        let zariadenie = if oddiel.starts_with('/') { oddiel.to_string() } else { format!("/dev/{oddiel}") };
        sys::pripoj_s_volbami(
            &zariadenie,
            BOD_PRIPOJENIA,
            "vfat",
            sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC | sys::MS_NOATIME,
            VOLBY_FAT_S3,
        )
    }
}

impl MiestoS3 for OddielKarty {
    fn otvor(&self) -> io::Result<Otvorene> {
        // kontrola karty môže práve mazať značku nečistého odpojenia (≈ 1 s) – rovnaký zámok ako hybrid (R420)
        let zamok = crate::kontrola_karty::ZAPIS.lock().unwrap_or_else(|e| e.into_inner());
        fs::DirBuilder::new().recursive(true).mode(0o700).create(BOD_PRIPOJENIA)?;
        let mut prvy_pripojitelny = None;
        let mut chyba = io::Error::new(io::ErrorKind::NotFound, "žiadny oddiel FAT na karte");
        for o in &self.oddiely {
            match Self::pripoj(o) {
                Ok(()) => {
                    let ma = Path::new(BOD_PRIPOJENIA).join(PRIECINOK_NA_NOSICI).is_dir();
                    let _ = sys::odpoj(BOD_PRIPOJENIA);
                    if ma {
                        prvy_pripojitelny = Some(o.clone());
                        break;
                    }
                    prvy_pripojitelny.get_or_insert_with(|| o.clone());
                }
                Err(e) => chyba = e,
            }
        }
        let Some(o) = prvy_pripojitelny else { return Err(chyba) };
        Self::pripoj(&o)?;
        let p = Path::new(BOD_PRIPOJENIA).join(PRIECINOK_NA_NOSICI);
        if let Err(e) = fs::DirBuilder::new().mode(0o700).create(&p)
            && e.kind() != io::ErrorKind::AlreadyExists
        {
            let _ = sys::odpoj(BOD_PRIPOJENIA);
            return Err(e);
        }
        Ok(Otvorene { priecinok: p, bod: Some(BOD_PRIPOJENIA.into()), _zamok: Some(zamok) })
    }
}

// ---------------------------------------------------------------------------------------------------------------
// R429: tokeny a adresa servera
// ---------------------------------------------------------------------------------------------------------------

/// Tokeny zariadenia na karte – [`UlozenieTokenov`] pre klient [`lyra_s3::Klient`].
#[derive(Debug, Clone)]
pub struct TokenyNaKarte<M: MiestoS3> {
    miesto: M,
}

impl<M: MiestoS3> TokenyNaKarte<M> {
    pub fn nove(miesto: M) -> Self {
        TokenyNaKarte { miesto }
    }
}

impl<M: MiestoS3> UlozenieTokenov for TokenyNaKarte<M> {
    fn nacitaj(&mut self) -> io::Result<Option<Tokeny>> {
        let o = self.miesto.otvor()?;
        let Some(b) = citaj_slot(o.priecinok(), TOKENY)? else { return Ok(None) };
        let j = rozober_json(&b).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
        tokeny_z_json(&j)
            .map(Some)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "slot tokenov S3 bez tokenov"))
    }

    fn uloz(&mut self, t: &Tokeny) -> io::Result<()> {
        let o = self.miesto.otvor()?;
        zapis_slot(o.priecinok(), TOKENY, tokeny_json(t).zapis().as_bytes()).map(|_| ())
    }

    fn zmaz(&mut self) -> io::Result<()> {
        let o = self.miesto.otvor()?;
        zmaz_slot(o.priecinok(), TOKENY)
    }
}

/// Adresa servera, ako ju vlastník napíše (ovládačom R424 alebo USB klávesnicou): bez schémy → `http://`; len
/// tlačiteľné ASCII bez medzier, najviac 200 znakov, s menom hostiteľa.
pub fn over_adresu(a: &str) -> Result<String, &'static str> {
    let a = a.trim();
    if a.is_empty() {
        return Err("adresa servera je prázdna");
    }
    if !a.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("adresa servera smie mať len písmená, číslice a znaky bez medzier");
    }
    let s = if a.starts_with("http://") || a.starts_with("https://") {
        a.to_string()
    } else {
        format!("http://{a}")
    };
    if s.len() > NAJDLHSIA_ADRESA {
        return Err("adresa servera je pridlhá");
    }
    let hostitel = s.split_once("://").map_or("", |(_, z)| z.split(['/', '?', '#']).next().unwrap_or(""));
    if hostitel.is_empty() || hostitel.starts_with(':') {
        return Err("adresa servera nemá meno ani adresu počítača");
    }
    Ok(s)
}

/// Uložená adresa servera; `None` = ešte nezadaná.
pub fn adresa_servera(m: &impl MiestoS3) -> io::Result<Option<String>> {
    let o = m.otvor()?;
    Ok(citaj_slot(o.priecinok(), SERVER)?.and_then(|b| String::from_utf8(b).ok()))
}

/// Uloží adresu servera (po [`over_adresu`]).
pub fn uloz_adresu_servera(m: &impl MiestoS3, adresa: &str) -> io::Result<()> {
    let a = over_adresu(adresa).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let o = m.otvor()?;
    zapis_slot(o.priecinok(), SERVER, a.as_bytes()).map(|_| ())
}

/// Zabudne adresu servera aj tokeny (vlastník zmenil server alebo chce krabičku odpojiť od S3).
pub fn zabudni(m: &impl MiestoS3) -> io::Result<()> {
    let o = m.otvor()?;
    zmaz_slot(o.priecinok(), TOKENY)?;
    zmaz_slot(o.priecinok(), SERVER)
}

/// Riadok pre záznam a zberača – len áno/nie, nič z obsahu.
pub fn stav(m: &impl MiestoS3) -> String {
    let Ok(o) = m.otvor() else { return "S3: karta nedostupná".into() };
    let ano = |b: bool| if b { "áno" } else { "nie" };
    let server = citaj_slot(o.priecinok(), SERVER).ok().flatten().is_some();
    let tokeny = citaj_slot(o.priecinok(), TOKENY).ok().flatten().is_some();
    format!("S3: server zadaný {} · spárované {}", ano(server), ano(tokeny))
}

// ---------------------------------------------------------------------------------------------------------------
// R430: profil schopností podľa dosky
// ---------------------------------------------------------------------------------------------------------------

/// Trieda dosky podľa čipu (`ProfilHardveru::cip`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriedaDosky {
    /// BCM2837(B0) – RPi 3 B+ (03, 04, 07)
    Rpi3,
    /// BCM2711 – RPi 4, RPi 400 (05)
    Rpi4,
    /// BCM2712 – RPi 5 (06)
    Rpi5,
    /// Amlogic S905X3 (SM1) – ODROID C4 (01), X96 Max Plus (02)
    S905x3,
    /// iná doska – len opatrný profil
    Ina,
}

/// Trieda dosky z mena čipu (`orchidea_zariadenie::ProfilHardveru::cip`).
pub fn trieda_dosky(cip: Option<&str>) -> TriedaDosky {
    match cip.unwrap_or("") {
        c if c.starts_with("BCM2837") => TriedaDosky::Rpi3,
        c if c.starts_with("BCM2711") => TriedaDosky::Rpi4,
        c if c.starts_with("BCM2712") => TriedaDosky::Rpi5,
        c if c.contains("S905X3") || c == "Amlogic SM1" => TriedaDosky::S905x3,
        _ => TriedaDosky::Ina,
    }
}

/// Odkiaľ údaj v profile je.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zdroj {
    /// zmerané na doske (kde, čo)
    Zmerane(&'static str),
    /// hypotéza (dôvod)
    Hypoteza(&'static str),
}

/// Riadok tabuľky overených: kodek, rozmery, bitová hĺbka, hardvér (fourcc V4L2) alebo náš softvér, zdroj.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OverenyKodek {
    kodek: &'static str,
    sirka: u32,
    vyska: u32,
    bitov: u32,
    hardver: Option<u32>,
    zdroj: Zdroj,
}

const fn hevc(bitov: u32, zdroj: Zdroj) -> OverenyKodek {
    OverenyKodek { kodek: "hevc", sirka: 1920, vyska: 1080, bitov, hardver: None, zdroj }
}

const fn h264_hardver(zdroj: Zdroj) -> OverenyKodek {
    OverenyKodek {
        kodek: "h264",
        sirka: 1920,
        vyska: 1080,
        bitov: 8,
        hardver: Some(sklenik_v4l2::H264),
        zdroj,
    }
}

/// R430: tabuľka overených podľa triedy dosky (jeden riadok na kodek – profil servera má na kodek jeden záznam).
/// RPi 3 B+: Main 10 1080p ≈ 21 obr./s (< 24) a 720p 10 b sa jedným záznamom nedá vyjadriť popri 1080p 8 b →
/// HEVC len 8 bitov, kým Main 10 1080p nebude ≥ 24 obr./s (B). RPi 400 a 5: film A6 sa nespustí (E, 3. 12.) →
/// hardvérový H.264 nie; RPi 5 hardvér H.264 nemá.
fn overene(t: TriedaDosky) -> &'static [OverenyKodek] {
    match t {
        TriedaDosky::Rpi3 => &RPI3,
        TriedaDosky::S905x3 => &S905X3,
        TriedaDosky::Rpi4 => &RPI4,
        TriedaDosky::Rpi5 => &RPI5,
        TriedaDosky::Ina => &INA,
    }
}

const RPI3: [OverenyKodek; 2] = [
    hevc(8, Zdroj::Zmerane("B na 03: 1080p bežný ≈ 30, ťažký ≈ 24 obr./s")),
    h264_hardver(Zdroj::Zmerane("film A6 na 03 (bcm2835-codec)")),
];
const S905X3: [OverenyKodek; 2] = [
    hevc(10, Zdroj::Zmerane("B na 01: Main aj Main 10 1080p ≈ 35 obr./s")),
    h264_hardver(Zdroj::Zmerane("film A6 na 02 (meson-vdec)")),
];
const RPI4: [OverenyKodek; 1] =
    [hevc(10, Zdroj::Hypoteza("Cortex-A72 rýchlejší než A55 na 01 (35 obr./s); nezmerané"))];
const RPI5: [OverenyKodek; 1] =
    [hevc(10, Zdroj::Hypoteza("Cortex-A76 rýchlejší než A55 na 01 (35 obr./s); nezmerané"))];
const INA: [OverenyKodek; 1] = [OverenyKodek {
    kodek: "hevc",
    sirka: 1280,
    vyska: 720,
    bitov: 8,
    hardver: None,
    zdroj: Zdroj::Hypoteza("neznáma doska – opatrne"),
}];

/// Naše dekodéry zvuku (balík `media`) a najviac kanálov; LÝRA zmieša na toľko, koľko televízor prijme.
const ZVUK: [(&str, u32); 5] = [("ac3", 6), ("flac", 8), ("mp3", 2), ("mp2", 2), ("opus", 8)];

/// R430: profil schopností krabičky pre server S3 a súhrn do záznamu (bez adries a mien).
/// `dekoder` = hardvérový dekodér V4L2, ak ho krabička má (`sklenik_v4l2::najdi()`), `max_bitrate` z merania siete.
pub fn profil(
    t: TriedaDosky,
    dekoder: Option<&sklenik_v4l2::Dekoder>,
    max_bitrate: Option<u64>,
) -> (lyra_s3::Schopnosti, String) {
    let mut s =
        lyra_s3::Schopnosti::nove().kontajnery(&["mkv", "mp4", "webm", "ts"]).max_bitrate(max_bitrate);
    let mut suhrn = Vec::new();
    for k in overene(t) {
        let (mut sirka, mut vyska) = (k.sirka, k.vyska);
        let cesta = match k.hardver {
            Some(f) => {
                // hardvér len keď ho dekodér naozaj ponúka; rozmery najviac jeho maximum
                let Some(fmt) = dekoder.and_then(|d| d.formaty.iter().find(|x| x.fourcc == f)) else {
                    suhrn.push(format!("{} nie (dekodér V4L2 ho neponúka)", k.kodek));
                    continue;
                };
                if let Some((s_max, v_max)) = fmt.max {
                    sirka = sirka.min(s_max);
                    vyska = vyska.min(v_max);
                }
                format!("hardvér {}", dekoder.map_or("", |d| d.ovladac.as_str()))
            }
            None => "náš softvér".to_string(),
        };
        s = s.video(k.kodek, sirka, vyska, k.bitov);
        let zdroj = match k.zdroj {
            Zdroj::Zmerane(z) => format!("zmerané – {z}"),
            Zdroj::Hypoteza(z) => format!("hypotéza – {z}"),
        };
        suhrn.push(format!("{} {sirka}×{vyska} {} b ({cesta}; {zdroj})", k.kodek, k.bitov));
    }
    for (kodek, kanalov) in ZVUK {
        s = s.zvuk(kodek, kanalov);
    }
    let zvuk: Vec<String> = ZVUK.iter().map(|(k, n)| format!("{k} {n}")).collect();
    let tok = max_bitrate.map_or("bez obmedzenia".into(), |b| format!("{:.1} Mb/s", b as f64 / 1e6));
    let text = format!(
        "S3 profil ({t:?}): video {} · zvuk {} (AAC prekóduje server) · tok {tok}",
        suhrn.join(" · "),
        zvuk.join(", ")
    );
    (s, text)
}

/// R430: profil tejto krabičky – čip z `orchidea-zariadenie`, dekodér V4L2 z `/dev/video*`.
#[allow(dead_code)] // použije ho zapojenie do Domova (S3-6 d)
pub fn profil_tejto_krabicky(max_bitrate: Option<u64>) -> (lyra_s3::Schopnosti, String) {
    let hw = orchidea_zariadenie::nacitaj(Path::new("/"));
    let dekoder = sklenik_v4l2::najdi();
    profil(trieda_dosky(hw.cip.as_deref()), dekoder.as_ref(), max_bitrate)
}

// ---------------------------------------------------------------------------------------------------------------
// Skúška na skutočnom oddiele FAT (CI: obraz FAT32 cez loop) – `klic --s3-skuska /dev/loopN`
// ---------------------------------------------------------------------------------------------------------------

/// `klic --s3-skuska <zariadenie FAT>`: zápis a čítanie tokenov a adresy cez skutočné pripojenie vfat s voľbami
/// R429, práva súborov, výpadok počas zápisu (neúplný novší slot), zmazanie. Vráti kód procesu (0 = všetko OK).
pub fn skuska(argumenty: &[String]) -> i32 {
    let Some(zariadenie) = argumenty.iter().skip_while(|a| *a != "--s3-skuska").nth(1) else {
        eprintln!("použitie: klic --s3-skuska <zariadenie FAT>");
        return 2;
    };
    let m = OddielKarty { oddiely: vec![zariadenie.clone()] };
    let mut chyby = 0;
    let mut over = |ok: bool, t: &str| {
        println!("{} {t}", if ok { "OK:" } else { "CHYBA:" });
        if !ok {
            chyby += 1;
        }
    };
    let t1 = Tokeny {
        pristupovy: "skuska-pristup-1".into(),
        obnovovaci: "skuska-obnova-1".into(),
        plati_s: Some(3600),
        zariadenie: Some("skuska-zariadenie".into()),
        druh: Some("Bearer".into()),
        obnova_odoslana: false,
    };
    let t2 =
        Tokeny { pristupovy: "skuska-pristup-2".into(), obnovovaci: "skuska-obnova-2".into(), ..t1.clone() };
    let mut k = TokenyNaKarte::nove(m.clone());
    over(k.nacitaj().is_ok_and(|t| t.is_none()), "prázdna karta: žiadne tokeny");
    over(stav(&m) == "S3: server zadaný nie · spárované nie", &stav(&m));
    over(uloz_adresu_servera(&m, "10.0.0.5:8096").is_ok(), "adresa servera uložená");
    over(
        adresa_servera(&m).ok().flatten().as_deref() == Some("http://10.0.0.5:8096"),
        "adresa servera prečítaná",
    );
    over(k.uloz(&t1).is_ok() && k.uloz(&t2).is_ok(), "tokeny uložené dvakrát (oba sloty)");
    over(k.nacitaj().ok().flatten().as_ref() == Some(&t2), "prečítané najnovšie tokeny");
    // práva na vfat s voľbami R429 a výpadok počas zápisu: novší slot neúplný → predošlé tokeny celé
    match m.otvor() {
        Ok(o) => {
            use std::os::unix::fs::PermissionsExt;
            let rezim = |p: &Path| fs::metadata(p).map(|x| x.permissions().mode() & 0o777).unwrap_or(0);
            let (s1, s2) = (cesta_slotu(o.priecinok(), TOKENY, 1), cesta_slotu(o.priecinok(), TOKENY, 2));
            over(
                rezim(&s1) == 0o600 && rezim(o.priecinok()) == 0o700,
                "práva: súbory 0600, priečinok 0700 (root)",
            );
            let novsi = if citaj_jeden(&s2).is_some_and(|x| citaj_jeden(&s1).is_none_or(|y| x > y)) {
                s2
            } else {
                s1
            };
            let d = fs::read(&novsi).unwrap_or_default();
            over(fs::write(&novsi, &d[..d.len() / 2]).is_ok(), "napodobnený výpadok: novší slot neúplný");
        }
        Err(e) => over(false, &format!("pripojenie: {e}")),
    }
    over(k.nacitaj().ok().flatten().as_ref() == Some(&t1), "po výpadku predošlé tokeny celé");
    over(k.uloz(&t2).is_ok() && k.nacitaj().ok().flatten().as_ref() == Some(&t2), "ďalší zápis po výpadku");
    over(k.zmaz().is_ok() && k.nacitaj().is_ok_and(|t| t.is_none()), "zmazané tokeny sa neobjavia");
    over(zabudni(&m).is_ok() && adresa_servera(&m).is_ok_and(|a| a.is_none()), "zabudnutý server");
    println!("VÝSLEDOK: {}", if chyby == 0 { "OK".to_string() } else { format!("{chyby} chýb") });
    i32::from(chyby > 0)
}

/// Poradové číslo platného slotu (skúška).
fn citaj_jeden(p: &Path) -> Option<u64> {
    rozober_slot(&fs::read(p).ok()?).map(|s| s.0)
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn docasny(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("s3-{meno}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn slot_kodovanie() {
        let s = zakoduj_slot(7, b"abc");
        assert_eq!(rozober_slot(&s), Some((7, b"abc".to_vec())));
        assert_eq!(rozober_slot(&zakoduj_slot(1, b"")), Some((1, Vec::new())));
        // poškodenie: každý bajt, skrátenie, predĺženie, cudzí súbor
        for i in 0..s.len() {
            let mut z = s.clone();
            z[i] ^= 0x40;
            assert_eq!(rozober_slot(&z), None, "bajt {i}");
        }
        assert_eq!(rozober_slot(&s[..s.len() - 1]), None);
        let mut dlhy = s.clone();
        dlhy.push(0);
        assert_eq!(rozober_slot(&dlhy), None);
        assert_eq!(rozober_slot(b"{\"access_token\":\"x\"}"), None);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926, "CRC-32 kontrolná hodnota");
    }

    #[test]
    fn dva_sloty_a_vypadok() {
        let d = docasny("sloty");
        fs::create_dir_all(&d).unwrap();
        assert_eq!(citaj_slot(&d, "x").unwrap(), None);
        assert_eq!(zapis_slot(&d, "x", b"A").unwrap(), 1);
        assert_eq!(zapis_slot(&d, "x", b"B").unwrap(), 2);
        assert_eq!(zapis_slot(&d, "x", b"C").unwrap(), 3);
        assert_eq!(citaj_slot(&d, "x").unwrap().as_deref(), Some(&b"C"[..]));
        // C je v slote 1 (1 → 2 → 1), B v slote 2
        assert_eq!(citaj_jeden(&cesta_slotu(&d, "x", 1)), Some(3));
        assert_eq!(citaj_jeden(&cesta_slotu(&d, "x", 2)), Some(2));
        // výpadok počas zápisu D (do slotu 2): neúplný → ostane C
        let s = zakoduj_slot(4, b"D");
        fs::write(cesta_slotu(&d, "x", 2), &s[..s.len() - 3]).unwrap();
        assert_eq!(citaj_slot(&d, "x").unwrap().as_deref(), Some(&b"C"[..]));
        // ďalší zápis ide do poškodeného slotu 2, nie cez platné C
        assert_eq!(zapis_slot(&d, "x", b"E").unwrap(), 4);
        assert_eq!(citaj_jeden(&cesta_slotu(&d, "x", 1)), Some(3));
        assert_eq!(citaj_slot(&d, "x").unwrap().as_deref(), Some(&b"E"[..]));
        // oba poškodené → nič (nové párovanie), zápis začne odznova
        fs::write(cesta_slotu(&d, "x", 1), b"zle").unwrap();
        fs::write(cesta_slotu(&d, "x", 2), b"zle").unwrap();
        assert_eq!(citaj_slot(&d, "x").unwrap(), None);
        assert_eq!(zapis_slot(&d, "x", b"F").unwrap(), 1);
        assert_eq!(citaj_slot(&d, "x").unwrap().as_deref(), Some(&b"F"[..]));
        // zmazanie: značka v oboch slotoch, staré sa neobjaví ani keď druhý zápis „nestihne“
        zapis_slot(&d, "x", b"G").unwrap();
        zmaz_slot(&d, "x").unwrap();
        assert_eq!(citaj_slot(&d, "x").unwrap(), None);
        assert!(
            citaj_jeden(&cesta_slotu(&d, "x", 1)).is_some()
                && citaj_jeden(&cesta_slotu(&d, "x", 2)).is_some()
        );
        zapis_slot(&d, "x", b"H").unwrap();
        assert_eq!(citaj_slot(&d, "x").unwrap().as_deref(), Some(&b"H"[..]));
        // priveľa údajov
        assert!(zapis_slot(&d, "x", &vec![0u8; NAJVIAC_UDAJOV + 1]).is_err());
        // práva súborov 0600
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(cesta_slotu(&d, "x", 1)).unwrap().permissions().mode() & 0o777, 0o600);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn tokeny_a_server_v_priecinku() {
        let d = docasny("tokeny");
        let m = Priecinok(d.join("S3"));
        let mut k = TokenyNaKarte::nove(m.clone());
        assert_eq!(k.nacitaj().unwrap(), None);
        assert_eq!(stav(&m), "S3: server zadaný nie · spárované nie");
        let t = Tokeny {
            pristupovy: "a".into(),
            obnovovaci: "b".into(),
            plati_s: Some(900),
            zariadenie: Some("z".into()),
            druh: None,
            obnova_odoslana: true,
        };
        k.uloz(&t).unwrap();
        assert_eq!(k.nacitaj().unwrap(), Some(t.clone()));
        // obsah súboru nevypisuje Debug miesta ani stav
        assert!(!format!("{k:?}").contains("\"b\""));
        uloz_adresu_servera(&m, "  https://server.domov:8443/  ").unwrap();
        assert_eq!(adresa_servera(&m).unwrap().as_deref(), Some("https://server.domov:8443/"));
        assert_eq!(stav(&m), "S3: server zadaný áno · spárované áno");
        assert!(uloz_adresu_servera(&m, "").is_err());
        k.zmaz().unwrap();
        assert_eq!(k.nacitaj().unwrap(), None);
        zabudni(&m).unwrap();
        assert_eq!(adresa_servera(&m).unwrap(), None);
        // slot s cudzím JSON → chyba, nie tichý pád
        zapis_slot(&d.join("S3"), TOKENY, b"{\"nic\":1}").unwrap();
        assert!(k.nacitaj().is_err());
        let _ = fs::remove_dir_all(&d);
    }

    fn dekoder(ovladac: &str, formaty: &[(u32, Option<(u32, u32)>)]) -> sklenik_v4l2::Dekoder {
        sklenik_v4l2::Dekoder {
            cesta: "/dev/video10".into(),
            ovladac: ovladac.into(),
            karta: String::new(),
            formaty: formaty
                .iter()
                .map(|&(fourcc, max)| sklenik_v4l2::FormatDekodera { fourcc, popis: String::new(), max })
                .collect(),
        }
    }

    #[test]
    fn profil_podla_dosky() {
        assert_eq!(trieda_dosky(Some("BCM2837B0")), TriedaDosky::Rpi3);
        assert_eq!(trieda_dosky(Some("BCM2711")), TriedaDosky::Rpi4);
        assert_eq!(trieda_dosky(Some("BCM2712 D0")), TriedaDosky::Rpi5);
        assert_eq!(trieda_dosky(Some("Amlogic S905X3")), TriedaDosky::S905x3);
        assert_eq!(trieda_dosky(Some("Amlogic SM1")), TriedaDosky::S905x3);
        assert_eq!(trieda_dosky(None), TriedaDosky::Ina);
        let v = |s: &lyra_s3::Schopnosti| {
            s.video
                .iter()
                .map(|x| (x.kodek.clone(), x.max_sirka, x.max_vyska, x.max_bitova_hlbka))
                .collect::<Vec<_>>()
        };
        // RPi 3 B+ s bcm2835-codec (H.264 do 1920×1920): HEVC 8 b 1080p, H.264 1080p hardvérom
        let rpi = dekoder("bcm2835-codec", &[(sklenik_v4l2::H264, Some((1920, 1920)))]);
        let (s, t) = profil(TriedaDosky::Rpi3, Some(&rpi), Some(40_000_000));
        assert_eq!(v(&s), [("hevc".into(), 1920, 1080, 8), ("h264".into(), 1920, 1080, 8)]);
        assert_eq!(s.max_bitrate, Some(40_000_000));
        assert!(
            t.contains("hevc 1920×1080 8 b (náš softvér; zmerané") && t.contains("hardvér bcm2835-codec"),
            "{t}"
        );
        assert!(t.contains("tok 40.0 Mb/s") || t.contains("tok 40,0 Mb/s"), "{t}");
        // bez dekodéra V4L2 (ovládač chýba) → H.264 sa nehlási
        let (s, t) = profil(TriedaDosky::Rpi3, None, None);
        assert_eq!(v(&s), [("hevc".into(), 1920, 1080, 8)]);
        assert!(t.contains("h264 nie (dekodér V4L2 ho neponúka)") && t.contains("tok bez obmedzenia"), "{t}");
        // dekodér s menším maximom obmedzí rozmery
        let maly = dekoder("x", &[(sklenik_v4l2::H264, Some((1280, 720)))]);
        assert_eq!(v(&profil(TriedaDosky::S905x3, Some(&maly), None).0)[1], ("h264".into(), 1280, 720, 8));
        // S905X3: HEVC 10 b softvérom, hardvérový HEVC sa nehlási ani keď ho V4L2 ponúka
        let meson =
            dekoder("meson-vdec", &[(sklenik_v4l2::H264, None), (sklenik_v4l2::HEVC, Some((3840, 2160)))]);
        assert_eq!(
            v(&profil(TriedaDosky::S905x3, Some(&meson), None).0),
            [("hevc".into(), 1920, 1080, 10), ("h264".into(), 1920, 1080, 8)]
        );
        // RPi 400 a 5: len HEVC (hypotéza), H.264 nie
        let (s, t) = profil(TriedaDosky::Rpi4, Some(&rpi), None);
        assert_eq!(v(&s), [("hevc".into(), 1920, 1080, 10)]);
        assert!(t.contains("hypotéza"), "{t}");
        assert_eq!(v(&profil(TriedaDosky::Rpi5, None, None).0), [("hevc".into(), 1920, 1080, 10)]);
        assert_eq!(v(&profil(TriedaDosky::Ina, None, None).0), [("hevc".into(), 1280, 720, 8)]);
        // nikde 4K, HDR ani Dolby Vision; zvuk bez AAC, priechod prázdny
        for tr in
            [TriedaDosky::Rpi3, TriedaDosky::Rpi4, TriedaDosky::Rpi5, TriedaDosky::S905x3, TriedaDosky::Ina]
        {
            let (s, _) = profil(tr, Some(&meson), None);
            assert!(
                s.video.iter().all(|x| x.max_sirka <= 1920 && x.hdr.is_empty() && x.dv_profily.is_empty())
            );
            assert!(s.zvuk.iter().all(|z| z.kodek != "aac"));
            assert!(s.priechod_zvuku.is_empty());
            assert_eq!(s.zvuk.iter().find(|z| z.kodek == "ac3").map(|z| z.max_kanalov), Some(6));
            assert!(s.priamo && s.hls);
        }
    }

    #[test]
    fn adresa_servera_overenie() {
        assert_eq!(over_adresu("192.168.1.20:8096").unwrap(), "http://192.168.1.20:8096");
        assert_eq!(over_adresu("https://a.b").unwrap(), "https://a.b");
        assert_eq!(over_adresu(" http://x/api ").unwrap(), "http://x/api");
        assert!(over_adresu("").is_err());
        assert!(over_adresu("a b").is_err());
        assert!(over_adresu("http://").is_err());
        assert!(over_adresu("http://:80").is_err());
        assert!(over_adresu("čšť.sk").is_err());
        assert!(over_adresu(&"a".repeat(300)).is_err());
    }
}
