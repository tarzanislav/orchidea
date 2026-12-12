//! Zmenšenie (prevzorkovanie) obrazu Lanczosovým filtrom s tromi lalokmi v lineárnom svetle.
//!
//! Vzorky sa dekódujú do lineárneho svetla (krivka sRGB, IEC 61966-2-1; plávajúce a lineárne obrazy bez zmeny),
//! farba sa vynásobí alfou, potom oddeliteľný filter po riadkoch a stĺpcoch a späť. Pri zmenšení sa filter
//! rozšíri o pomer (pásmový filter proti aliasu). Okraje: okno sa oreže na obraz a váhy sa znormujú.
//! Lanczos: L(x) = sinc(x) · sinc(x/3) pre |x| < 3 (Duchon 1979; Turkowski, Graphics Gems 1990).

use crate::obraz::{Model, Obraz, Vzorky};
use orchidea_farba::Prenos;
use orchidea_jadro::matematika::sin;
use orchidea_jadro::{Chyba, Vysledok, paralel};

/// Rozmery, aby sa obraz zmestil do štvorca `max` × `max` (nikdy sa nezväčšuje).
pub fn rozmer_do(sirka: usize, vyska: usize, max: usize) -> (usize, usize) {
    let dlhsia = sirka.max(vyska);
    if dlhsia <= max || max == 0 {
        return (sirka, vyska);
    }
    let k = max as f64 / dlhsia as f64;
    (((sirka as f64 * k).round() as usize).max(1), ((vyska as f64 * k).round() as usize).max(1))
}

fn lanczos(x: f64) -> f64 {
    let x = x.abs();
    if x >= 3.0 {
        return 0.0;
    }
    if x < 1e-12 {
        return 1.0;
    }
    let p = std::f64::consts::PI * x;
    3.0 * sin(p) * sin(p / 3.0) / (p * p)
}

/// Váhy pre jednu os: pre každý výstupný bod (prvý vstupný index, váhy).
fn vahy(vstup: usize, vystup: usize) -> Vec<(usize, Vec<f32>)> {
    let mierka = vstup as f64 / vystup as f64;
    let roztiahnutie = mierka.max(1.0);
    let dosah = 3.0 * roztiahnutie;
    (0..vystup)
        .map(|x| {
            let stred = (x as f64 + 0.5) * mierka;
            let od = ((stred - dosah + 0.5).floor().max(0.0)) as usize;
            let po = ((stred + dosah + 0.5).floor() as usize).min(vstup);
            let mut w: Vec<f64> =
                (od..po).map(|i| lanczos((i as f64 + 0.5 - stred) / roztiahnutie)).collect();
            let s: f64 = w.iter().sum();
            if s != 0.0 {
                w.iter_mut().for_each(|v| *v /= s);
            }
            (od, w.into_iter().map(|v| v as f32).collect())
        })
        .collect()
}

/// Zmenší (alebo zväčší) obraz na presné rozmery. Metadáta a popis farby ostanú.
pub fn zmensi(o: &Obraz, sirka: usize, vyska: usize) -> Vysledok<Obraz> {
    if sirka == 0 || vyska == 0 || sirka > 1 << 16 || vyska > 1 << 16 {
        return Err(Chyba::MimoRozsahu(format!("zmenšenie na {sirka} × {vyska}")));
    }
    if sirka == o.sirka && vyska == o.vyska {
        return Ok(o.clone());
    }
    let k = o.kanaly();
    let alfa = o.alfa.then_some(k - 1);
    let farebnych = if o.alfa { k - 1 } else { k };
    let linearne =
        matches!(o.vzorky, Vzorky::F32(_)) || o.farba.linearne || matches!(o.model, Model::Cmyk | Model::Iny);
    let srgb = Prenos::Srgb;
    // dekódovanie do lineárneho svetla (tabuľkou pre celé čísla)
    let tabulka = |max: usize| -> Vec<f32> {
        (0..=max)
            .map(|i| {
                if linearne {
                    i as f32 / max as f32
                } else {
                    srgb.do_linearneho(i as f64 / max as f64) as f32
                }
            })
            .collect()
    };
    let mut v: Vec<f32> = match &o.vzorky {
        Vzorky::U8(d) => {
            let t = tabulka(255);
            d.iter()
                .enumerate()
                .map(|(i, &x)| if Some(i % k) == alfa { x as f32 / 255.0 } else { t[x as usize] })
                .collect()
        }
        Vzorky::U16(d) => {
            let t = tabulka(65535);
            d.iter()
                .enumerate()
                .map(|(i, &x)| if Some(i % k) == alfa { x as f32 / 65535.0 } else { t[x as usize] })
                .collect()
        }
        Vzorky::F32(d) => d.clone(),
    };
    if let Some(a) = alfa {
        for p in v.chunks_exact_mut(k) {
            for c in 0..farebnych {
                p[c] *= p[a];
            }
        }
    }
    // vodorovne
    let vx = vahy(o.sirka, sirka);
    let mut medzi = vec![0f32; sirka * o.vyska * k];
    paralel::pre_kusy(&mut medzi, sirka * k, |y, riadok| {
        let zdroj = &v[y * o.sirka * k..(y + 1) * o.sirka * k];
        for (x, (od, w)) in vx.iter().enumerate() {
            let ciel = &mut riadok[x * k..(x + 1) * k];
            for (j, &wj) in w.iter().enumerate() {
                let s = &zdroj[(od + j) * k..(od + j + 1) * k];
                for c in 0..k {
                    ciel[c] += wj * s[c];
                }
            }
        }
    });
    drop(v);
    // zvislo
    let vy = vahy(o.vyska, vyska);
    let mut von = vec![0f32; sirka * vyska * k];
    paralel::pre_kusy(&mut von, sirka * k, |y, riadok| {
        let (od, w) = &vy[y];
        for (j, &wj) in w.iter().enumerate() {
            let s = &medzi[(od + j) * sirka * k..(od + j + 1) * sirka * k];
            for (d, &x) in riadok.iter_mut().zip(s) {
                *d += wj * x;
            }
        }
    });
    if let Some(a) = alfa {
        for p in von.chunks_exact_mut(k) {
            let al = p[a];
            for x in &mut p[..farebnych] {
                *x = if al > 1e-8 { *x / al } else { 0.0 };
            }
        }
    }
    // späť do pôvodného typu (celé čísla presným zaokrúhlením cez prahy krivky)
    let zakoduj = |max: u32| -> Vec<u32> {
        let prahy: Vec<f32> = (0..max)
            .map(|i| {
                let u = (i as f64 + 0.5) / max as f64;
                (if linearne { u } else { srgb.do_linearneho(u) }) as f32
            })
            .collect();
        let alfa_k = |x: f32| (x.clamp(0.0, 1.0) * max as f32).round() as u32;
        von.iter()
            .enumerate()
            .map(
                |(i, &x)| {
                    if Some(i % k) == alfa { alfa_k(x) } else { prahy.partition_point(|&p| p <= x) as u32 }
                },
            )
            .collect()
    };
    let vzorky = match o.vzorky {
        Vzorky::U8(_) => Vzorky::U8(zakoduj(255).into_iter().map(|x| x as u8).collect()),
        Vzorky::U16(_) => Vzorky::U16(zakoduj(65535).into_iter().map(|x| x as u16).collect()),
        Vzorky::F32(_) => Vzorky::F32(von),
    };
    let mut n = Obraz::novy(sirka, vyska, o.model, o.alfa, vzorky)?;
    n.mena_kanalov = o.mena_kanalov.clone();
    n.bitov = o.bitov;
    n.farba = o.farba.clone();
    n.metadata = o.metadata.clone();
    Ok(n)
}

/// **H240:** výrez obdĺžnika `w × h` od bodu (`x`, `y`) – vzorky sa len skopírujú (bez prevzorkovania).
pub fn orez(o: &Obraz, x: usize, y: usize, w: usize, h: usize) -> Vysledok<Obraz> {
    if w == 0 || h == 0 || x + w > o.sirka || y + h > o.vyska {
        return Err(Chyba::MimoRozsahu(format!("výrez {w} × {h} od ({x}, {y})")));
    }
    let k = o.kanaly();
    fn rez<T: Copy>(d: &[T], sirka: usize, k: usize, x: usize, y: usize, w: usize, h: usize) -> Vec<T> {
        (y..y + h).flat_map(|r| d[(r * sirka + x) * k..(r * sirka + x + w) * k].iter().copied()).collect()
    }
    let vzorky = match &o.vzorky {
        Vzorky::U8(d) => Vzorky::U8(rez(d, o.sirka, k, x, y, w, h)),
        Vzorky::U16(d) => Vzorky::U16(rez(d, o.sirka, k, x, y, w, h)),
        Vzorky::F32(d) => Vzorky::F32(rez(d, o.sirka, k, x, y, w, h)),
    };
    let mut n = Obraz::novy(w, h, o.model, o.alfa, vzorky)?;
    n.mena_kanalov = o.mena_kanalov.clone();
    n.bitov = o.bitov;
    n.farba = o.farba.clone();
    n.metadata = o.metadata.clone();
    Ok(n)
}

/// **H240 – na celú plochu (*cover*):** stred obrazu orezaný na pomer strán `sirka × vyska`, potom presne na ten
/// rozmer ([`zmensi`]; ak výrez už má rozmer cieľa, len výrez – bez prevzorkovania).
pub fn vypln(o: &Obraz, sirka: usize, vyska: usize) -> Vysledok<Obraz> {
    if sirka == 0 || vyska == 0 {
        return Err(Chyba::MimoRozsahu(format!("výplň {sirka} × {vyska}")));
    }
    let (w, h) = (o.sirka as u64, o.vyska as u64);
    let (sw, sh) = (sirka as u64, vyska as u64);
    let (cw, ch) =
        if w * sh > h * sw { ((h * sw).div_ceil(sh).min(w), h) } else { (w, (w * sh).div_ceil(sw).min(h)) };
    let (cw, ch) = (cw.max(1) as usize, ch.max(1) as usize);
    let v = orez(o, (o.sirka - cw) / 2, (o.vyska - ch) / 2, cw, ch)?;
    zmensi(&v, sirka, vyska)
}

/// **H240 – celé dielo (*contain*):** obraz zmenšený tak, aby sa celý zmestil do `sirka × vyska` (pomer strán
/// zachovaný, nezväčšuje sa); okraje dokreslí zobrazenie.
pub fn vmesti(o: &Obraz, sirka: usize, vyska: usize) -> Vysledok<Obraz> {
    let (w, h) = (o.sirka as u64, o.vyska as u64);
    if w <= sirka as u64 && h <= vyska as u64 {
        return Ok(o.clone());
    }
    let (nw, nh) = if w * vyska as u64 > h * sirka as u64 {
        (sirka as u64, ((h * sirka as u64) / w).max(1))
    } else {
        (((w * vyska as u64) / h).max(1), vyska as u64)
    };
    zmensi(o, nw as usize, nh as usize)
}

/// **H240 – obrázok šetriča:** obrázok (JPEG, PNG, TIFF … – vlastné dekodéry) → JPEG presne `sirka × vyska` na
/// celú plochu ([`vypln`], `vyplnit`) alebo celý zmenšený do rozmeru bez orezu ([`vmesti`]); kvalita 88, baseline
/// (krabička dekóduje s malou pamäťou). Krabička aj server zberača volajú tú istú funkciu.
pub fn jpeg_na_obrazovku(data: &[u8], sirka: usize, vyska: usize, vyplnit: bool) -> Vysledok<Vec<u8>> {
    // H246: zmenšenina zo zdroja má šírku obrazovky – prísnejšie limity ako predvolené (2 GiB), krabička aj server
    let limity = crate::obraz::Limity { pixelov: 1 << 25, bajtov: 256 << 20, metadat: 8 << 20 };
    let o = crate::citaj(data, &limity)?;
    let o = if vyplnit { vypln(&o, sirka, vyska)? } else { vmesti(&o, sirka, vyska)? };
    crate::jpeg::zapis(&o, &crate::jpeg::NastavenieJpeg { kvalita: 88, ..Default::default() })
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn rozmery() {
        assert_eq!(rozmer_do(4000, 3000, 1600), (1600, 1200));
        assert_eq!(rozmer_do(300, 200, 1600), (300, 200));
        assert_eq!(rozmer_do(3000, 1, 100), (100, 1));
    }

    #[test]
    fn jednofarebny_ostane_jednofarebny() {
        let o =
            Obraz::novy(37, 23, Model::Rgb, true, Vzorky::U8([200u8, 100, 30, 255].repeat(37 * 23))).unwrap();
        let z = zmensi(&o, 11, 7).unwrap();
        let Vzorky::U8(v) = &z.vzorky else { panic!() };
        assert!(v.chunks_exact(4).all(|p| p == [200, 100, 30, 255]), "{:?}", &v[..8]);
        let z = zmensi(&o, 80, 50).unwrap();
        let Vzorky::U8(v) = &z.vzorky else { panic!() };
        assert!(v.chunks_exact(4).all(|p| p == [200, 100, 30, 255]));
    }
    /// **H240:** výrez, výplň na 16 : 9 (3 : 2 – orez hore a dole; širší – orez po bokoch; presný rozmer bez
    /// prevzorkovania) a vmestenie bez orezu.
    #[test]
    fn h240_orez_vypln_vmesti() {
        let w = 30;
        let h = 20;
        let d: Vec<u8> = (0..w * h).flat_map(|i| [(i % w) as u8, (i / w) as u8, 7]).collect();
        let o = Obraz::novy(w, h, Model::Rgb, false, Vzorky::U8(d)).unwrap();
        let v = orez(&o, 2, 3, 4, 5).unwrap();
        assert_eq!((v.sirka, v.vyska), (4, 5));
        let Vzorky::U8(x) = &v.vzorky else { panic!() };
        assert_eq!(&x[..3], &[2, 3, 7]);
        assert!(orez(&o, 28, 0, 4, 1).is_err());
        // 30 × 20 (3 : 2) → 16 : 9: výrez 30 × 17 v strede (riadky 1–17), potom presne 16 × 9
        let f = vypln(&o, 16, 9).unwrap();
        assert_eq!((f.sirka, f.vyska), (16, 9));
        // výrez s rozmerom cieľa – len výrez (stred, žiadne prevzorkovanie)
        let f = vypln(&o, 30, 17).unwrap();
        let Vzorky::U8(x) = &f.vzorky else { panic!() };
        assert_eq!((f.sirka, f.vyska, x[1]), (30, 17, 1), "prvý riadok výrezu je riadok 1");
        // širší ako cieľ – orez po bokoch
        let f = vypln(&o, 10, 10).unwrap();
        assert_eq!((f.sirka, f.vyska), (10, 10));
        let c = vmesti(&o, 16, 9).unwrap();
        assert_eq!((c.sirka, c.vyska), (13, 9), "celé dielo, pomer strán zachovaný");
        assert_eq!(vmesti(&o, 100, 100).unwrap(), o, "nezväčšuje sa");
    }
    /// **H240:** JPEG 3 : 2 → JPEG 1920 × 1080 na celú plochu (orez stredu); celé dielo 3 : 2 → 1620 × 1080.
    #[test]
    fn h240_jpeg_na_obrazovku() {
        let (w, h) = (2400, 1600);
        let d: Vec<u8> = (0..w * h).flat_map(|i| [(i % w / 10) as u8, (i / w / 7) as u8, 90]).collect();
        let o = Obraz::novy(w, h, Model::Rgb, false, Vzorky::U8(d)).unwrap();
        let j = crate::jpeg::zapis(&o, &Default::default()).unwrap();
        let v = jpeg_na_obrazovku(&j, 1920, 1080, true).unwrap();
        let p = crate::citaj_popis(&v, &Default::default()).unwrap();
        assert_eq!((p.sirka, p.vyska), (1920, 1080));
        let c = jpeg_na_obrazovku(&j, 1920, 1080, false).unwrap();
        let p = crate::citaj_popis(&c, &Default::default()).unwrap();
        assert_eq!((p.sirka, p.vyska), (1620, 1080));
        assert!(jpeg_na_obrazovku(b"<html>", 1920, 1080, true).is_err());
    }
}
