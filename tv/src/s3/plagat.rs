//! Plagáty a obrázky položiek servera S3: dekódovanie bajtov (JPEG originál, PNG, WebP stratový aj bezstratový –
//! zmenšené obrázky servera),
//! zmenšenie Lanczosom v lineárnom svetle (`formaty::zmensenie`) a rozmazanie pri rodičovskom zámku.
//!
//! Sťahovanie robí hostiteľ (`lyra_s3::Klient::adresa_obrazka` + `otvor`); tu je len čistá funkcia nad bajtmi.
//! Výsledok je 0xRRGGBB po riadkoch – priamo pre `prvky_tv::Obrazok` a kreslič.

use orchidea_formaty::nahlad::nahlad_z_dat;
use orchidea_formaty::obraz::{Limity, Model, Obraz, Vzorky};
use orchidea_formaty::zmensenie::zmensi;

/// Obrázok pripravený na kreslenie (0xRRGGBB po riadkoch).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plagat {
    pub body: Vec<u32>,
    pub w: usize,
    pub h: usize,
}

impl Plagat {
    /// Pohľad na obrázok pre kreslič.
    pub fn obrazok(&self) -> orchidea_vzhlad::prvky_tv::Obrazok<'_> {
        orchidea_vzhlad::prvky_tv::Obrazok { body: &self.body, w: self.w, h: self.h }
    }
}

/// Limity dekódovania na krabičke (RPi 3 B+ má 1 GB): plagát zo servera má najviac desiatky megapixelov.
fn limity() -> Limity {
    Limity { pixelov: 50_000_000, bajtov: 256 << 20, metadat: 8 << 20 }
}

/// Dekóduje obrázok z bajtov a zmenší ho na šírku najviac `sirka` bodov (pomer strán ostane; nikdy sa
/// nezväčšuje). `None`, ak formát nepoznáme (napr. animovaný WebP) alebo je súbor poškodený.
pub fn plagat_z_bajtov(data: &[u8], sirka: usize) -> Option<Plagat> {
    let sirka = sirka.max(1);
    // náhľad do štvorca dosť veľkého pre plagát 2 : 3 aj pozadie 16 : 9 (JPEG sa zmenší už v DCT)
    let o = nahlad_z_dat(data, sirka * 2, &limity()).ok()?;
    let o = if o.sirka > sirka {
        let h = ((o.vyska as f64 * sirka as f64 / o.sirka as f64).round() as usize).max(1);
        zmensi(&o, sirka, h).ok()?
    } else {
        o
    };
    na_body(&o)
}

/// 8-bitové sRGB (sivá, RGB, s alfou alebo bez) → 0xRRGGBB; alfa sa zloží na čiernu.
fn na_body(o: &Obraz) -> Option<Plagat> {
    let Vzorky::U8(v) = &o.vzorky else { return None };
    let k = o.kanaly();
    let farebnych = if o.alfa { k - 1 } else { k };
    let body = v
        .chunks_exact(k)
        .map(|p| {
            let a = if o.alfa { p[k - 1] as u32 } else { 255 };
            let (r, g, b) = match (o.model, farebnych) {
                (Model::Siva, _) | (_, 1) => (p[0], p[0], p[0]),
                _ => (p[0], p[1], p[2]),
            };
            let s = |c: u8| (c as u32 * a + 127) / 255;
            (s(r) << 16) | (s(g) << 8) | s(b)
        })
        .collect();
    Some(Plagat { body, w: o.sirka, h: o.vyska })
}

/// Silné rozmazanie (rodičovský zámok – plagát nemá byť rozpoznateľný): trikrát rámčekový filter s polomerom
/// 1/10 šírky po riadkoch a stĺpcoch (blízko Gaussovmu filtru).
pub fn rozmaz(p: &Plagat) -> Plagat {
    let r = (p.w.max(p.h) / 10).max(2);
    let mut kanaly: [Vec<f32>; 3] =
        [0, 8, 16].map(|posun| p.body.iter().map(|b| ((b >> posun) & 0xFF) as f32).collect::<Vec<f32>>());
    for k in kanaly.iter_mut() {
        for _ in 0..3 {
            *k = ramcek(k, p.w, p.h, r, true);
            *k = ramcek(k, p.w, p.h, r, false);
        }
    }
    let body = (0..p.body.len())
        .map(|i| {
            let c = |k: &Vec<f32>| k[i].round().clamp(0.0, 255.0) as u32;
            (c(&kanaly[2]) << 16) | (c(&kanaly[1]) << 8) | c(&kanaly[0])
        })
        .collect();
    Plagat { body, w: p.w, h: p.h }
}

/// Rámčekový filter s polomerom `r` po riadkoch (`vodorovne`) alebo stĺpcoch; okraje sa opakujú.
fn ramcek(v: &[f32], w: usize, h: usize, r: usize, vodorovne: bool) -> Vec<f32> {
    let mut out = vec![0.0; v.len()];
    let (dlzka, pocet) = if vodorovne { (w, h) } else { (h, w) };
    let index = |rad: usize, i: usize| if vodorovne { rad * w + i } else { i * w + rad };
    let n = (2 * r + 1) as f32;
    for rad in 0..pocet {
        let bod = |i: isize| v[index(rad, i.clamp(0, dlzka as isize - 1) as usize)];
        let mut sucet: f32 = (-(r as isize)..=r as isize).map(bod).sum();
        for i in 0..dlzka {
            out[index(rad, i)] = sucet / n;
            sucet += bod(i as isize + r as isize + 1) - bod(i as isize - r as isize);
        }
    }
    out
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_formaty::png;

    /// Skúšobný obrázok PNG (vlastný – prechod a pruhy).
    fn png_obrazok(w: usize, h: usize) -> Vec<u8> {
        let v: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                [
                    ((i % w) * 255 / w) as u8,
                    ((i / w) * 255 / h) as u8,
                    if (i % w / 8).is_multiple_of(2) { 40 } else { 220 },
                ]
            })
            .collect();
        let o = Obraz::novy(w, h, Model::Rgb, false, Vzorky::U8(v)).unwrap();
        png::zapis(&o, &png::NastaveniePng::default()).unwrap()
    }

    #[test]
    fn zmensi_plagat_a_zachova_pomer() {
        let p = plagat_z_bajtov(&png_obrazok(400, 600), 200).unwrap();
        assert_eq!((p.w, p.h), (200, 300));
        assert_eq!(p.body.len(), 200 * 300);
        // malý obrázok sa nezväčšuje
        let q = plagat_z_bajtov(&png_obrazok(120, 180), 200).unwrap();
        assert_eq!((q.w, q.h), (120, 180));
        // pozadie 16 : 9
        let z = plagat_z_bajtov(&png_obrazok(640, 360), 320).unwrap();
        assert_eq!((z.w, z.h), (320, 180));
        assert!(plagat_z_bajtov(b"RIFF....WEBPVP8 ", 200).is_none());
        // bezstratový WebP (libwebp) – 160 × 120 → 80 × 60
        let w = plagat_z_bajtov(include_bytes!("../../../formaty/tests/data/bezstratovy_velky.webp"), 80)
            .unwrap();
        assert_eq!((w.w, w.h), (80, 60));
        // stratový WebP s priehľadnosťou (zmenšený obrázok servera) – 61 × 37 → 30 × 18
        let s = plagat_z_bajtov(include_bytes!("../../../formaty/tests/data/stratovy_alfa_prechod.webp"), 30)
            .unwrap();
        assert_eq!((s.w, s.h), (30, 18));
        assert!(plagat_z_bajtov(&[0xFF, 0xD8, 0xFF], 200).is_none());
    }

    #[test]
    fn rozmazanie_skryje_podrobnosti() {
        let p = plagat_z_bajtov(&png_obrazok(160, 240), 160).unwrap();
        let r = rozmaz(&p);
        assert_eq!((r.w, r.h), (p.w, p.h));
        // pruhy po 8 bodov (modrá 40 / 220) po rozmazaní takmer zmiznú
        let modra = |q: &Plagat, x: usize| (q.body[120 * q.w + x] & 0xFF) as i32;
        let rozdiel = |q: &Plagat| (0..q.w - 8).map(|x| (modra(q, x) - modra(q, x + 8)).abs()).max().unwrap();
        assert!(rozdiel(&p) > 120, "{}", rozdiel(&p));
        assert!(rozdiel(&r) < 20, "{}", rozdiel(&r));
    }
}
