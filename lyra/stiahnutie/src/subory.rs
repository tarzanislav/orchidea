//! **Prebalenie súborov MKV a MP4 → Matroska** (H471) – VOD vo forme súboru už nejde bez zmeny: výber stôp, mená,
//! príznaky a kapitoly platia rovnako ako pri MPEG-TS.
//!
//! - **Čítanie:** vlastné čítačky ORCHIDEE z balíka orchidea-media – Matroska (RFC 9559: lacing, odstránená
//!   hlavička, zhluky neznámej dĺžky) a ISO BMFF (ISO/IEC 14496-12: `stsd`, `stts`, `ctts`, `stsc`, `stsz`,
//!   `stco`/`co64`, `stss`, zoznam úprav, aj fragmentované MP4). Pri MKV sa zoznam stôp navyše rozoberie vlastnou
//!   čítačkou [`crate::citanie`] – presný `CodecID`, `CodecPrivate`, príznaky (`FlagOriginal`, `FlagCommentary` …)
//!   a prvky, ktoré sa prenesú bez zmeny (`Colour` s HDR, `BlockAdditionMapping`, `OutputSamplingFrequency`).
//! - **MP4 → Matroska** (zoznam kodekov Matroska, ISO/IEC 14496-15): `avcC`/`hvcC`/`av1C` = `CodecPrivate` (rámce
//!   už majú dĺžky NAL), AAC `AudioSpecificConfig` z `esds`, Opus `dOps` → `OpusHead` (RFC 7845 §5.1) s `CodecDelay`
//!   a `SeekPreRoll` 80 ms, FLAC `dfLa` → „fLaC“ + bloky metaúdajov, titulky 3GPP (`tx3g`, 3GPP TS 26.245: dĺžka +
//!   text) a WebVTT v MP4 (`wvtt`, ISO/IEC 14496-30: `vttc`/`payl`) → `S_TEXT/UTF8`; prázdne vzorky sa vynechajú.
//! - **Poradie blokov:** pakety idú zo súboru v jeho poradí; v okne 2 s sa preložia podľa času (v rámci stopy
//!   poradie ostane – snímky B), aby klastre mali stopy prepletené. Časy sa posunú na spoločný začiatok 0.

use crate::citanie::{self, StopaMkv};
use crate::kapitoly::Kapitola;
use crate::mkv::{DruhMkv, PopisStopy, VolbyMkv, ZapisovacMkv, zrno_z_hodin};
use crate::mp4_udaje::{self, UdajeStopyMp4};
use crate::pravidla::{self, StopaNaZapis};
use crate::prebalenie::{self, StavStopy, Suhrn, VolbyPrebalenia, ZaznamStopy};
use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::kontajner::{FormatKontajnera, Kontajner};
use orchidea_media::zdroj::ZdrojBajtov;
use orchidea_media::{DruhStopy, Kodek, Limity, Paket, Stopa};
use std::collections::VecDeque;
use std::io::{Seek, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Koľko bajtov zo začiatku MKV sa prečíta pre zoznam stôp.
pub const HLAVICKA_MKV: usize = 8 << 20;
/// Okno prekladania podľa času (ns).
const OKNO_NS: i64 = 2_000_000_000;
/// Najviac bajtov v okne prekladania (súbor bez prekladania stôp nesmie zaplniť pamäť).
const NAJVIAC_V_OKNE: usize = 64 << 20;

/// Prevod obsahu rámca pri prebalení súboru.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PrevodSuboru {
    Bez,
    /// textové titulky z MP4 (`tx3g` alebo `wvtt` – rozlíši sa podľa obsahu vzorky)
    TextMp4,
}

/// Stopa z MKV (zoznam stôp vlastnou čítačkou): popis Matroska bez zmeny kodeku; `Err` = dôvod preskočenia.
pub(crate) fn stopa_z_mkv(s: &StopaMkv, poradie: usize) -> Result<StopaNaZapis, String> {
    let druh = match s.typ {
        1 => DruhMkv::Video,
        2 => DruhMkv::Zvuk,
        17 => DruhMkv::Titulky,
        t => return Err(format!("druh stopy {t} (nie obraz, zvuk ani titulky) sa neprenáša")),
    };
    if s.kodek.is_empty() {
        return Err("stopa bez CodecID – preskočené".into());
    }
    let mut p = PopisStopy::novy(druh, &s.kodek);
    p.privatne = s.privatne.clone();
    // Matroska: bez Language platí „eng“ (RFC 9559 §5.1.4.1.19)
    p.jazyk = s.jazyk_bcp47.clone().or_else(|| s.jazyk.clone()).or_else(|| Some("eng".into()));
    p.predvolena = s.predvolena;
    p.vynutena = s.vynutena;
    p.pre_nepocujucich = s.pre_nepocujucich;
    p.pre_nevidiacich = s.pre_nevidiacich;
    p.komentar = s.komentar;
    p.povodna = s.povodna;
    p.sirka = s.sirka.map(|v| v as u32);
    p.vyska = s.vyska.map(|v| v as u32);
    p.zobrazena_sirka = s.zobrazena_sirka.map(|v| v as u32);
    p.zobrazena_vyska = s.zobrazena_vyska.map(|v| v as u32);
    p.prekladane = s.prekladane.and_then(|v| match v {
        1 => Some(true),
        2 => Some(false),
        _ => None,
    });
    p.frekvencia = s.frekvencia;
    p.kanalov = s.kanalov.map(|k| k.min(255) as u8);
    p.predvolene_trvanie_ns = s.predvolene_trvanie_ns;
    p.oneskorenie_kodeku_ns = s.oneskorenie_kodeku_ns;
    p.predbeh_posunu_ns = s.predbeh_posunu_ns;
    p.navyse_stopa = s.navyse_stopa.clone();
    p.navyse_video = s.navyse_video.clone();
    p.navyse_zvuk = s.navyse_zvuk.clone();
    let mut z = StopaNaZapis::nova(s.cislo, poradie, p, &pravidla::kodek_z_codec_id(&s.kodek));
    z.meno_zdroja = s.meno.clone().filter(|m| !m.trim().is_empty());
    z.textove = pravidla::textove_titulky(&s.kodek);
    Ok(z)
}

/// `dOps` (Opus v ISO BMFF) → `OpusHead` (RFC 7845 §5.1): čísla z big-endian na little-endian.
pub fn opus_head(dops: &[u8]) -> Option<Vec<u8>> {
    if dops.len() < 11 {
        return None;
    }
    let mut h = b"OpusHead".to_vec();
    h.push(1);
    h.push(dops[1]);
    h.extend_from_slice(&u16::from_be_bytes([dops[2], dops[3]]).to_le_bytes());
    h.extend_from_slice(&u32::from_be_bytes([dops[4], dops[5], dops[6], dops[7]]).to_le_bytes());
    h.extend_from_slice(&i16::from_be_bytes([dops[8], dops[9]]).to_le_bytes());
    h.push(dops[10]);
    if dops[10] != 0 {
        h.extend_from_slice(dops.get(11..)?);
    }
    Some(h)
}

/// Stopa z MP4 (údaje čítačky orchidea-media): `CodecID` a `CodecPrivate` podľa zoznamu kodekov Matroska.
pub(crate) fn stopa_z_mp4(
    s: &Stopa,
    poradie: usize,
    u: Option<&UdajeStopyMp4>,
) -> Result<(PrevodSuboru, StopaNaZapis), String> {
    let k = &s.konfiguracia;
    let potrebna = |co: &str| -> Result<Vec<u8>, String> {
        if k.is_empty() {
            Err(format!("chýba konfigurácia kodeku ({co}) – preskočené"))
        } else {
            Ok(k.clone())
        }
    };
    let mut prevod = PrevodSuboru::Bez;
    let (druh, id, privatne) = match &s.kodek {
        Kodek::H264 => (DruhMkv::Video, "V_MPEG4/ISO/AVC".to_string(), potrebna("avcC")?),
        Kodek::Hevc => (DruhMkv::Video, "V_MPEGH/ISO/HEVC".into(), potrebna("hvcC")?),
        Kodek::Av1 => (DruhMkv::Video, "V_AV1".into(), k.clone()),
        Kodek::Vp9 => (DruhMkv::Video, "V_VP9".into(), Vec::new()),
        Kodek::Vp8 => (DruhMkv::Video, "V_VP8".into(), Vec::new()),
        Kodek::Mpeg4Cast2 => (DruhMkv::Video, "V_MPEG4/ISO/ASP".into(), k.clone()),
        Kodek::Mpeg2Video => (DruhMkv::Video, "V_MPEG2".into(), k.clone()),
        Kodek::Aac => (DruhMkv::Zvuk, "A_AAC".into(), potrebna("AudioSpecificConfig")?),
        Kodek::Ac3 => (DruhMkv::Zvuk, "A_AC3".into(), Vec::new()),
        Kodek::Eac3 => (DruhMkv::Zvuk, "A_EAC3".into(), Vec::new()),
        Kodek::MpegAudio { vrstva: v @ 1..=3 } => (DruhMkv::Zvuk, format!("A_MPEG/L{v}"), Vec::new()),
        Kodek::Dts => (DruhMkv::Zvuk, "A_DTS".into(), Vec::new()),
        Kodek::TrueHd => (DruhMkv::Zvuk, "A_TRUEHD".into(), Vec::new()),
        Kodek::Opus => {
            (DruhMkv::Zvuk, "A_OPUS".into(), opus_head(k).ok_or("Opus bez platného dOps – preskočené")?)
        }
        Kodek::Flac => {
            let mut f = b"fLaC".to_vec();
            f.extend_from_slice(&potrebna("dfLa")?);
            (DruhMkv::Zvuk, "A_FLAC".into(), f)
        }
        Kodek::TextUtf8 => {
            prevod = PrevodSuboru::TextMp4;
            (DruhMkv::Titulky, "S_TEXT/UTF8".into(), Vec::new())
        }
        k => return Err(format!("kodek {} sa do MKV zatiaľ neprebaľuje, preskočené", k.meno())),
    };
    let mut p = PopisStopy::novy(druh, &id);
    p.privatne = privatne;
    p.jazyk = s.jazyk.clone();
    p.predvolena = s.predvolena;
    p.vynutena = s.vynutena;
    p.pre_nepocujucich = s.pre_nepocujucich;
    if let Some(v) = &s.video {
        p.sirka = Some(v.sirka);
        p.vyska = Some(v.vyska);
        p.zobrazena_sirka = v.zobrazena_sirka;
        p.zobrazena_vyska = v.zobrazena_vyska;
        p.prekladane = v.prekladane;
        p.predvolene_trvanie_ns = v
            .snimkova_frekvencia
            .filter(|f| f.citatel() > 0)
            .map(|f| (1_000_000_000u128 * f.menovatel() as u128 / f.citatel() as u128) as u64);
    }
    let mut basy = None;
    if let Some(z) = &s.zvuk {
        p.frekvencia = Some(z.frekvencia as f64);
        p.kanalov = Some(z.kanalov);
        basy = (z.rozlozenie.0 != 0)
            .then_some(z.rozlozenie.0 & orchidea_media::zvuk::RozlozenieKanalov::BASY != 0);
    }
    if matches!(s.kodek, Kodek::Opus) {
        p.oneskorenie_kodeku_ns = u64::try_from(s.oneskorenie_kodeku_ns).ok().filter(|&n| n > 0);
        p.predbeh_posunu_ns = Some(80_000_000);
    }
    if let Some(u) = u {
        p.predvolena = u.zapnuta;
        p.vynutena |= u.vynutena;
        p.komentar = u.komentar;
        p.pre_nepocujucich |= u.pre_nepocujucich;
        p.pre_nevidiacich = u.pre_nevidiacich;
        p.povodna = u.povodna;
        if u.jazyk_bcp47.is_some() {
            p.jazyk = u.jazyk_bcp47.clone();
        }
    }
    let mut z = StopaNaZapis::nova(s.cislo, poradie, p, &pravidla::kodek_z_codec_id(&id));
    let meno = u.and_then(|u| u.meno.clone()).or_else(|| s.meno.clone());
    z.meno_zdroja = meno.filter(|m| !m.trim().is_empty() && !genericke_meno(m));
    z.textove = druh == DruhMkv::Titulky;
    z.basy = basy;
    Ok((prevod, z))
}

/// Meno obsluhy (`hdlr`), ktoré dávajú nástroje každej stope – nie je to meno stopy.
fn genericke_meno(m: &str) -> bool {
    let n = pravidla::normalizuj(m);
    [
        "soundhandler",
        "videohandler",
        "core media",
        "iso media",
        "gpac",
        "l smash",
        "apple",
        "mainconcept",
        "handler",
    ]
    .iter()
    .any(|g| n.starts_with(g) || n.ends_with("handler"))
}

/// Počet titulkov a ich bajty z indexu súboru (MP4 tabuľky vzoriek; prázdne vzorky 3GPP s 2 B sa nerátajú).
pub(crate) fn pocty_titulkov(kont: &dyn Kontajner, i: usize) -> (Option<u64>, Option<u64>) {
    let Some(p) = kont.polohy_stopy(i) else { return (None, None) };
    let plne: Vec<u64> = p.iter().filter_map(|x| x.velkost).filter(|&v| v > 2).collect();
    (Some(plne.len() as u64), Some(plne.iter().sum()))
}

/// Text titulku z MP4: `wvtt` (boxy `vttc` s `payl`, `vtte` = nič) alebo `tx3g` (dĺžka 16 b + text UTF-8 alebo
/// UTF-16 s BOM). Prázdny titulok = `None`.
pub fn text_mp4(d: &[u8]) -> Option<Vec<u8>> {
    let typ = d.get(4..8).unwrap_or_default();
    if matches!(typ, b"vttc" | b"vtte" | b"vtta") {
        let mut texty: Vec<&[u8]> = Vec::new();
        let mut boxy = vec![d];
        while let Some(b) = boxy.pop() {
            let mut i = 0;
            while i + 8 <= b.len() {
                let n = u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
                if n < 8 || i + n > b.len() {
                    break;
                }
                match &b[i + 4..i + 8] {
                    b"vttc" => boxy.push(&b[i + 8..i + n]),
                    b"payl" => texty.push(&b[i + 8..i + n]),
                    _ => {}
                }
                i += n;
            }
        }
        let t = texty.join(&b'\n');
        return (!t.is_empty()).then_some(t);
    }
    let n = u16::from_be_bytes([*d.first()?, *d.get(1)?]) as usize;
    let t = d.get(2..2 + n)?;
    if t.starts_with(&[0xFE, 0xFF]) {
        let u: Vec<u16> = t[2..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        return Some(String::from_utf16_lossy(&u).into_bytes()).filter(|t| !t.is_empty());
    }
    (!t.is_empty()).then(|| t.to_vec())
}

/// Prekladanie paketov stôp podľa času v okne (v rámci stopy ostane poradie súboru).
#[derive(Debug, Default)]
struct Preplietac {
    fronty: Vec<VecDeque<(i64, Paket)>>,
    /// Najväčší čas (kľúč) doteraz v každej stope – monotónny kľúč aj pre Matrosku bez DTS.
    najvac: Vec<i64>,
    najvac_celkom: i64,
    bajtov: usize,
    /// Najmenší čas zobrazenia doteraz (spoločný začiatok záznamu).
    najmensi_pts: i64,
}

impl Preplietac {
    fn novy(stop: usize) -> Preplietac {
        Preplietac {
            fronty: (0..stop).map(|_| VecDeque::new()).collect(),
            najvac: vec![i64::MIN; stop],
            najvac_celkom: i64::MIN,
            bajtov: 0,
            najmensi_pts: i64::MAX,
        }
    }

    fn pridaj(&mut self, stopa: usize, cas_ns: i64, pts_ns: i64, p: Paket) {
        self.najmensi_pts = self.najmensi_pts.min(pts_ns);
        let k = self.najvac[stopa].max(cas_ns);
        self.najvac[stopa] = k;
        self.najvac_celkom = self.najvac_celkom.max(k);
        self.bajtov += p.data.len();
        self.fronty[stopa].push_back((k, p));
    }

    /// Ďalší paket, ktorý je mimo okna (alebo je okno plné); `vsetko` = koniec súboru.
    fn dalsi(&mut self, vsetko: bool) -> Option<Paket> {
        let (i, k) = self
            .fronty
            .iter()
            .enumerate()
            .filter_map(|(i, f)| f.front().map(|x| (i, x.0)))
            .min_by_key(|x| x.1)?;
        if !vsetko && k > self.najvac_celkom - OKNO_NS && self.bajtov <= NAJVIAC_V_OKNE {
            return None;
        }
        let (_, p) = self.fronty[i].pop_front()?;
        self.bajtov -= p.data.len();
        Some(p)
    }
}

/// Zapisovaná stopa súboru.
#[derive(Debug, Clone, Copy)]
struct VystupSuboru {
    mkv: usize,
    prevod: PrevodSuboru,
    video: bool,
    /// ns pridané k času (CodecDelay sa zapíše – čítačka ho od času odpočítala)
    posun_ns: i64,
}

/// Trvania snímok a rámcov (ns) zmerané zo začiatku súboru ([`crate::os_casu::zmeraj_trvanie`]); kontajner sa pri
/// tom čita od začiatku – patrí sem vlastné otvorenie súboru.
pub(crate) fn zmerane_trvania(kont: &mut dyn Kontajner) -> Vec<Option<u64>> {
    const PAKETOV: usize = 150;
    let stopy = kont.stopy().to_vec();
    let mut casy: Vec<Vec<i64>> = vec![Vec::new(); stopy.len()];
    let meria = |s: &Stopa| matches!(s.druh, DruhStopy::Video | DruhStopy::Zvuk);
    for _ in 0..PAKETOV * 20 {
        let Ok(Some(p)) = kont.dalsi_paket() else { break };
        if let (Some(c), Some(t)) = (casy.get_mut(p.stopa), p.dts.or(p.pts))
            && let Some(ns) = orchidea_media::cas::na_ns(t, stopy[p.stopa].zakladna)
        {
            c.push(ns);
        }
        if stopy.iter().zip(&casy).all(|(s, c)| !meria(s) || c.len() >= PAKETOV) {
            break;
        }
    }
    stopy
        .iter()
        .zip(casy)
        .map(|(s, mut c)| {
            // súbor bez časov dekódovania (MKV): poradie zobrazenia
            c.sort_unstable();
            meria(s).then(|| crate::os_casu::zmeraj_trvanie(&c)).flatten()
        })
        .collect()
}

/// Doplní trvanie snímky (obraz: zmerané má prednosť pred údajom kodeku) alebo rámca zvuku.
pub(crate) fn dopln_trvanie(p: &mut PopisStopy, zmerane: Option<u64>) {
    p.predvolene_trvanie_ns = match p.druh {
        DruhMkv::Video => zmerane.or(p.predvolene_trvanie_ns),
        DruhMkv::Zvuk => p.predvolene_trvanie_ns.or(zmerane),
        DruhMkv::Titulky => p.predvolene_trvanie_ns,
    };
}

/// Prebalí súbor MKV alebo MP4 (zdroj ľubovoľný – súbor, pamäť) do Matrosky; `zrusit` sa kontroluje priebežne.
pub fn prebal_subor<Z: ZdrojBajtov + 'static, W: Write + Seek>(
    zdroj: Z,
    vystup: W,
    volby: &VolbyPrebalenia,
    zrusit: Option<&AtomicBool>,
) -> Vysledok<(W, Suhrn)> {
    let zdroj = Arc::new(zdroj);
    let mut zaciatok = vec![0u8; (zdroj.dlzka().min(HLAVICKA_MKV as u64)) as usize];
    let n = zdroj.citaj_na(0, &mut zaciatok)?;
    zaciatok.truncate(n);
    let format = orchidea_media::rozpoznaj(&zaciatok[..zaciatok.len().min(1024)]);
    let hlavicka_mkv = match format {
        Some(FormatKontajnera::Matroska | FormatKontajnera::WebM) => Some(citanie::hlavicka(&zaciatok)?),
        Some(FormatKontajnera::Mp4 | FormatKontajnera::QuickTime) => None,
        Some(f) => {
            return Err(Chyba::Chybajuce(format!("prebalenie: formát {} sa do MKV neprebaľuje", f.meno())));
        }
        None => {
            return Err(Chyba::PoskodeneData("prebalenie: neznámy formát súboru (nie MKV ani MP4)".into()));
        }
    };
    drop(zaciatok);
    let udaje_mp4 = match hlavicka_mkv {
        None => mp4_udaje::najdi_moov(zdroj.as_ref()).map(|m| mp4_udaje::udaje_stop(&m)).unwrap_or_default(),
        Some(_) => Vec::new(),
    };
    let trvania = zmerane_trvania(orchidea_media::otvor(zdroj.clone(), Limity::default())?.as_mut());
    let mut kont = orchidea_media::otvor(zdroj, Limity::default())?;
    let stopy = kont.stopy().to_vec();
    let trvanie_ms = kont.trvanie_ns().map(|n| n / 1_000_000);
    // kandidáti a dôvody preskočenia
    let mut na_zapis = Vec::new();
    let mut prevody = vec![None; stopy.len()];
    let mut dovody: Vec<Option<String>> = vec![None; stopy.len()];
    for (i, s) in stopy.iter().enumerate() {
        let opis = match &hlavicka_mkv {
            Some(h) => match h.stopy.iter().find(|t| t.cislo == s.cislo) {
                Some(t) if t.kodovanie && matches!(&s.kodek, Kodek::Neznamy(m) if m.ends_with(')')) => {
                    Err("stopa je komprimovaná alebo šifrovaná – preskočené".to_string())
                }
                Some(t) => stopa_z_mkv(t, i).map(|z| (PrevodSuboru::Bez, z)),
                None => Err("stopa chýba v zozname stôp".into()),
            },
            None => stopa_z_mp4(s, i, udaje_mp4.iter().find(|u| u.id == s.cislo)).map(|(pv, mut z)| {
                if z.popis.druh == DruhMkv::Titulky {
                    (z.titulkov, z.bajtov) = pocty_titulkov(kont.as_ref(), i);
                }
                (pv, z)
            }),
        };
        match opis {
            Ok((pv, mut z)) => {
                dopln_trvanie(&mut z.popis, trvania.get(i).copied().flatten());
                prevody[i] = Some(pv);
                na_zapis.push(z);
            }
            Err(d) => dovody[i] = Some(d),
        }
    }
    let (na_zapis, vynechane) = prebalenie::vyber_a_uprav(na_zapis, volby, trvanie_ms);
    for (id, d) in vynechane {
        if let Some(i) = stopy.iter().position(|s| s.cislo == id) {
            dovody[i] = Some(d);
        }
    }
    if na_zapis.is_empty() {
        return Err(Chyba::Chybajuce(
            "prebalenie: v súbore nie je žiadna vybraná stopa, ktorú vie MKV zapísať".into(),
        ));
    }
    let mut mapa: Vec<Option<VystupSuboru>> = vec![None; stopy.len()];
    for (cislo, z) in na_zapis.iter().enumerate() {
        let i = z.poradie;
        let posun = z.popis.oneskorenie_kodeku_ns.map_or(0, |n| n as i64);
        let prevod = prevody[i].unwrap_or(PrevodSuboru::Bez);
        mapa[i] =
            Some(VystupSuboru { mkv: cislo, prevod, video: z.popis.druh == DruhMkv::Video, posun_ns: posun });
    }
    let mut zaznam: Vec<ZaznamStopy> = stopy
        .iter()
        .enumerate()
        .map(|(i, s)| ZaznamStopy {
            pid: s.cislo.min(u16::MAX as u64) as u16,
            druh: s.druh,
            kodek: s.kodek.meno(),
            jazyk: s.jazyk.clone(),
            stav: match (&dovody[i], mapa[i]) {
                (_, Some(v)) => StavStopy::Zapisana { cislo: v.mkv as u64 + 1 },
                (Some(d), None) => StavStopy::Preskocena(d.clone()),
                (None, None) => StavStopy::Preskocena("nezapísaná".into()),
            },
        })
        .collect();
    let volby_mkv = VolbyMkv {
        nazov: volby.nazov.clone(),
        datum_unix_s: volby.datum_unix_s,
        zrno_uid: volby.zrno_uid.unwrap_or_else(zrno_z_hodin),
        znacky: volby.znacky.clone(),
        ..VolbyMkv::default()
    };
    let popisy: Vec<PopisStopy> = na_zapis.into_iter().map(|z| z.popis).collect();
    let mut zap = ZapisovacMkv::novy(vystup, volby_mkv, popisy)?;
    let zakladne: Vec<_> = stopy.iter().map(|s| s.zakladna).collect();
    let mut prepl = Preplietac::novy(stopy.len());
    let mut t0: Option<i64> = None;
    let zaciatok_osi = kont.zaciatok_ns().unwrap_or(0);
    let (mut zahodenych, mut prijatych_b) = (0u64, 0u64);
    let mut koniec = false;
    let mut pocet = 0u64;
    while !koniec {
        pocet += 1;
        if pocet.is_multiple_of(256) && zrusit.is_some_and(|z| z.load(Ordering::Relaxed)) {
            return Err(Chyba::Limit("prebalenie zrušené".into()));
        }
        match kont.dalsi_paket()? {
            Some(p) => {
                let Some(v) = mapa.get(p.stopa).copied().flatten() else { continue };
                prijatych_b += p.data.len() as u64;
                let Some(pts) = p.pts.and_then(|t| orchidea_media::cas::na_ns(t, zakladne[p.stopa])) else {
                    zahodenych += 1;
                    continue;
                };
                let kluc =
                    p.dts.and_then(|t| orchidea_media::cas::na_ns(t, zakladne[p.stopa])).unwrap_or(pts);
                prepl.pridaj(p.stopa, kluc + v.posun_ns, pts + v.posun_ns, p);
            }
            None => koniec = true,
        }
        while let Some(p) = prepl.dalsi(koniec) {
            // spoločný začiatok: najmenší čas v prvom okne (nie neskôr ako začiatok osi kontajnera)
            let nula = *t0.get_or_insert(prepl.najmensi_pts.min(zaciatok_osi));
            let Some(v) = mapa.get(p.stopa).copied().flatten() else { continue };
            let cas = cas_paketu(&p, &mapa, &zakladne) - nula;
            if cas < 0 {
                zahodenych += 1;
                continue;
            }
            let data = match v.prevod {
                PrevodSuboru::Bez => p.data,
                PrevodSuboru::TextMp4 => match text_mp4(&p.data) {
                    Some(t) => t,
                    None => continue,
                },
            };
            if data.is_empty() {
                zahodenych += 1;
                continue;
            }
            let trvanie = p
                .trvanie
                .and_then(|t| orchidea_media::cas::na_ns(t, zakladne[p.stopa]))
                .map(|n| (n + 500_000) / 1_000_000);
            zap.zapis_blok(v.mkv, (cas + 500_000) / 1_000_000, trvanie, p.klucovy || !v.video, &data)?;
        }
    }
    let nula = t0.unwrap_or(0);
    let zdrojove: Vec<Kapitola> = kont
        .kapitoly()
        .iter()
        .map(|k| Kapitola {
            od_ms: (k.od_ns - nula).max(0) / 1_000_000,
            meno: k.nazov.clone().unwrap_or_default(),
        })
        .collect();
    let kapitol = prebalenie::nastav_kapitoly(&mut zap, &volby.kapitoly, zdrojove);
    for z in &mut zaznam {
        if let StavStopy::Zapisana { cislo } = z.stav
            && cislo == 0
        {
            z.stav = StavStopy::Preskocena("nezapísaná".into());
        }
    }
    let suhrn = Suhrn {
        stopy: zaznam,
        blokov: zap.blokov(),
        trvanie_ms: zap.trvanie_ms(),
        zaciatok_pts: None,
        zahodenych,
        kapitol,
        prijatych_b,
        zapisanych_b: zap.bajtov_blokov(),
    };
    Ok((zap.dokonci()?, suhrn))
}

/// Čas paketu v ns (PTS + posun kodeku).
fn cas_paketu(p: &Paket, mapa: &[Option<VystupSuboru>], zakladne: &[orchidea_jadro::Zlomok]) -> i64 {
    let posun = mapa.get(p.stopa).copied().flatten().map_or(0, |v| v.posun_ns);
    p.pts.and_then(|t| orchidea_media::cas::na_ns(t, zakladne[p.stopa])).unwrap_or(0) + posun
}

/// Druh stopy orchidea-media → druh Matroska (na zobrazenie v sonde).
pub(crate) fn druh_mkv(d: DruhStopy) -> Option<DruhMkv> {
    match d {
        DruhStopy::Video => Some(DruhMkv::Video),
        DruhStopy::Zvuk => Some(DruhMkv::Zvuk),
        DruhStopy::Titulky => Some(DruhMkv::Titulky),
        _ => None,
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn opus_z_dops() {
        let dops = [0, 2, 0x01, 0x38, 0, 0, 0xBB, 0x80, 0, 0, 0];
        let h = opus_head(&dops).unwrap();
        assert_eq!(&h[..8], b"OpusHead");
        assert_eq!(h[8..], [1, 2, 0x38, 0x01, 0x80, 0xBB, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn texty_mp4() {
        let mut tx3g = vec![0, 5];
        tx3g.extend_from_slice(b"Ahoj!");
        assert_eq!(text_mp4(&tx3g).as_deref(), Some(&b"Ahoj!"[..]));
        assert_eq!(text_mp4(&[0, 0]), None);
        let mut payl = 12u32.to_be_bytes().to_vec();
        payl.extend_from_slice(b"paylTEXT");
        let mut vttc = ((8 + payl.len()) as u32).to_be_bytes().to_vec();
        vttc.extend_from_slice(b"vttc");
        vttc.extend_from_slice(&payl);
        assert_eq!(text_mp4(&vttc).as_deref(), Some(&b"TEXT"[..]));
        assert_eq!(text_mp4(&[0, 0, 0, 8, b'v', b't', b't', b'e']), None);
    }

    #[test]
    fn genericke_mena_obsluhy() {
        assert!(genericke_meno("SoundHandler"));
        assert!(genericke_meno("Core Media Audio"));
        assert!(!genericke_meno("Slovenčina"));
    }
}
