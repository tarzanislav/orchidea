// SPDX-License-Identifier: Apache-2.0
//! Kreslenie mimo obrazovky porovnané s výpočtom na procesore.
#![allow(clippy::unwrap_used)]

use super::*;

/// Obrázkový titulok sa zmieša so snímkou na správnom mieste a ďalšie kreslenie už nemieša.
#[test]
fn titulky_v_snimke() {
    use crate::vystup::ObrazoveTitulky;
    use crate::windows::titulky::KresleneTitulky;
    use orchidea_formaty::pgs::ObrazokPgs;
    let g = Grafika::nova().unwrap();
    let mut k = KresleneVideo::z_pamate(&Kreslenie::nove(&g).unwrap(), (64, 48), Hlbka::Osem).unwrap();
    let (jas, farba) = (vec![200; 64 * 48], vec![128; 64 * 24]);
    k.nahraj_z_pamate(Roviny { jas: &jas, krok_jasu: 64, farba: &farba, krok_farby: 64 }, false).unwrap();
    let p = PopisObrazu::nove(None, true, None);
    let mut t = KresleneTitulky::nove(&g).unwrap();
    // plátno je dvakrát väčšie než obraz; ľavá polovica obrázka kryje, pravá je napoly priehľadná
    let argb = (0..32 * 16).map(|i| if i % 32 < 16 { 0xffff_0000 } else { 0x8000_0000 }).collect();
    let obrazky = vec![ObrazokPgs { x: 16, y: 32, sirka: 32, vyska: 16, argb }];
    t.nastav(&ObrazoveTitulky { obrazky, platno: (128, 96), ulozenie: Default::default() }).unwrap();
    let b = body(&g, (64, 48), |c| {
        t.kresli(c, (64, 48), false);
        k.kresli(c, [0, 0, 64, 48], &p, None);
        t.kresli(c, (64, 48), false);
    });
    let bod = |x: usize, y: usize| b[y * 64 + x];
    assert_eq!(bod(10, 20), [255, 0, 0]);
    assert!(bod(21, 20).iter().all(|v| v.abs_diff(100) <= 1), "{:?}", bod(21, 20));
    for (x, y) in [(7, 20), (24, 20), (10, 15), (10, 24), (60, 40)] {
        assert_eq!(bod(x, y), [200; 3], "{x},{y}");
    }
}

/// Najjasnejšie body stĺpcov a riadkov zo skutočnej karty vedú k orezaniu pruhov, aj keď má obraz dekodéra okraj.
#[test]
fn pruhy_v_snimke() {
    let g = Grafika::nova().unwrap();
    let k = Kreslenie::nove(&g).unwrap();
    let (s, v) = (336usize, 192usize);
    for hlbka in [Hlbka::Osem, Hlbka::Desat] {
        let mut video = KresleneVideo::z_pamate(&k, (s as u32, v as u32), hlbka).unwrap();
        // viditeľné je 320 × 180 od (8, 4), film v ňom má hore a dole pruh 24 bodov; okraj dekodéra svieti
        let bod = |x: usize, y: usize| match (x.wrapping_sub(8), y.wrapping_sub(4)) {
            (x, y) if x >= 320 || y >= 180 => 235,
            (_, y) if !(24..156).contains(&y) => 16 + (y % 3) as u8,
            (x, y) => 60 + ((x * 7 + y * 3) % 150) as u8,
        };
        let jas = (0..s * v).map(|i| bod(i % s, i / s));
        let (jas, bajtov): (Vec<u8>, _) = match hlbka {
            Hlbka::Osem => (jas.collect(), 1),
            Hlbka::Desat => (jas.flat_map(|b| (u16::from(b) << 8).to_le_bytes()).collect(), 2),
        };
        let krok = s * bajtov;
        let r = Roviny { jas: &jas, krok_jasu: krok, farba: &vec![128; krok * v / 2], krok_farby: krok };
        video.nahraj_z_pamate(r, false).unwrap();
        let mut sonda = sonda::Sonda::nova(&k, (320, 180)).unwrap();
        assert_eq!(sonda.vezmi(), None);
        let mut p = crate::pruhy::Pruhy::default();
        for _ in 0..12 {
            sonda.zadaj(&video, [8, 4, 320, 180]);
            assert!(sonda.caka());
            let [stlpce, riadky] = loop {
                match sonda.vezmi() {
                    Some(v) => break v,
                    None => std::thread::sleep(std::time::Duration::from_millis(1)),
                }
            };
            assert_eq!((stlpce.len(), riadky.len()), (320, 180));
            assert!(riadky[..24].iter().chain(&riadky[156..]).all(|x| (16..=18).contains(x)), "{riadky:?}");
            assert!(riadky[24..156].iter().chain(&stlpce).all(|x| (190..=210).contains(x)), "{riadky:?}");
            p.meraj(&stlpce, &riadky, 16);
        }
        assert_eq!(p.orez().pouzi([8, 4, 320, 180]), [8, 28, 320, 132]);
    }
}

/// Vykreslí snímku mimo obrazovky a vráti body RGB.
fn vykresli(jas: &[u8], farba: &[u8], (s, v): (u32, u32), okno: [u32; 4], p: &PopisObrazu) -> Vec<[u8; 3]> {
    vykresli_pole(&[(jas, farba)], (s, v), okno, p, None)
}

/// To isté po niekoľkých snímkach za sebou; vráti poslednú (alebo jej pole).
fn vykresli_pole(
    snimky: &[(&[u8], &[u8])],
    (s, v): (u32, u32),
    okno: [u32; 4],
    p: &PopisObrazu,
    pole: Option<Pole>,
) -> Vec<[u8; 3]> {
    let g = Grafika::nova().unwrap();
    let mut k = KresleneVideo::z_pamate(&Kreslenie::nove(&g).unwrap(), (s, v), Hlbka::Osem).unwrap();
    for &(jas, farba) in snimky {
        let r = Roviny { jas, krok_jasu: s as usize, farba, krok_farby: s as usize };
        k.nahraj_z_pamate(r, pole.is_some()).unwrap();
    }
    body(&g, (okno[2], okno[3]), |c| k.kresli(c, okno, p, pole))
}

fn body(g: &Grafika, rozmer: (u32, u32), kresli: impl FnOnce(&ID3D11RenderTargetView)) -> Vec<[u8; 3]> {
    spat::body(g, rozmer, kresli).unwrap()
}

#[test]
fn farby_karty_sedia_s_vypoctom() {
    // 16 × 16 plôch po 8 × 8 bodov, každá s inou farbou; stred plochy nemá susedov inej farby
    let (s, v) = (128u32, 128u32);
    let farba_plochy = |x: usize, y: usize| {
        let i = (y / 8 * 16 + x / 8) as u32;
        [(16 + i * 7 % 220) as u8, (16 + i * 13 % 225) as u8, (16 + i * 29 % 225) as u8]
    };
    let jas: Vec<u8> = (0..128 * 128).map(|i| farba_plochy(i % 128, i / 128)[0]).collect();
    let farba: Vec<u8> = (0..64 * 64)
        .flat_map(|i| {
            let f = farba_plochy(i % 64 * 2, i / 64 * 2);
            [f[1], f[2]]
        })
        .collect();
    for (kod, plny, m) in [
        (1, false, Matica::Bt709),
        (6, false, Matica::Bt601),
        (9, false, Matica::Bt2020),
        (1, true, Matica::Bt709),
    ] {
        let p = PopisObrazu::nove(Some((1, 1, kod)), plny, None);
        let b = vykresli(&jas, &farba, (s, v), [0, 0, s, v], &p);
        for y in (4..128).step_by(8) {
            for x in (4..128).step_by(8) {
                let (ma, treba) = (b[y * 128 + x], m.rgb(plny, farba_plochy(x, y)));
                assert!(
                    ma.iter().zip(&treba).all(|(a, b)| a.abs_diff(*b) <= 1),
                    "{m:?} {x},{y}: {ma:?} namiesto {treba:?}"
                );
            }
        }
    }
}

#[test]
fn orezanie_a_ostrost() {
    // stĺpce jasu sú bez zväčšenia presne tie isté body: žiadne rozmazanie, orezanie o 4 body vľavo
    let (s, v) = (64u32, 32u32);
    let jas: Vec<u8> = (0..64 * 32).map(|i| if i % 64 % 2 == 0 { 40 } else { 200 }).collect();
    let farba = vec![128u8; 64 * 16];
    let p = PopisObrazu::nove(None, true, None);
    let b = vykresli(&jas, &farba, (s, v), [4, 2, 48, 20], &p);
    assert_eq!(b.len(), 48 * 20);
    for (i, b) in b.iter().enumerate() {
        let treba = if i % 48 % 2 == 0 { 40u8 } else { 200 };
        assert!(b.iter().all(|x| x.abs_diff(treba) <= 1), "bod {i}: {b:?}");
    }
}

#[test]
fn kratke_roviny_sa_odmietnu() {
    let g = Grafika::nova().unwrap();
    let mut k = KresleneVideo::z_pamate(&Kreslenie::nove(&g).unwrap(), (64, 32), Hlbka::Osem).unwrap();
    let (jas, farba) = (vec![0; 64 * 32], vec![0; 64 * 16]);
    let r = Roviny { jas: &jas, krok_jasu: 64, farba: &farba, krok_farby: 64 };
    assert!(k.nahraj_z_pamate(r, false).is_ok());
    assert!(k.nahraj_z_pamate(Roviny { jas: &jas[1..], ..r }, false).is_err());
    assert!(k.nahraj_z_pamate(Roviny { krok_farby: 60, ..r }, false).is_err());
}

/// Náhodná, ale vždy rovnaká snímka 64 × 48.
fn sum(zaciatok: u32) -> (Vec<u8>, Vec<u8>) {
    let mut x = zaciatok | 1;
    let mut dalsie = |n: usize| {
        let v = (0..n).map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (16 + x % 220) as u8
        });
        v.collect::<Vec<_>>()
    };
    (dalsie(64 * 48), dalsie(64 * 24))
}

fn rovnake(a: &[[u8; 3]], b: &[[u8; 3]], najviac: u8) {
    assert_eq!(a.len(), b.len());
    for (i, (a, b)) in a.iter().zip(b).enumerate() {
        let sedi = a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= najviac);
        assert!(sedi, "bod {},{}: {a:?} namiesto {b:?}", i % 64, i / 64);
    }
}

/// Všetko sa hýbe: rovnaký výsledok, ako keď sa polia rozložia referenčným výpočtom a nakreslí sa celá snímka.
#[test]
fn pole_v_pohybe_ako_referencny_bob() {
    use orchidea_farba::prekladanie::{self, Rovina, bob};
    let (jas, farba) = sum(7);
    let p = PopisObrazu::nove(Some((1, 1, 1)), true, None);
    let cele = [0, 0, 64, 48];
    // predošlá snímka je iná v každom bode, alebo žiadna nie je
    let ina: (Vec<u8>, Vec<u8>) = (jas.iter().map(|v| v ^ 0x80).collect(), farba.clone());
    for (pole, ref_pole) in [(Pole::Horne, prekladanie::Pole::Horne), (Pole::Dolne, prekladanie::Pole::Dolne)]
    {
        let rj = bob(&Rovina { vzorky: &jas, sirka: 64, vyska: 48, krok: 64 }, ref_pole);
        // farba je striedavo Cb a Cr; zvislý priemer je pre obe rovnaký
        let rf = bob(&Rovina { vzorky: &farba, sirka: 64, vyska: 24, krok: 64 }, ref_pole);
        let treba = vykresli(&rj, &rf, (64, 48), cele, &p);
        let bez = vykresli_pole(&[(&jas, &farba)], (64, 48), cele, &p, Some(pole));
        // o jednotku viac než inde: referencia zaokrúhľuje aj medzivýsledok farby
        rovnake(&bez, &treba, 3);
        let po = vykresli_pole(&[(&ina.0, &ina.1), (&jas, &farba)], (64, 48), cele, &p, Some(pole));
        rovnake(&po, &treba, 3);
    }
}

/// Nič sa nehýbe: obe polia dajú pôvodnú snímku v plnej ostrosti, aj s orezaním.
#[test]
fn nehybny_obraz_ostane_ostry() {
    let (jas, farba) = sum(11);
    let p = PopisObrazu::nove(Some((1, 1, 1)), true, None);
    // šum do 5 úrovní nie je pohyb
    let skoro: Vec<u8> = jas.iter().enumerate().map(|(i, v)| v + (i % 5) as u8).collect();
    let okno = [0, 3, 64, 40];
    let treba = vykresli(&jas, &farba, (64, 48), okno, &p);
    for pole in [Pole::Horne, Pole::Dolne] {
        let ma = vykresli_pole(&[(&skoro, &farba), (&jas, &farba)], (64, 48), okno, &p, Some(pole));
        rovnake(&ma, &treba, 2);
    }
}

/// Plocha 8 × 8 bodov obrazca HDR: jas po celom rozsahu, farba okolo stredu aj sýta (10 bitov).
fn plocha_hdr(x: usize, y: usize) -> [u16; 3] {
    let i = (y / 8 * 16 + x / 8) as u32;
    [64 + i * 876 / 255, 512 + (i * 37 % 401) - 200, 512 + (i * 71 % 401) - 200].map(|k| k as u16)
}

/// Obrazec 128 × 128 z plôch [`plocha_hdr`]; stred plochy nemá susedov inej farby.
fn obrazec_hdr(g: &Grafika) -> KresleneVideo {
    let bajty = |v: Vec<u16>| v.into_iter().flat_map(|k| (k << 6).to_le_bytes()).collect::<Vec<u8>>();
    let jas = bajty((0..128 * 128).map(|i| plocha_hdr(i % 128, i / 128)[0]).collect());
    let farby = (0..64 * 64).flat_map(|i| {
        let f = plocha_hdr(i % 64 * 2, i / 64 * 2);
        [f[1], f[2]]
    });
    let farba = bajty(farby.collect());
    let mut k = KresleneVideo::z_pamate(&Kreslenie::nove(g).unwrap(), (128, 128), Hlbka::Desat).unwrap();
    k.nahraj_z_pamate(Roviny { jas: &jas, krok_jasu: 256, farba: &farba, krok_farby: 256 }, false).unwrap();
    k
}

/// Signál R′G′B′ v strede každej plochy obrazca, presne.
fn signal_hdr(x: usize, y: usize) -> [f64; 3] {
    let v = plocha_hdr(x, y).map(|v| f64::from(v << 6) / 65_535.0);
    let m = Matica::Bt2020.cisla(false, Hlbka::Desat).map(|r| r.map(f64::from));
    m.map(|r| (r[0] * v[0] + r[1] * v[1] + r[2] * v[2] + r[3]).clamp(0.0, 1.0))
}

fn stredy() -> impl Iterator<Item = (usize, usize)> {
    (4..128).step_by(8).flat_map(|y| (4..128).step_by(8).map(move |x| (x, y)))
}

/// HDR10 aj HLG: karta dá to isté ako presný výpočet na procesore (`farba::hdr`).
#[test]
fn hdr_na_beznej_obrazovke() {
    use orchidea_farba::hdr::{Eetf, bod, bod_hlg};
    let g = Grafika::nova().unwrap();
    let mut k = obrazec_hdr(&g);
    for (prenos, max_zdroja) in [(16, 1000.0), (16, 4000.0), (18, 1000.0)] {
        let popis = PopisObrazu::nove(Some((9, prenos, 9)), false, None);
        let pre = Parametre { max_zdroja, ..Parametre::default() };
        k.priprav_hdr(&popis, Some(pre), None).unwrap();
        let b = body(&g, (128, 128), |c| k.kresli(c, [0, 0, 128, 128], &popis, None));
        let (e, m) = (Eetf::nova(&pre), PrevodHdr::novy(&pre).matica().map(|r| r.map(f64::from)));
        for (x, y) in stredy() {
            let prevod = if prenos == 16 { bod } else { bod_hlg };
            let treba = prevod(signal_hdr(x, y), &e, &pre, &m).map(|v| v * 255.0);
            let ma = b[y * 128 + x];
            let sedi = ma.iter().zip(&treba).all(|(a, b)| (f64::from(*a) - b).abs() < 1.6);
            assert!(sedi, "{prenos} {max_zdroja} {x},{y}: {ma:?} namiesto {treba:?}");
        }
    }
}

/// Obrazovka so zapnutým HDR: signál PQ s 10 bitmi. Film, ktorý zvládne, dostane bez zmeny, jasnejší sa jej prispôsobí.
#[test]
fn hdr_na_hdr_obrazovke() {
    use orchidea_farba::hdr::{Eetf, bod_hlg_na_hdr, bod_na_hdr};
    let g = Grafika::nova().unwrap();
    let mut k = obrazec_hdr(&g);
    for (prenos, max_zdroja, jas) in
        [(16, 1000.0, 1000), (16, 4000.0, 600), (18, 1000.0, 1000), (18, 1000.0, 450)]
    {
        let popis = PopisObrazu::nove(Some((9, prenos, 9)), false, None);
        let pre = Parametre { max_zdroja, ..Parametre::default() };
        k.priprav_hdr(&popis, Some(pre), Some(jas)).unwrap();
        let b = spat::body_hdr(&g, (128, 128), |c| k.kresli(c, [0, 0, 128, 128], &popis, None)).unwrap();
        let e = Eetf::nova(&Parametre { biela_sdr: f64::from(jas), ..pre });
        let mut najviac = 0.0f64;
        for (x, y) in stredy() {
            let s = signal_hdr(x, y);
            let treba = if prenos == 16 { bod_na_hdr(s, &e) } else { bod_hlg_na_hdr(s, &e) };
            for (a, b) in b[y * 128 + x].iter().zip(treba) {
                najviac = najviac.max((f64::from(*a) - b * 1023.0).abs());
            }
        }
        println!("prenos {prenos}, film {max_zdroja}, obrazovka {jas}: rozdiel najviac {najviac:.2} z 1023");
        assert!(najviac < 2.0, "{prenos} {max_zdroja} {jas}: {najviac}");
    }
}

/// Obrázkové titulky na obrazovke so zapnutým HDR majú jas bielej 203 cd/m², nie jas slnka, a farby ostanú.
#[test]
fn titulky_na_hdr_obrazovke() {
    use crate::vystup::ObrazoveTitulky;
    use crate::windows::titulky::KresleneTitulky;
    use orchidea_farba::hdr::sdr_na_hdr;
    use orchidea_formaty::pgs::ObrazokPgs;
    let g = Grafika::nova().unwrap();
    let mut t = KresleneTitulky::nove(&g).unwrap();
    let farby = [0xffff_ffff_u32, 0xffff_ff00, 0xff30_60c0, 0x0000_0000];
    let argb = (0..64 * 16).map(|i| farby[i % 64 / 16]).collect();
    let obrazky = vec![ObrazokPgs { x: 0, y: 0, sirka: 64, vyska: 16, argb }];
    t.nastav(&ObrazoveTitulky { obrazky, platno: (64, 16), ulozenie: Default::default() }).unwrap();
    let mut k = KresleneVideo::z_pamate(&Kreslenie::nove(&g).unwrap(), (64, 16), Hlbka::Osem).unwrap();
    let (jas, farba) = (vec![100; 64 * 16], vec![128; 64 * 8]);
    k.nahraj_z_pamate(Roviny { jas: &jas, krok_jasu: 64, farba: &farba, krok_farby: 64 }, false).unwrap();
    let p = PopisObrazu::nove(None, true, None);
    let b = spat::body_hdr(&g, (64, 16), |c| {
        k.kresli(c, [0, 0, 64, 16], &p, None);
        t.kresli(c, (64, 16), true);
    })
    .unwrap();
    for (i, f) in farby.iter().enumerate().take(3) {
        let treba = sdr_na_hdr([16, 8, 0].map(|posun| f64::from(f >> posun & 255) / 255.0));
        let ma = b[8 * 64 + i * 16 + 8];
        let sedi = ma.iter().zip(treba).all(|(a, b)| (f64::from(*a) - b * 1023.0).abs() < 2.0);
        assert!(sedi, "{f:08x}: {ma:?} namiesto {:?}", treba.map(|v| v * 1023.0));
    }
    assert!(
        b[8 * 64 + 56].iter().all(|v| v.abs_diff(401) <= 1),
        "pod priehľadným ostane obraz: {:?}",
        b[8 * 64 + 56]
    );
}

/// Snímka v jednej textúre, akú dáva dekodér karty (NV12, P010), sa kreslí rovnako ako z dvoch samostatných rovín.
#[test]
fn textura_dekodera_sa_kresli_rovnako() {
    let g = Grafika::nova().unwrap();
    let k = Kreslenie::nove(&g).unwrap();
    let (s, v) = (128usize, 96usize);
    let nahodne = |n: usize, od: u32| (0..n as u32).map(move |i| (i + od).wrapping_mul(2_654_435_761) >> 20);
    for hlbka in [Hlbka::Osem, Hlbka::Desat] {
        let bajty = |h: u32| match hlbka {
            Hlbka::Osem => vec![(h >> 4) as u8],
            Hlbka::Desat => ((h >> 2) as u16 * 64).to_le_bytes().to_vec(),
        };
        let data: Vec<u8> = nahodne(s * v * 3 / 2, 7).flat_map(bajty).collect();
        let krok = data.len() * 2 / 3 / v;
        let (jas, farba) = data.split_at(krok * v);
        let rozmer = (s as u32, v as u32);
        let Ok(mut jedna) = KresleneVideo::z_karty(&k, rozmer, hlbka) else {
            println!("VYNECHANÉ: {hlbka:?}, náhradná karta takú textúru nemá");
            continue;
        };
        let Zdroj::Karta(t) = &jedna.teraz.zdroj else { unreachable!() };
        // SAFETY: údaje majú obe roviny za sebou s rovnakým krokom riadkov
        unsafe {
            let celkom = data.len() as u32;
            g.kontext.UpdateSubresource(t, 0, None, data.as_ptr().cast(), krok as u32, celkom);
        }
        let mut dve = KresleneVideo::z_pamate(&k, rozmer, hlbka).unwrap();
        dve.nahraj_z_pamate(Roviny { jas, krok_jasu: krok, farba, krok_farby: krok }, false).unwrap();
        for prenos in [1, 16, 18] {
            let popis = PopisObrazu::nove(Some((9, prenos, 9)), false, None);
            let nakresli = |x: &mut KresleneVideo| {
                x.priprav_hdr(&popis, None, None).unwrap();
                body(&g, (100, 80), |c| x.kresli(c, [8, 4, 100, 80], &popis, None))
            };
            let (a, b) = (nakresli(&mut jedna), nakresli(&mut dve));
            assert!(a.iter().any(|x| x != &a[0]), "obraz nie je jednofarebný");
            rovnake(&a, &b, 1);
            println!("{hlbka:?}, prenos {prenos}: rovnaké");
        }
    }
}
