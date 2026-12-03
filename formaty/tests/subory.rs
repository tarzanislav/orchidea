//! Skúšobné súbory cudzích kodérov (`tests/data`): bezstratové naše čítanie musí dať presne to isté, čo
//! referenčná knižnica – kontrolný súčet CRC-32 vzoriek (little-endian) je spočítaný z jej výstupu. Stratové
//! súbory sa porovnávajú s výstupom referenčnej knižnice uloženým v PNG (odchýlka najviac 1 – zaokrúhlenie).
//!
//! Súbory sú vložené do programu skúšok (`include_bytes!`), takže skúšky bežia rovnako vo WebAssembly,
//! na Androide aj na doske bez prístupu k zdrojovým súborom.

use orchidea_formaty::kontrola::crc32;
use orchidea_formaty::obraz::{Limity, Vzorky};

fn bajty(v: &Vzorky) -> Vec<u8> {
    match v {
        Vzorky::U8(x) => x.clone(),
        Vzorky::U16(x) => x.iter().flat_map(|a| a.to_le_bytes()).collect(),
        Vzorky::F32(x) => x.iter().flat_map(|a| a.to_le_bytes()).collect(),
    }
}

macro_rules! subor {
    ($m:literal, $w:expr, $h:expr, $k:expr, $crc:expr) => {
        ($m, include_bytes!(concat!("data/", $m)).as_slice(), $w, $h, $k, $crc)
    };
}

/// Súbor, údaje, šírka, výška, kanály, CRC-32 vzoriek z referenčnej knižnice.
pub type Subor = (&'static str, &'static [u8], usize, usize, usize, u32);

pub const SUBORY: [Subor; 8] = [
    subor!("bezstratovy_f32.jxl", 16, 12, 3, 0x9006_90C6),
    subor!("bezstratovy_paleta.jxl", 32, 24, 3, 0x69C4_C6AE),
    subor!("bezstratovy_rgb_e1.jxl", 32, 24, 3, 0x9ED3_EC4C),
    subor!("bezstratovy_rgb_e2.jxl", 32, 24, 3, 0x9ED3_EC4C),
    subor!("bezstratovy_rgb_e9.jxl", 32, 24, 3, 0x9ED3_EC4C),
    subor!("bezstratovy_rgba16.jxl", 32, 24, 4, 0x83B7_1D9E),
    subor!("bezstratovy_sivy.jxl", 32, 24, 1, 0xA061_79BA),
    subor!("bezstratovy_zaplaty.jxl", 160, 120, 3, 0x0B5A_127E),
];

/// Bezstratové súbory WebP (VP8L) z libwebp 1.6.0 cez Pillow (`nastroje/webp_skusobne.py`): predikcia,
/// farebná transformácia, odčítanie zelenej, paleta s 2, 4, 16 a 200 farbami (8, 4, 2 a 1 index v bode),
/// vyrovnávacia pamäť farieb, priehľadnosť, skupiny kódov podľa blokov a rozšírený kontajner VP8X s ICC a Exif.
pub const WEBP: [Subor; 9] = [
    subor!("bezstratovy_rgb.webp", 48, 32, 3, 0x4728_246E),
    subor!("bezstratovy_rgb_m0.webp", 48, 32, 3, 0x4728_246E),
    subor!("bezstratovy_rgba.webp", 40, 24, 4, 0x1480_2065),
    subor!("bezstratovy_paleta2.webp", 37, 19, 3, 0x6F8C_93AC),
    subor!("bezstratovy_paleta4.webp", 61, 43, 3, 0x37A2_7460),
    subor!("bezstratovy_paleta16.webp", 64, 48, 3, 0x33B2_D63E),
    subor!("bezstratovy_paleta200.webp", 41, 23, 3, 0xC558_A6B8),
    subor!("bezstratovy_velky.webp", 160, 120, 3, 0x26C8_B416),
    subor!("bezstratovy_vp8x.webp", 24, 16, 3, 0x3473_D3BB),
];

#[test]
fn webp_rovnako_ako_libwebp() {
    let mut chyby = Vec::new();
    for (meno, data, w, h, k, crc) in WEBP {
        match orchidea_formaty::citaj(data, &Limity::default()) {
            Ok(o) => {
                if (o.sirka, o.vyska, o.kanaly()) != (w, h, k) {
                    chyby.push(format!("{meno}: rozmer {}×{}×{}", o.sirka, o.vyska, o.kanaly()));
                } else if crc32(&bajty(&o.vzorky)) != crc {
                    chyby.push(format!("{meno}: vzorky sa líšia od libwebp"));
                }
            }
            Err(e) => chyby.push(format!("{meno}: {e}")),
        }
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
    // rozšírený kontajner: profil ICC a Exif s natočením 6
    let o = orchidea_formaty::citaj(WEBP[8].1, &Limity::default()).unwrap();
    assert_eq!(o.farba.icc.as_ref().map(|i| i.len()), Some(128));
    assert_eq!(o.metadata.natocenie, 6);
    let p = orchidea_formaty::citaj_popis(WEBP[8].1, &Limity::default()).unwrap();
    assert_eq!((p.sirka, p.vyska, p.kanalov), (24, 16, 3));
}

#[test]
fn rovnako_ako_referencna_kniznica() {
    for (meno, data, w, h, k, crc) in SUBORY {
        let o = orchidea_formaty::citaj(data, &Limity::default()).unwrap_or_else(|e| panic!("{meno}: {e}"));
        assert_eq!((o.sirka, o.vyska, o.kanaly()), (w, h, k), "{meno}");
        assert_eq!(crc32(&bajty(&o.vzorky)), crc, "{meno}: vzorky sa líšia od referenčnej knižnice");
    }
}

macro_rules! stratovy {
    ($m:literal) => {
        (
            $m,
            include_bytes!(concat!("data/", $m, ".jxl")).as_slice(),
            include_bytes!(concat!("data/", $m, ".png")).as_slice(),
        )
    };
}

/// Stratový súbor JPEG XL (VarDCT) a výstup libjxl v PNG.
pub const STRATOVE: [(&str, &[u8], &[u8]); 7] = [
    stratovy!("stratovy_d1"),
    stratovy!("stratovy_d2"),
    stratovy!("stratovy_d5"),
    stratovy!("stratovy_d12"),
    stratovy!("stratovy_rgba"),
    stratovy!("stratovy_zaplaty"),
    stratovy!("stratovy_jpeg420"),
];

#[test]
fn stratove_ako_referencna_kniznica() {
    for (meno, jxl, png) in STRATOVE {
        let o = orchidea_formaty::citaj(jxl, &Limity::default()).unwrap_or_else(|e| panic!("{meno}: {e}"));
        let r =
            orchidea_formaty::citaj(png, &Limity::default()).unwrap_or_else(|e| panic!("{meno}.png: {e}"));
        assert_eq!((o.sirka, o.vyska, o.kanaly()), (r.sirka, r.vyska, r.kanaly()), "{meno}");
        let (Vzorky::U8(a), Vzorky::U8(b)) = (&o.vzorky, &r.vzorky) else {
            panic!("{meno}: čakané 8-bitové vzorky")
        };
        let max = a.iter().zip(b).map(|(&x, &y)| x.abs_diff(y)).max().unwrap_or(0);
        assert!(max <= 1, "{meno}: odchýlka {max} od libjxl");
    }
}
