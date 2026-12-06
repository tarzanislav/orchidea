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

macro_rules! stratovy {
    ($m:literal, $w:literal, $h:literal, $a:literal, $crc:literal) => {
        ($m, include_bytes!(concat!("data/", $m)).as_slice(), $w, $h, $a, $crc)
    };
}

/// Stratové súbory WebP (VP8, s priehľadnosťou ALPH) z libwebp 1.6.0 cez Pillow; CRC-32 rovín Y, U, V (a A)
/// v poradí FFmpeg `yuv420p` / `yuva420p` – výstup nezávislého dekodéra FFmpeg (rozhodca). Dekódovanie VP8 je
/// normou určené presne, roviny musia sedieť bit po bite.
/// Stratový súbor: meno, údaje, šírka, výška, priehľadnosť, CRC-32 rovín.
pub type Stratovy = (&'static str, &'static [u8], usize, usize, bool, u32);

pub const WEBP_STRATOVE: [Stratovy; 10] = [
    stratovy!("stratovy_q80.webp", 50, 38, false, 0x30E3_87D2),
    stratovy!("stratovy_q10.webp", 97, 61, false, 0xA5AA_60B3),
    stratovy!("stratovy_q100.webp", 64, 48, false, 0x5794_9B58),
    stratovy!("stratovy_q50.webp", 33, 129, false, 0x3679_9463),
    stratovy!("stratovy_alfa_prechod.webp", 61, 37, true, 0x046D_FC6A),
    stratovy!("stratovy_alfa_kruh.webp", 48, 40, true, 0xF382_55B2),
    stratovy!("stratovy_alfa_sum.webp", 40, 30, true, 0x367B_CC39),
    stratovy!("stratovy_alfa_schody.webp", 57, 43, true, 0x0F72_16DB),
    stratovy!("stratovy_alfa_schody6.webp", 70, 52, true, 0xDF28_805F),
    stratovy!("stratovy_plagat.webp", 160, 240, false, 0x8062_C711),
];

/// Kus `meno` zo súboru RIFF (pre skúšku rovín pred prevodom do RGB).
fn kus_riff<'a>(d: &'a [u8], meno: &[u8; 4]) -> Option<&'a [u8]> {
    let mut p = 12;
    while p + 8 <= d.len() {
        let n = u32::from_le_bytes([d[p + 4], d[p + 5], d[p + 6], d[p + 7]]) as usize;
        if &d[p..p + 4] == meno {
            return d.get(p + 8..p + 8 + n);
        }
        p += 8 + n + (n & 1);
    }
    None
}

#[test]
fn webp_stratovy_rovnako_ako_ffmpeg() {
    use orchidea_formaty::webp::vp8;
    let mut chyby = Vec::new();
    for (meno, data, w, h, alfa, crc) in WEBP_STRATOVE {
        let s = vp8::dekoduj(kus_riff(data, b"VP8 ").unwrap(), &Limity::default()).unwrap();
        assert_eq!((s.sirka, s.vyska), (w, h), "{meno}");
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        let mut roviny = Vec::new();
        for y in 0..h {
            roviny.extend_from_slice(&s.y[y * s.y_krok..y * s.y_krok + w]);
        }
        for c in [&s.u, &s.v] {
            for y in 0..ch {
                roviny.extend_from_slice(&c[y * s.uv_krok..y * s.uv_krok + cw]);
            }
        }
        let o = orchidea_formaty::citaj(data, &Limity::default()).unwrap();
        assert_eq!((o.sirka, o.vyska, o.alfa), (w, h, alfa), "{meno}");
        if alfa {
            let v = bajty(&o.vzorky);
            roviny.extend(v.chunks_exact(4).map(|p| p[3]));
        }
        if crc32(&roviny) != crc {
            chyby.push(format!("{meno}: roviny sa líšia od FFmpeg"));
        }
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

/// Zmenšené čítanie WebP (mierka 1 : 1 až 1 : 8) proti priemeru plochy plného obrazu. Mierka 1 je presne plné
/// čítanie a bezstratový obraz sa zmenšuje rovnakým priemerom (presná zhoda). Stratový sa zmenšuje priamo
/// z rovín Y, U, V – farba bez bilineárnej interpolácie a prevod po priemerovaní, preto len malá odchýlka.
#[test]
fn webp_zmensene_ako_priemer_plneho() {
    let l = Limity::default();
    let stratove = WEBP_STRATOVE.iter().map(|s| (s.0, s.1, true));
    let bezstratove = [WEBP[2], WEBP[7]].into_iter().map(|s| (s.0, s.1, false));
    for (meno, data, stratovy) in stratove.chain(bezstratove) {
        let plny = orchidea_formaty::citaj(data, &l).unwrap();
        let v = bajty(&plny.vzorky);
        let k = plny.kanaly();
        for m in [1, 2, 4, 8] {
            let z = orchidea_formaty::webp::citaj_zmensene(data, &l, m).unwrap();
            let (zw, zh) = (plny.sirka.div_ceil(m), plny.vyska.div_ceil(m));
            assert_eq!((z.sirka, z.vyska, z.kanaly(), z.alfa), (zw, zh, k, plny.alfa), "{meno} 1:{m}");
            let zv = bajty(&z.vzorky);
            let (mut najviac, mut sucet) = (0i32, 0i64);
            for zy in 0..zh {
                for zx in 0..zw {
                    for c in 0..k {
                        let (mut s, mut n) = (0u32, 0u32);
                        for y in zy * m..((zy + 1) * m).min(plny.vyska) {
                            for x in zx * m..((zx + 1) * m).min(plny.sirka) {
                                s += v[(y * plny.sirka + x) * k + c] as u32;
                                n += 1;
                            }
                        }
                        let d = ((s + n / 2) / n) as i32 - zv[(zy * zw + zx) * k + c] as i32;
                        najviac = najviac.max(d.abs());
                        sucet += d.abs() as i64;
                    }
                }
            }
            let priemer = sucet as f64 / (zw * zh * k) as f64;
            if m == 1 || !stratovy {
                assert_eq!(najviac, 0, "{meno} 1:{m}: zmenšené čítanie sa líši od priemeru plného");
            } else {
                // skúšobné obrazy majú ostré farebné hrany (najhorší prípad pre 4 : 2 : 0); na fotografiách
                // 1000 × 1500 je priemerná odchýlka 0,3–1,1 (zmerané pri H46)
                let hranica = if m == 2 { 4.0 } else { 2.75 };
                assert!(
                    priemer <= hranica && najviac <= 80,
                    "{meno} 1:{m}: odchýlka priemer {priemer:.2}, najviac {najviac}"
                );
            }
        }
    }
}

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
