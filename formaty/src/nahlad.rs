//! Náhľad obrázka z bajtov súboru: JPEG sa dekóduje rovno zmenšený (1/2–1/8 v oblasti DCT), ostatné formáty celé
//! a zmenšia sa Lanczosom ([`crate::zmensenie`]); výsledok je vždy 8-bitové sRGB (s alfou, ak ju obrázok má),
//! natočené podľa Exif; profil ICC sa prevedie do sRGB balíkom `farba`, lineárne a plávajúce obrazy sa zakódujú
//! krivkou sRGB (orezanie na 0–1). Spoločné pre prehliadač fotografií (Pohľad) a obrazovky TV (plagáty).

use crate::obraz::{Limity, Model, Obraz, Vzorky};
use crate::{Format, jpeg, zmensenie};
use orchidea_farba::{Prenos, Prevod, Priestor, Zamer};
use orchidea_jadro::Vysledok;

/// Otočí obraz podľa natočenia Exif (1–8) do správnej polohy.
pub fn natoc(o: &Obraz) -> Vysledok<Obraz> {
    let n = o.metadata.natocenie;
    if !(2..=8).contains(&n) {
        return Ok(o.clone());
    }
    let (w, h, k) = (o.sirka, o.vyska, o.kanaly());
    let prehod = n >= 5;
    let (nw, nh) = if prehod { (h, w) } else { (w, h) };
    // zdrojový bod pre cieľový (x, y)
    let zdroj = |x: usize, y: usize| -> (usize, usize) {
        match n {
            2 => (w - 1 - x, y),
            3 => (w - 1 - x, h - 1 - y),
            4 => (x, h - 1 - y),
            5 => (y, x),
            6 => (y, h - 1 - x),
            7 => (w - 1 - y, h - 1 - x),
            _ => (w - 1 - y, x),
        }
    };
    fn premiestni<T: Copy + Default>(
        d: &[T],
        nw: usize,
        nh: usize,
        k: usize,
        w: usize,
        z: impl Fn(usize, usize) -> (usize, usize),
    ) -> Vec<T> {
        let mut v = vec![T::default(); nw * nh * k];
        for y in 0..nh {
            for x in 0..nw {
                let (sx, sy) = z(x, y);
                v[(y * nw + x) * k..(y * nw + x + 1) * k]
                    .copy_from_slice(&d[(sy * w + sx) * k..(sy * w + sx + 1) * k]);
            }
        }
        v
    }
    let vzorky = match &o.vzorky {
        Vzorky::U8(d) => Vzorky::U8(premiestni(d, nw, nh, k, w, zdroj)),
        Vzorky::U16(d) => Vzorky::U16(premiestni(d, nw, nh, k, w, zdroj)),
        Vzorky::F32(d) => Vzorky::F32(premiestni(d, nw, nh, k, w, zdroj)),
    };
    let mut r = Obraz::novy(nw, nh, o.model, o.alfa, vzorky)?;
    r.mena_kanalov = o.mena_kanalov.clone();
    r.bitov = o.bitov;
    r.farba = o.farba.clone();
    r.metadata = o.metadata.clone();
    r.metadata.natocenie = 1;
    Ok(r)
}

/// Prevedie obraz na 8-bitové sRGB (sivá ostane sivou, alfa ostane).
fn na_srgb8(o: Obraz) -> Vysledok<Obraz> {
    let k = o.kanaly();
    let farebnych = if o.alfa { k - 1 } else { k };
    // farebný priestor súboru (ICC, cICP, gAMA/cHRM …) → sRGB balíkom farba
    let srgb = Priestor::srgb();
    let uz_srgb = |p: &Priestor| match p {
        Priestor::Rgb { primarne, prenos } => {
            *primarne == orchidea_farba::primarne::SRGB && *prenos == Prenos::Srgb
        }
        Priestor::Sivy { prenos } => *prenos == Prenos::Srgb,
        _ => false,
    };
    if let Some(z) = crate::priestor::priestor(&o)
        && !uz_srgb(&z)
        && z.kanalov() == farebnych
        && let Ok(p) = Prevod::novy(&z, &srgb, Zamer::Percepcny)
    {
        let kc = 3 + o.alfa as usize;
        let v: Option<Vec<u8>> = match &o.vzorky {
            Vzorky::U8(d) => p.preved_u8(d, k, kc).ok(),
            Vzorky::U16(d) => p
                .preved_u16(d, k, kc)
                .ok()
                .map(|v| v.iter().map(|&x| ((x as u32 + 128) / 257) as u8).collect()),
            Vzorky::F32(d) => p
                .preved_f32(d, k, kc)
                .ok()
                .map(|v| v.iter().map(|&x| (x.clamp(0.0, 1.0) * 255.0).round() as u8).collect()),
        };
        if let Some(v) = v {
            let mut n = Obraz::novy(o.sirka, o.vyska, Model::Rgb, o.alfa, Vzorky::U8(v))?;
            n.metadata = o.metadata;
            return Ok(n);
        }
    }
    let linearne = matches!(o.vzorky, Vzorky::F32(_)) || o.farba.linearne;
    let srgb = Prenos::Srgb;
    let kod = |x: f32| -> u8 {
        let l = x.clamp(0.0, 1.0) as f64;
        ((if linearne { srgb.z_linearneho(l) } else { l }) * 255.0).round() as u8
    };
    let mut v: Vec<u8> = match &o.vzorky {
        Vzorky::U8(d) if !linearne => d.clone(),
        Vzorky::U8(d) => d.iter().map(|&x| kod(x as f32 / 255.0)).collect(),
        Vzorky::U16(d) if !linearne => d.iter().map(|&x| ((x as u32 + 128) / 257) as u8).collect(),
        Vzorky::U16(d) => d.iter().map(|&x| kod(x as f32 / 65535.0)).collect(),
        Vzorky::F32(d) => {
            d.iter()
                .enumerate()
                .map(|(i, &x)| {
                    if o.alfa && i % k == k - 1 { (x.clamp(0.0, 1.0) * 255.0).round() as u8 } else { kod(x) }
                })
                .collect()
        }
    };
    let model = match o.model {
        Model::Cmyk if farebnych == 4 => {
            // CMYK bez profilu: jednoduchý prevod (len pre náhľad)
            let mut r = Vec::with_capacity(o.sirka * o.vyska * (3 + o.alfa as usize));
            for p in v.chunks_exact(k) {
                let kk = 255 - p[3] as u32;
                r.extend((0..3).map(|c| ((255 - p[c] as u32) * kk / 255) as u8));
                if o.alfa {
                    r.push(p[4]);
                }
            }
            v = r;
            Model::Rgb
        }
        Model::Iny | Model::Cmyk => {
            // iné kanály: prvý (alebo prvé tri) ako jas
            let n = if farebnych >= 3 { 3 } else { 1 };
            v = v.chunks_exact(k).flat_map(|p| p[..n].to_vec()).collect();
            let mut r = Obraz::novy(
                o.sirka,
                o.vyska,
                if n == 3 { Model::Rgb } else { Model::Siva },
                false,
                Vzorky::U8(v),
            )?;
            r.metadata = o.metadata;
            return Ok(r);
        }
        m => m,
    };
    let mut r = Obraz::novy(o.sirka, o.vyska, model, o.alfa, Vzorky::U8(v))?;
    r.metadata = o.metadata;
    Ok(r)
}

/// Obraz na zobrazenie: 8-bitové sRGB (s alfou, ak ju má), natočené podľa Exif.
pub fn na_zobrazenie(o: Obraz) -> Vysledok<Obraz> {
    natoc(&na_srgb8(o)?)
}

/// Náhľad z bajtov súboru.
pub fn nahlad_z_dat(data: &[u8], strana: usize, limity: &Limity) -> Vysledok<Obraz> {
    let (o, (w, h)) = match crate::rozpoznaj(data) {
        Some(Format::Jpeg) => {
            let hl = jpeg::citaj_hlavicku(data)?;
            let (cw, ch) = zmensenie::rozmer_do(hl.sirka, hl.vyska, strana);
            // aspoň dvojnásobok cieľa: zmenšenie v DCT priemeruje v kódovaných hodnotách, Lanczos potom v lineárnom svetle
            let mierka = [8, 4, 2, 1]
                .into_iter()
                .find(|&m| hl.sirka / m >= 2 * cw && hl.vyska / m >= 2 * ch)
                .unwrap_or(1);
            (jpeg::citaj_zmensene(data, limity, mierka)?, (hl.sirka, hl.vyska))
        }
        _ => {
            let o = crate::citaj(data, limity)?;
            let r = (o.sirka, o.vyska);
            (o, r)
        }
    };
    let (cw, ch) = zmensenie::rozmer_do(w, h, strana);
    let o = if (cw, ch) != (o.sirka, o.vyska) { zmensenie::zmensi(&o, cw, ch)? } else { o };
    natoc(&na_srgb8(o)?)
}
