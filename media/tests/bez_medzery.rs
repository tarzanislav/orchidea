//! Skladby bez medzery: z každého súboru musí vyjsť presne toľko vzoriek, koľko do kodéra vošlo, a na spoji dvoch
//! súborov musí tón pokračovať. Súbory vyrobil `nastroje/spoj_skladieb.sh`: ľavý kanál je sínus, pravý kosínus, takže
//! z dvojice vzoriek je hneď jasná fáza aj sila tónu.

use orchidea_media::limity::Limity;
use orchidea_media::prehravanie::{Prehravanie, VolbyPrehravania};
use orchidea_media::r5::{FormatVzoriekHdmi, SchopnostiHdmi};
use orchidea_media::{PametovyZdroj, Posun};
use std::f64::consts::{PI, TAU};

macro_rules! dvojica {
    ($f:literal) => {
        [
            include_bytes!(concat!("data/spoj/ton-a.", $f)).as_slice(),
            include_bytes!(concat!("data/spoj/ton-b.", $f)).as_slice(),
        ]
    };
}

const HZ: f64 = 441.7;
const SILA: f64 = 12_000.0 / 32_768.0;
const DLZKY_44: [usize; 2] = [35_077, 37_011];

fn otvor(d: &[u8]) -> Prehravanie {
    let k = orchidea_media::otvor(PametovyZdroj::novy(d.to_vec()), Limity::default()).unwrap();
    let vystup = SchopnostiHdmi {
        formaty: vec![FormatVzoriekHdmi::S32Le],
        max_kanalov: 2,
        max_bitov: 24,
        ..SchopnostiHdmi::default()
    };
    Prehravanie::otvor(k, &vystup, &VolbyPrehravania::default()).unwrap()
}

fn vzorky(p: &mut Prehravanie) -> Vec<[f64; 2]> {
    let mut v = Vec::new();
    while let Some(z) = p.dalsi_zvuk().unwrap() {
        v.extend(z.data.chunks_exact(8).map(|r| {
            let x = |o: usize| f64::from(i32::from_le_bytes(r[o..o + 4].try_into().unwrap())) / 2f64.powi(31);
            [x(0), x(4)]
        }));
    }
    v
}

/// Najväčšia odchýlka fázy (rad) a sily tónu (podiel) od súvislého tónu; kraje celého tónu sa nepočítajú.
fn odchylky(v: &[[f64; 2]], fs: f64) -> (f64, f64) {
    let stred = v.iter().enumerate().skip(2_000).take(v.len() - 4_000);
    stred.fold((0.0, 0.0), |(f, s): (f64, f64), (i, [l, p])| {
        let o = (l.atan2(*p) - TAU * HZ * i as f64 / fs + PI).rem_euclid(TAU) - PI;
        (f.max(o.abs()), s.max((l.hypot(*p) / SILA - 1.0).abs()))
    })
}

/// FLAC je presný; ostatné kodéry nevedia, že tón pokračuje v ďalšom súbore, preto kraj mierne skreslia. Medzera alebo
/// rámec navyše by však dali odchýlku fázy až 3 a sily 1.
#[test]
fn pocet_vzoriek_a_spoj() {
    for (meno, d, fs, dlzky, najviac) in [
        ("FLAC", dvojica!("flac"), 44_100.0, DLZKY_44, (0.001, 0.001)),
        ("MP3", dvojica!("mp3"), 44_100.0, DLZKY_44, (0.2, 0.45)),
        ("M4A", dvojica!("m4a"), 44_100.0, DLZKY_44, (0.3, 0.45)),
        ("Opus", dvojica!("opus"), 48_000.0, [38_077, 40_011], (0.2, 0.45)),
    ] {
        let casti = d.map(|d| vzorky(&mut otvor(d)));
        assert_eq!([casti[0].len(), casti[1].len()], dlzky, "{meno}: rámcov");
        let (faza, sila) = odchylky(&casti.concat(), fs);
        println!("{meno}: na spoji fáza {faza:.4} rad, sila {sila:.4}");
        assert!(faza < najviac.0 && sila < najviac.1, "{meno}: {faza} rad, {sila}");
    }
}

/// Po posune sa koniec oreže rovnako. Miesto v MP3 sa len odhaduje, preto začiatok môže byť o rámec vedľa; posledná
/// vzorka však musí byť naozaj posledná.
#[test]
fn koniec_po_posune() {
    for (d, fs, dlzka, vedla) in [
        (dvojica!("flac")[0], 44_100, DLZKY_44[0], 0),
        (dvojica!("m4a")[0], 44_100, DLZKY_44[0], 0),
        (dvojica!("mp3")[0], 44_100, DLZKY_44[0], 1152),
        (dvojica!("opus")[0], 48_000, 38_077, 0),
    ] {
        let mut p = otvor(d);
        p.posun(500_000_000, Posun::Presny).unwrap();
        let v = vzorky(&mut p);
        assert!(v.len().abs_diff(dlzka - fs / 2) <= vedla, "{}", v.len());
        for (i, [l, p]) in v.iter().rev().enumerate().skip(100).take(4_000) {
            let uhol = TAU * HZ * (dlzka - 1 - i) as f64 / fs as f64;
            let o = (l.atan2(*p) - uhol + PI).rem_euclid(TAU) - PI;
            assert!(o.abs() < 0.05, "{i} od konca: {o}");
        }
    }
}

fn najdi(d: &[u8], co: &[u8]) -> usize {
    d.windows(co.len()).position(|w| w == co).unwrap()
}

/// Tak píše iTunes: bez zoznamu úprav, všetky vzorky rovnako dlhé, nábeh a počet vzoriek v značke.
fn ako_itunes(d: &[u8], znacka: &str) -> Vec<u8> {
    fn bx(typ: &[u8; 4], obsah: &[u8]) -> Vec<u8> {
        [&(obsah.len() as u32 + 8).to_be_bytes(), typ.as_slice(), obsah].concat()
    }
    let mut d = d.to_vec();
    let i = najdi(&d, b"edts");
    d[i..i + 4].copy_from_slice(b"free");
    let i = najdi(&d, b"stts");
    // druhý beh má jednu kratšiu vzorku
    assert_eq!(d[i + 4..i + 12], [0, 0, 0, 0, 0, 0, 0, 2]);
    d[i + 24..i + 28].copy_from_slice(&1024u32.to_be_bytes());
    let volna = [
        bx(b"mean", b"\0\0\0\0com.apple.iTunes"),
        bx(b"name", b"\0\0\0\0iTunSMPB"),
        bx(b"data", &[&[0, 0, 0, 1, 0, 0, 0, 0], znacka.as_bytes()].concat()),
    ]
    .concat();
    let hdlr = bx(b"hdlr", b"\0\0\0\0\0\0\0\0mdirappl\0\0\0\0\0\0\0\0\0");
    let meta = bx(b"meta", &[&[0; 4], hdlr.as_slice(), &bx(b"ilst", &bx(b"----", &volna))].concat());
    let udta = bx(b"udta", &meta);
    let i = najdi(&d, b"moov") - 4;
    let velkost = u32::from_be_bytes(d[i..i + 4].try_into().unwrap());
    // pôvodné značky preč, aby platili nové
    if let Some(j) = d.windows(4).position(|w| w == b"udta") {
        d[j..j + 4].copy_from_slice(b"free");
    }
    // zvuk je za `moov`, jeho polohy sa posunú o novú značku
    let navyse = udta.len() as u32;
    let j = najdi(&d, b"stco") + 8;
    let kuskov = u32::from_be_bytes(d[j..j + 4].try_into().unwrap()) as usize;
    for p in d[j + 4..i + velkost as usize].chunks_exact_mut(4).take(kuskov) {
        let nove = u32::from_be_bytes(p.try_into().unwrap()) + navyse;
        p.copy_from_slice(&nove.to_be_bytes());
    }
    d[i..i + 4].copy_from_slice(&(velkost + navyse).to_be_bytes());
    d.splice(i + velkost as usize..i + velkost as usize, udta);
    d
}

#[test]
fn znacka_itunes() {
    let [a, b] = dvojica!("m4a");
    let znacka = |n: usize| {
        let vypln = (n + 1024).next_multiple_of(1024) - n - 1024;
        format!(" 00000000 00000400 {vypln:08X} {n:016X} 00000000 00000000 00000000 00000000")
    };
    let casti = [ako_itunes(a, &znacka(DLZKY_44[0])), ako_itunes(b, &znacka(DLZKY_44[1]))];
    let casti = casti.map(|d| vzorky(&mut otvor(&d)));
    assert_eq!([casti[0].len(), casti[1].len()], DLZKY_44);
    assert!(odchylky(&casti.concat(), 44_100.0).0 < 0.3);
    // značka, ktorá k súboru nepatrí, sa nepoužije: nič sa nestratí
    for zla in
        ["", "zle", " 00000000 00000400 00000000 0000000000000010", " 0 FFFFFFFF FFFFFFFF 7FFFFFFFFFFFFFFF"]
    {
        assert_eq!(vzorky(&mut otvor(&ako_itunes(a, zla))).len(), 36 * 1024, "{zla:?}");
    }
}
