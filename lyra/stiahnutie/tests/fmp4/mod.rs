//! Vlastný jednoduchý generátor fragmentovaného MP4 na skúšky H479 (ISO/IEC 14496-12 §8.8): inicializácia
//! (`ftyp`, `moov` s jednou stopou bez vzoriek a `mvex/trex`) a segmenty (`styp`, `moof` s `mfhd`, `traf` –
//! `tfhd` s `default-base-is-moof`, `tfdt` verzie 1, `trun` s posunom údajov, trvaním, veľkosťou a príznakmi
//! vzoriek – a `mdat`), ako ich dáva HLS s `EXT-X-MAP` (RFC 8216 §3.3).

#![allow(dead_code)]

use crate::zdroje::bx;

fn plny(typ: &[u8; 4], verzia: u8, priznaky: u32, obsah: &[u8]) -> Vec<u8> {
    let mut v = vec![verzia];
    v.extend_from_slice(&priznaky.to_be_bytes()[1..]);
    v.extend_from_slice(obsah);
    bx(typ, &v)
}

fn jazyk_mdhd(j: [u8; 3]) -> u16 {
    j.iter().fold(0u16, |a, &c| (a << 5) | (c - 0x60) as u16)
}

/// Inicializačný segment s jednou stopou (`hdlr` vide/soun, záznam `stsd`).
pub fn init(id: u32, hdlr: [u8; 4], mierka: u32, jazyk: [u8; 3], zaznam: &[u8]) -> Vec<u8> {
    let mut ftyp = b"iso6".to_vec();
    ftyp.extend_from_slice(&0u32.to_be_bytes());
    ftyp.extend_from_slice(b"iso6cmfcdash");
    let mut mvhd = vec![0; 8];
    mvhd.extend_from_slice(&1000u32.to_be_bytes());
    mvhd.extend_from_slice(&0u32.to_be_bytes());
    mvhd.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    mvhd.extend_from_slice(&0x0100u16.to_be_bytes());
    mvhd.extend_from_slice(&[0; 10]);
    for m in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
        mvhd.extend_from_slice(&m.to_be_bytes());
    }
    mvhd.extend_from_slice(&[0; 24]);
    mvhd.extend_from_slice(&(id + 1).to_be_bytes());
    let mut tkhd = vec![0; 8];
    tkhd.extend_from_slice(&id.to_be_bytes());
    tkhd.extend_from_slice(&[0; 8]);
    tkhd.extend_from_slice(&[0; 16]);
    for m in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
        tkhd.extend_from_slice(&m.to_be_bytes());
    }
    tkhd.extend_from_slice(&[0; 8]);
    let mut mdhd = vec![0; 8];
    mdhd.extend_from_slice(&mierka.to_be_bytes());
    mdhd.extend_from_slice(&0u32.to_be_bytes());
    mdhd.extend_from_slice(&jazyk_mdhd(jazyk).to_be_bytes());
    mdhd.extend_from_slice(&[0, 0]);
    let mut hd = vec![0; 4];
    hd.extend_from_slice(&hdlr);
    hd.extend_from_slice(&[0; 12]);
    hd.extend_from_slice(b"Handler\0");
    let mut stsd = 1u32.to_be_bytes().to_vec();
    stsd.extend_from_slice(zaznam);
    let prazdne = 0u32.to_be_bytes();
    let mut stsz = 0u32.to_be_bytes().to_vec();
    stsz.extend_from_slice(&0u32.to_be_bytes());
    let stbl = [
        plny(b"stsd", 0, 0, &stsd),
        plny(b"stts", 0, 0, &prazdne),
        plny(b"stsc", 0, 0, &prazdne),
        plny(b"stsz", 0, 0, &stsz),
        plny(b"stco", 0, 0, &prazdne),
    ]
    .concat();
    let minf = bx(b"minf", &bx(b"stbl", &stbl));
    let mdia = bx(b"mdia", &[plny(b"mdhd", 0, 0, &mdhd), plny(b"hdlr", 0, 0, &hd), minf].concat());
    let trak = bx(b"trak", &[plny(b"tkhd", 0, 3, &tkhd), mdia].concat());
    let mut trex = id.to_be_bytes().to_vec();
    trex.extend_from_slice(&1u32.to_be_bytes());
    trex.extend_from_slice(&[0; 12]);
    let mvex = bx(b"mvex", &plny(b"trex", 0, 0, &trex));
    [bx(b"ftyp", &ftyp), bx(b"moov", &[plny(b"mvhd", 0, 0, &mvhd), trak, mvex].concat())].concat()
}

/// Segment fMP4: vzorky (údaje, trvanie v tikoch, kľúčová) od času `tfdt`.
pub fn segment(id: u32, poradie: u32, tfdt: u64, vzorky: &[(Vec<u8>, u32, bool)]) -> Vec<u8> {
    let styp = bx(b"styp", b"msdh\0\0\0\0msdhmsix");
    let mfhd = plny(b"mfhd", 0, 0, &poradie.to_be_bytes());
    let tfhd = plny(b"tfhd", 0, 0x02_0000, &id.to_be_bytes());
    let tfdt_b = plny(b"tfdt", 1, 0, &tfdt.to_be_bytes());
    let trun_obsah = |posun: u32| {
        let mut v = (vzorky.len() as u32).to_be_bytes().to_vec();
        v.extend_from_slice(&posun.to_be_bytes());
        for (d, t, k) in vzorky {
            v.extend_from_slice(&t.to_be_bytes());
            v.extend_from_slice(&(d.len() as u32).to_be_bytes());
            let priz: u32 = if *k { 0x0200_0000 } else { 0x0101_0000 };
            v.extend_from_slice(&priz.to_be_bytes());
        }
        plny(b"trun", 0, 0x0701, &v)
    };
    let moof = |posun: u32| {
        bx(
            b"moof",
            &[mfhd.clone(), bx(b"traf", &[tfhd.clone(), tfdt_b.clone(), trun_obsah(posun)].concat())]
                .concat(),
        )
    };
    let n = moof(0).len() as u32;
    let data: Vec<u8> = vzorky.iter().flat_map(|v| v.0.clone()).collect();
    [styp, moof(n + 8), bx(b"mdat", &data)].concat()
}
