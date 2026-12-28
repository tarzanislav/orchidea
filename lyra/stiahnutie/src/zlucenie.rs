//! **Zlúčenie stôp HLS do jedného MKV** (H479) – video, všetky zvukové vydania a titulky stiahnuté ako samostatné
//! mediálne zoznamy (každá stopa vo vlastnom dočasnom súbore) sa zapíšu do jedného súboru Matroska.
//!
//! - **fMP4** (RFC 8216 §3.3, ISO/IEC 14496-12 §8.8): súbor stopy = inicializácia (`EXT-X-MAP`: `moov` so `stsd` –
//!   `avcC`/`hvcC`/`esds`/`dac3`/`dec3` – a `mvex/trex`) a za ňou segmenty `moof`+`mdat`; číta ho čítačka
//!   orchidea-media (fragmentované MP4: `tfhd`, `tfdt`, `trun`), popis stopy pre Matrosku ako pri MP4 → MKV
//!   ([`crate::subory`]).
//! - **WebVTT:** súbor stopy = rámce segmentov (`OVTT`, začiatok segmentu v zozname v ms, dĺžka, text segmentu);
//!   tágy sa prevedú na `S_TEXT/UTF8` ([`crate::webvtt`]), rovnaké tágy zo susedných segmentov sa zapíšu raz.
//! - **Časová os:** všetky stopy jedného zoznamu majú spoločnú os médií (`tfdt`, RFC 8216 §3.3 a §6.2.4); nula
//!   zoznamu = začiatok osi videa (najskorší čas prezentácie, `Kontajner::zaciatok_ns`). WebVTT podľa
//!   `X-TIMESTAMP-MAP` (MPEGTS v 90 kHz, 33-bitové pretečenie sa dorovná k osi videa); keď mapa vedie mimo
//!   segment o viac ako 2 min, berie sa čas tágy od začiatku zoznamu (zoznamy bez mapy).
//! - **Orezanie** (`zaciatok_s`, `koniec_s` od začiatku zoznamu): záznam začne poslednou kľúčovou snímkou videa
//!   pred začiatkom (všetky stopy od jej času), pakety s časom za koncom sa zahodia – ako pri MPEG-TS.
//! - Pakety sa berú zo súborov podľa času dekódovania (najmenší najprv) – klastre majú stopy prepletené.
//! - Mená, poradie, príznaky ([`crate::pravidla`]), výber stôp ([`crate::VyberStop`]) a kapitoly
//!   ([`crate::kapitoly`]) platia rovnako ako pri iných zdrojoch.

use crate::hls_vydania::{self, PopisHls};
use crate::jazyky;
use crate::mkv::{DruhMkv, PopisStopy, VolbyMkv, ZapisovacMkv, zrno_z_hodin};
use crate::mp4_udaje;
use crate::os_casu::{OsCasu, Prahy};
use crate::pravidla::StopaNaZapis;
use crate::prebalenie::{self, StavStopy, Suhrn, VolbyPrebalenia, ZaznamStopy};
use crate::subory::{self, PrevodSuboru};
use crate::webvtt;
use orchidea_jadro::{Chyba, Vysledok, Zlomok};
use orchidea_media::zdroj::SuborovyZdroj;
use orchidea_media::{DruhStopy, Kontajner, Limity};
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Značka rámca segmentu WebVTT v dočasnom súbore.
pub const RAMEC_VTT: &[u8; 4] = b"OVTT";
/// Najväčší segment WebVTT.
pub const NAJVIAC_VTT: usize = 4 << 20;
/// Odchýlka času tágy od segmentu, nad ktorou sa mapa `X-TIMESTAMP-MAP` považuje za nepoužiteľnú.
const ODCHYLKA_VTT_NS: i64 = 120_000_000_000;
/// Ako dlho za začiatkom orezania sa čaká na kľúčovú snímku.
const CAKANIE_NA_KLUC_NS: i64 = 20_000_000_000;
/// 2^33 tikov 90 kHz – pretečenie časových značiek MPEG.
const PRETECENIE_90K: i64 = 1 << 33;

/// Obsah dočasného súboru stopy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObsahZdroja {
    /// inicializácia fMP4 a segmenty
    Mp4(PathBuf),
    /// rámce segmentov WebVTT
    Vtt(PathBuf),
    /// stopa sa nestiahla (dôvod)
    Nepodporeny(String),
}

/// Zdroj zlúčenia – jedna stopa HLS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZdrojZlucenia {
    pub id: u64,
    pub druh: DruhMkv,
    pub obsah: ObsahZdroja,
    pub popis: PopisHls,
}

/// Rámec segmentu WebVTT do dočasného súboru.
pub fn ramec_vtt(zaciatok_ms: u64, text: &[u8]) -> Vec<u8> {
    let mut v = RAMEC_VTT.to_vec();
    v.extend_from_slice(&zaciatok_ms.to_be_bytes());
    v.extend_from_slice(&(text.len() as u32).to_be_bytes());
    v.extend_from_slice(text);
    v
}

/// Rámce segmentov WebVTT zo súboru: (začiatok segmentu v ms, text).
pub fn citaj_ramce_vtt(cesta: &Path) -> Vysledok<Vec<(u64, String)>> {
    let mut d = Vec::new();
    std::fs::File::open(cesta)
        .and_then(|mut f| f.read_to_end(&mut d))
        .map_err(|e| Chyba::Chybajuce(format!("titulky: dočasný súbor ({:?})", e.kind())))?;
    let mut v = Vec::new();
    let mut i = 0;
    while i + 16 <= d.len() {
        if &d[i..i + 4] != RAMEC_VTT {
            return Err(Chyba::PoskodeneData("titulky: poškodený dočasný súbor WebVTT".into()));
        }
        let zac = u64::from_be_bytes(d[i + 4..i + 12].try_into().unwrap_or_default());
        let n = u32::from_be_bytes(d[i + 12..i + 16].try_into().unwrap_or_default()) as usize;
        let Some(t) = d.get(i + 16..i + 16 + n) else { break };
        v.push((zac, String::from_utf8_lossy(t).into_owned()));
        i += 16 + n;
    }
    Ok(v)
}

/// Tága v osi médií (ns).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct TagaOs {
    od_ns: i64,
    do_ns: i64,
    text: String,
    /// čas nesedí s polohou segmentu v zozname (za skokom časovej osi): poloha segmentu, podľa ktorej sa zaradí
    odhad_ns: Option<i64>,
}

/// Tágy WebVTT všetkých segmentov v osi médií; `t0_ns` = začiatok osi videa (nula zoznamu).
fn tagy_v_osi(ramce: &[(u64, String)], t0_ns: i64) -> Vec<TagaOs> {
    let t0_90k = (t0_ns as i128 * 90_000 / 1_000_000_000) as i64;
    let mut v = Vec::new();
    for (zac_ms, text) in ramce {
        let Some(s) = webvtt::rozober(text) else { continue };
        let segment_ns = t0_ns + *zac_ms as i64 * 1_000_000;
        let (mpegts, local_ms) = s.mapa.unwrap_or((0, 0));
        // 33-bitové pretečenie: MPEGTS najbližšie k osi videa
        let k = ((t0_90k - mpegts) as f64 / PRETECENIE_90K as f64).round() as i64;
        let zaklad_ns = ((mpegts + k * PRETECENIE_90K) as i128 * 1_000_000_000 / 90_000) as i64;
        let podla_mapy = |ms: i64| zaklad_ns + (ms - local_ms) * 1_000_000;
        let od_zoznamu = |ms: i64| t0_ns + ms * 1_000_000;
        let prvy = s.tagy.first().map_or(0, |t| t.od_ms);
        let mapa_sedi = (podla_mapy(prvy) - segment_ns).abs() <= ODCHYLKA_VTT_NS;
        let zoznam_sedi = (od_zoznamu(prvy) - segment_ns).abs() <= ODCHYLKA_VTT_NS;
        let prevod: &dyn Fn(i64) -> i64 = if mapa_sedi || !zoznam_sedi { &podla_mapy } else { &od_zoznamu };
        let odhad_ns = (!mapa_sedi && !zoznam_sedi).then_some(segment_ns);
        for t in s.tagy {
            v.push(TagaOs { od_ns: prevod(t.od_ms), do_ns: prevod(t.do_ms), text: t.text, odhad_ns });
        }
    }
    v.sort_by(|a, b| (a.odhad_ns.unwrap_or(a.od_ns), a).cmp(&(b.odhad_ns.unwrap_or(b.od_ns), b)));
    // rovnaká tága zo susedných segmentov raz (za skokom sa líši len odhadom)
    v.dedup_by(|b, a| (a.od_ns, a.do_ns, &a.text) == (b.od_ns, b.do_ns, &b.text));
    v
}

/// Položka na zápis.
#[derive(Debug)]
struct Polozka {
    /// index stopy v zozname všetkých stôp
    stopa: usize,
    kluc_ns: i64,
    pts_ns: i64,
    trvanie_ns: Option<i64>,
    klucovy: bool,
    data: Vec<u8>,
    /// titulky za skokom osi: `pts_ns` je ešte v pôvodných značkách, `kluc_ns` je odhad podľa zoznamu
    odhad: bool,
}

/// Čítač jedného zdroja.
enum Citac {
    Mp4 {
        kont: Box<dyn Kontajner>,
        /// index stopy kontajnera → index v zozname všetkých stôp
        mapa: Vec<Option<usize>>,
        zakladne: Vec<Zlomok>,
        posuny: Vec<i64>,
        prevody: Vec<PrevodSuboru>,
        riedke: Vec<bool>,
    },
    Vtt {
        stopa: usize,
        tagy: std::vec::IntoIter<TagaOs>,
    },
}

impl Citac {
    fn dalsi(&mut self, os: &mut OsCasu) -> Vysledok<Option<Polozka>> {
        match self {
            Citac::Mp4 { kont, mapa, zakladne, posuny, prevody, riedke } => loop {
                let Some(p) = kont.dalsi_paket()? else { return Ok(None) };
                let Some(stopa) = mapa.get(p.stopa).copied().flatten() else { continue };
                let z = zakladne[p.stopa];
                let Some(pts) = p.pts.and_then(|t| orchidea_media::cas::na_ns(t, z)) else { continue };
                let posun = posuny[p.stopa];
                let kluc = p.dts.and_then(|t| orchidea_media::cas::na_ns(t, z)).unwrap_or(pts);
                let data = match prevody[p.stopa] {
                    PrevodSuboru::Bez => p.data,
                    PrevodSuboru::TextMp4 => match subory::text_mp4(&p.data) {
                        Some(t) => t,
                        None => continue,
                    },
                };
                let trvanie_ns = p.trvanie.and_then(|t| orchidea_media::cas::na_ns(t, z));
                // neohlásený skok časových značiek (záznam z viacerých kusov) – os ostane súvislá
                let posun = posun + os.posun(stopa, kluc, trvanie_ns.unwrap_or(0), riedke[p.stopa]);
                return Ok(Some(Polozka {
                    stopa,
                    kluc_ns: kluc + posun,
                    pts_ns: pts + posun,
                    trvanie_ns,
                    klucovy: p.klucovy,
                    data,
                    odhad: false,
                }));
            },
            Citac::Vtt { stopa, tagy } => Ok(tagy.next().map(|t| Polozka {
                stopa: *stopa,
                kluc_ns: t.odhad_ns.unwrap_or(t.od_ns),
                pts_ns: t.od_ns,
                odhad: t.odhad_ns.is_some(),
                trvanie_ns: Some(t.do_ns - t.od_ns),
                klucovy: true,
                data: t.text.into_bytes(),
            })),
        }
    }
}

/// Stopa zlúčenia.
struct Stopa {
    z: StopaNaZapis,
    druh: DruhStopy,
    kodek: String,
}

/// Údaje z hlavného zoznamu do popisu stopy (jazyk, meno, príznaky); jazyk zo zdroja ostane, keď ho HLS neuvádza.
fn pouzi_popis(z: &mut StopaNaZapis, p: &PopisHls) {
    let d = &mut z.popis;
    if p.jazyk.is_some() {
        d.jazyk = p.jazyk.clone();
    } else if p.povodna || jazyky::neurceny(d.jazyk.as_deref()) {
        d.jazyk = Some("und".into());
    }
    d.predvolena |= p.predvolena;
    d.vynutena |= p.vynutena;
    d.pre_nepocujucich |= p.pre_nepocujucich;
    d.pre_nevidiacich |= p.pre_nevidiacich;
    if p.povodna {
        d.povodna = Some(true);
    }
    if p.meno.is_some() {
        z.meno_zdroja = p.meno.clone();
    }
}

fn druh_media(d: DruhMkv) -> DruhStopy {
    match d {
        DruhMkv::Video => DruhStopy::Video,
        DruhMkv::Zvuk => DruhStopy::Zvuk,
        DruhMkv::Titulky => DruhStopy::Titulky,
    }
}

/// Zlúči stopy HLS do MKV. `trvanie_ms` = dĺžka záznamu (pravidlá titulkov podľa množstva).
pub fn zluc<W: Write + Seek>(
    zdroje: &[ZdrojZlucenia],
    vystup: W,
    volby: &VolbyPrebalenia,
    trvanie_ms: Option<i64>,
    zrusit: Option<&AtomicBool>,
) -> Vysledok<(W, Suhrn)> {
    let mut stopy: Vec<Stopa> = Vec::new();
    let mut nezapisane: Vec<ZaznamStopy> = Vec::new();
    let mut citace: Vec<Citac> = Vec::new();
    let mut t0_videa: Option<i64> = None;
    let mut t0_ine: Option<i64> = None;
    let mut vtt: Vec<(usize, Vec<(u64, String)>)> = Vec::new();
    for zdroj in zdroje {
        match &zdroj.obsah {
            ObsahZdroja::Nepodporeny(d) => nezapisane.push(ZaznamStopy {
                pid: zdroj.id.min(u16::MAX as u64) as u16,
                druh: druh_media(zdroj.druh),
                kodek: "?".into(),
                jazyk: zdroj.popis.jazyk.clone(),
                stav: StavStopy::Preskocena(d.clone()),
            }),
            ObsahZdroja::Mp4(cesta) => {
                let subor = Arc::new(SuborovyZdroj::otvor(cesta)?);
                let trvania = subory::zmerane_trvania(
                    orchidea_media::otvor(subor.clone(), Limity::default())?.as_mut(),
                );
                let udaje = mp4_udaje::najdi_moov(subor.as_ref())
                    .map(|m| mp4_udaje::udaje_stop(&m))
                    .unwrap_or_default();
                let kont = orchidea_media::otvor(subor, Limity::default())?;
                let n = kont.stopy().len();
                let (mut mapa, mut posuny, mut prevody) =
                    (vec![None; n], vec![0; n], vec![PrevodSuboru::Bez; n]);
                let zakladne: Vec<Zlomok> = kont.stopy().iter().map(|s| s.zakladna).collect();
                let riedke = kont.stopy().iter().map(|s| s.druh == DruhStopy::Titulky).collect();
                let mut prva = true;
                for (i, s) in kont.stopy().iter().enumerate() {
                    let poradie = stopy.len() + nezapisane.len();
                    match subory::stopa_z_mp4(s, poradie, udaje.iter().find(|u| u.id == s.cislo)) {
                        Ok((pv, mut z)) => {
                            subory::dopln_trvanie(&mut z.popis, trvania.get(i).copied().flatten());
                            let hlavna = prva && z.popis.druh == zdroj.druh;
                            z.id = if hlavna { zdroj.id } else { zdroj.id * 100 + i as u64 + 1 };
                            if hlavna {
                                prva = false;
                                pouzi_popis(&mut z, &zdroj.popis);
                            }
                            posuny[i] = z.popis.oneskorenie_kodeku_ns.map_or(0, |n| n as i64);
                            prevody[i] = pv;
                            mapa[i] = Some(stopy.len());
                            stopy.push(Stopa { z, druh: s.druh, kodek: s.kodek.meno() });
                        }
                        Err(d) => nezapisane.push(ZaznamStopy {
                            pid: zdroj.id.min(u16::MAX as u64) as u16,
                            druh: s.druh,
                            kodek: s.kodek.meno(),
                            jazyk: s.jazyk.clone(),
                            stav: StavStopy::Preskocena(d),
                        }),
                    }
                }
                let t0 = kont.zaciatok_ns().unwrap_or(0);
                if zdroj.druh == DruhMkv::Video {
                    t0_videa = Some(t0_videa.map_or(t0, |v| v.min(t0)));
                } else {
                    t0_ine = Some(t0_ine.map_or(t0, |v| v.min(t0)));
                }
                citace.push(Citac::Mp4 { kont, mapa, zakladne, posuny, prevody, riedke });
            }
            ObsahZdroja::Vtt(cesta) => {
                let ramce = citaj_ramce_vtt(cesta)?;
                let mut z = hls_vydania::stopa_na_zapis(
                    zdroj.id,
                    stopy.len() + nezapisane.len(),
                    DruhMkv::Titulky,
                    "S_TEXT/UTF8",
                    &zdroj.popis,
                );
                let mut tagov = 0u64;
                let mut bajtov = 0u64;
                for (_, t) in &ramce {
                    if let Some(s) = webvtt::rozober(t) {
                        tagov += s.tagy.len() as u64;
                        bajtov += s.tagy.iter().map(|t| t.text.len() as u64).sum::<u64>();
                    }
                }
                (z.titulkov, z.bajtov) = (Some(tagov), Some(bajtov));
                vtt.push((stopy.len(), ramce));
                stopy.push(Stopa { z, druh: DruhStopy::Titulky, kodek: "WebVTT".into() });
            }
        }
    }
    // nula zoznamu = začiatok osi videa (bez videa najskorší začiatok ostatných stôp)
    let t0 = t0_videa.or(t0_ine).unwrap_or(0);
    for (stopa, ramce) in vtt {
        citace.push(Citac::Vtt { stopa, tagy: tagy_v_osi(&ramce, t0).into_iter() });
    }
    let kandidati: Vec<StopaNaZapis> = stopy.iter().map(|s| s.z.clone()).collect();
    let (na_zapis, vynechane) = prebalenie::vyber_a_uprav(kandidati, volby, trvanie_ms);
    if na_zapis.is_empty() {
        return Err(Chyba::Chybajuce("zlúčenie: žiadna vybraná stopa, ktorú vie MKV zapísať".into()));
    }
    // index v zozname všetkých stôp → index stopy MKV
    let mut mkv: Vec<Option<usize>> = vec![None; stopy.len()];
    for (cislo, z) in na_zapis.iter().enumerate() {
        if let Some(i) = stopy.iter().position(|s| s.z.id == z.id) {
            mkv[i] = Some(cislo);
        }
    }
    let hlavne_video = na_zapis.iter().find(|z| z.popis.druh == DruhMkv::Video).map(|z| z.id);
    let hlavne_video = hlavne_video.and_then(|id| stopy.iter().position(|s| s.z.id == id));
    let mut zaznam: Vec<ZaznamStopy> = stopy
        .iter()
        .enumerate()
        .map(|(i, s)| ZaznamStopy {
            pid: s.z.id.min(u16::MAX as u64) as u16,
            druh: s.druh,
            kodek: s.kodek.clone(),
            jazyk: s.z.popis.jazyk.clone(),
            stav: match mkv[i] {
                Some(c) => StavStopy::Zapisana { cislo: c as u64 + 1 },
                None => StavStopy::Preskocena(
                    vynechane
                        .iter()
                        .find(|(id, _)| *id == s.z.id)
                        .map_or("nezapísaná".to_string(), |x| x.1.clone()),
                ),
            },
        })
        .collect();
    zaznam.extend(nezapisane);
    let volby_mkv = VolbyMkv {
        nazov: volby.nazov.clone(),
        datum_unix_s: volby.datum_unix_s,
        zrno_uid: volby.zrno_uid.unwrap_or_else(zrno_z_hodin),
        znacky: volby.znacky.clone(),
        ..VolbyMkv::default()
    };
    let popisy: Vec<PopisStopy> = na_zapis.into_iter().map(|z| z.popis).collect();
    let mut zap = ZapisovacMkv::novy(vystup, volby_mkv, popisy)?;
    let video: Vec<bool> = stopy.iter().map(|s| s.z.popis.druh == DruhMkv::Video).collect();
    let zac_ns = t0 + volby.zaciatok_s.map_or(0, |s| (s.max(0.0) * 1e9) as i64);
    let kon_ns = volby.koniec_s.map(|s| t0 + (s * 1e9) as i64);
    // objem zdrojov, z ktorých sa niečo zapisuje (obálka fMP4 je pár percent)
    let prijatych_b: u64 = zdroje
        .iter()
        .filter(|z| stopy.iter().enumerate().any(|(i, s)| s.z.id == z.id && mkv[i].is_some()))
        .filter_map(|z| match &z.obsah {
            ObsahZdroja::Mp4(c) => std::fs::metadata(c).ok().map(|m| m.len()),
            _ => None,
        })
        .sum();
    let mut os = OsCasu::nova(Prahy::za_sekundu(1_000_000_000));
    let mut cakajuce: Vec<Option<Polozka>> = (0..citace.len()).map(|_| None).collect();
    let mut hotove = vec![false; citace.len()];
    let mut nula: Option<i64> = None;
    let mut kandidat: Option<i64> = None;
    let mut predbeh: Vec<Polozka> = Vec::new();
    let mut zahodenych = 0u64;
    let mut pocet = 0u64;
    loop {
        pocet += 1;
        if pocet.is_multiple_of(256) && zrusit.is_some_and(|z| z.load(Ordering::Relaxed)) {
            return Err(Chyba::Limit("zlúčenie zrušené".into()));
        }
        for (i, c) in citace.iter_mut().enumerate() {
            if cakajuce[i].is_none() && !hotove[i] {
                match c.dalsi(&mut os)? {
                    Some(p) => cakajuce[i] = Some(p),
                    None => hotove[i] = true,
                }
            }
        }
        let Some(i) = (0..cakajuce.len())
            .filter(|&i| cakajuce[i].is_some())
            .min_by_key(|&i| cakajuce[i].as_ref().map_or(i64::MAX, |p| p.kluc_ns))
        else {
            break;
        };
        let Some(mut p) = cakajuce[i].take() else { break };
        if p.odhad {
            p.pts_ns = os.blizko(p.pts_ns, p.kluc_ns, ODCHYLKA_VTT_NS).unwrap_or(p.kluc_ns);
        }
        if mkv[p.stopa].is_none() {
            continue;
        }
        if let Some(k) = kon_ns {
            if p.kluc_ns >= k + 1_000_000_000 {
                // všetky zdroje sú za koncom (berie sa najmenší čas) – hotovo
                break;
            }
            if p.pts_ns >= k {
                zahodenych += 1;
                continue;
            }
        }
        if nula.is_none() {
            // začiatok: posledná kľúčová snímka hlavného videa pred cieľom (ako pri MPEG-TS)
            match hlavne_video {
                Some(hv) if p.stopa == hv => {
                    if p.klucovy && p.pts_ns <= zac_ns {
                        kandidat = Some(p.pts_ns);
                        zahodenych += predbeh.len() as u64;
                        predbeh.clear();
                        predbeh.push(p);
                        continue;
                    }
                    if p.pts_ns > zac_ns {
                        if kandidat.is_none() {
                            if !p.klucovy && p.pts_ns <= zac_ns + CAKANIE_NA_KLUC_NS {
                                zahodenych += 1;
                                continue;
                            }
                            kandidat = Some(p.pts_ns);
                        }
                        nula = kandidat;
                        for q in std::mem::take(&mut predbeh) {
                            zapis(&mut zap, &mkv, &video, nula.unwrap_or(0), q, &mut zahodenych)?;
                        }
                        zapis(&mut zap, &mkv, &video, nula.unwrap_or(0), p, &mut zahodenych)?;
                        continue;
                    }
                    if kandidat.is_some() {
                        predbeh.push(p);
                    } else {
                        zahodenych += 1;
                    }
                    continue;
                }
                Some(_) => {
                    if kandidat.is_some() {
                        predbeh.push(p);
                    } else {
                        zahodenych += 1;
                    }
                    continue;
                }
                None => {
                    if p.pts_ns + p.trvanie_ns.unwrap_or(0) <= zac_ns {
                        zahodenych += 1;
                        continue;
                    }
                    nula = Some(p.pts_ns.max(zac_ns.min(p.pts_ns)));
                }
            }
        }
        zapis(&mut zap, &mkv, &video, nula.unwrap_or(0), p, &mut zahodenych)?;
    }
    // krátky záznam: video nikdy neprekročilo cieľ – zapíše sa od kandidáta
    if nula.is_none()
        && let Some(k) = kandidat
    {
        for q in std::mem::take(&mut predbeh) {
            zapis(&mut zap, &mkv, &video, k, q, &mut zahodenych)?;
        }
    }
    let kapitol = prebalenie::nastav_kapitoly(&mut zap, &volby.kapitoly, Vec::new());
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

/// Zápis bloku: čas od nuly v ms; záporný (snímky pred začiatkom) sa zahodí.
fn zapis<W: Write + Seek>(
    zap: &mut ZapisovacMkv<W>,
    mkv: &[Option<usize>],
    video: &[bool],
    nula: i64,
    p: Polozka,
    zahodenych: &mut u64,
) -> Vysledok<()> {
    let Some(cislo) = mkv[p.stopa] else { return Ok(()) };
    let cas = p.pts_ns - nula;
    if cas < 0 || p.data.is_empty() {
        *zahodenych += 1;
        return Ok(());
    }
    let trvanie = p.trvanie_ns.map(|n| (n + 500_000) / 1_000_000);
    let kluc = p.klucovy || !video[p.stopa];
    zap.zapis_blok(cislo, (cas + 500_000) / 1_000_000, trvanie, kluc, &p.data)
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI bez dočasného priečinka")]
    fn ramce_a_mapa_vtt() {
        let p =
            (if cfg!(target_family = "wasm") { std::path::PathBuf::from(".") } else { std::env::temp_dir() })
                .join(format!("orchidea-h479-vtt-{}", std::process::id()));
        let t1 =
            "WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:900000,LOCAL:00:00:00.000\n\n00:00:01.000 --> 00:00:02.000\nA\n";
        let t2 = "WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:900000,LOCAL:00:00:00.000\n\n00:00:01.000 --> 00:00:02.000\nA\n\n\
                  00:00:11.000 --> 00:00:12.000\nB\n";
        let mut d = ramec_vtt(0, t1.as_bytes());
        d.extend(ramec_vtt(10_000, t2.as_bytes()));
        std::fs::write(&p, &d).unwrap();
        let r = citaj_ramce_vtt(&p).unwrap();
        let _ = std::fs::remove_file(&p);
        assert_eq!(r.len(), 2);
        // os videa začína na 10 s (MPEGTS 900000) – tága A je 1 s od začiatku, raz
        let t = tagy_v_osi(&r, 10_000_000_000);
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].od_ns, 11_000_000_000);
        assert_eq!(t[1].od_ns, 21_000_000_000);
        // os s pretečením 2^33: MPEGTS sa dorovná
        let t0 = (PRETECENIE_90K + 900_000) as i128 * 1_000_000_000 / 90_000;
        let t = tagy_v_osi(&r, t0 as i64);
        assert_eq!(t[0].od_ns - t0 as i64, 1_000_000_000);
    }
}
