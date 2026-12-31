//! **Matroska a WebM** – čítačka kontajnera podľa RFC 9559 (Matroska) a RFC 8794 (EBML), etapa L1.
//!
//! - Pri otvorení sa prečíta hlavička EBML, `SeekHead`, `Info`, `Tracks` a `Cues` (cez `SeekHead` aj z konca
//!   súboru) – zhluky (`Cluster`) sa pri otvorení nečítajú.
//! - Pakety idú v poradí súboru: `SimpleBlock` aj `BlockGroup`, lacing Xiph, EBML aj pevný, odstránenie hlavičky
//!   (`ContentCompAlgo` 3), `DiscardPadding` (orezanie konca zvuku), zhluky s neznámou veľkosťou (živé toky).
//! - Rámce zbalené **zlib** (`ContentCompAlgo` 0) sa rozbalia: mkvmerge tak ukladá obrázkové titulky (PGS, VobSub).
//!   Rámec, ktorý sa rozbaliť nedá, sa vynechá.
//! - Posun podľa `Cues`; bez nich delením intervalu so synchronizáciou na ID zhluku a kontrolou jeho času.
//! - Poškodený zhluk sa preskočí – čítanie pokračuje ďalším nájdeným zhlukom a ďalšie pakety majú príznak
//!   prerušenia. Nikdy pád, alokácie len po kontrole voči [`Limity`] a zvyšku súboru.
//! - **Začiatok časovej osi** ([`Kontajner::zaciatok_ns`], H110): čas bloku = `Timestamp` zhluku + relatívny čas
//!   bloku − `CodecDelay` stopy (RFC 9559 §11.2 – čas prezentácie). Norma nežiada, aby prvý zhluk začínal na 0
//!   (výrez, prekódovanie od polohy, záznam vysielania) → pri otvorení sa prečítajú prvé bloky (najviac
//!   [`ZACIATOK_BAJTOV`] za prvým zhlukom, kým nie je známy prvý blok každej stopy obrazu a zvuku) a začiatok =
//!   najmenší čas ich prezentácie. Záporný čas (rámec sa dekóduje, ale neprehrá – §11.2) aj 0 = os od 0 (`None`).
//!   Mimo okna čítača (napr. `Cues` na konci) sa číta malými dávkami ([`ZACIATOK_DAVKA`], H114) – pri pokračovaní
//!   od polohy sa nečítajú zbytočne 4 MiB od prvého zhluku.

use crate::cas::{na_ns, z_ns, zakladna_z_ns};
use crate::kontajner::{FormatKontajnera, Kapitola, Kontajner, PolohaPaketu, Posun};
use crate::limity::Limity;
use crate::paket::Paket;
use crate::poradie::PodlaCasu;
use crate::stopa::{
    CisloPcm, DruhStopy, FarbaVidea, Kodek, ParametreVidea, ParametreZvuku, PopisPcm, PoradieBajtov, Stopa,
};
use crate::zdroj::{Citac, ZdrojBajtov};
use crate::znacky::{NAJVIAC_OBAL, Znacky};
use crate::zvuk::RozlozenieKanalov;
use orchidea_formaty::deflate::zlib_rozbal;
use orchidea_jadro::{Chyba, Vysledok, Zlomok};
use std::collections::{BTreeMap, VecDeque};

/// Identifikátory prvkov EBML a Matrosky (RFC 8794, RFC 9559) – s bitmi dĺžky, ako sú v súbore.
mod id {
    pub const EBML: u32 = 0x1A45_DFA3;
    pub const DOC_TYPE: u32 = 0x4282;
    pub const DOC_TYPE_READ_VERSION: u32 = 0x4285;
    pub const EBML_MAX_ID_LENGTH: u32 = 0x42F2;
    pub const EBML_MAX_SIZE_LENGTH: u32 = 0x42F3;
    pub const SEGMENT: u32 = 0x1853_8067;
    pub const SEEK_HEAD: u32 = 0x114D_9B74;
    pub const SEEK: u32 = 0x4DBB;
    pub const SEEK_ID: u32 = 0x53AB;
    pub const SEEK_POSITION: u32 = 0x53AC;
    pub const INFO: u32 = 0x1549_A966;
    pub const TIMESTAMP_SCALE: u32 = 0x2AD7B1;
    pub const DURATION: u32 = 0x4489;
    pub const TITLE: u32 = 0x7BA9;
    pub const TRACKS: u32 = 0x1654_AE6B;
    pub const TRACK_ENTRY: u32 = 0xAE;
    pub const TRACK_NUMBER: u32 = 0xD7;
    pub const TRACK_TYPE: u32 = 0x83;
    pub const FLAG_DEFAULT: u32 = 0x88;
    /// H199: RFC 9559 – `FlagForced`, `FlagHearingImpaired` (TrackEntry)
    pub const FLAG_FORCED: u32 = 0x55AA;
    pub const FLAG_HEARING_IMPAIRED: u32 = 0x55AB;
    pub const DEFAULT_DURATION: u32 = 0x23E383;
    pub const NAME: u32 = 0x536E;
    pub const LANGUAGE: u32 = 0x22B59C;
    pub const LANGUAGE_BCP47: u32 = 0x22B59D;
    pub const CODEC_ID: u32 = 0x86;
    pub const CODEC_PRIVATE: u32 = 0x63A2;
    pub const CODEC_DELAY: u32 = 0x56AA;
    pub const SEEK_PRE_ROLL: u32 = 0x56BB;
    pub const VIDEO: u32 = 0xE0;
    pub const PIXEL_WIDTH: u32 = 0xB0;
    pub const PIXEL_HEIGHT: u32 = 0xBA;
    pub const DISPLAY_WIDTH: u32 = 0x54B0;
    pub const DISPLAY_HEIGHT: u32 = 0x54BA;
    pub const COLOUR: u32 = 0x55B0;
    pub const MATRIX_COEFFICIENTS: u32 = 0x55B1;
    pub const BITS_PER_CHANNEL: u32 = 0x55B2;
    pub const RANGE: u32 = 0x55B9;
    pub const TRANSFER_CHARACTERISTICS: u32 = 0x55BA;
    pub const PRIMARIES: u32 = 0x55BB;
    pub const AUDIO: u32 = 0xE1;
    pub const SAMPLING_FREQUENCY: u32 = 0xB5;
    pub const OUTPUT_SAMPLING_FREQUENCY: u32 = 0x78B5;
    pub const CHANNELS: u32 = 0x9F;
    pub const BIT_DEPTH: u32 = 0x6264;
    pub const CONTENT_ENCODINGS: u32 = 0x6D80;
    pub const CONTENT_ENCODING: u32 = 0x6240;
    pub const CONTENT_ENCODING_SCOPE: u32 = 0x5032;
    pub const CONTENT_ENCODING_TYPE: u32 = 0x5033;
    pub const CONTENT_COMPRESSION: u32 = 0x5034;
    pub const CONTENT_COMP_ALGO: u32 = 0x4254;
    pub const CONTENT_COMP_SETTINGS: u32 = 0x4255;
    pub const CLUSTER: u32 = 0x1F43_B675;
    pub const TIMESTAMP: u32 = 0xE7;
    pub const SIMPLE_BLOCK: u32 = 0xA3;
    pub const BLOCK_GROUP: u32 = 0xA0;
    pub const BLOCK: u32 = 0xA1;
    pub const BLOCK_DURATION: u32 = 0x9B;
    pub const REFERENCE_BLOCK: u32 = 0xFB;
    pub const DISCARD_PADDING: u32 = 0x75A2;
    pub const CUES: u32 = 0x1C53_BB6B;
    // kapitoly (RFC 9559 5.1.7)
    pub const EDITION_ENTRY: u32 = 0x45B9;
    pub const EDITION_FLAG_DEFAULT: u32 = 0x45DB;
    pub const EDITION_FLAG_ORDERED: u32 = 0x45DD;
    pub const CHAPTER_ATOM: u32 = 0xB6;
    pub const CHAPTER_TIME_START: u32 = 0x91;
    pub const CHAPTER_FLAG_HIDDEN: u32 = 0x98;
    pub const CHAPTER_DISPLAY: u32 = 0x80;
    pub const CHAP_STRING: u32 = 0x85;
    pub const CUE_POINT: u32 = 0xBB;
    pub const CUE_TIME: u32 = 0xB3;
    pub const CUE_TRACK_POSITIONS: u32 = 0xB7;
    pub const CUE_TRACK: u32 = 0xF7;
    pub const CUE_CLUSTER_POSITION: u32 = 0xF1;
    pub const CUE_RELATIVE_POSITION: u32 = 0xF0;
    pub const CHAPTERS: u32 = 0x1043_A770;
    pub const TAGS: u32 = 0x1254_C367;
    pub const TAG: u32 = 0x7373;
    pub const TARGETS: u32 = 0x63C0;
    pub const TARGET_TYPE_VALUE: u32 = 0x68CA;
    pub const SIMPLE_TAG: u32 = 0x67C8;
    pub const TAG_NAME: u32 = 0x45A3;
    pub const TAG_STRING: u32 = 0x4487;
    pub const ATTACHMENTS: u32 = 0x1941_A469;
    pub const ATTACHED_FILE: u32 = 0x61A7;
    pub const FILE_DESCRIPTION: u32 = 0x467E;
    pub const FILE_NAME: u32 = 0x466E;
    pub const FILE_MEDIA_TYPE: u32 = 0x4660;
    pub const FILE_DATA: u32 = 0x465C;
}

/// Prvky najvyššej úrovne segmentu – ukončia zhluk s neznámou veľkosťou.
const UROVEN_1: [u32; 8] =
    [id::SEEK_HEAD, id::INFO, id::TRACKS, id::CUES, id::CHAPTERS, id::TAGS, id::ATTACHMENTS, id::CLUSTER];

/// Najviac prvkov najvyššej úrovne prejdených pri otvorení (súbor s miliónmi prázdnych prvkov sa neotvorí naveky).
const NAJVIAC_PRVKOV_PRI_OTVORENI: usize = 100_000;
/// Koľko bajtov najviac prehľadať pri hľadaní ďalšieho zhluku (synchronizácia po poškodení, posun bez Cues).
const NAJVIAC_HLADANIA: u64 = 64 << 20;

/// Hlavička prvku EBML.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Hlavicka {
    id: u32,
    /// `None` = neznáma veľkosť (všetky bity hodnoty sú 1).
    velkost: Option<u64>,
    dlzka: usize,
}

/// Dĺžka čísla s premenlivou dĺžkou podľa prvého bajtu (počet úvodných núl + 1).
fn dlzka_vint(prvy: u8) -> Option<usize> {
    if prvy == 0 { None } else { Some(prvy.leading_zeros() as usize + 1) }
}

/// Hlavička prvku zo začiatku `d`. `Ok(None)` = bajtov je málo (koniec súboru).
fn hlavicka(d: &[u8]) -> Vysledok<Option<Hlavicka>> {
    let Some(&a) = d.first() else { return Ok(None) };
    let n = dlzka_vint(a)
        .filter(|&n| n <= 4)
        .ok_or_else(|| Chyba::PoskodeneData("neplatné ID prvku EBML".into()))?;
    let Some(bajty_id) = d.get(..n) else { return Ok(None) };
    let id = bajty_id.iter().fold(0u32, |x, &b| (x << 8) | b as u32);
    let Some(&b) = d.get(n) else { return Ok(None) };
    let m = dlzka_vint(b).ok_or_else(|| Chyba::PoskodeneData("neplatná veľkosť prvku EBML".into()))?;
    let Some(bajty) = d.get(n..n + m) else { return Ok(None) };
    let maska = if m == 8 { u64::MAX >> 8 } else { (1u64 << (7 * m)) - 1 };
    let hodnota = bajty.iter().fold(0u64, |x, &c| (x << 8) | c as u64) & maska;
    let velkost = if hodnota == maska { None } else { Some(hodnota) };
    Ok(Some(Hlavicka { id, velkost, dlzka: n + m }))
}

/// Číslo s premenlivou dĺžkou bez bitu dĺžky (číslo stopy v bloku, veľkosti v lacingu EBML): (hodnota, dĺžka).
fn vint(d: &[u8]) -> Vysledok<(u64, usize)> {
    let chyba = || Chyba::PoskodeneData("neplatné číslo s premenlivou dĺžkou".into());
    let n = dlzka_vint(*d.first().ok_or_else(chyba)?).ok_or_else(chyba)?;
    let b = d.get(..n).ok_or_else(chyba)?;
    let maska = if n == 8 { u64::MAX >> 8 } else { (1u64 << (7 * n)) - 1 };
    Ok((b.iter().fold(0u64, |x, &c| (x << 8) | c as u64) & maska, n))
}

/// Prvky vnútri načítaného nadradeného prvku.
struct Prvky<'a> {
    d: &'a [u8],
    p: usize,
}

fn prvky(d: &[u8]) -> Prvky<'_> {
    Prvky { d, p: 0 }
}

impl<'a> Iterator for Prvky<'a> {
    type Item = Vysledok<(u32, &'a [u8])>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.p >= self.d.len() {
            return None;
        }
        let zvysok = &self.d[self.p..];
        let h = match hlavicka(zvysok) {
            Ok(Some(h)) => h,
            Ok(None) => {
                self.p = self.d.len();
                return Some(Err(Chyba::PoskodeneData("skrátený prvok EBML".into())));
            }
            Err(e) => {
                self.p = self.d.len();
                return Some(Err(e));
            }
        };
        let Some(v) =
            h.velkost.and_then(|v| usize::try_from(v).ok()).filter(|&v| v <= zvysok.len() - h.dlzka)
        else {
            self.p = self.d.len();
            return Some(Err(Chyba::PoskodeneData(format!("prvok {:X} presahuje nadradený prvok", h.id))));
        };
        let obsah = &zvysok[h.dlzka..h.dlzka + v];
        self.p += h.dlzka + v;
        Some(Ok((h.id, obsah)))
    }
}

fn uint(d: &[u8]) -> Vysledok<u64> {
    if d.len() > 8 {
        return Err(Chyba::PoskodeneData("celé číslo EBML dlhšie ako 8 B".into()));
    }
    Ok(d.iter().fold(0u64, |x, &b| (x << 8) | b as u64))
}

fn sint(d: &[u8]) -> Vysledok<i64> {
    let u = uint(d)?;
    if d.is_empty() {
        return Ok(0);
    }
    let s = 64 - 8 * d.len() as u32;
    Ok(((u << s) as i64) >> s)
}

fn float(d: &[u8]) -> Vysledok<f64> {
    match d.len() {
        0 => Ok(0.0),
        4 => Ok(f32::from_be_bytes([d[0], d[1], d[2], d[3]]) as f64),
        8 => Ok(f64::from_be_bytes([d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]])),
        n => Err(Chyba::PoskodeneData(format!("číslo s pohyblivou čiarkou s {n} B"))),
    }
}

fn text(d: &[u8]) -> String {
    let d = match d.iter().position(|&b| b == 0) {
        Some(i) => &d[..i],
        None => d,
    };
    String::from_utf8_lossy(d).into_owned()
}

/// Kodek podľa `CodecID` (kódy kodekov Matrosky).
fn kodek(codec_id: &str, bitov: Option<u8>) -> Kodek {
    let pcm = |poradie, cislo| {
        let b = bitov.unwrap_or(16).max(1);
        // 8-bitové PCM v Matroske je bez znamienka
        let cislo = if cislo == CisloPcm::SoZnamienkom && b <= 8 { CisloPcm::BezZnamienka } else { cislo };
        Kodek::Pcm(PopisPcm { bitov: b, bajtov: b.div_ceil(8), poradie, cislo })
    };
    match codec_id {
        "A_PCM/INT/LIT" => pcm(PoradieBajtov::MaloKoncove, CisloPcm::SoZnamienkom),
        "A_PCM/INT/BIG" => pcm(PoradieBajtov::VelkoKoncove, CisloPcm::SoZnamienkom),
        "A_PCM/FLOAT/IEEE" => pcm(PoradieBajtov::MaloKoncove, CisloPcm::Plavajuce),
        "A_FLAC" => Kodek::Flac,
        "A_OPUS" => Kodek::Opus,
        "A_MPEG/L1" => Kodek::MpegAudio { vrstva: 1 },
        "A_MPEG/L2" => Kodek::MpegAudio { vrstva: 2 },
        "A_MPEG/L3" => Kodek::MpegAudio { vrstva: 3 },
        "A_AC3" | "A_AC3/BSID9" | "A_AC3/BSID10" => Kodek::Ac3,
        "A_EAC3" => Kodek::Eac3,
        "A_TRUEHD" => Kodek::TrueHd,
        "A_VORBIS" => Kodek::Vorbis,
        "V_MPEG4/ISO/AVC" => Kodek::H264,
        "V_MPEGH/ISO/HEVC" => Kodek::Hevc,
        "V_AV1" => Kodek::Av1,
        "V_VP9" => Kodek::Vp9,
        "V_VP8" => Kodek::Vp8,
        "V_MJPEG" => Kodek::Mjpeg,
        "V_MPEG1" | "V_MPEG2" => Kodek::Mpeg2Video,
        "V_MPEG4/ISO/SP" | "V_MPEG4/ISO/ASP" | "V_MPEG4/ISO/AP" => Kodek::Mpeg4Cast2,
        // H193: WebVTT v Matroske/WebM (Matroska Codec Specifications) – text značky WebVTT ako textová stopa
        "S_TEXT/UTF8" | "S_TEXT/WEBVTT" | "D_WEBVTT/SUBTITLES" => Kodek::TextUtf8,
        "S_TEXT/ASS" | "S_TEXT/SSA" | "S_ASS" | "S_SSA" => Kodek::Ass,
        "S_HDMV/PGS" => Kodek::Pgs,
        "S_VOBSUB" => Kodek::VobSub,
        "S_DVBSUB" => Kodek::DvbTitulky,
        s if s.starts_with("A_AAC") => Kodek::Aac,
        s if s.starts_with("A_DTS") => Kodek::Dts,
        s => Kodek::Neznamy(s.to_string()),
    }
}

/// Údaje stopy potrebné pri čítaní blokov.
#[derive(Debug, Clone, Default)]
struct StavStopy {
    cislo: u64,
    /// Bajty odstránené z hlavičky každého rámca (`ContentCompAlgo` 3) – vrátia sa pred rámec.
    hlavicka: Vec<u8>,
    /// Rámce sú zbalené zlib (`ContentCompAlgo` 0).
    zlib: bool,
    /// Predvolené trvanie rámca (ns).
    trvanie_ns: Option<u64>,
    /// Ďalší paket je po posune alebo poškodení.
    prerusenie: bool,
    /// `CodecDelay` v tikoch – RFC 9559: odčíta sa od času každého rámca (čas, keď rámec naozaj zaznie).
    oneskorenie: i64,
    /// stopa prevzatá z AVI (`V_MS/VFW/FOURCC`) má časy v poradí toku, nie zobrazenia
    poradie: Option<PodlaCasu>,
}

/// Bod posunu z `Cues`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BodPosunu {
    cas: i64,
    stopa: u64,
    pozicia: u64,
    /// **H223:** `CueRelativePosition` – poloha bloku od začiatku údajov zhluku (čítanie jednej stopy)
    relativna: Option<u64>,
}

/// **H223:** dávka čítania jedného paketu podľa indexu ([`Kontajner::paket_na`]) – hlavička zhluku a blok titulkov
/// (na sieti jedna malá požiadavka s rozsahom, nie okno 4 MiB).
const DAVKA_PAKETU: usize = 4 << 10;

/// **H148:** najviac zhlukov späť pri posune bez Cues (hľadanie kľúčovej snímky pred cieľom).
const ZHLUKOV_SPAT: usize = 16;
/// H148: najviac paketov prečítaných v jednom zhluku pri hľadaní kľúča (H152: prvkov – hlavičiek blokov).
const NAJVIAC_PAKETOV_ZHLUKU: usize = 4096;
/// **H152 (nález H150 D2):** dávka čítania pri posune bez Cues (delenie aj hlavičky blokov) – na sieti jedna
/// požiadavka s rozsahom za čítanie.
const DAVKA_HLADANIA: usize = 64 << 10;
/// **H152 (nález H150 D2):** najviac bajtov, ktoré prečíta hľadanie kľúča späť (po prvom delení) – potom od zhluku
/// s cieľom (brána dekodéra počká na kľúč).
const NAJVIAC_HLADANIA_KLUCA_B: u64 = 8 << 20;
/// H152: najviac krokov po veľkosti zhluku (hlavička) od známeho zhluku k hľadanému pri kroku späť.
const KROKOV_PO_ZHLUKOCH: usize = 8;

/// Rozpracovaný zhluk.
#[derive(Debug, Clone, Copy)]
struct Zhluk {
    cas: Option<i64>,
    koniec: Option<u64>,
}

/// Čítačka Matroska / WebM.
#[derive(Debug)]
pub struct Mkv<Z> {
    c: Citac<Z>,
    limity: Limity,
    format: FormatKontajnera,
    stopy: Vec<Stopa>,
    stav: Vec<StavStopy>,
    zakladna: Zlomok,
    ns_na_tik: u64,
    segment: u64,
    koniec: u64,
    prvy_zhluk: Option<u64>,
    body: Vec<BodPosunu>,
    trvanie_ns: Option<i64>,
    p: u64,
    zhluk: Option<Zhluk>,
    fronta: VecDeque<Paket>,
    znacky: Option<Znacky>,
    kapitoly: Vec<Kapitola>,
    /// začiatok časovej osi ([`Kontajner::zaciatok_ns`]) – prvé bloky nie od 0
    zaciatok_ns: Option<i64>,
}

/// Koľko bajtov za prvým zhlukom najviac prečítať pri otvorení na určenie začiatku osi (prvá kľúčová snímka a zvuk
/// bývajú v prvých stovkách kB). Zvyčajne v okne čítača – žiadne čítanie navyše; inak malými dávkami
/// ([`ZACIATOK_DAVKA`]).
const ZACIATOK_BAJTOV: u64 = 2 << 20;

/// **H114 (H112 nález 3):** prvá dávka čítania pri určení začiatku, keď prvý zhluk nie je v okne čítača (`Cues` na
/// konci súboru cez `SeekHead` presunuli okno na koniec). Každé ďalšie čítanie s dvojnásobnou dávkou (najviac
/// pôvodná) – zvyčajne jedno čítanie 64 KiB namiesto 4 MiB; pri pokračovaní od polohy (posun hneď po otvorení) sa
/// predtým celá dávka od prvého zhluku prečítala zbytočne (pri S3 jedna požiadavka HTTP a 4 MiB navyše).
const ZACIATOK_DAVKA: usize = 64 << 10;

/// Výsledok čítania prvku zo súboru.
enum Prvok {
    Koniec,
    Hlavicka(Hlavicka),
}

impl<Z: ZdrojBajtov> Mkv<Z> {
    /// Otvorí súbor Matroska alebo WebM.
    pub fn otvor(zdroj: Z, limity: Limity) -> Vysledok<Mkv<Z>> {
        let mut m = Mkv {
            c: Citac::novy(zdroj, Citac::<Z>::PREDVOLENA_DAVKA),
            limity,
            format: FormatKontajnera::Matroska,
            stopy: Vec::new(),
            stav: Vec::new(),
            zakladna: zakladna_z_ns(1_000_000).unwrap_or(Zlomok::JEDNA),
            ns_na_tik: 1_000_000,
            segment: 0,
            koniec: 0,
            prvy_zhluk: None,
            body: Vec::new(),
            trvanie_ns: None,
            p: 0,
            zhluk: None,
            fronta: VecDeque::new(),
            znacky: None,
            kapitoly: Vec::new(),
            zaciatok_ns: None,
        };
        m.otvor_hlavicky()?;
        m.urci_zaciatok();
        Ok(m)
    }

    /// H110: začiatok časovej osi z prvých blokov (pozri popis modulu); potom späť na prvý zhluk – stav čítania
    /// ako po otvorení. Chyba v prvých blokoch začiatok len neurčí.
    fn urci_zaciatok(&mut self) {
        let od = self.p;
        let av: Vec<bool> =
            self.stopy.iter().map(|s| matches!(s.druh, DruhStopy::Video | DruhStopy::Zvuk)).collect();
        let mut prve: Vec<Option<i64>> = vec![None; self.stopy.len()];
        let mut paketov = 0;
        // H114: čítanie mimo okna malými dávkami (v okne sa dávka neuplatní – nič sa nečíta)
        let davka = self.c.davka();
        let mut mala = ZACIATOK_DAVKA.min(davka);
        self.c.nastav_davku(mala);
        let mut citani = self.c.statistika().0;
        while paketov < 10_000
            && self.p <= od.saturating_add(ZACIATOK_BAJTOV)
            && prve.iter().zip(&av).any(|(t, &av)| av && t.is_none())
        {
            let Ok(Some(p)) = self.dalsi_paket() else { break };
            paketov += 1;
            if prve[p.stopa].is_none() {
                prve[p.stopa] = p.pts.and_then(|t| na_ns(t, self.stopy[p.stopa].zakladna));
            }
            if self.c.statistika().0 != citani {
                citani = self.c.statistika().0;
                mala = mala.saturating_mul(2).min(davka);
                self.c.nastav_davku(mala);
            }
        }
        self.c.nastav_davku(davka);
        self.p = od;
        self.zabudni();
        let najmensi =
            |len_av: bool| prve.iter().zip(&av).filter(|&(_, &a)| !len_av || a).filter_map(|(t, _)| *t).min();
        self.zaciatok_ns = najmensi(true).or_else(|| najmensi(false)).filter(|&t| t > 0);
    }

    /// Čítač (štatistika čítaní – chladné čítanie).
    pub fn citac(&self) -> &Citac<Z> {
        &self.c
    }

    fn hlavicka_na(&mut self, p: u64) -> Vysledok<Prvok> {
        let d = self.c.bajty(p, 12)?;
        Ok(match hlavicka(d)? {
            None => Prvok::Koniec,
            Some(h) => Prvok::Hlavicka(h),
        })
    }

    /// Načíta obsah prvku celý (po kontrole limitu a zvyšku súboru).
    fn obsah(&mut self, p: u64, h: Hlavicka, limit: u64) -> Vysledok<Vec<u8>> {
        let v =
            h.velkost.ok_or_else(|| Chyba::PoskodeneData(format!("prvok {:X} má neznámu veľkosť", h.id)))?;
        let zaciatok = p + h.dlzka as u64;
        let zostava = self.c.dlzka().saturating_sub(zaciatok);
        let n = Limity { prvok: limit, ..self.limity }.over_prvok(v, zostava)?;
        Ok(self.c.presne(zaciatok, n)?.to_vec())
    }

    fn otvor_hlavicky(&mut self) -> Vysledok<()> {
        let Prvok::Hlavicka(h) = self.hlavicka_na(0)? else {
            return Err(Chyba::PoskodeneData("prázdny súbor".into()));
        };
        if h.id != id::EBML {
            return Err(Chyba::PoskodeneData("súbor nezačína hlavičkou EBML".into()));
        }
        let ebml = self.obsah(0, h, 64 << 10)?;
        let mut doc_type = String::from("matroska");
        for prvok in prvky(&ebml) {
            let (i, d) = prvok?;
            match i {
                id::DOC_TYPE => doc_type = text(d),
                id::DOC_TYPE_READ_VERSION if uint(d)? > 4 => {
                    return Err(Chyba::MimoRozsahu(format!(
                        "Matroska verzie na čítanie {} nie je podporená",
                        uint(d)?
                    )));
                }
                id::EBML_MAX_ID_LENGTH if uint(d)? > 4 => {
                    return Err(Chyba::MimoRozsahu("ID dlhšie ako 4 B".into()));
                }
                id::EBML_MAX_SIZE_LENGTH if uint(d)? > 8 => {
                    return Err(Chyba::MimoRozsahu("veľkosti dlhšie ako 8 B".into()));
                }
                _ => {}
            }
        }
        self.format = match doc_type.as_str() {
            "matroska" => FormatKontajnera::Matroska,
            "webm" => FormatKontajnera::WebM,
            d => return Err(Chyba::MimoRozsahu(format!("dokument EBML typu „{d}“ nie je Matroska"))),
        };
        // segment (pred ním smú byť len prvky Void)
        let mut p = h.dlzka as u64 + h.velkost.unwrap_or(0);
        loop {
            let Prvok::Hlavicka(h) = self.hlavicka_na(p)? else {
                return Err(Chyba::PoskodeneData("súbor nemá segment".into()));
            };
            if h.id == id::SEGMENT {
                self.segment = p + h.dlzka as u64;
                let dlzka = self.c.dlzka();
                self.koniec = h.velkost.map_or(dlzka, |v| self.segment.saturating_add(v).min(dlzka));
                break;
            }
            let v = h
                .velkost
                .ok_or_else(|| Chyba::PoskodeneData("prvok pred segmentom má neznámu veľkosť".into()))?;
            p = p.saturating_add(h.dlzka as u64).saturating_add(v);
        }
        self.prechod_segmentu()
    }

    /// Prejde prvky najvyššej úrovne segmentu po prvý zhluk; chýbajúce Info, Tracks a Cues dočíta cez SeekHead.
    fn prechod_segmentu(&mut self) -> Vysledok<()> {
        let (mut info, mut tracks, mut cues, mut znacky, mut prilohy) = (false, false, false, false, false);
        let mut kapitoly = false;
        let mut odkazy: Vec<(u32, u64)> = Vec::new();
        let mut p = self.segment;
        let mut prejdenych = 0;
        while p < self.koniec {
            prejdenych += 1;
            if prejdenych > NAJVIAC_PRVKOV_PRI_OTVORENI {
                return Err(Chyba::Limit("príliš veľa prvkov pred stopami".into()));
            }
            let Prvok::Hlavicka(h) = self.hlavicka_na(p)? else { break };
            match h.id {
                id::CLUSTER => {
                    self.prvy_zhluk.get_or_insert(p);
                    if tracks || h.velkost.is_none() {
                        break;
                    }
                }
                id::SEEK_HEAD => {
                    let d = self.obsah(p, h, self.limity.prvok)?;
                    odkazy.extend(seek_head(&d)?);
                }
                id::INFO => {
                    let d = self.obsah(p, h, self.limity.prvok)?;
                    self.citaj_info(&d)?;
                    info = true;
                }
                id::TRACKS => {
                    let d = self.obsah(p, h, self.limity.prvok)?;
                    self.citaj_stopy(&d)?;
                    tracks = true;
                }
                id::CUES => {
                    let d = self.obsah(p, h, self.limity.prvok.max(self.limity.index))?;
                    self.citaj_cues(&d)?;
                    cues = true;
                }
                id::TAGS => {
                    // chyba v značkách nebráni prehrávaniu
                    if let Ok(d) = self.obsah(p, h, self.limity.prvok) {
                        self.citaj_znacky(&d);
                    }
                    znacky = true;
                }
                id::ATTACHMENTS => {
                    self.citaj_prilohy(p, h);
                    prilohy = true;
                }
                id::CHAPTERS => {
                    // chyba v kapitolách nebráni prehrávaniu
                    if let Ok(d) = self.obsah(p, h, self.limity.prvok) {
                        self.kapitoly = kapitoly_matroska(&d);
                    }
                    kapitoly = true;
                }
                _ => {}
            }
            let Some(v) = h.velkost else { break };
            p = p.saturating_add(h.dlzka as u64).saturating_add(v);
        }
        for (i, poz) in odkazy {
            let hotovo = match i {
                id::INFO => info,
                id::TRACKS => tracks,
                id::CUES => cues,
                id::TAGS => znacky,
                id::ATTACHMENTS => prilohy,
                id::CHAPTERS => kapitoly,
                _ => true,
            };
            if hotovo {
                continue;
            }
            let p = self.segment.saturating_add(poz);
            let Ok(Prvok::Hlavicka(h)) = self.hlavicka_na(p) else { continue };
            if h.id != i {
                continue; // zlý odkaz – nevadí, len ho nepoužijeme
            }
            match i {
                id::INFO => {
                    let d = self.obsah(p, h, self.limity.prvok)?;
                    self.citaj_info(&d)?;
                    info = true;
                }
                id::TRACKS => {
                    let d = self.obsah(p, h, self.limity.prvok)?;
                    self.citaj_stopy(&d)?;
                    tracks = true;
                }
                id::TAGS => {
                    if let Ok(d) = self.obsah(p, h, self.limity.prvok) {
                        self.citaj_znacky(&d);
                    }
                    znacky = true;
                }
                id::ATTACHMENTS => {
                    self.citaj_prilohy(p, h);
                    prilohy = true;
                }
                id::CHAPTERS => {
                    if let Ok(d) = self.obsah(p, h, self.limity.prvok) {
                        self.kapitoly = kapitoly_matroska(&d);
                    }
                    kapitoly = true;
                }
                _ => {
                    // Cues na konci súboru: chyba v nich nebráni prehrávaniu (posun pôjde delením intervalu)
                    if let Ok(d) = self.obsah(p, h, self.limity.prvok.max(self.limity.index)) {
                        cues = self.citaj_cues(&d).is_ok();
                    }
                }
            }
        }
        if !tracks || self.stopy.is_empty() {
            return Err(Chyba::PoskodeneData("súbor Matroska nemá stopy".into()));
        }
        self.p = self.prvy_zhluk.unwrap_or(self.koniec);
        for (s, stopa) in self.stav.iter_mut().zip(&self.stopy) {
            s.prerusenie = true;
            s.oneskorenie = z_ns(stopa.oneskorenie_kodeku_ns, self.zakladna).unwrap_or(0);
        }
        Ok(())
    }

    /// Značky (RFC 9559 – Tags, Tag, Targets, SimpleTag): TagName a TagString priamych SimpleTag každej Tag
    /// (vnorené SimpleTag sú doplnky k nadradenej položke). `REPLAYGAIN_GAIN`/`REPLAYGAIN_PEAK`
    /// (`matroska_tags.xml`) sa podľa TargetTypeValue (≥ 50 album, inak skladba) prevedú na kľúče ReplayGain.
    fn citaj_znacky(&mut self, d: &[u8]) {
        let mut z = self.znacky.take().unwrap_or_default();
        for prvok in prvky(d) {
            let Ok((i, tag)) = prvok else { break };
            if i != id::TAG {
                continue;
            }
            let mut uroven = 50u64;
            let mut jednoduche = Vec::new();
            for p in prvky(tag) {
                let Ok((i, o)) = p else { break };
                match i {
                    id::TARGETS => {
                        for q in prvky(o) {
                            if let Ok((id::TARGET_TYPE_VALUE, v)) = q {
                                uroven = uint(v).unwrap_or(50);
                            }
                        }
                    }
                    id::SIMPLE_TAG => jednoduche.push(o),
                    _ => {}
                }
            }
            for st in jednoduche {
                let (mut meno, mut hodnota) = (None, None);
                for q in prvky(st) {
                    match q {
                        Ok((id::TAG_NAME, v)) => meno = Some(text(v)),
                        Ok((id::TAG_STRING, v)) => hodnota = Some(text(v)),
                        Ok(_) => {}
                        Err(_) => break,
                    }
                }
                let (Some(meno), Some(hodnota)) = (meno, hodnota) else { continue };
                let cast = if uroven >= 50 { "ALBUM" } else { "TRACK" };
                let meno = match meno.to_ascii_uppercase().as_str() {
                    "REPLAYGAIN_GAIN" => format!("REPLAYGAIN_{cast}_GAIN"),
                    "REPLAYGAIN_PEAK" => format!("REPLAYGAIN_{cast}_PEAK"),
                    _ => meno,
                };
                z.pridaj(&meno, &hodnota);
            }
        }
        self.znacky = (!z.je_prazdne()).then_some(z);
    }

    /// Obal z príloh (RFC 9559 – Attachments, AttachedFile; „Cover Art“ v `attachments.md`): súbory
    /// `cover.(jpg|png)`, `cover_land.*`, `small_cover.*`, `small_cover_land.*` (mená rozlišujú veľkosť písmen)
    /// v tomto poradí ako predná strana obalu (typ 3). Prílohy sa čítajú po prvkoch – dáta (napr. písma
    /// titulkov) sa načítajú len pri obale do [`NAJVIAC_OBAL`]. Chyba nebráni prehrávaniu.
    fn citaj_prilohy(&mut self, p: u64, h: Hlavicka) {
        let Some(velkost) = h.velkost else { return };
        let (mut q, koniec) = (p + h.dlzka as u64, (p + h.dlzka as u64).saturating_add(velkost));
        let mut obaly: Vec<(usize, String, String, Vec<u8>)> = Vec::new();
        for _ in 0..256 {
            if q >= koniec {
                break;
            }
            let Ok(Prvok::Hlavicka(a)) = self.hlavicka_na(q) else { break };
            let Some(v) = a.velkost else { break };
            if a.id == id::ATTACHED_FILE {
                let (mut r, k) = (q + a.dlzka as u64, (q + a.dlzka as u64).saturating_add(v));
                let (mut meno, mut mime, mut popis, mut data) =
                    (String::new(), String::new(), String::new(), None);
                while r < k {
                    let Ok(Prvok::Hlavicka(c)) = self.hlavicka_na(r) else { break };
                    let Some(cv) = c.velkost else { break };
                    match c.id {
                        id::FILE_NAME | id::FILE_MEDIA_TYPE | id::FILE_DESCRIPTION => {
                            let t = self.obsah(r, c, 4096).map(|d| text(&d)).unwrap_or_default();
                            match c.id {
                                id::FILE_NAME => meno = t,
                                id::FILE_MEDIA_TYPE => mime = t,
                                _ => popis = t,
                            }
                        }
                        id::FILE_DATA => data = Some((r, c)),
                        _ => {}
                    }
                    r = r.saturating_add(c.dlzka as u64).saturating_add(cv);
                }
                let poradie = ["cover.", "cover_land.", "small_cover.", "small_cover_land."]
                    .iter()
                    .position(|z| meno.starts_with(z) && [".jpg", ".png"].iter().any(|x| meno.ends_with(x)));
                if let (Some(poradie), Some((r, c))) = (poradie, data)
                    && let Ok(d) = self.obsah(r, c, NAJVIAC_OBAL as u64)
                {
                    obaly.push((poradie, mime, popis, d));
                }
            }
            q = q.saturating_add(a.dlzka as u64).saturating_add(v);
        }
        obaly.sort_by_key(|o| o.0);
        if !obaly.is_empty() {
            let z = self.znacky.get_or_insert_default();
            for (_, mime, popis, d) in obaly {
                z.pridaj_obal(&mime, 3, &popis, &d);
            }
        }
    }

    fn citaj_info(&mut self, d: &[u8]) -> Vysledok<()> {
        let mut trvanie = None;
        for prvok in prvky(d) {
            let (i, d) = prvok?;
            match i {
                id::TIMESTAMP_SCALE => {
                    let s = uint(d)?;
                    self.zakladna =
                        zakladna_z_ns(s).ok_or_else(|| Chyba::PoskodeneData("TimestampScale 0".into()))?;
                    self.ns_na_tik = s;
                }
                id::DURATION => trvanie = Some(float(d)?),
                // názov segmentu (RFC 9559 Info\Title) – značka TITLE pred značkami z Tags
                id::TITLE => self.znacky.get_or_insert_default().pridaj("TITLE", &text(d)),
                _ => {}
            }
        }
        self.trvanie_ns = trvanie
            .map(|t| t * self.ns_na_tik as f64)
            .filter(|t| t.is_finite() && *t >= 0.0 && *t < 9.0e18)
            .map(|t| t as i64);
        for s in &mut self.stopy {
            s.zakladna = self.zakladna;
        }
        Ok(())
    }

    fn citaj_stopy(&mut self, d: &[u8]) -> Vysledok<()> {
        for prvok in prvky(d) {
            let (i, d) = prvok?;
            if i != id::TRACK_ENTRY {
                continue;
            }
            self.limity.over_stopy(self.stopy.len() + 1)?;
            let (stopa, stav) = self.citaj_stopu(d)?;
            if self.stav.iter().any(|s| s.cislo == stav.cislo) {
                return Err(Chyba::PoskodeneData(format!("dve stopy s číslom {}", stav.cislo)));
            }
            self.stopy.push(stopa);
            self.stav.push(stav);
        }
        Ok(())
    }

    fn citaj_stopu(&self, d: &[u8]) -> Vysledok<(Stopa, StavStopy)> {
        let (mut cislo, mut typ, mut codec_id, mut privat) = (0u64, 0u64, String::new(), Vec::new());
        let (mut meno, mut jazyk, mut jazyk_bcp, mut predvolena) = (None, None, None, true);
        let (mut trvanie_ns, mut oneskorenie, mut predbeh) = (None, 0u64, 0u64);
        let (mut vynutena, mut pre_nepocujucich) = (false, false);
        let mut video: Option<ParametreVidea> = None;
        let (mut frekvencia, mut vystupna, mut kanalov, mut bitov) = (8000.0f64, None, 1u64, None);
        let mut je_zvuk = false;
        let mut hlavicka = Vec::new();
        // zbalené zlib: rámce a zvlášť konfigurácia kodeku
        let (mut zlib, mut zlib_privat) = (false, false);
        let mut nepodporene = None;
        for prvok in prvky(d) {
            let (i, d) = prvok?;
            match i {
                id::TRACK_NUMBER => cislo = uint(d)?,
                id::TRACK_TYPE => typ = uint(d)?,
                id::FLAG_DEFAULT => predvolena = uint(d)? != 0,
                id::FLAG_FORCED => vynutena = uint(d)? != 0,
                id::FLAG_HEARING_IMPAIRED => pre_nepocujucich = uint(d)? != 0,
                id::DEFAULT_DURATION => trvanie_ns = Some(uint(d)?).filter(|&t| t > 0),
                id::NAME => meno = Some(text(d)),
                id::LANGUAGE => jazyk = Some(text(d)),
                id::LANGUAGE_BCP47 => jazyk_bcp = Some(text(d)),
                id::CODEC_ID => codec_id = text(d),
                id::CODEC_PRIVATE => privat = d.to_vec(),
                id::CODEC_DELAY => oneskorenie = uint(d)?,
                id::SEEK_PRE_ROLL => predbeh = uint(d)?,
                id::VIDEO => video = Some(citaj_video(d)?),
                id::AUDIO => {
                    je_zvuk = true;
                    for prvok in prvky(d) {
                        let (i, d) = prvok?;
                        match i {
                            id::SAMPLING_FREQUENCY => frekvencia = float(d)?,
                            id::OUTPUT_SAMPLING_FREQUENCY => vystupna = Some(float(d)?),
                            id::CHANNELS => kanalov = uint(d)?,
                            id::BIT_DEPTH => bitov = Some(uint(d)?),
                            _ => {}
                        }
                    }
                }
                id::CONTENT_ENCODINGS => {
                    for prvok in prvky(d) {
                        let (i, d) = prvok?;
                        if i == id::CONTENT_ENCODING {
                            match citaj_kodovanie(d)? {
                                Kodovanie::OdstranenaHlavicka(h) => hlavicka = h,
                                Kodovanie::Zlib { ramce, privat } => (zlib, zlib_privat) = (ramce, privat),
                                Kodovanie::Nepodporene(s) => nepodporene = Some(s),
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if cislo == 0 {
            return Err(Chyba::PoskodeneData("stopa bez čísla".into()));
        }
        let bitov = bitov.and_then(|b| u8::try_from(b).ok()).filter(|b| (1..=64).contains(b));
        let mut privat = if zlib_privat { zlib_rozbal(&privat, NAJVIAC_PRIVAT)? } else { privat };
        let mut k = kodek(&codec_id, bitov);
        let mut poradie = None;
        if codec_id == "V_MS/VFW/FOURCC"
            && let Some(meno) = privat.get(16..20).and_then(|m| m.try_into().ok())
        {
            // súkromné údaje sú hlavička obrazu z AVI (40 bajtov) a za ňou konfigurácia kodeku
            k = crate::avi::kodek_obrazu(meno);
            poradie = PodlaCasu::pre(&k);
            privat.drain(..privat.len().min(40));
        }
        if let Some(s) = nepodporene {
            // stopa ostáva viditeľná, ale jej pakety dekodér nepozná
            k = Kodek::Neznamy(format!("{codec_id} ({s})"));
        }
        let mut stopa = Stopa::nova(cislo, k, self.zakladna);
        stopa.druh = match typ {
            1 => DruhStopy::Video,
            2 => DruhStopy::Zvuk,
            0x11 => DruhStopy::Titulky,
            _ => stopa.druh,
        };
        stopa.konfiguracia = privat;
        stopa.meno = meno;
        stopa.jazyk = jazyk_bcp.or(jazyk).or_else(|| Some("eng".into()));
        stopa.predvolena = predvolena;
        stopa.vynutena = vynutena;
        stopa.pre_nepocujucich = pre_nepocujucich;
        stopa.oneskorenie_kodeku_ns = i64::try_from(oneskorenie).unwrap_or(0);
        stopa.predbeh_posunu_ns = i64::try_from(predbeh).unwrap_or(0);
        if let Some(mut v) = video {
            v.snimkova_frekvencia = trvanie_ns.and_then(|t| crate::cas::typicka_frekvencia(t as i64));
            // 14. 12.: bez `DefaultDuration` frekvencia z časovania VUI v sade parametrov (`CodecPrivate`);
            // prekladanie (polia) vždy zo sady parametrov
            if let Some(s) = crate::sps::z_konfiguracie(&stopa.kodek, &stopa.konfiguracia) {
                v.snimkova_frekvencia = v.snimkova_frekvencia.or(s.snimkova_frekvencia);
                v.prekladane = s.prekladane;
            }
            stopa.video = Some(v);
        }
        if je_zvuk || stopa.druh == DruhStopy::Zvuk {
            let f = if stopa.kodek == Kodek::Opus { 48_000.0 } else { vystupna.unwrap_or(frekvencia) };
            let kanalov = u8::try_from(kanalov).unwrap_or(0).max(1);
            stopa.zvuk = Some(ParametreZvuku {
                frekvencia: if (1.0..4.0e9).contains(&f) { f.round() as u32 } else { 0 },
                kanalov,
                rozlozenie: RozlozenieKanalov::predvolene(kanalov).unwrap_or_default(),
                bitov,
            });
        }
        let stav = StavStopy { cislo, hlavicka, zlib, trvanie_ns, prerusenie: true, oneskorenie: 0, poradie };
        Ok((stopa, stav))
    }

    fn citaj_cues(&mut self, d: &[u8]) -> Vysledok<()> {
        let mut body = Vec::new();
        for prvok in prvky(d) {
            let (i, d) = prvok?;
            if i != id::CUE_POINT {
                continue;
            }
            let mut cas = None;
            let mut pozicie = Vec::new();
            for prvok in prvky(d) {
                let (i, d) = prvok?;
                match i {
                    id::CUE_TIME => cas = Some(uint(d)?),
                    id::CUE_TRACK_POSITIONS => {
                        let (mut stopa, mut poz, mut rel) = (0, None, None);
                        for prvok in prvky(d) {
                            let (i, d) = prvok?;
                            match i {
                                id::CUE_TRACK => stopa = uint(d)?,
                                id::CUE_CLUSTER_POSITION => poz = Some(uint(d)?),
                                id::CUE_RELATIVE_POSITION => rel = Some(uint(d)?),
                                _ => {}
                            }
                        }
                        if let Some(p) = poz {
                            pozicie.push((stopa, p, rel));
                        }
                    }
                    _ => {}
                }
            }
            let Some(cas) = cas.and_then(|c| i64::try_from(c).ok()) else { continue };
            for (stopa, p, relativna) in pozicie {
                let pozicia = self.segment.saturating_add(p);
                if pozicia < self.koniec {
                    self.limity.over_index(body.len() as u64 * 32, 32)?;
                    body.push(BodPosunu { cas, stopa, pozicia, relativna });
                }
            }
        }
        body.sort_by_key(|b| (b.stopa, b.cas, b.pozicia));
        self.body = body;
        Ok(())
    }

    fn index_stopy(&self, cislo: u64) -> Option<usize> {
        self.stav.iter().position(|s| s.cislo == cislo)
    }

    /// Nájde ďalší zhluk od `od` (ID zhluku, prijateľná veľkosť a prvý prvok `Timestamp`): (poloha, čas).
    fn hladaj_zhluk(&mut self, od: u64, do_: u64) -> Vysledok<Option<(u64, i64)>> {
        const KUS: usize = 64 << 10;
        let do_ = do_.min(self.koniec).min(od.saturating_add(NAJVIAC_HLADANIA));
        let mut p = od;
        while p + 4 <= do_ {
            let n = ((do_ - p) as usize).min(KUS + 3);
            let kus = self.c.bajty(p, n)?.to_vec();
            if kus.len() < 4 {
                break;
            }
            for i in 0..kus.len() - 3 {
                if kus[i..i + 4] != [0x1F, 0x43, 0xB6, 0x75] {
                    continue;
                }
                let q = p + i as u64;
                if let Some(cas) = self.over_zhluk(q)? {
                    return Ok(Some((q, cas)));
                }
            }
            p += (kus.len() - 3) as u64;
        }
        Ok(None)
    }

    /// Je na `q` platný zhluk? Vráti jeho čas.
    fn over_zhluk(&mut self, q: u64) -> Vysledok<Option<i64>> {
        let d = self.c.bajty(q, 64)?.to_vec();
        let Ok(Some(h)) = hlavicka(&d) else { return Ok(None) };
        if h.id != id::CLUSTER || h.velkost.is_some_and(|v| v > self.koniec.saturating_sub(q)) {
            return Ok(None);
        }
        let mut zvysok = &d[h.dlzka..];
        // nález H157: pred Timestamp smie byť CRC-32 (0xBF, RFC 8794 §11.3.1 – ffmpeg ho píše predvolene) alebo
        // Void (0xEC); preskočiť ich (najviac 2), inak by sa žiadny zhluk nenašiel a posun skočil na koniec súboru
        let mut t = None;
        for _ in 0..3 {
            let Ok(Some(x)) = hlavicka(zvysok) else { return Ok(None) };
            if x.id == 0xBF || x.id == 0xEC {
                let Some(v) = x.velkost.filter(|&v| v <= 16) else { return Ok(None) };
                let Some(dalej) = zvysok.get(x.dlzka + v as usize..) else { return Ok(None) };
                zvysok = dalej;
                continue;
            }
            t = Some(x);
            break;
        }
        let Some(t) = t else { return Ok(None) };
        let Some(v) = t.velkost.filter(|&v| t.id == id::TIMESTAMP && v <= 8) else { return Ok(None) };
        let Some(b) = zvysok.get(t.dlzka..t.dlzka + v as usize) else { return Ok(None) };
        Ok(uint(b).ok().and_then(|c| i64::try_from(c).ok()))
    }

    /// Po poškodení: pokračuj najbližším platným zhlukom za `p`.
    fn synchronizuj(&mut self, p: u64) -> Vysledok<()> {
        self.zhluk = None;
        for s in &mut self.stav {
            s.prerusenie = true;
        }
        self.p = match self.hladaj_zhluk(p + 1, self.koniec)? {
            Some((q, _)) => q,
            None => self.koniec,
        };
        Ok(())
    }

    /// Rozbor bloku (`SimpleBlock` alebo `Block` v `BlockGroup`) na pakety vo fronte.
    fn blok(&mut self, d: &[u8], pozicia: u64, skupina: Option<Skupina>) -> Vysledok<()> {
        let (cislo, n) = vint(d)?;
        let Some(ix) = self.index_stopy(cislo) else { return Ok(()) }; // blok neznámej stopy sa ignoruje
        let hlava = d.get(n..n + 3).ok_or_else(|| Chyba::PoskodeneData("skrátený blok".into()))?;
        let rel = i16::from_be_bytes([hlava[0], hlava[1]]) as i64;
        let priznaky = hlava[2];
        let telo = &d[n + 3..];
        let ramce = lacing(telo, (priznaky >> 1) & 3)?;
        let klucovy = match skupina {
            None => priznaky & 0x80 != 0,
            Some(s) => !s.referencia,
        };
        let zaklad = self
            .zhluk
            .and_then(|z| z.cas)
            .unwrap_or(0)
            .saturating_add(rel)
            .saturating_sub(self.stav[ix].oneskorenie);
        // trvanie rámca v ns: BlockDuration bloku delené počtom rámcov, inak DefaultDuration stopy
        let pocet = ramce.len() as u64;
        let trvanie_ns = skupina
            .and_then(|s| s.trvanie)
            .map(|t| (t as u128 * self.ns_na_tik as u128 / pocet as u128) as u64)
            .or(self.stav[ix].trvanie_ns);
        let tiky = |ns: u128| (ns + self.ns_na_tik as u128 / 2) / self.ns_na_tik as u128;
        let frekvencia = self.stopy[ix].zvuk.map(|z| z.frekvencia).unwrap_or(0);
        // čas k-teho rámca lacingu = čas bloku + súčet trvaní predošlých rámcov (presne v ns, potom k najbližšiemu
        // tiku); trvanie rámca z DefaultDuration, inak z kodeku, ak ho určuje sám rámec (Opus – TOC, RFC 6716)
        let opus = self.stopy[ix].kodek == Kodek::Opus;
        let mut odstup_ns: Option<u128> = Some(0);
        for (k, ramec) in ramce.iter().enumerate() {
            let posun = odstup_ns.and_then(|o| i64::try_from(tiky(o)).ok());
            let vlastne =
                trvanie_ns.or_else(|| if opus { crate::opus::trvanie_paketu_ns(ramec) } else { None });
            odstup_ns = match (odstup_ns, vlastne) {
                (Some(o), Some(t)) => Some(o + t as u128),
                _ => None,
            };
            let data = if self.stav[ix].zlib {
                let limit = usize::try_from(self.limity.prvok).unwrap_or(usize::MAX);
                // jeden poškodený rámec nesmie zastaviť čítanie ostatných stôp
                let Ok(d) = zlib_rozbal(ramec, limit) else {
                    self.stav[ix].prerusenie = true;
                    continue;
                };
                d
            } else {
                [&self.stav[ix].hlavicka, *ramec].concat()
            };
            let mut paket = Paket {
                stopa: ix,
                data,
                pts: posun.map(|p| zaklad.saturating_add(p)),
                dts: None,
                trvanie: vlastne.and_then(|t| i64::try_from(tiky(t as u128)).ok()),
                klucovy,
                prerusenie: std::mem::take(&mut self.stav[ix].prerusenie),
                orezat_zaciatok: 0,
                orezat_koniec: 0,
                pozicia,
            };
            if k + 1 == ramce.len()
                && let Some(ns) = skupina.and_then(|s| s.orezanie_ns).filter(|&ns| ns > 0 && frekvencia > 0)
            {
                let vzorky = (ns as u128 * frekvencia as u128 + 500_000_000) / 1_000_000_000;
                paket.orezat_koniec = u32::try_from(vzorky).unwrap_or(u32::MAX);
            }
            match &mut self.stav[ix].poradie {
                Some(o) => o.pridaj(paket, &mut self.fronta),
                None => self.fronta.push_back(paket),
            }
        }
        Ok(())
    }
}

/// Údaje `BlockGroup` okrem samotného bloku.
#[derive(Debug, Clone, Copy, Default)]
struct Skupina {
    trvanie: Option<u64>,
    referencia: bool,
    orezanie_ns: Option<i64>,
}

/// Najväčšia rozbalená konfigurácia kodeku.
const NAJVIAC_PRIVAT: usize = 16 << 20;

enum Kodovanie {
    OdstranenaHlavicka(Vec<u8>),
    /// Čo z dvojice rámce a konfigurácia kodeku je zbalené (`ContentEncodingScope`).
    Zlib {
        ramce: bool,
        privat: bool,
    },
    Nepodporene(String),
}

fn citaj_kodovanie(d: &[u8]) -> Vysledok<Kodovanie> {
    let (mut typ, mut algo, mut rozsah, mut nastavenie) = (0u64, 0u64, 1u64, Vec::new());
    for prvok in prvky(d) {
        let (i, d) = prvok?;
        match i {
            id::CONTENT_ENCODING_TYPE => typ = uint(d)?,
            id::CONTENT_ENCODING_SCOPE => rozsah = uint(d)?,
            id::CONTENT_COMPRESSION => {
                for prvok in prvky(d) {
                    let (i, d) = prvok?;
                    match i {
                        id::CONTENT_COMP_ALGO => algo = uint(d)?,
                        id::CONTENT_COMP_SETTINGS => nastavenie = d.to_vec(),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    Ok(match (typ, algo) {
        (0, 3) => Kodovanie::OdstranenaHlavicka(nastavenie),
        (0, 0) => Kodovanie::Zlib { ramce: rozsah & 1 != 0, privat: rozsah & 2 != 0 },
        (0, _) => Kodovanie::Nepodporene("nepodporená kompresia".into()),
        _ => Kodovanie::Nepodporene("šifrované".into()),
    })
}

fn citaj_video(d: &[u8]) -> Vysledok<ParametreVidea> {
    let mut v = ParametreVidea::default();
    let u32_ = |d: &[u8]| uint(d).map(|x| u32::try_from(x).unwrap_or(0));
    for prvok in prvky(d) {
        let (i, d) = prvok?;
        match i {
            id::PIXEL_WIDTH => v.sirka = u32_(d)?,
            id::PIXEL_HEIGHT => v.vyska = u32_(d)?,
            id::DISPLAY_WIDTH => v.zobrazena_sirka = Some(u32_(d)?),
            id::DISPLAY_HEIGHT => v.zobrazena_vyska = Some(u32_(d)?),
            id::COLOUR => v.farba = citaj_farbu(d, &mut v.bitov)?,
            _ => {}
        }
    }
    Ok(v)
}

fn citaj_farbu(d: &[u8], bitov: &mut Option<u8>) -> Vysledok<FarbaVidea> {
    let mut f = FarbaVidea::default();
    let u8_ = |d: &[u8]| uint(d).map(|x| u8::try_from(x).unwrap_or(2));
    for prvok in prvky(d) {
        let (i, d) = prvok?;
        match i {
            id::MATRIX_COEFFICIENTS => f.matica = u8_(d)?,
            id::TRANSFER_CHARACTERISTICS => f.prenos = u8_(d)?,
            id::PRIMARIES => f.zakladne = u8_(d)?,
            id::RANGE => {
                f.plny_rozsah = match uint(d)? {
                    1 => Some(false),
                    2 => Some(true),
                    _ => None,
                }
            }
            id::BITS_PER_CHANNEL => *bitov = u8::try_from(uint(d)?).ok().filter(|&b| b > 0),
            _ => {}
        }
    }
    Ok(f)
}

fn seek_head(d: &[u8]) -> Vysledok<Vec<(u32, u64)>> {
    let mut v = Vec::new();
    for prvok in prvky(d) {
        let (i, d) = prvok?;
        if i != id::SEEK {
            continue;
        }
        let (mut cielove, mut poz) = (None, None);
        for prvok in prvky(d) {
            let (i, d) = prvok?;
            match i {
                id::SEEK_ID => cielove = u32::try_from(uint(d)?).ok(),
                id::SEEK_POSITION => poz = Some(uint(d)?),
                _ => {}
            }
        }
        if let (Some(c), Some(p)) = (cielove, poz) {
            v.push((c, p));
        }
    }
    Ok(v)
}

/// Rozdelenie tela bloku na rámce podľa lacingu (0 žiadny, 1 Xiph, 2 pevný, 3 EBML – RFC 9559, kap. 10.3).
fn lacing(telo: &[u8], druh: u8) -> Vysledok<Vec<&[u8]>> {
    if druh == 0 {
        return Ok(vec![telo]);
    }
    let chyba = || Chyba::PoskodeneData("poškodený lacing bloku".into());
    let pocet = *telo.first().ok_or_else(chyba)? as usize + 1;
    let mut p = 1usize;
    let mut velkosti = Vec::with_capacity(pocet);
    match druh {
        1 => {
            for _ in 0..pocet - 1 {
                let mut v = 0usize;
                loop {
                    let b = *telo.get(p).ok_or_else(chyba)?;
                    p += 1;
                    v += b as usize;
                    if b != 255 {
                        break;
                    }
                }
                velkosti.push(v);
            }
        }
        3 if pocet > 1 => {
            let (prva, n) = vint(telo.get(p..).ok_or_else(chyba)?)?;
            p += n;
            let mut v = i64::try_from(prva).map_err(|_| chyba())?;
            velkosti.push(usize::try_from(v).map_err(|_| chyba())?);
            for _ in 1..pocet - 1 {
                let (r, n) = vint(telo.get(p..).ok_or_else(chyba)?)?;
                p += n;
                // rozdiel so znamienkom: hodnota − (2^(7n−1) − 1)
                let rozdiel = r as i64 - ((1i64 << (7 * n - 1)) - 1);
                v = v.checked_add(rozdiel).filter(|&x| x >= 0).ok_or_else(chyba)?;
                velkosti.push(v as usize);
            }
        }
        3 => {}
        _ => {
            let zvysok = telo.len() - p;
            if !zvysok.is_multiple_of(pocet) {
                return Err(chyba());
            }
            velkosti.resize(pocet - 1, zvysok / pocet);
        }
    }
    let spolu: usize = velkosti.iter().try_fold(0usize, |a, &v| a.checked_add(v)).ok_or_else(chyba)?;
    let posledna = telo.len().checked_sub(p).and_then(|z| z.checked_sub(spolu)).ok_or_else(chyba)?;
    velkosti.push(posledna);
    let mut ramce = Vec::with_capacity(pocet);
    for v in velkosti {
        ramce.push(&telo[p..p + v]);
        p += v;
    }
    Ok(ramce)
}

/// Kapitoly z prvku `Chapters` (RFC 9559 5.1.7, 20.1–20.2): vydanie s `EditionFlagDefault`, inak prvé; usporiadané
/// vydania (`EditionFlagOrdered` – iné poradie prehrávania) sa ako značky nepoužijú. Vnorené kapitoly sa zaradia
/// medzi ostatné, skryté (`ChapterFlagHidden`) sa vynechajú. `ChapterTimeStart` je v ns (Matroska Ticks, nie
/// v tikoch `TimestampScale`).
fn kapitoly_matroska(d: &[u8]) -> Vec<Kapitola> {
    let vydania: Vec<&[u8]> =
        prvky(d).map_while(Result::ok).filter(|(i, _)| *i == id::EDITION_ENTRY).map(|(_, o)| o).collect();
    let priznak = |v: &[u8], meno: u32| {
        prvky(v).map_while(Result::ok).any(|(i, o)| i == meno && uint(o).is_ok_and(|x| x == 1))
    };
    let Some(vydanie) =
        vydania.iter().find(|v| priznak(v, id::EDITION_FLAG_DEFAULT)).or(vydania.first()).copied()
    else {
        return Vec::new();
    };
    if priznak(vydanie, id::EDITION_FLAG_ORDERED) {
        return Vec::new();
    }
    let mut v = Vec::new();
    fn atomy(d: &[u8], hlbka: u32, v: &mut Vec<Kapitola>) {
        for (i, o) in prvky(d).map_while(Result::ok) {
            if i != id::CHAPTER_ATOM || v.len() >= NAJVIAC_KAPITOL || hlbka > 8 {
                continue;
            }
            let (mut od, mut skryta, mut nazov) = (None, false, None);
            for (j, p) in prvky(o).map_while(Result::ok) {
                match j {
                    id::CHAPTER_TIME_START => od = uint(p).ok(),
                    id::CHAPTER_FLAG_HIDDEN => skryta = uint(p).is_ok_and(|x| x == 1),
                    id::CHAPTER_DISPLAY if nazov.is_none() => {
                        nazov = prvky(p)
                            .map_while(Result::ok)
                            .find(|(k, _)| *k == id::CHAP_STRING)
                            .map(|(_, t)| text(t).trim().to_string())
                            .filter(|t| !t.is_empty());
                    }
                    _ => {}
                }
            }
            if !skryta && let Some(od) = od.and_then(|x| i64::try_from(x).ok()) {
                v.push(Kapitola { od_ns: od, nazov });
                // vnorené kapitoly (20.2.3) – len pri viditeľnom rodičovi
                atomy(o, hlbka + 1, v);
            }
        }
    }
    atomy(vydanie, 0, &mut v);
    v.sort_by_key(|k| k.od_ns);
    v
}

/// Najviac kapitol (ochrana pred obrovským zoznamom).
const NAJVIAC_KAPITOL: usize = 1000;

impl<Z: ZdrojBajtov> Kontajner for Mkv<Z> {
    fn znacky(&self) -> Option<&Znacky> {
        self.znacky.as_ref()
    }

    fn kapitoly(&self) -> &[Kapitola] {
        &self.kapitoly
    }

    /// **H223:** body `Cues` stopy s polohou bloku v zhluku (`CueRelativePosition` – mkvmerge ich píše pre každý
    /// blok titulkov). Bod bez nej = `None` (index stopu celú nepokrýva).
    fn polohy_stopy(&self, stopa: usize) -> Option<Vec<PolohaPaketu>> {
        let cislo = self.stav.get(stopa)?.cislo;
        let body: Vec<&BodPosunu> = self.body.iter().filter(|b| b.stopa == cislo).collect();
        if body.is_empty() {
            return None;
        }
        let mut v = body
            .iter()
            .map(|b| {
                Some(PolohaPaketu {
                    cas_ns: na_ns(b.cas, self.zakladna)?,
                    pozicia: b.pozicia,
                    vnutri: b.relativna?,
                    velkost: None,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        v.sort();
        v.dedup();
        Some(v)
    }

    fn paket_na(&mut self, stopa: usize, poloha: &PolohaPaketu) -> Vysledok<Option<Paket>> {
        if stopa >= self.stav.len() {
            return Err(Chyba::Chybajuce("stopa nie je v súbore".into()));
        }
        let davka = self.c.davka();
        self.c.nastav_davku(DAVKA_PAKETU);
        let zhluk = self.zhluk.take();
        let fronta = std::mem::take(&mut self.fronta);
        let prerusenie = self.stav[stopa].prerusenie;
        let r = self.blok_na(poloha);
        let nove = std::mem::replace(&mut self.fronta, fronta);
        self.zhluk = zhluk;
        self.stav[stopa].prerusenie = prerusenie;
        self.c.nastav_davku(davka);
        r?;
        Ok(nove.into_iter().find(|p| p.stopa == stopa))
    }

    fn format(&self) -> FormatKontajnera {
        self.format
    }

    fn stopy(&self) -> &[Stopa] {
        &self.stopy
    }

    fn trvanie_ns(&self) -> Option<i64> {
        self.trvanie_ns
    }

    fn zaciatok_ns(&self) -> Option<i64> {
        self.zaciatok_ns
    }

    fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
        if let Some(p) = self.citaj_paket()? {
            return Ok(Some(p));
        }
        for o in self.stav.iter_mut().filter_map(|s| s.poradie.as_mut()) {
            o.uzavri(&mut self.fronta);
        }
        Ok(self.fronta.pop_front())
    }

    fn posun(&mut self, ciel_ns: i64, sposob: Posun) -> Vysledok<i64> {
        let predbeh = match sposob {
            Posun::KlucovyPred => 0,
            Posun::Presny | Posun::KlucBlizko => {
                self.stopy.iter().map(|s| s.predbeh_posunu_ns).max().unwrap_or(0)
            }
        };
        let ciel = z_ns(ciel_ns.saturating_sub(predbeh).max(0), self.zakladna).unwrap_or(0);
        // stopa, podľa ktorej sa posúva: prvé video, inak prvá stopa s bodmi posunu
        let cislo = self
            .stopy
            .iter()
            .find(|s| s.druh == DruhStopy::Video)
            .or_else(|| self.stopy.first())
            .map(|s| s.cislo)
            .unwrap_or(0);
        let cislo = if self.body.iter().any(|b| b.stopa == cislo) {
            Some(cislo)
        } else {
            self.body.first().map(|b| b.stopa)
        };
        let (pozicia, cas) = match cislo {
            Some(c) => {
                let body: Vec<_> = self.body.iter().filter(|b| b.stopa == c).collect();
                let mut i = body.partition_point(|b| b.cas <= ciel).saturating_sub(1);
                // H195: pretáčanie – bod posunu (kľúč z `Cues`) najbližší cieľu do 1 s, pred ním aj za ním
                if sposob == Posun::KlucBlizko {
                    let z = z_ns(ciel_ns.max(0), self.zakladna).unwrap_or(0);
                    let j = body.partition_point(|b| b.cas <= z);
                    let ns = |k: usize| body.get(k).and_then(|b| na_ns(b.cas, self.zakladna));
                    match crate::kontajner::blizky_kluc(j.checked_sub(1).and_then(ns), ns(j), ciel_ns) {
                        Some(false) => i = j - 1,
                        Some(true) => i = j,
                        None => {}
                    }
                }
                (body[i].pozicia, body[i].cas)
            }
            None => self.posun_delenim_ku_klucu(ciel)?,
        };
        self.p = pozicia;
        self.zabudni();
        Ok(na_ns(cas, self.zakladna).unwrap_or(0))
    }
}

impl<Z: ZdrojBajtov> Mkv<Z> {
    /// Čítanie pokračuje odinakiaľ.
    fn zabudni(&mut self) {
        self.zhluk = None;
        self.fronta.clear();
        for s in &mut self.stav {
            s.prerusenie = true;
            if let Some(o) = &mut s.poradie {
                o.vynuluj();
            }
        }
    }

    /// Ďalší paket v poradí súboru; `None` = koniec.
    fn citaj_paket(&mut self) -> Vysledok<Option<Paket>> {
        loop {
            if let Some(p) = self.fronta.pop_front() {
                return Ok(Some(p));
            }
            if self.p >= self.koniec {
                return Ok(None);
            }
            if let Some(Zhluk { koniec: Some(k), .. }) = self.zhluk
                && self.p >= k
            {
                self.zhluk = None;
            }
            let p = self.p;
            let h = match self.hlavicka_na(p) {
                Ok(Prvok::Hlavicka(h)) => h,
                Ok(Prvok::Koniec) => return Ok(None), // skrátený súbor – koniec, nie chyba
                Err(Chyba::VstupVystup(e)) => return Err(Chyba::VstupVystup(e)),
                Err(_) => {
                    self.synchronizuj(p)?;
                    continue;
                }
            };
            let zaciatok = p + h.dlzka as u64;
            if h.id == id::CLUSTER {
                let koniec = h.velkost.map(|v| zaciatok.saturating_add(v).min(self.koniec));
                self.zhluk = Some(Zhluk { cas: None, koniec });
                self.p = zaciatok;
                continue;
            }
            if UROVEN_1.contains(&h.id) {
                self.zhluk = None;
            }
            let Some(v) = h.velkost else {
                self.synchronizuj(p)?;
                continue;
            };
            let koniec_prvku = zaciatok.saturating_add(v);
            let hranica = self.zhluk.and_then(|z| z.koniec).unwrap_or(self.koniec);
            if self.zhluk.is_some() && koniec_prvku > hranica {
                self.synchronizuj(p)?;
                continue;
            }
            self.p = koniec_prvku;
            if self.zhluk.is_none() {
                continue; // prvok najvyššej úrovne mimo zhlukov (Cues, Tags, Void …)
            }
            match h.id {
                id::TIMESTAMP => match self.obsah(p, h, 8) {
                    Ok(d) => {
                        if let Some(z) = &mut self.zhluk {
                            z.cas = uint(&d).ok().and_then(|c| i64::try_from(c).ok());
                        }
                    }
                    Err(Chyba::VstupVystup(e)) => return Err(Chyba::VstupVystup(e)),
                    Err(_) => self.synchronizuj(p)?,
                },
                id::SIMPLE_BLOCK | id::BLOCK_GROUP => {
                    let d = match self.obsah(p, h, self.limity.paket) {
                        Ok(d) => d,
                        Err(Chyba::VstupVystup(e)) => return Err(Chyba::VstupVystup(e)),
                        Err(_) => {
                            self.synchronizuj(p)?;
                            continue;
                        }
                    };
                    let r = if h.id == id::SIMPLE_BLOCK {
                        self.blok(&d, zaciatok, None)
                    } else {
                        self.skupina(&d, zaciatok)
                    };
                    if r.is_err() {
                        // poškodený blok sa preskočí, ostatné pokračujú
                        for s in &mut self.stav {
                            s.prerusenie = true;
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// **H223:** blok z polohy indexu do fronty: hlavička zhluku a jeho `Timestamp` (prvé prvky zhluku – pred
    /// blokmi, RFC 9559 §5.1.3), potom blok na `CueRelativePosition` od začiatku údajov zhluku.
    fn blok_na(&mut self, poloha: &PolohaPaketu) -> Vysledok<()> {
        let Prvok::Hlavicka(h) = self.hlavicka_na(poloha.pozicia)? else { return Ok(()) };
        if h.id != id::CLUSTER {
            return Err(Chyba::PoskodeneData("index neukazuje na zhluk".into()));
        }
        let udaje = poloha.pozicia + h.dlzka as u64;
        let koniec = h.velkost.map(|v| udaje.saturating_add(v).min(self.koniec));
        let mut cas = None;
        let mut p = udaje;
        // pred `Timestamp` môže byť `CRC-32` či `Void`
        for _ in 0..4 {
            let Prvok::Hlavicka(x) = self.hlavicka_na(p)? else { break };
            if x.id == id::TIMESTAMP {
                cas = i64::try_from(uint(&self.obsah(p, x, 8)?)?).ok();
                break;
            }
            match x.velkost {
                Some(v) if !matches!(x.id, id::SIMPLE_BLOCK | id::BLOCK_GROUP) => {
                    p = p.saturating_add(x.dlzka as u64).saturating_add(v)
                }
                _ => break,
            }
        }
        let q = udaje.saturating_add(poloha.vnutri);
        if koniec.is_some_and(|k| q >= k) {
            return Err(Chyba::PoskodeneData("poloha bloku je za koncom zhluku".into()));
        }
        let Prvok::Hlavicka(b) = self.hlavicka_na(q)? else { return Ok(()) };
        if !matches!(b.id, id::SIMPLE_BLOCK | id::BLOCK_GROUP) {
            return Err(Chyba::PoskodeneData("index neukazuje na blok".into()));
        }
        let d = self.obsah(q, b, self.limity.paket)?;
        self.zhluk = Some(Zhluk { cas, koniec });
        let telo = q + b.dlzka as u64;
        if b.id == id::SIMPLE_BLOCK { self.blok(&d, telo, None) } else { self.skupina(&d, telo) }
    }

    fn skupina(&mut self, d: &[u8], pozicia: u64) -> Vysledok<()> {
        let mut s = Skupina::default();
        let mut blok = None;
        for prvok in prvky(d) {
            let (i, d) = prvok?;
            match i {
                id::BLOCK => blok = Some(d),
                id::BLOCK_DURATION => s.trvanie = Some(uint(d)?),
                id::REFERENCE_BLOCK => s.referencia = true,
                id::DISCARD_PADDING => s.orezanie_ns = Some(sint(d)?),
                _ => {}
            }
        }
        match blok {
            Some(b) => self.blok(b, pozicia, Some(s)),
            None => Err(Chyba::PoskodeneData("BlockGroup bez bloku".into())),
        }
    }

    /// **H148 – posun bez Cues ku kľúčovej snímke pred cieľom:** zhluk s časom ≤ cieľ ([`Mkv::posun_delenim`]) nemusí
    /// mať kľúčovú snímku obrazu pred cieľom (zhluky nezačínajú vždy kľúčom – Matroska kľúč nevyžaduje, `SimpleBlock`
    /// kľúčový bit / `BlockGroup` bez `ReferenceBlock`) – dekodér by čakal na kľúč za cieľom (skupina obrazov až
    /// sekundy). Preto sa zhluk prečíta (len po cieľ) a keď v ňom kľúč obrazu s časom ≤ cieľ nie je, ide sa
    /// o zhluk späť (najviac [`ZHLUKOV_SPAT`]). Súbor bez obrazu: ako doteraz.
    ///
    /// **H152 (nález H150 D2 – 35 MB a 100 čítaní pri GOP 4 s, najhoršie 157 MB):** všetko malou dávkou
    /// ([`DAVKA_HLADANIA`]); zhluk sa prechádza len po **hlavičkách prvkov** ([`Mkv::kluc_v_zhluku`]); krok späť
    /// nedelí celý súbor znova – zhluky nájdené pri delení sa pamätajú a zhluk pred `q` sa hľadá od najbližšieho
    /// známeho (krokmi po veľkosti zhluku, inak delením len v [známy, q)); hľadanie prečíta najviac
    /// [`NAJVIAC_HLADANIA_KLUCA_B`]. Keď sa kľúč pred cieľom nenájde, posun ide od zhluku s cieľom (predtým od
    /// posledného prezretého zhluku bez kľúča – čítanie navyše bez úžitku).
    fn posun_delenim_ku_klucu(&mut self, ciel: i64) -> Vysledok<(u64, i64)> {
        let davka = self.c.davka();
        self.c.nastav_davku(DAVKA_HLADANIA);
        let r = self.ku_klucu(ciel);
        self.c.nastav_davku(davka);
        r
    }

    fn ku_klucu(&mut self, ciel: i64) -> Vysledok<(u64, i64)> {
        let mut zname = BTreeMap::new();
        let (q0, cas0) = self.posun_delenim(ciel, None, &mut zname)?;
        let Some(obraz) = self.stopy.iter().position(|s| s.druh == DruhStopy::Video) else {
            return Ok((q0, cas0));
        };
        let prvy = self.prvy_zhluk.unwrap_or(0);
        let bajtov_od = self.c.statistika().1;
        let (mut q, mut cas) = (q0, cas0);
        for _ in 0..ZHLUKOV_SPAT {
            if self.kluc_v_zhluku(q, ciel, obraz)? {
                return Ok((q, cas));
            }
            if q <= prvy || cas <= 0 || self.c.statistika().1 - bajtov_od >= NAJVIAC_HLADANIA_KLUCA_B {
                break;
            }
            match self.posun_delenim(cas - 1, Some(q), &mut zname)? {
                (p, t) if p < q => (q, cas) = (p, t),
                _ => break,
            }
        }
        Ok((q0, cas0))
    }

    /// H148: má zhluk na polohe `q` kľúčový paket obrazu (stopa `obraz`) s časom ≤ `ciel`? **H152 (nález H150 D2):**
    /// len z **hlavičiek prvkov** (EBML, RFC 8794): `Timestamp` zhluku; pri `SimpleBlock` prvé bajty tela – číslo
    /// stopy (vint), relatívny čas (int16) a príznaky (bit 0x80 = kľúčový; Matroska, RFC 9559 – SimpleBlock); pri
    /// `BlockGroup` hlavičky jeho prvkov – `Block` (stopa, čas) a `ReferenceBlock` (bez neho je blok kľúčový). Telá
    /// blokov sa nečítajú (predtým celý zhluk dávkou 4 MiB). Končí prvým blokom obrazu za cieľom. Poloha čítania sa
    /// potom nastaví znova (volajúci).
    fn kluc_v_zhluku(&mut self, q: u64, ciel: i64, obraz: usize) -> Vysledok<bool> {
        let Some(st) = self.stav.get(obraz) else { return Ok(false) };
        let (cislo, oneskorenie) = (st.cislo, st.oneskorenie);
        let h = match self.hlavicka_na(q) {
            Ok(Prvok::Hlavicka(h)) if h.id == id::CLUSTER => h,
            Err(Chyba::VstupVystup(e)) => return Err(Chyba::VstupVystup(e)),
            _ => return Ok(false),
        };
        let zaciatok = q + h.dlzka as u64;
        let koniec = h.velkost.map_or(self.koniec, |v| zaciatok.saturating_add(v).min(self.koniec));
        let mut p = zaciatok;
        let mut cas_zhluku = 0i64;
        for _ in 0..NAJVIAC_PAKETOV_ZHLUKU {
            if p >= koniec {
                break;
            }
            let h = match self.hlavicka_na(p) {
                Ok(Prvok::Hlavicka(h)) => h,
                Ok(Prvok::Koniec) => break,
                Err(Chyba::VstupVystup(e)) => return Err(Chyba::VstupVystup(e)),
                Err(_) => break,
            };
            // zhluk neznámej veľkosti končí ďalším prvkom najvyššej úrovne
            if h.id == id::CLUSTER || UROVEN_1.contains(&h.id) {
                break;
            }
            let Some(v) = h.velkost else { break };
            let telo = p + h.dlzka as u64;
            p = telo.saturating_add(v);
            let blok = match h.id {
                id::TIMESTAMP if v <= 8 => {
                    let d = self.c.bajty(telo, v as usize)?;
                    cas_zhluku = uint(d).ok().and_then(|c| i64::try_from(c).ok()).unwrap_or(0);
                    continue;
                }
                id::SIMPLE_BLOCK => self.hlava_bloku(telo, v)?.map(|(s, rel, pr)| (s, rel, pr & 0x80 != 0)),
                id::BLOCK_GROUP => self.hlava_skupiny(telo, v)?,
                _ => continue,
            };
            let Some((_, rel, klucovy)) = blok.filter(|b| b.0 == cislo) else { continue };
            if cas_zhluku.saturating_add(rel).saturating_sub(oneskorenie) > ciel {
                return Ok(false);
            }
            if klucovy {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// H152: (číslo stopy, relatívny čas, príznaky) z prvých bajtov tela bloku na `telo` (dĺžka `v`) – Matroska
    /// `SimpleBlock` / `Block`: vint stopy, int16 čas voči zhluku, bajt príznakov.
    fn hlava_bloku(&mut self, telo: u64, v: u64) -> Vysledok<Option<(u64, i64, u8)>> {
        let d = self.c.bajty(telo, v.min(12) as usize)?;
        let Ok((stopa, n)) = vint(d) else { return Ok(None) };
        let Some(h) = d.get(n..n + 3) else { return Ok(None) };
        Ok(Some((stopa, i64::from(i16::from_be_bytes([h[0], h[1]])), h[2])))
    }

    /// H152: `BlockGroup` na `telo` (dĺžka `v`) z hlavičiek jeho prvkov: (stopa, relatívny čas, kľúčový = bez
    /// `ReferenceBlock`).
    fn hlava_skupiny(&mut self, telo: u64, v: u64) -> Vysledok<Option<(u64, i64, bool)>> {
        let koniec = telo.saturating_add(v);
        let mut p = telo;
        let mut blok = None;
        let mut referencia = false;
        while p < koniec {
            let h = match self.hlavicka_na(p) {
                Ok(Prvok::Hlavicka(h)) => h,
                Err(Chyba::VstupVystup(e)) => return Err(Chyba::VstupVystup(e)),
                _ => return Ok(None),
            };
            let Some(d) = h.velkost else { return Ok(None) };
            let t = p + h.dlzka as u64;
            match h.id {
                id::BLOCK => blok = self.hlava_bloku(t, d)?,
                id::REFERENCE_BLOCK => referencia = true,
                _ => {}
            }
            p = t.saturating_add(d);
        }
        Ok(blok.map(|(s, rel, _)| (s, rel, !referencia)))
    }

    /// H152: poloha za zhlukom na `q` (hlavička zhluku so známou veľkosťou), inak `None`.
    fn za_zhlukom(&mut self, q: u64) -> Vysledok<Option<u64>> {
        Ok(match self.hlavicka_na(q) {
            Ok(Prvok::Hlavicka(h)) if h.id == id::CLUSTER => {
                h.velkost.map(|v| (q + h.dlzka as u64).saturating_add(v))
            }
            Err(Chyba::VstupVystup(e)) => return Err(Chyba::VstupVystup(e)),
            _ => None,
        })
    }

    /// Posun bez Cues: delenie intervalu podľa polohy v súbore – najneskorší zhluk s časom ≤ cieľ. **H152:** `pred`
    /// = len zhluky pred touto polohou (krok späť pri hľadaní kľúča); interval začína najbližším známym zhlukom
    /// s časom ≤ cieľ zo `zname` (zhluky nájdené pri predošlom delení) – nie celý súbor znova – a pri kroku späť sa
    /// najprv skúsi ísť od neho po veľkostiach zhlukov (najviac [`KROKOV_PO_ZHLUKOCH`]).
    fn posun_delenim(
        &mut self,
        ciel: i64,
        pred: Option<u64>,
        zname: &mut BTreeMap<u64, i64>,
    ) -> Vysledok<(u64, i64)> {
        let hi0 = pred.unwrap_or(self.koniec);
        let (prvy, cas_prveho) = match zname.range(..hi0).rev().find(|&(_, &t)| t <= ciel) {
            Some((&p, &t)) => (p, t),
            None => {
                let prvy = self.prvy_zhluk.unwrap_or(self.koniec);
                let Some((p, t)) = self.hladaj_zhluk(prvy, hi0)? else {
                    return Ok((self.koniec, 0));
                };
                zname.insert(p, t);
                (p, t)
            }
        };
        let davka = self.c.davka();
        self.c.nastav_davku(DAVKA_HLADANIA); // malé čítania pri hľadaní
        let r = self.delenie(ciel, (prvy, cas_prveho), hi0, pred.is_some(), zname);
        self.c.nastav_davku(davka);
        r
    }

    fn delenie(
        &mut self,
        ciel: i64,
        od: (u64, i64),
        hi0: u64,
        krokmi: bool,
        zname: &mut BTreeMap<u64, i64>,
    ) -> Vysledok<(u64, i64)> {
        let mut najlepsi = od;
        // H152: krok späť – od známeho zhluku po veľkostiach zhlukov, kým ďalší nezačína na `hi0`
        if krokmi {
            for _ in 0..KROKOV_PO_ZHLUKOCH {
                let Some(za) = self.za_zhlukom(najlepsi.0)? else { break };
                if za == hi0 {
                    return Ok(najlepsi);
                }
                if za > hi0 {
                    break;
                }
                match self.over_zhluk(za)? {
                    Some(t) if t <= ciel => {
                        zname.insert(za, t);
                        najlepsi = (za, t);
                    }
                    _ => break,
                }
            }
        }
        let (mut lo, mut hi) = (najlepsi.0, hi0);
        let mut pokusov = 0;
        while hi > lo + 1 && pokusov < 64 {
            pokusov += 1;
            let stred = lo + (hi - lo) / 2;
            match self.hladaj_zhluk(stred, hi)? {
                Some((q, cas)) => {
                    zname.insert(q, cas);
                    if cas <= ciel {
                        if cas >= najlepsi.1 {
                            najlepsi = (q, cas);
                        }
                        lo = q.max(stred);
                    } else {
                        hi = stred;
                    }
                }
                None => hi = stred,
            }
        }
        Ok(najlepsi)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn hlavicky_ebml() {
        assert_eq!(
            hlavicka(&[0x1A, 0x45, 0xDF, 0xA3, 0x84]).unwrap(),
            Some(Hlavicka { id: id::EBML, velkost: Some(4), dlzka: 5 })
        );
        // neznáma veľkosť (všetky bity 1) v 1 aj 8 bajtoch
        assert_eq!(hlavicka(&[0xA3, 0xFF]).unwrap().unwrap().velkost, None);
        assert_eq!(
            hlavicka(&[0xA3, 0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]).unwrap().unwrap().velkost,
            None
        );
        assert_eq!(
            hlavicka(&[0xA3, 0x40, 0x02]).unwrap().unwrap(),
            Hlavicka { id: 0xA3, velkost: Some(2), dlzka: 3 }
        );
        assert!(hlavicka(&[0x00]).is_err());
        assert!(hlavicka(&[0x08, 1, 2, 3, 4]).is_err()); // ID dlhšie ako 4 B
        assert_eq!(hlavicka(&[0x1A, 0x45]).unwrap(), None);
        assert_eq!(hlavicka(&[]).unwrap(), None);
    }

    #[test]
    fn cisla() {
        assert_eq!(uint(&[]).unwrap(), 0);
        assert_eq!(uint(&[1, 0]).unwrap(), 256);
        assert!(uint(&[0; 9]).is_err());
        assert_eq!(sint(&[0xFF]).unwrap(), -1);
        assert_eq!(sint(&[0xFF, 0x38]).unwrap(), -200);
        assert_eq!(float(&1.5f32.to_be_bytes()).unwrap(), 1.5);
        assert_eq!(float(&2.25f64.to_be_bytes()).unwrap(), 2.25);
        assert!(float(&[0; 3]).is_err());
        assert_eq!(vint(&[0x81]).unwrap(), (1, 1));
        assert_eq!(vint(&[0x40, 0x02]).unwrap(), (2, 2));
        assert_eq!(text(b"eng\0\0"), "eng");
    }

    #[test]
    fn lacing_vsetky_druhy() {
        // Xiph: 3 rámce 300, 2, zvyšok 4
        let mut t = vec![2u8, 255, 45, 2];
        t.extend(std::iter::repeat_n(7u8, 306));
        let r = lacing(&t, 1).unwrap();
        assert_eq!(r.iter().map(|r| r.len()).collect::<Vec<_>>(), [300, 2, 4]);
        // pevný: 4 rámce po 3
        let r = lacing(&[3, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12], 2).unwrap();
        assert_eq!(r, [&[1u8, 2, 3][..], &[4, 5, 6], &[7, 8, 9], &[10, 11, 12]]);
        assert!(lacing(&[3, 1, 2, 3, 4, 5], 2).is_err());
        // EBML: 3 rámce – 5, 5 − 2 = 3, zvyšok 1 (rozdiel −2 v 1 B: 63 − 2 = 61 → 0x80 | 61)
        let mut t = vec![2u8, 0x85, 0x80 | 61];
        t.extend([1u8; 9]);
        let r = lacing(&t, 3).unwrap();
        assert_eq!(r.iter().map(|r| r.len()).collect::<Vec<_>>(), [5, 3, 1]);
        // poškodené: veľkosti presahujú telo
        assert!(lacing(&[1, 200, 1, 2], 1).is_err());
        assert!(lacing(&[], 1).is_err());
        assert!(lacing(&[2, 0x85, 0x80], 3).is_err());
    }

    #[test]
    fn kody_kodekov() {
        assert_eq!(kodek("V_MPEG4/ISO/AVC", None), Kodek::H264);
        assert_eq!(kodek("A_AAC/MPEG4/LC/SBR", None), Kodek::Aac);
        assert_eq!(
            kodek("A_PCM/INT/LIT", Some(8)),
            Kodek::Pcm(PopisPcm {
                bitov: 8,
                bajtov: 1,
                poradie: PoradieBajtov::MaloKoncove,
                cislo: CisloPcm::BezZnamienka
            })
        );
        assert_eq!(
            kodek("A_PCM/INT/BIG", Some(24)),
            Kodek::Pcm(PopisPcm {
                bitov: 24,
                bajtov: 3,
                poradie: PoradieBajtov::VelkoKoncove,
                cislo: CisloPcm::SoZnamienkom
            })
        );
        assert_eq!(kodek("X_NIECO", None), Kodek::Neznamy("X_NIECO".into()));
    }
}
