// SPDX-License-Identifier: Apache-2.0
//! Kreslenie mimo obrazovky porovnané s výpočtom na procesore.
#![allow(clippy::unwrap_used)]

use super::*;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
    D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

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
        t.kresli(c, (64, 48));
        k.kresli(c, [0, 0, 64, 48], &p, None);
        t.kresli(c, (64, 48));
    });
    let bod = |x: usize, y: usize| b[y * 64 + x];
    assert_eq!(bod(10, 20), [255, 0, 0]);
    assert!(bod(21, 20).iter().all(|v| v.abs_diff(100) <= 1), "{:?}", bod(21, 20));
    for (x, y) in [(7, 20), (24, 20), (10, 15), (10, 24), (60, 40)] {
        assert_eq!(bod(x, y), [200; 3], "{x},{y}");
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

/// Čo `kresli` nakreslí do cieľa mimo obrazovky, ako body RGB.
fn body(g: &Grafika, (cs, cv): (u32, u32), kresli: impl FnOnce(&ID3D11RenderTargetView)) -> Vec<[u8; 3]> {
    let mut t = D3D11_TEXTURE2D_DESC {
        Width: cs,
        Height: cv,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
        ..Default::default()
    };
    // SAFETY: skúška; opisy a výstupy sú platné, číta sa v rozsahu textúry
    unsafe {
        let (mut ciel, mut pohlad, mut kopia) = (None, None, None);
        g.zariadenie.CreateTexture2D(&t, None, Some(&mut ciel)).unwrap();
        let ciel: ID3D11Texture2D = ciel.unwrap();
        g.zariadenie.CreateRenderTargetView(&ciel, None, Some(&mut pohlad)).unwrap();
        kresli(&pohlad.unwrap());
        (t.Usage, t.BindFlags, t.CPUAccessFlags) = (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32);
        g.zariadenie.CreateTexture2D(&t, None, Some(&mut kopia)).unwrap();
        let kopia: ID3D11Texture2D = kopia.unwrap();
        g.kontext.CopyResource(&kopia, &ciel);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        g.kontext.Map(&kopia, 0, D3D11_MAP_READ, 0, Some(&mut m)).unwrap();
        (0..cv as usize)
            .flat_map(|y| {
                let r = m.pData.cast::<u8>().add(y * m.RowPitch as usize);
                let r = std::slice::from_raw_parts(r, cs as usize * 4);
                r.chunks_exact(4).map(|b| [b[2], b[1], b[0]]).collect::<Vec<_>>()
            })
            .collect()
    }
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

/// HDR10: karta dá to isté ako presný výpočet na procesore (`farba::hdr`).
#[test]
fn hdr10_na_beznej_obrazovke() {
    use orchidea_farba::hdr::{Eetf, ycbcr10_na_ycbcr8};
    // plochy 8 × 8 bodov; stred plochy nemá susedov inej farby
    let (s, v) = (128usize, 128usize);
    let plocha = |x: usize, y: usize| {
        let i = (y / 8 * 16 + x / 8) as u32;
        // jas po celom rozsahu, farba okolo stredu aj sýta
        [64 + i * 876 / 255, 512 + (i * 37 % 401) - 200, 512 + (i * 71 % 401) - 200].map(|k| k as u16)
    };
    let bajty = |v: Vec<u16>| v.into_iter().flat_map(|k| (k << 6).to_le_bytes()).collect::<Vec<u8>>();
    let jas = bajty((0..s * v).map(|i| plocha(i % s, i / s)[0]).collect());
    let farba = bajty(
        (0..s / 2 * (v / 2))
            .flat_map(|i| {
                let f = plocha(i % (s / 2) * 2, i / (s / 2) * 2);
                [f[1], f[2]]
            })
            .collect(),
    );
    let popis = PopisObrazu::nove(Some((9, 16, 9)), false, None);
    let g = Grafika::nova().unwrap();
    let mut k = KresleneVideo::z_pamate(&Kreslenie::nove(&g).unwrap(), (128, 128), Hlbka::Desat).unwrap();
    k.nahraj_z_pamate(Roviny { jas: &jas, krok_jasu: 256, farba: &farba, krok_farby: 256 }, false).unwrap();
    for max_zdroja in [1000.0, 4000.0] {
        let pre = Parametre { max_zdroja, ..Parametre::default() };
        k.nastav_hdr(pre).unwrap();
        let b = body(&g, (128, 128), |c| k.kresli(c, [0, 0, 128, 128], &popis, None));
        let (e, m) = (Eetf::nova(&pre), PrevodHdr::novy(&pre).matica().map(|r| r.map(f64::from)));
        for y in (4..128).step_by(8) {
            for x in (4..128).step_by(8) {
                let kod = plocha(x, y);
                // presný výpočet dáva Y′CbCr BT.709 v 8-bitových jednotkách bez zaokrúhlenia
                let ycc = ycbcr10_na_ycbcr8(kod, &e, &pre, &m).map(|v| v / 255.0);
                let treba = Matica::Bt709.cisla(false, Hlbka::Osem).map(|r| {
                    let v: f64 = (0..3).map(|i| f64::from(r[i]) * ycc[i]).sum::<f64>() + f64::from(r[3]);
                    v.clamp(0.0, 1.0) * 255.0
                });
                let ma = b[y * s + x];
                let sedi = ma.iter().zip(&treba).all(|(a, b)| (f64::from(*a) - b).abs() < 1.6);
                assert!(sedi, "{max_zdroja} {kod:?}: {ma:?} namiesto {treba:?}");
            }
        }
    }
}
