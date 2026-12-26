//! **Jednoduché čítanie Matrosky** – rozbor súboru zapísaného týmto balíkom: na skúšky zapisovača a na
//! pokračovanie prerušeného sťahovania (posledný celý blok, stopy).
//!
//! Znesie, čo nechá prerušený živý zápis: segment a posledný klaster s **neznámou dĺžkou** (klaster neznámej
//! dĺžky končí prvým prvkom, ktorý je priamym dieťaťom segmentu – RFC 8794 §6.2, RFC 9559 §6.2) a súbor
//! useknutý uprostred prvku (neúplný posledný prvok sa vynechá a `uplny` = `false`). Nečíta lacing (zapisovač
//! ho nepoužíva) – blok s lacingom sa vráti s údajmi tak, ako sú.

use crate::ebml::{self, Hlavicka};
use crate::id::*;
use crate::mkv::BodCue;
use orchidea_jadro::{Chyba, Vysledok};

/// Stopa z `Tracks`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StopaMkv {
    pub cislo: u64,
    pub uid: u64,
    pub typ: u64,
    pub kodek: String,
    pub privatne: Vec<u8>,
    pub jazyk: Option<String>,
    pub jazyk_bcp47: Option<String>,
    pub meno: Option<String>,
    /// `FlagDefault` (predvolená hodnota normy je 1).
    pub predvolena: bool,
    pub vynutena: bool,
    pub pre_nepocujucich: bool,
    pub pre_nevidiacich: bool,
    pub lacing: bool,
    pub predvolene_trvanie_ns: Option<u64>,
    pub sirka: Option<u64>,
    pub vyska: Option<u64>,
    pub prekladane: Option<u64>,
    pub frekvencia: Option<f64>,
    pub kanalov: Option<u64>,
}

/// Blok (SimpleBlock alebo Block v BlockGroup).
#[derive(Debug, Clone, PartialEq)]
pub struct BlokMkv {
    pub stopa: u64,
    /// Absolútny čas (čas klastra + relatívny čas) v jednotkách `TimestampScale`.
    pub cas_ms: i64,
    pub klucovy: bool,
    /// Blok bol v `BlockGroup`.
    pub skupina: bool,
    pub trvanie: Option<u64>,
    /// Rozsah údajov rámca v súbore.
    pub od: usize,
    pub po: usize,
    /// Poloha klastra od začiatku údajov segmentu.
    pub klaster: u64,
    /// Poloha bloku (SimpleBlock alebo BlockGroup) od začiatku údajov klastra.
    pub relativna: u64,
}

impl BlokMkv {
    pub fn data<'a>(&self, subor: &'a [u8]) -> &'a [u8] {
        &subor[self.od..self.po]
    }
}

/// Výsledok rozboru.
#[derive(Debug, Clone, Default)]
pub struct RozborMkv {
    pub doc_type: String,
    pub doc_type_verzia: u64,
    pub doc_type_verzia_citania: u64,
    pub mierka_ns: u64,
    pub trvanie: Option<f64>,
    pub muxing_app: Option<String>,
    pub writing_app: Option<String>,
    pub nazov: Option<String>,
    pub stopy: Vec<StopaMkv>,
    pub bloky: Vec<BlokMkv>,
    pub cues: Vec<BodCue>,
    /// SeekHead: (ID, poloha od začiatku údajov segmentu).
    pub seek: Vec<(u32, u64)>,
    /// Polohy klastrov od začiatku údajov segmentu.
    pub klastre: Vec<u64>,
    /// Poloha začiatku údajov segmentu v súbore.
    pub segment_od: u64,
    /// Dĺžka segmentu je zapísaná (zápis bol dokončený).
    pub segment_uzavrety: bool,
    /// Nič nechýbalo (súbor nie je useknutý uprostred prvku).
    pub uplny: bool,
}

impl RozborMkv {
    /// Blok, na ktorý ukazuje bod posunu (klaster + relatívna poloha).
    pub fn blok_cue(&self, c: &BodCue) -> Option<&BlokMkv> {
        self.bloky.iter().find(|b| b.klaster == c.klaster && b.relativna == c.relativna)
    }

    /// Bloky jednej stopy (číslo stopy) v poradí súboru.
    pub fn bloky_stopy(&self, cislo: u64) -> impl Iterator<Item = &BlokMkv> {
        self.bloky.iter().filter(move |b| b.stopa == cislo)
    }

    /// Poloha prvku podľa SeekHead (od začiatku súboru).
    pub fn poloha_seek(&self, id: u32) -> Option<u64> {
        self.seek.iter().find(|s| s.0 == id).map(|s| self.segment_od + s.1)
    }
}

fn text(d: &[u8]) -> String {
    String::from_utf8_lossy(d).trim_end_matches('\0').to_string()
}

/// Rozoberie súbor Matroska v pamäti.
pub fn rozober(d: &[u8]) -> Vysledok<RozborMkv> {
    let chyba = |s: &str| Chyba::PoskodeneData(format!("MKV: {s}"));
    let h =
        ebml::citaj_hlavicku(d, 0).filter(|h| h.id == EBML).ok_or_else(|| chyba("chýba hlavička EBML"))?;
    let n = h.dlzka.ok_or_else(|| chyba("hlavička EBML s neznámou dĺžkou"))? as usize;
    let telo =
        d.get(h.dlzka_hlavicky..h.dlzka_hlavicky + n).ok_or_else(|| chyba("useknutá hlavička EBML"))?;
    let mut r = RozborMkv { mierka_ns: 1_000_000, uplny: true, ..RozborMkv::default() };
    for (c, v) in ebml::deti(telo, h.udaje_od()) {
        match c.id {
            DOC_TYPE => r.doc_type = text(v),
            DOC_TYPE_VERZIA => r.doc_type_verzia = ebml::uint_z(v),
            DOC_TYPE_VERZIA_CITANIA => r.doc_type_verzia_citania = ebml::uint_z(v),
            _ => {}
        }
    }
    // segment (pred ním smie byť Void)
    let mut p = h.dlzka_hlavicky + n;
    let seg = loop {
        let s = ebml::citaj_hlavicku(d.get(p..).unwrap_or(&[]), p as u64)
            .ok_or_else(|| chyba("chýba Segment"))?;
        if s.id == SEGMENT {
            break s;
        }
        p +=
            s.dlzka_hlavicky + s.dlzka.ok_or_else(|| chyba("prvok s neznámou dĺžkou pred Segment"))? as usize;
    };
    let seg_od = seg.udaje_od() as usize;
    r.segment_od = seg_od as u64;
    r.segment_uzavrety = seg.dlzka.is_some();
    let seg_po = match seg.dlzka {
        Some(n) if seg_od as u64 + n <= d.len() as u64 => seg_od + n as usize,
        Some(_) => {
            r.uplny = false;
            d.len()
        }
        None => d.len(),
    };
    let mut p = seg_od;
    while p < seg_po {
        let Some(c) = ebml::citaj_hlavicku(&d[p..seg_po], p as u64) else {
            r.uplny = false;
            break;
        };
        let od = p + c.dlzka_hlavicky;
        match c.dlzka {
            Some(n) if od as u64 + n <= seg_po as u64 => {
                let po = od + n as usize;
                prvok_segmentu(&mut r, d, &c, od, po, true);
                p = po;
            }
            Some(_) => {
                // useknutý prvok: z klastra sa vezmú celé bloky
                if c.id == CLUSTER {
                    prvok_segmentu(&mut r, d, &c, od, seg_po, false);
                }
                r.uplny = false;
                break;
            }
            None if c.id == CLUSTER => {
                p = prvok_segmentu(&mut r, d, &c, od, seg_po, false);
            }
            None => {
                r.uplny = false;
                break;
            }
        }
    }
    Ok(r)
}

/// Spracuje priame dieťa segmentu; vráti polohu konca (pri klastri neznámej dĺžky skutočný koniec).
fn prvok_segmentu(r: &mut RozborMkv, d: &[u8], c: &Hlavicka, od: usize, po: usize, znama: bool) -> usize {
    let v = &d[od..po];
    match c.id {
        SEEK_HEAD => {
            for (s, sv) in ebml::deti(v, od as u64).into_iter().filter(|x| x.0.id == SEEK) {
                let (mut id, mut poloha) = (0u32, None);
                for (x, xv) in ebml::deti(sv, s.udaje_od()) {
                    match x.id {
                        SEEK_ID => id = ebml::uint_z(xv) as u32,
                        SEEK_POSITION => poloha = Some(ebml::uint_z(xv)),
                        _ => {}
                    }
                }
                if let Some(pp) = poloha {
                    r.seek.push((id, pp));
                }
            }
        }
        INFO => {
            for (x, xv) in ebml::deti(v, od as u64) {
                match x.id {
                    TIMESTAMP_SCALE => r.mierka_ns = ebml::uint_z(xv),
                    DURATION => r.trvanie = Some(ebml::float_z(xv)),
                    MUXING_APP => r.muxing_app = Some(text(xv)),
                    WRITING_APP => r.writing_app = Some(text(xv)),
                    TITLE => r.nazov = Some(text(xv)),
                    _ => {}
                }
            }
        }
        TRACKS => {
            for (t, tv) in ebml::deti(v, od as u64).into_iter().filter(|x| x.0.id == TRACK_ENTRY) {
                r.stopy.push(stopa(tv, t.udaje_od()));
            }
        }
        CUES => {
            for (cp, cv) in ebml::deti(v, od as u64).into_iter().filter(|x| x.0.id == CUE_POINT) {
                let mut bod = BodCue { cas_ms: 0, stopa: 0, klaster: 0, relativna: 0 };
                for (x, xv) in ebml::deti(cv, cp.udaje_od()) {
                    match x.id {
                        CUE_TIME => bod.cas_ms = ebml::uint_z(xv),
                        CUE_TRACK_POSITIONS => {
                            for (y, yv) in ebml::deti(xv, x.udaje_od()) {
                                match y.id {
                                    CUE_TRACK => bod.stopa = ebml::uint_z(yv),
                                    CUE_CLUSTER_POSITION => bod.klaster = ebml::uint_z(yv),
                                    CUE_RELATIVE_POSITION => bod.relativna = ebml::uint_z(yv),
                                    _ => {}
                                }
                            }
                        }
                        _ => {}
                    }
                }
                r.cues.push(bod);
            }
        }
        CLUSTER => return klaster(r, d, c, od, po, znama),
        _ => {}
    }
    po
}

fn stopa(v: &[u8], od: u64) -> StopaMkv {
    let mut s = StopaMkv { predvolena: true, lacing: true, ..StopaMkv::default() };
    for (x, xv) in ebml::deti(v, od) {
        let u = || ebml::uint_z(xv);
        match x.id {
            TRACK_NUMBER => s.cislo = u(),
            TRACK_UID => s.uid = u(),
            TRACK_TYPE => s.typ = u(),
            CODEC_ID => s.kodek = text(xv),
            CODEC_PRIVATE => s.privatne = xv.to_vec(),
            LANGUAGE => s.jazyk = Some(text(xv)),
            LANGUAGE_BCP47 => s.jazyk_bcp47 = Some(text(xv)),
            NAME => s.meno = Some(text(xv)),
            FLAG_DEFAULT => s.predvolena = u() != 0,
            FLAG_FORCED => s.vynutena = u() != 0,
            FLAG_HEARING_IMPAIRED => s.pre_nepocujucich = u() != 0,
            FLAG_VISUAL_IMPAIRED => s.pre_nevidiacich = u() != 0,
            FLAG_LACING => s.lacing = u() != 0,
            DEFAULT_DURATION => s.predvolene_trvanie_ns = Some(u()),
            VIDEO => {
                for (y, yv) in ebml::deti(xv, x.udaje_od()) {
                    match y.id {
                        PIXEL_WIDTH => s.sirka = Some(ebml::uint_z(yv)),
                        PIXEL_HEIGHT => s.vyska = Some(ebml::uint_z(yv)),
                        FLAG_INTERLACED => s.prekladane = Some(ebml::uint_z(yv)),
                        _ => {}
                    }
                }
            }
            AUDIO => {
                for (y, yv) in ebml::deti(xv, x.udaje_od()) {
                    match y.id {
                        SAMPLING_FREQUENCY => s.frekvencia = Some(ebml::float_z(yv)),
                        CHANNELS => s.kanalov = Some(ebml::uint_z(yv)),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    s
}

/// Hlavička bloku: (číslo stopy, relatívny čas, príznaky, dĺžka hlavičky).
fn hlavicka_bloku(v: &[u8]) -> Option<(u64, i16, u8, usize)> {
    let (stopa, n) = ebml::citaj_vint(v)?;
    let b = v.get(n..n + 3)?;
    Some((stopa?, i16::from_be_bytes([b[0], b[1]]), b[2], n + 3))
}

/// Klaster: bloky s absolútnym časom. Pri neznámej dĺžke (`znama` = `false`) končí prvým priamym dieťaťom
/// segmentu; vráti polohu konca.
fn klaster(r: &mut RozborMkv, d: &[u8], c: &Hlavicka, od: usize, po: usize, znama: bool) -> usize {
    let poloha_klastra = c.poloha - r.segment_od;
    r.klastre.push(poloha_klastra);
    let mut cas_klastra = 0i64;
    let mut p = od;
    while p < po {
        let Some(x) = ebml::citaj_hlavicku(&d[p..po], p as u64) else {
            r.uplny = false;
            return po;
        };
        if !znama && DETI_SEGMENTU.contains(&x.id) {
            return p;
        }
        let Some(n) = x.dlzka.filter(|&n| (p + x.dlzka_hlavicky) as u64 + n <= po as u64) else {
            r.uplny = false;
            return po;
        };
        let vo = p + x.dlzka_hlavicky;
        let v = &d[vo..vo + n as usize];
        let relativna = (p - od) as u64;
        match x.id {
            TIMESTAMP => cas_klastra = ebml::uint_z(v) as i64,
            SIMPLE_BLOCK => {
                if let Some((stopa, rel, priznaky, h)) = hlavicka_bloku(v) {
                    r.bloky.push(BlokMkv {
                        stopa,
                        cas_ms: cas_klastra + rel as i64,
                        klucovy: priznaky & 0x80 != 0,
                        skupina: false,
                        trvanie: None,
                        od: vo + h,
                        po: vo + v.len(),
                        klaster: poloha_klastra,
                        relativna,
                    });
                }
            }
            BLOCK_GROUP => {
                let mut blok = None;
                let mut trvanie = None;
                for (y, yv) in ebml::deti(v, vo as u64) {
                    match y.id {
                        BLOCK => blok = hlavicka_bloku(yv).map(|b| (b, y.udaje_od() as usize, yv.len())),
                        BLOCK_DURATION => trvanie = Some(ebml::uint_z(yv)),
                        _ => {}
                    }
                }
                if let Some(((stopa, rel, _, h), zac, dlzka)) = blok {
                    r.bloky.push(BlokMkv {
                        stopa,
                        cas_ms: cas_klastra + rel as i64,
                        klucovy: true,
                        skupina: true,
                        trvanie,
                        od: zac + h,
                        po: zac + dlzka,
                        klaster: poloha_klastra,
                        relativna,
                    });
                }
            }
            _ => {}
        }
        p = vo + n as usize;
    }
    po
}

/// Čas posledného celého bloku (najväčší čas) – odkiaľ pokračovať v prerušenom sťahovaní.
pub fn posledny_cas_ms(d: &[u8]) -> Option<i64> {
    rozober(d).ok()?.bloky.iter().map(|b| b.cas_ms).max()
}
