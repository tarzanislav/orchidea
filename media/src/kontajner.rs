//! **Kontajnery** – rozpoznanie formátu podľa obsahu (nie podľa prípony) a spoločné rozhranie čítačiek.
//!
//! Čítačky (Matroska/WebM – L1, MP4/MOV – L3, MPEG-TS – L4) dodržiavajú spoločné zásady z návrhu: nikdy pád,
//! alokácia až po kontrole limitov, pri otvorení len hlavička a indexy, pakety v poradí súboru (čítanie ide
//! súvisle dopredu), kompaktné indexy.

use crate::limity::Limity;
use crate::paket::Paket;
use crate::stopa::Stopa;
use crate::zdroj::ZdrojBajtov;
use orchidea_jadro::{Chyba, Vysledok};

/// Formát kontajnera.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatKontajnera {
    /// Matroska (EBML, RFC 9559). WebM je podmnožina – rozlíši sa podľa `DocType` pri otvorení.
    Matroska,
    WebM,
    /// ISO BMFF (MP4, M4A, 3GP …).
    Mp4,
    /// QuickTime (MOV) – značka `qt  ` alebo starý súbor bez `ftyp`.
    QuickTime,
    /// MPEG-TS: 188 B (vysielanie), 192 B (M2TS, Blu-ray – 4 B značka príchodu), 204 B (s Reed-Solomonom).
    MpegTs {
        velkost_paketu: u16,
    },
    /// Programový tok MPEG (`.mpg`, `.mpeg`, `.vob`).
    MpegPs,
    /// Súbor FLAC (`.flac`, RFC 9639) – zároveň kontajner aj kodek.
    Flac,
    /// Súbor MPEG audio (`.mp3`, `.mp2`) – rámce za sebou, voliteľne Xing/Info/VBRI a značka LAME.
    MpegAudio,
    /// Ogg (RFC 3533) – `.opus`, `.ogg`, `.oga`.
    Ogg,
    /// Surový tok AC-3 alebo E-AC-3 (`.ac3`, `.eac3`, `.ec3`) – rámce za sebou (ATSC A/52).
    Ac3 {
        eac3: bool,
    },
    /// Surový tok AAC v rámcoch ADTS (`.aac`, internetové rádio AAC).
    Adts,
    /// AVI (Microsoft) – DivX a Xvid, kamery.
    Avi,
    /// Flash Video (`.flv`).
    Flv,
    /// Nekomprimovaný zvuk Microsoftu (`.wav`), aj RF64 nad 4 GB.
    Wav,
    /// Nekomprimovaný zvuk Apple (`.aiff`, `.aif`, `.aifc`).
    Aiff,
}

impl FormatKontajnera {
    pub fn meno(self) -> &'static str {
        match self {
            FormatKontajnera::Matroska => "Matroska",
            FormatKontajnera::WebM => "WebM",
            FormatKontajnera::Mp4 => "MP4",
            FormatKontajnera::QuickTime => "QuickTime",
            FormatKontajnera::MpegTs { velkost_paketu: 192 } => "MPEG-TS (M2TS)",
            FormatKontajnera::MpegTs { .. } => "MPEG-TS",
            FormatKontajnera::MpegPs => "MPEG-PS",
            FormatKontajnera::Flac => "FLAC",
            FormatKontajnera::MpegAudio => "MPEG audio",
            FormatKontajnera::Ogg => "Ogg",
            FormatKontajnera::Ac3 { eac3: false } => "AC-3",
            FormatKontajnera::Ac3 { eac3: true } => "E-AC-3",
            FormatKontajnera::Adts => "AAC (ADTS)",
            FormatKontajnera::Avi => "AVI",
            FormatKontajnera::Flv => "FLV",
            FormatKontajnera::Wav => "WAV",
            FormatKontajnera::Aiff => "AIFF",
        }
    }
}

/// Typy boxov, ktorými môže začínať súbor ISO BMFF alebo QuickTime.
const BOXY_NA_ZACIATKU: [&[u8; 4]; 11] =
    [b"ftyp", b"styp", b"moov", b"mdat", b"free", b"skip", b"wide", b"pnot", b"uuid", b"moof", b"sidx"];

/// Rozpozná kontajner zo začiatku súboru (stačí 1 KiB; pri MPEG-TS sa kontroluje synchronizačný bajt
/// 0x47 v troch po sebe idúcich paketoch, ak je údajov dosť, inak v dvoch).
pub fn rozpoznaj(zaciatok: &[u8]) -> Option<FormatKontajnera> {
    if zaciatok.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return Some(FormatKontajnera::Matroska);
    }
    // Ogg: stránka „OggS“ verzie 0 so začiatkom logického toku (RFC 3533)
    if zaciatok.len() >= 6 && zaciatok.starts_with(b"OggS") && zaciatok[4] == 0 && zaciatok[5] & 2 != 0 {
        return Some(FormatKontajnera::Ogg);
    }
    if crate::avi::je_subor(zaciatok) {
        return Some(FormatKontajnera::Avi);
    }
    if crate::flv::je_subor(zaciatok) {
        return Some(FormatKontajnera::Flv);
    }
    if crate::ps::je_tok(zaciatok) {
        return Some(FormatKontajnera::MpegPs);
    }
    if let Some(f) = crate::pcm_subor::rozpoznaj(zaciatok) {
        return Some(f);
    }
    // FLAC: „fLaC“, alebo tok začínajúci rámcom s platnou hlavičkou (CRC-8)
    if zaciatok.starts_with(b"fLaC") || crate::flac::hlavicka_ramca(zaciatok, None).is_some() {
        return Some(FormatKontajnera::Flac);
    }
    if zaciatok.len() >= 8 {
        let velkost = u32::from_be_bytes([zaciatok[0], zaciatok[1], zaciatok[2], zaciatok[3]]);
        let typ = &zaciatok[4..8];
        // veľkosť 0 = do konca súboru, 1 = 64-bitová veľkosť nasleduje, inak aspoň hlavička 8 B
        if (velkost == 0 || velkost == 1 || velkost >= 8) && BOXY_NA_ZACIATKU.iter().any(|b| &b[..] == typ) {
            if typ == b"ftyp" {
                let qt = zaciatok.get(8..12) == Some(b"qt  ");
                return Some(if qt { FormatKontajnera::QuickTime } else { FormatKontajnera::Mp4 });
            }
            // bez ftyp: starý QuickTime alebo fragment – rozlíši sa pri otvorení
            return Some(if typ == b"styp" || typ == b"moof" || typ == b"sidx" {
                FormatKontajnera::Mp4
            } else {
                FormatKontajnera::QuickTime
            });
        }
    }
    for (velkost, posun) in [(188usize, 0usize), (192, 4), (204, 0)] {
        let pocet = if zaciatok.len() > posun + 2 * velkost { 3 } else { 2 };
        if (0..pocet).all(|k| zaciatok.get(posun + k * velkost) == Some(&0x47)) {
            return Some(FormatKontajnera::MpegTs { velkost_paketu: velkost as u16 });
        }
    }
    // surový AC-3 / E-AC-3: synchronizácia 0x0B77, platná hlavička a za ňou ďalšia zhodná (ak sa zmestí)
    if let Some(eac3) = crate::ac3_subor::je_tok(zaciatok) {
        return Some(FormatKontajnera::Ac3 { eac3 });
    }
    // surový AAC v ADTS: synchronizácia 0xFFF s vrstvou 00 (MPEG audio má vrstvu 01–11) a ďalšia zhodná hlavička
    if crate::adts_subor::je_tok(zaciatok) {
        return Some(FormatKontajnera::Adts);
    }
    // MPEG audio: platná hlavička rámca a za ním ďalšia zhodná (ak sa zmestí do začiatku)
    if crate::mpa_subor::je_tok(zaciatok) {
        return Some(FormatKontajnera::MpegAudio);
    }
    None
}

/// Spôsob posunu v súbore.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Posun {
    /// Najbližší kľúčový paket pred cieľom alebo v ňom (rýchle, napríklad pri ťahaní posuvníka).
    KlucovyPred,
    /// Kľúčový paket pred cieľom so začiatkom o predbeh dekodéra skôr; pakety pred cieľom sa dekódujú, ale
    /// nezobrazia ani nezahrajú (presné na snímku a vzorku).
    Presny,
    /// **H195 – pretáčanie:** kľúčový paket z indexu (Matroska `Cues`, MP4 `stss`) najbližší cieľu, pred ním aj za
    /// ním, najviac [`BLIZKO_KLUCA_NS`] od cieľa – prehrávanie začne priamo ním (prvá dekódovaná snímka je prvá
    /// zobrazená); bez takého kľúča (alebo bez indexu – MPEG-TS, Ogg, Matroska bez `Cues`) kontajner ako
    /// [`Posun::Presny`]. Jadro prehrávania zobrazí pakety od [`prah_kluca_blizko`] (čas kľúča, najskôr 1 s pred
    /// cieľom). Vráti čas kľúčového paketu – [`je_blizky_kluc`] povie, či posun skončil na blízkom kľúči.
    KlucBlizko,
}

/// **H195:** najväčšia vzdialenosť kľúčového paketu od cieľa pri [`Posun::KlucBlizko`] (vlákno A 10. 12.: „cieľ do
/// 1 s“).
pub const BLIZKO_KLUCA_NS: i64 = 1_000_000_000;

/// **H195:** posun [`Posun::KlucBlizko`] na cieľ `ciel_ns` vrátil čas `cas_ns` – je to kľúčový paket do
/// [`BLIZKO_KLUCA_NS`] od cieľa (prehrávanie od neho), alebo presný posun (pakety pred cieľom sa nezobrazia)?
pub fn je_blizky_kluc(ciel_ns: i64, cas_ns: i64) -> bool {
    cas_ns.abs_diff(ciel_ns) <= BLIZKO_KLUCA_NS.unsigned_abs()
}

/// **H195 (kontrola H196 D4):** od akého času jadro prehrávania zobrazí snímky po posune [`Posun::KlucBlizko`] –
/// od kľúča (`cas_ns` z kontajnera), najskôr [`BLIZKO_KLUCA_NS`] pred cieľom. Vedúce snímky otvoreného GOP (H.264
/// obraz I s bodom obnovy, HEVC CRA – v poradí dekódovania za kľúčom, čas pred ním, odkazujú na predošlý GOP – kocky)
/// sa tak nezobrazia; kľúč ďalej ako 1 s → od 1 s pred cieľom; čas neznámy (vlákno siete vráti cieľ) → od cieľa
/// ako [`Posun::Presny`].
pub fn prah_kluca_blizko(ciel_ns: i64, cas_ns: i64) -> i64 {
    cas_ns.max(ciel_ns.saturating_sub(BLIZKO_KLUCA_NS))
}

/// **H195:** z dvoch kľúčov okolo cieľa (`pred_ns` ≤ cieľ, `po_ns` > cieľ – v ns) vyberie bližší, ak je do
/// [`BLIZKO_KLUCA_NS`]: `Some(false)` = ten pred cieľom, `Some(true)` = ten za ním, `None` = žiadny blízky (rovnaká
/// vzdialenosť – ten pred cieľom).
pub fn blizky_kluc(pred_ns: Option<i64>, po_ns: Option<i64>, ciel_ns: i64) -> Option<bool> {
    let d = |t: Option<i64>| t.map(|t| t.abs_diff(ciel_ns)).filter(|&d| d <= BLIZKO_KLUCA_NS.unsigned_abs());
    match (d(pred_ns), d(po_ns)) {
        (Some(a), Some(b)) => Some(b < a),
        (Some(_), None) => Some(false),
        (None, Some(_)) => Some(true),
        (None, None) => None,
    }
}

/// Čítačka kontajnera.
pub trait Kontajner: std::fmt::Debug {
    fn format(&self) -> FormatKontajnera;

    /// Stopy súboru (index do tohto zoznamu je `Paket::stopa`).
    fn stopy(&self) -> &[Stopa];

    /// Trvanie v ns, ak je známe.
    fn trvanie_ns(&self) -> Option<i64>;

    /// Začiatok časovej osi média v ns: najmenší čas zobrazenia (PTS) prvých paketov stôp – prehrávač (rozhranie
    /// libmpv, `time-pos`) ukazuje čas od neho (MPEG-TS začína spravidla inde ako na 0, napr. 1,4 s z FFmpeg;
    /// fragmentované MP4 podľa `tfdt` a zoznamu úprav; Matroska s prvým zhlukom inde ako na 0 – H110).
    /// `None` = časová os začína na 0 (súbory s časom od nuly, nefragmentované MP4 podľa ISO/IEC 14496-12, surové
    /// toky, Ogg – čas z granule a trvanie sa tam rátajú od 0).
    fn zaciatok_ns(&self) -> Option<i64> {
        None
    }

    /// Ďalší paket v poradí súboru (prekladané stopy); `None` = koniec – pri živom prúde môže znamenať aj
    /// „zatiaľ nič“, rozlíši to [`Kontajner::caka_na_udaje`].
    fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>>;

    /// Posledné `None` z [`Kontajner::dalsi_paket`] nie je koniec: živý prúd čaká na ďalšie údaje zo siete
    /// ([`crate::zivy::ZivyZdroj`]). Súbor vždy `false`.
    fn caka_na_udaje(&self) -> bool {
        false
    }

    /// Posun na čas v ns (časová os média); vráti čas prvého kľúčového paketu, od ktorého čítanie pokračuje.
    fn posun(&mut self, ciel_ns: i64, sposob: Posun) -> Vysledok<i64>;

    /// Značky súboru (názov, interpret, album, ReplayGain …), ak ich formát má a súbor ich obsahuje.
    fn znacky(&self) -> Option<&crate::znacky::Znacky> {
        None
    }

    /// Kapitoly súboru v poradí začiatku (Matroska `Chapters`); prázdne = súbor kapitoly nemá.
    fn kapitoly(&self) -> &[Kapitola] {
        &[]
    }

    /// **H223:** polohy paketov stopy `stopa` z indexu súboru (Matroska `Cues` s `CueRelativePosition`, MP4
    /// tabuľky vzoriek), zoradené podľa času – čítanie jednej stopy (titulky) bez prechodu celým súborom. `None` =
    /// index stopu nepokrýva celú (Matroska bez polohy bloku v zhluku, fragmentované MP4, iné kontajnery).
    fn polohy_stopy(&self, _stopa: usize) -> Option<Vec<PolohaPaketu>> {
        None
    }

    /// **H223:** paket stopy `stopa` z polohy [`Kontajner::polohy_stopy`] – prečíta len jeho bajty malou dávkou;
    /// stav čítania [`Kontajner::dalsi_paket`] sa nemení. `Ok(None)` = na polohe nie je (koniec súboru).
    fn paket_na(&mut self, _stopa: usize, _poloha: &PolohaPaketu) -> Vysledok<Option<Paket>> {
        Err(Chyba::Chybajuce("kontajner nečíta pakety podľa indexu".into()))
    }
}

/// **H223:** poloha jedného paketu stopy v súbore podľa indexu kontajnera ([`Kontajner::polohy_stopy`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PolohaPaketu {
    /// čas zobrazenia (ns, os kontajnera)
    pub cas_ns: i64,
    /// Matroska: poloha zhluku (`CueClusterPosition` od začiatku súboru); MP4: poloha vzorky
    pub pozicia: u64,
    /// Matroska: poloha bloku od začiatku údajov zhluku (`CueRelativePosition`); MP4: poradie vzorky v stope
    pub vnutri: u64,
    /// MP4: veľkosť vzorky (B); Matroska `None` (veľkosť dá hlavička bloku)
    pub velkost: Option<u64>,
}

/// Kapitola filmu – značka na časovej osi (ponuka Kapitoly v OSD).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kapitola {
    /// začiatok na časovej osi média (ns)
    pub od_ns: i64,
    /// názov (prvý `ChapString`); bez neho „Kapitola N“ podľa obrazovky
    pub nazov: Option<String>,
}

/// Otvorí **živý prúd** zo siete (IPTV a internetové rádio, D5) podľa obsahu doteraz prijatých údajov.
/// Podporovaný je MPEG-TS (súvislý prúd aj segmenty HLS za sebou), MPEG audio (MP3, MP2; aj so značkou ID3v2
/// na začiatku), fragmentované MP4 (segmenty fMP4 v HLS za inicializáciou; `moov` pred vzorkami) a Ogg (Opus,
/// FLAC – internetové rádio, aj zreťazené články); iný formát → chyba `Chybajuce`. Otvoriť, keď je v okne aspoň ≈ 1 MiB
/// ([`crate::zivy::ZivyZdroj::v_okne`]) alebo prúd skončil.
pub fn otvor_zivy(
    zdroj: std::sync::Arc<crate::zivy::ZivyZdroj>,
    limity: Limity,
) -> Vysledok<Box<dyn Kontajner>> {
    match format_ziveho(&zdroj)? {
        Some(FormatKontajnera::MpegTs { .. }) => Ok(Box::new(crate::ts::Ts::otvor_zivy(zdroj, limity)?)),
        Some(FormatKontajnera::MpegAudio) => {
            Ok(Box::new(crate::mpa_subor::SuborMpa::otvor_zivy(zdroj, limity)?))
        }
        Some(FormatKontajnera::Mp4 | FormatKontajnera::QuickTime) => {
            Ok(Box::new(crate::mp4::Mp4::otvor_zivy(zdroj, limity)?))
        }
        Some(FormatKontajnera::Ogg) => Ok(Box::new(crate::ogg::Ogg::otvor_zivy(zdroj, limity)?)),
        Some(FormatKontajnera::Adts) => {
            Ok(Box::new(crate::adts_subor::SuborAdts::otvor_zivy(zdroj, limity)?))
        }
        // H408b: balený zvuk HLS v AC-3 / E-AC-3 (RFC 8216 §3.4) – zvukové vydania filmov IPTV
        Some(FormatKontajnera::Ac3 { .. }) => {
            Ok(Box::new(crate::ac3_subor::SuborAc3::otvor_zivy(zdroj, limity)?))
        }
        Some(f) => {
            Err(Chyba::Chybajuce(format!("živý prúd vo formáte {} zatiaľ nie je podporovaný", f.meno())))
        }
        None => Err(Chyba::PoskodeneData(
            "živý prúd: neznámy formát (nie MPEG-TS, MPEG audio, AAC, AC-3, MP4 ani Ogg)".into(),
        )),
    }
}

/// Najviac bajtov od začiatku okna, v ktorých sa hľadá začiatok surového zvuku živého prúdu.
pub const HLADANIE_ZIVEHO: usize = 64 << 10;
/// Zhodných rámcov za sebou, ktoré overia začiatok surového zvuku živého prúdu (MPEG audio, ADTS, AC-3).
pub const OVERENIE_ZIVEHO: usize = 3;

/// Začiatok surového zvuku v `d`: prvá poloha, odkiaľ ide [`OVERENIE_ZIVEHO`] zhodných rámcov za sebou
/// (MPEG audio, AAC v ADTS, AC-3 / E-AC-3). Internetové rádio (Icecast) posiela prúd od ľubovoľného bajtu –
/// začiatok býva uprostred rámca (oprava 26. 12.: stanice Icecast s MP3 nehrali, lebo prvý bajt nebol začiatok rámca).
pub fn zaciatok_zvuku(d: &[u8]) -> Option<(usize, FormatKontajnera)> {
    let n = OVERENIE_ZIVEHO;
    (0..d.len().saturating_sub(4)).find_map(|i| {
        let z = &d[i..];
        match z[0] {
            0xFF if crate::adts_subor::ramcov_za_sebou(z, n) >= n => Some((i, FormatKontajnera::Adts)),
            0xFF if crate::mpa_subor::ramcov_za_sebou(z, n) >= n => Some((i, FormatKontajnera::MpegAudio)),
            0x0B if z[1] == 0x77 => match crate::ac3_subor::ramcov_za_sebou(z, n) {
                (k, eac3) if k >= n => Some((i, FormatKontajnera::Ac3 { eac3 })),
                _ => None,
            },
            _ => None,
        }
    })
}

/// Formát živého prúdu z okna zdroja: kontajnery (MPEG-TS, MP4, Ogg) od začiatku okna, surový zvuk od prvého
/// overeného rámca kdekoľvek v prvých [`HLADANIE_ZIVEHO`] bajtoch; bez toho rozpoznanie len od začiatku.
fn format_ziveho(zdroj: &crate::zivy::ZivyZdroj) -> Vysledok<Option<FormatKontajnera>> {
    let od = zdroj.dlzka().saturating_sub(zdroj.v_okne() as u64);
    let citaj = |p: u64, n: usize| -> Vysledok<Vec<u8>> {
        let mut d = vec![0u8; n];
        let n = zdroj.citaj_na(p, &mut d)?;
        d.truncate(n);
        Ok(d)
    };
    let mut za_id3 = od;
    let mut zaciatok = citaj(od, 1024)?;
    if zaciatok.len() >= 10 && zaciatok.starts_with(b"ID3") {
        let v = zaciatok[6..10].iter().fold(0u64, |x, &b| (x << 7) | (b & 0x7F) as u64);
        za_id3 = od + 10 + v + if zaciatok[5] & 0x10 != 0 { 10 } else { 0 };
        zaciatok = citaj(za_id3, 1024)?;
    }
    let f = rozpoznaj(&zaciatok);
    if matches!(
        f,
        Some(
            FormatKontajnera::MpegTs { .. }
                | FormatKontajnera::Mp4
                | FormatKontajnera::QuickTime
                | FormatKontajnera::Ogg
        )
    ) {
        return Ok(f);
    }
    let okno = citaj(za_id3, HLADANIE_ZIVEHO)?;
    Ok(zaciatok_zvuku(&okno).map(|(_, f)| f).or(f))
}

/// Je v okne živého prúdu už overený začiatok surového zvuku (rádio)? Živý prúd sa potom môže otvoriť skôr ako
/// po plnom predstihu pre MPEG-TS (oprava 26. 12.: rádio AAC začínalo až po ~10 s).
pub fn zivy_zvuk_pripraveny(zdroj: &crate::zivy::ZivyZdroj) -> bool {
    matches!(
        format_ziveho(zdroj),
        Ok(Some(FormatKontajnera::MpegAudio | FormatKontajnera::Adts | FormatKontajnera::Ac3 { .. }))
    )
}

/// Otvorí kontajner podľa obsahu zdroja.
pub fn otvor<Z: ZdrojBajtov + 'static>(zdroj: Z, limity: Limity) -> Vysledok<Box<dyn Kontajner>> {
    let citaj = |od: u64| -> Vysledok<Vec<u8>> {
        // H406: najprv obmedziť v u64 – neznáma dĺžka prúdu (2^62) by po `as usize` na 32 bitoch dala 0 B
        let mut d = vec![0u8; zdroj.dlzka().saturating_sub(od).min(1024) as usize];
        let n = zdroj.citaj_na(od, &mut d)?;
        d.truncate(n);
        Ok(d)
    };
    let mut zaciatok = citaj(0)?;
    // značka ID3v2 (hudobné súbory): formát sa určí podľa toho, čo je za ňou
    if zaciatok.len() >= 10 && zaciatok.starts_with(b"ID3") {
        let v = zaciatok[6..10].iter().fold(0u64, |x, &b| (x << 7) | (b & 0x7F) as u64);
        zaciatok = citaj(10 + v + if zaciatok[5] & 0x10 != 0 { 10 } else { 0 })?;
    }
    match rozpoznaj(&zaciatok) {
        Some(FormatKontajnera::Flac) => Ok(Box::new(crate::flac_subor::FlacSubor::otvor(zdroj, limity)?)),
        Some(FormatKontajnera::Matroska | FormatKontajnera::WebM) => {
            Ok(Box::new(crate::mkv::Mkv::otvor(zdroj, limity)?))
        }
        Some(FormatKontajnera::Mp4 | FormatKontajnera::QuickTime) => {
            Ok(Box::new(crate::mp4::Mp4::otvor(zdroj, limity)?))
        }
        Some(FormatKontajnera::MpegTs { .. }) => Ok(Box::new(crate::ts::Ts::otvor(zdroj, limity)?)),
        Some(FormatKontajnera::MpegPs) => Ok(Box::new(crate::ps::Ps::otvor(zdroj, limity)?)),
        Some(FormatKontajnera::MpegAudio) => Ok(Box::new(crate::mpa_subor::SuborMpa::otvor(zdroj, limity)?)),
        Some(FormatKontajnera::Ogg) => Ok(Box::new(crate::ogg::Ogg::otvor(zdroj, limity)?)),
        Some(FormatKontajnera::Ac3 { .. }) => Ok(Box::new(crate::ac3_subor::SuborAc3::otvor(zdroj, limity)?)),
        Some(FormatKontajnera::Adts) => Ok(Box::new(crate::adts_subor::SuborAdts::otvor(zdroj, limity)?)),
        Some(FormatKontajnera::Avi) => Ok(Box::new(crate::avi::Avi::otvor(zdroj, limity)?)),
        Some(FormatKontajnera::Flv) => Ok(Box::new(crate::flv::Flv::otvor(zdroj, limity)?)),
        Some(FormatKontajnera::Wav | FormatKontajnera::Aiff) => {
            Ok(Box::new(crate::pcm_subor::SuborPcm::otvor(zdroj, limity)?))
        }
        // posledný pokus: tok FLAC s neparsovateľnými údajmi na začiatku (rámec overí CRC-8 aj CRC-16)
        None => {
            let zdroj = std::sync::Arc::new(zdroj);
            match crate::flac_subor::FlacSubor::otvor(zdroj.clone(), limity) {
                Ok(f) => Ok(Box::new(f)),
                // súbor MPEG audio s neparsovateľnými údajmi pred rámcami (hľadanie s overením ďalšieho rámca)
                Err(_) => match crate::mpa_subor::SuborMpa::otvor(zdroj.clone(), limity) {
                    Ok(m) => Ok(Box::new(m)),
                    // surový AC-3 / E-AC-3 s údajmi pred prvým rámcom
                    Err(_) => match crate::ac3_subor::SuborAc3::otvor(zdroj.clone(), limity) {
                        Ok(a) => Ok(Box::new(a)),
                        // surový AAC (ADTS) s údajmi pred prvým rámcom
                        Err(_) => match crate::adts_subor::SuborAdts::otvor(zdroj, limity) {
                            Ok(a) => Ok(Box::new(a)),
                            Err(_) => Err(Chyba::PoskodeneData("neznámy formát kontajnera".into())),
                        },
                    },
                },
            }
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn ts(velkost: usize, posun: usize, paketov: usize) -> Vec<u8> {
        let mut d = vec![0u8; velkost * paketov];
        for k in 0..paketov {
            d[k * velkost + posun] = 0x47;
        }
        d
    }

    /// H195: blízky kľúč – bližší z dvoch do 1 s, rovnaká vzdialenosť = pred cieľom, ďalej ako 1 s = žiadny.
    #[test]
    fn blizky_kluc_do_sekundy() {
        let s = 1_000_000_000i64;
        assert_eq!(blizky_kluc(Some(9 * s), Some(12 * s), 10 * s), Some(false));
        assert_eq!(blizky_kluc(Some(8 * s), Some(10 * s + s / 2), 10 * s), Some(true));
        assert_eq!(blizky_kluc(Some(10 * s - s / 2), Some(10 * s + s / 2), 10 * s), Some(false));
        assert_eq!(blizky_kluc(Some(10 * s - s / 4), Some(10 * s + s / 5), 10 * s), Some(true));
        assert_eq!(blizky_kluc(Some(8 * s), Some(12 * s), 10 * s), None);
        assert_eq!(blizky_kluc(None, None, 10 * s), None);
        assert_eq!(blizky_kluc(Some(10 * s), None, 10 * s), Some(false));
        assert!(je_blizky_kluc(10 * s, 9 * s) && je_blizky_kluc(10 * s, 11 * s));
        assert!(!je_blizky_kluc(10 * s, 9 * s - 1) && !je_blizky_kluc(10 * s, 11 * s + 1));
        // H196 D4: prah zobrazenia – od kľúča (vedúce snímky s časom pred ním nie), najskôr 1 s pred cieľom
        assert_eq!(prah_kluca_blizko(10 * s, 9 * s + s / 2), 9 * s + s / 2);
        assert_eq!(prah_kluca_blizko(10 * s, 10 * s + s / 2), 10 * s + s / 2, "kľúč za cieľom");
        assert_eq!(prah_kluca_blizko(10 * s, 6 * s), 9 * s, "kľúč ďalej – od 1 s pred cieľom");
        assert_eq!(prah_kluca_blizko(10 * s, 10 * s), 10 * s, "čas neznámy – ako presný");
    }

    #[test]
    fn rozpoznanie() {
        assert_eq!(rozpoznaj(&[0x1A, 0x45, 0xDF, 0xA3, 0x9F]), Some(FormatKontajnera::Matroska));
        let mut mp4 = vec![0, 0, 0, 0x18];
        mp4.extend_from_slice(b"ftypisom\0\0\x02\0isomiso2");
        assert_eq!(rozpoznaj(&mp4), Some(FormatKontajnera::Mp4));
        let mut mov = vec![0, 0, 0, 0x14];
        mov.extend_from_slice(b"ftypqt  \0\0\x02\0qt  ");
        assert_eq!(rozpoznaj(&mov), Some(FormatKontajnera::QuickTime));
        assert_eq!(rozpoznaj(b"\0\0\0\x08wide\0\0\0\x10mdat"), Some(FormatKontajnera::QuickTime));
        assert_eq!(rozpoznaj(b"\0\0\0\x10moof\0\0\0\x10mfhd"), Some(FormatKontajnera::Mp4));
        assert_eq!(rozpoznaj(&ts(188, 0, 4)), Some(FormatKontajnera::MpegTs { velkost_paketu: 188 }));
        assert_eq!(rozpoznaj(&ts(192, 4, 4)), Some(FormatKontajnera::MpegTs { velkost_paketu: 192 }));
        assert_eq!(rozpoznaj(&ts(204, 0, 4)), Some(FormatKontajnera::MpegTs { velkost_paketu: 204 }));
        // jeden synchronizačný bajt nestačí
        assert_eq!(rozpoznaj(&[0x47, 0, 0, 0]), None);
        assert_eq!(rozpoznaj(b"RIFF\0\0\0\0AVI "), Some(FormatKontajnera::Avi));
        assert_eq!(rozpoznaj(b"RIFF\0\0\0\0CDXA"), None);
        assert_eq!(rozpoznaj(b"RIFF\0\0\0\0WAVEfmt "), Some(FormatKontajnera::Wav));
        assert_eq!(rozpoznaj(b"FORM\0\0\0\0AIFCFVER"), Some(FormatKontajnera::Aiff));
        // box so zlou veľkosťou nie je MP4
        assert_eq!(rozpoznaj(b"\0\0\0\x04ftypisom"), None);
        for n in 0..12 {
            let _ = rozpoznaj(&mp4[..n]);
        }
    }
}
