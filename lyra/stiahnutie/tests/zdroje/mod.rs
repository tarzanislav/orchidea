//! Syntetické zdroje na skúšky H471 (vlastný kód skúšok): súbor MP4 (ISO/IEC 14496-12 – `ftyp`, `moov` so stopami,
//! `mdat`; každá vzorka vo vlastnom kúsku, vzorky prepletené podľa času) a súbor MKV zapísaný vlastným zapisovačom.

#![allow(dead_code)]

use lyra_stiahnutie::kapitoly::Kapitola;
use lyra_stiahnutie::{DruhMkv, PopisStopy, VolbyMkv, ZapisovacMkv};
use std::io::Cursor;

pub fn bx(typ: &[u8; 4], obsah: &[u8]) -> Vec<u8> {
    let mut v = ((obsah.len() + 8) as u32).to_be_bytes().to_vec();
    v.extend_from_slice(typ);
    v.extend_from_slice(obsah);
    v
}

fn plny(typ: &[u8; 4], verzia: u8, priznaky: u32, obsah: &[u8]) -> Vec<u8> {
    let mut v = vec![verzia];
    v.extend_from_slice(&priznaky.to_be_bytes()[1..]);
    v.extend_from_slice(obsah);
    bx(typ, &v)
}

/// SPS a PPS H.264 (bez počiatočných kódov) zo skúšok MPEG-TS.
pub fn avcc(sps: &[u8], pps: &[u8]) -> Vec<u8> {
    let mut v = vec![1, sps[1], sps[2], sps[3], 0xFF, 0xE1];
    v.extend_from_slice(&(sps.len() as u16).to_be_bytes());
    v.extend_from_slice(sps);
    v.push(1);
    v.extend_from_slice(&(pps.len() as u16).to_be_bytes());
    v.extend_from_slice(pps);
    v
}

/// Rámec H.264 s dĺžkou NAL (4 B): IDR alebo P.
pub fn ramec_avc(kluc: bool, i: usize) -> Vec<u8> {
    let n = if kluc { 400 } else { 60 + i % 30 };
    let mut nal = vec![if kluc { 0x65 } else { 0x41 }, 0x88];
    nal.extend((0..n).map(|k| ((k * 7 + i * 13) % 255) as u8 | 1));
    let mut v = (nal.len() as u32).to_be_bytes().to_vec();
    v.extend(nal);
    v
}

/// Stopa súboru MP4.
pub struct StopaMp4 {
    pub id: u32,
    pub hdlr: [u8; 4],
    pub mierka: u32,
    pub jazyk: [u8; 3],
    /// záznam `stsd` (celý box)
    pub zaznam: Vec<u8>,
    /// (údaje, trvanie v tikoch, kľúčová)
    pub vzorky: Vec<(Vec<u8>, u32, bool)>,
    pub meno: Option<String>,
}

pub fn zaznam_avc1(sirka: u16, vyska: u16, avcc: &[u8]) -> Vec<u8> {
    let mut v = vec![0; 6];
    v.extend_from_slice(&1u16.to_be_bytes());
    v.extend_from_slice(&[0; 16]);
    v.extend_from_slice(&sirka.to_be_bytes());
    v.extend_from_slice(&vyska.to_be_bytes());
    v.extend_from_slice(&0x0048_0000u32.to_be_bytes());
    v.extend_from_slice(&0x0048_0000u32.to_be_bytes());
    v.extend_from_slice(&[0; 4]);
    v.extend_from_slice(&1u16.to_be_bytes());
    v.extend_from_slice(&[0; 32]);
    v.extend_from_slice(&0x18u16.to_be_bytes());
    v.extend_from_slice(&0xFFFFu16.to_be_bytes());
    v.extend(bx(b"avcC", avcc));
    bx(b"avc1", &v)
}

fn zvuk_zaznam(typ: &[u8; 4], kanalov: u16, frekvencia: u32, deti: &[u8]) -> Vec<u8> {
    let mut v = vec![0; 6];
    v.extend_from_slice(&1u16.to_be_bytes());
    v.extend_from_slice(&[0; 8]);
    v.extend_from_slice(&kanalov.to_be_bytes());
    v.extend_from_slice(&16u16.to_be_bytes());
    v.extend_from_slice(&[0; 4]);
    v.extend_from_slice(&(frekvencia << 16).to_be_bytes());
    v.extend_from_slice(deti);
    bx(typ, &v)
}

fn deskriptor(tag: u8, obsah: &[u8]) -> Vec<u8> {
    let mut v = vec![tag, obsah.len() as u8];
    v.extend_from_slice(obsah);
    v
}

/// `mp4a` s `esds` (AAC LC, `AudioSpecificConfig`).
pub fn zaznam_mp4a(kanalov: u16, frekvencia: u32, asc: &[u8]) -> Vec<u8> {
    let mut dcd = vec![0x40, 0x15, 0, 0, 0];
    dcd.extend_from_slice(&128_000u32.to_be_bytes());
    dcd.extend_from_slice(&128_000u32.to_be_bytes());
    dcd.extend(deskriptor(5, asc));
    let mut es = vec![0, 1, 0];
    es.extend(deskriptor(4, &dcd));
    es.extend(deskriptor(6, &[2]));
    zvuk_zaznam(b"mp4a", kanalov, frekvencia, &plny(b"esds", 0, 0, &deskriptor(3, &es)))
}

/// `ac-3` s `dac3` (48 kHz, 3/2 + LFE = 5.1).
pub fn zaznam_ac3() -> Vec<u8> {
    zvuk_zaznam(b"ac-3", 2, 48_000, &bx(b"dac3", &[0x10, 0x3D, 0xC0]))
}

/// `tx3g` (3GPP TS 26.245) s príznakmi zobrazenia.
pub fn zaznam_tx3g(priznaky: u32) -> Vec<u8> {
    let mut v = vec![0; 6];
    v.extend_from_slice(&1u16.to_be_bytes());
    v.extend_from_slice(&priznaky.to_be_bytes());
    v.extend_from_slice(&[0, 0]);
    v.extend_from_slice(&[0; 4]);
    v.extend_from_slice(&[0; 8]);
    v.extend_from_slice(&[0; 12]);
    bx(b"tx3g", &v)
}

/// Vzorka `tx3g`: dĺžka + text (prázdny = 2 B).
pub fn text_tx3g(t: &str) -> Vec<u8> {
    let mut v = (t.len() as u16).to_be_bytes().to_vec();
    v.extend_from_slice(t.as_bytes());
    v
}

fn jazyk_mdhd(j: [u8; 3]) -> u16 {
    j.iter().fold(0u16, |a, &c| (a << 5) | (c - 0x60) as u16)
}

fn trak(s: &StopaMp4, ofsety: &[u32]) -> Vec<u8> {
    let trvanie: u64 = s.vzorky.iter().map(|v| v.1 as u64).sum();
    let mut tkhd = Vec::new();
    tkhd.extend_from_slice(&[0; 8]);
    tkhd.extend_from_slice(&s.id.to_be_bytes());
    tkhd.extend_from_slice(&[0; 4]);
    tkhd.extend_from_slice(&((trvanie * 1000 / s.mierka as u64) as u32).to_be_bytes());
    tkhd.extend_from_slice(&[0; 8]);
    tkhd.extend_from_slice(&[0; 8]);
    for m in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
        tkhd.extend_from_slice(&m.to_be_bytes());
    }
    tkhd.extend_from_slice(&[0; 8]);
    let mut mdhd = Vec::new();
    mdhd.extend_from_slice(&[0; 8]);
    mdhd.extend_from_slice(&s.mierka.to_be_bytes());
    mdhd.extend_from_slice(&(trvanie as u32).to_be_bytes());
    mdhd.extend_from_slice(&jazyk_mdhd(s.jazyk).to_be_bytes());
    mdhd.extend_from_slice(&[0, 0]);
    let mut hdlr = vec![0; 4];
    hdlr.extend_from_slice(&s.hdlr);
    hdlr.extend_from_slice(&[0; 12]);
    hdlr.extend_from_slice(b"Handler\0");
    // stts po behoch
    let mut behy: Vec<(u32, u32)> = Vec::new();
    for v in &s.vzorky {
        match behy.last_mut() {
            Some(b) if b.1 == v.1 => b.0 += 1,
            _ => behy.push((1, v.1)),
        }
    }
    let mut stts = (behy.len() as u32).to_be_bytes().to_vec();
    for (n, d) in &behy {
        stts.extend_from_slice(&n.to_be_bytes());
        stts.extend_from_slice(&d.to_be_bytes());
    }
    let mut stsd = 1u32.to_be_bytes().to_vec();
    stsd.extend_from_slice(&s.zaznam);
    let mut stsc = 1u32.to_be_bytes().to_vec();
    for x in [1u32, 1, 1] {
        stsc.extend_from_slice(&x.to_be_bytes());
    }
    let mut stsz = 0u32.to_be_bytes().to_vec();
    stsz.extend_from_slice(&(s.vzorky.len() as u32).to_be_bytes());
    for v in &s.vzorky {
        stsz.extend_from_slice(&(v.0.len() as u32).to_be_bytes());
    }
    let mut stco = (ofsety.len() as u32).to_be_bytes().to_vec();
    for o in ofsety {
        stco.extend_from_slice(&o.to_be_bytes());
    }
    let mut stbl = [
        plny(b"stsd", 0, 0, &stsd),
        plny(b"stts", 0, 0, &stts),
        plny(b"stsc", 0, 0, &stsc),
        plny(b"stsz", 0, 0, &stsz),
        plny(b"stco", 0, 0, &stco),
    ]
    .concat();
    if s.vzorky.iter().any(|v| !v.2) {
        let kluce: Vec<u32> = s.vzorky.iter().enumerate().filter(|x| x.1.2).map(|x| x.0 as u32 + 1).collect();
        let mut stss = (kluce.len() as u32).to_be_bytes().to_vec();
        for k in kluce {
            stss.extend_from_slice(&k.to_be_bytes());
        }
        stbl.extend(plny(b"stss", 0, 0, &stss));
    }
    let minf = bx(b"minf", &bx(b"stbl", &stbl));
    let mdia = bx(b"mdia", &[plny(b"mdhd", 0, 0, &mdhd), plny(b"hdlr", 0, 0, &hdlr), minf].concat());
    let mut obsah = plny(b"tkhd", 0, 3, &tkhd);
    if let Some(m) = &s.meno {
        let mut n = m.as_bytes().to_vec();
        n.push(0);
        obsah.extend(bx(b"udta", &bx(b"name", &n)));
    }
    obsah.extend(mdia);
    bx(b"trak", &obsah)
}

fn moov(stopy: &[StopaMp4], ofsety: &[Vec<u32>]) -> Vec<u8> {
    let trvanie = stopy
        .iter()
        .map(|s| s.vzorky.iter().map(|v| v.1 as u64).sum::<u64>() * 1000 / s.mierka as u64)
        .max()
        .unwrap_or(0);
    let mut mvhd = Vec::new();
    mvhd.extend_from_slice(&[0; 8]);
    mvhd.extend_from_slice(&1000u32.to_be_bytes());
    mvhd.extend_from_slice(&(trvanie as u32).to_be_bytes());
    mvhd.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    mvhd.extend_from_slice(&0x0100u16.to_be_bytes());
    mvhd.extend_from_slice(&[0; 10]);
    for m in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
        mvhd.extend_from_slice(&m.to_be_bytes());
    }
    mvhd.extend_from_slice(&[0; 24]);
    mvhd.extend_from_slice(&(stopy.len() as u32 + 1).to_be_bytes());
    let mut v = plny(b"mvhd", 0, 0, &mvhd);
    for (s, o) in stopy.iter().zip(ofsety) {
        v.extend(trak(s, o));
    }
    bx(b"moov", &v)
}

/// Súbor MP4: vzorky v `mdat` prepletené podľa času dekódovania; `moov` pred `mdat` alebo za ním.
pub fn subor_mp4(stopy: &[StopaMp4], moov_na_konci: bool) -> Vec<u8> {
    let mut ftyp = b"isom".to_vec();
    ftyp.extend_from_slice(&512u32.to_be_bytes());
    ftyp.extend_from_slice(b"isomiso2avc1mp41");
    let ftyp = bx(b"ftyp", &ftyp);
    // poradie vzoriek v mdat podľa času
    let mut poradie: Vec<(f64, usize, usize)> = Vec::new();
    for (i, s) in stopy.iter().enumerate() {
        let mut t = 0u64;
        for (k, v) in s.vzorky.iter().enumerate() {
            poradie.push((t as f64 / s.mierka as f64, i, k));
            t += v.1 as u64;
        }
    }
    poradie.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let rozloz = |zaciatok: u32| -> (Vec<Vec<u32>>, Vec<u8>) {
        let mut ofsety: Vec<Vec<u32>> = stopy.iter().map(|s| vec![0; s.vzorky.len()]).collect();
        let mut data = Vec::new();
        for &(_, i, k) in &poradie {
            ofsety[i][k] = zaciatok + 8 + data.len() as u32;
            data.extend_from_slice(&stopy[i].vzorky[k].0);
        }
        (ofsety, data)
    };
    let prazdne: Vec<Vec<u32>> = stopy.iter().map(|s| vec![0; s.vzorky.len()]).collect();
    let dlzka_moov = moov(stopy, &prazdne).len() as u32;
    if moov_na_konci {
        let (ofsety, data) = rozloz(ftyp.len() as u32);
        [ftyp, bx(b"mdat", &data), moov(stopy, &ofsety)].concat()
    } else {
        let (ofsety, data) = rozloz(ftyp.len() as u32 + dlzka_moov);
        [ftyp, moov(stopy, &ofsety), bx(b"mdat", &data)].concat()
    }
}

/// Blok zdroja MKV: (stopa, čas ms, trvanie ms, kľúčový, údaje).
pub type Blok = (usize, i64, Option<i64>, bool, Vec<u8>);

/// Súbor MKV vlastným zapisovačom: stopy a bloky (stopa, čas ms, trvanie, kľúčový, údaje), voliteľne kapitoly.
pub fn subor_mkv(stopy: Vec<PopisStopy>, bloky: &[Blok], kapitoly: Vec<Kapitola>) -> Vec<u8> {
    let volby = VolbyMkv { zrno_uid: 77, ..VolbyMkv::default() };
    let mut z = ZapisovacMkv::novy(Cursor::new(Vec::new()), volby, stopy).unwrap();
    for b in bloky {
        z.zapis_blok(b.0, b.1, b.2, b.3, &b.4).unwrap();
    }
    if !kapitoly.is_empty() {
        z.nastav_kapitoly(kapitoly, "sk");
    }
    z.dokonci().unwrap().into_inner()
}

/// Popis stopy MKV na skúšky.
pub fn popis(druh: DruhMkv, kodek: &str, jazyk: &str) -> PopisStopy {
    let mut p = PopisStopy::novy(druh, kodek);
    p.jazyk = Some(jazyk.into());
    p
}

/// Zdroj MKV: video 25 snímok/s s kľúčovou snímkou každých 42 snímok, AC-3 slk 5.1 (dabing), AAC eng „Commentary“,
/// titulky eng úplné a slk vynútené; `sekund` dlhý.
pub fn zdroj_mkv(sekund: i64, kapitoly: Vec<Kapitola>) -> Vec<u8> {
    let avc = avcc(&crate::spolocne::sps_h264(), &crate::spolocne::pps_h264());
    let mut v = popis(DruhMkv::Video, "V_MPEG4/ISO/AVC", "und");
    v.privatne = avc;
    v.sirka = Some(320);
    v.vyska = Some(240);
    v.predvolene_trvanie_ns = Some(40_000_000);
    v.navyse_video = {
        // Colour s MatrixCoefficients 1 – prenesie sa bez zmeny
        let mut c = Vec::new();
        lyra_stiahnutie::ebml::hlavny(&mut c, 0x55B0, |x| lyra_stiahnutie::ebml::uint(x, 0x55B1, 1));
        c
    };
    let mut a1 = popis(DruhMkv::Zvuk, "A_AC3", "cze");
    a1.frekvencia = Some(48000.0);
    a1.kanalov = Some(6);
    a1.povodna = Some(false);
    let mut a2 = popis(DruhMkv::Zvuk, "A_AAC", "eng");
    a2.privatne = vec![0x11, 0x90];
    a2.frekvencia = Some(48000.0);
    a2.kanalov = Some(2);
    a2.meno = Some("Commentary".into());
    let t1 = popis(DruhMkv::Titulky, "S_TEXT/UTF8", "eng");
    let mut t2 = popis(DruhMkv::Titulky, "S_TEXT/UTF8", "slk");
    t2.vynutena = true;
    let mut bloky = Vec::new();
    for i in 0..(sekund * 25) {
        bloky.push((0, i * 40, None, i % 42 == 0, ramec_avc(i % 42 == 0, i as usize)));
        if i % 8 == 0 {
            bloky.push((1, i * 40, Some(32), true, vec![0x0B, 0x77, i as u8, 1, 2, 3]));
            bloky.push((2, i * 40, Some(21), true, vec![0x21, i as u8, 5]));
        }
        if i % 50 == 25 {
            bloky.push((3, i * 40, Some(1500), true, format!("Titulok {i}").into_bytes()));
        }
        if i == 100 {
            bloky.push((4, i * 40, Some(1500), true, b"Napis".to_vec()));
        }
    }
    subor_mkv(vec![v, a1, a2, t1, t2], &bloky, kapitoly)
}

/// Zdroj MP4: video 30 s (mierka 12 800, kľúčová snímka každých 25), AAC slk 48 kHz, titulky eng (120 titulkov
/// a prázdne vzorky medzi nimi) a slk (6 titulkov – vynútené podľa množstva).
pub fn stopy_mp4() -> Vec<StopaMp4> {
    let avc = avcc(&crate::spolocne::sps_h264(), &crate::spolocne::pps_h264());
    let video = StopaMp4 {
        id: 1,
        hdlr: *b"vide",
        mierka: 12_800,
        jazyk: *b"und",
        zaznam: zaznam_avc1(320, 240, &avc),
        vzorky: (0..750).map(|i| (ramec_avc(i % 25 == 0, i), 512, i % 25 == 0)).collect(),
        meno: None,
    };
    let zvuk = StopaMp4 {
        id: 2,
        hdlr: *b"soun",
        mierka: 48_000,
        jazyk: *b"slk",
        zaznam: zaznam_mp4a(2, 48_000, &[0x11, 0x90]),
        vzorky: (0..1406).map(|i| (vec![0x21, (i % 251) as u8, 7, 7], 1024, true)).collect(),
        meno: None,
    };
    let ac3 = StopaMp4 {
        id: 3,
        hdlr: *b"soun",
        mierka: 48_000,
        jazyk: *b"eng",
        zaznam: zaznam_ac3(),
        vzorky: (0..937).map(|i| (vec![0x0B, 0x77, (i % 251) as u8, 9], 1536, true)).collect(),
        meno: Some("Original".into()),
    };
    let mut eng = Vec::new();
    for i in 0..120 {
        eng.push((text_tx3g(&format!("Line {i}")), 150, true));
        eng.push((text_tx3g(""), 100, true));
    }
    let mut slk = Vec::new();
    for i in 0..6 {
        slk.push((text_tx3g(""), 4000, true));
        slk.push((text_tx3g(&format!("Nápis {i}")), 1000, true));
    }
    let t_eng = StopaMp4 {
        id: 4,
        hdlr: *b"sbtl",
        mierka: 1000,
        jazyk: *b"eng",
        zaznam: zaznam_tx3g(0),
        vzorky: eng,
        meno: None,
    };
    let t_slk = StopaMp4 {
        id: 5,
        hdlr: *b"sbtl",
        mierka: 1000,
        jazyk: *b"slk",
        zaznam: zaznam_tx3g(0),
        vzorky: slk,
        meno: None,
    };
    vec![video, zvuk, ac3, t_eng, t_slk]
}
