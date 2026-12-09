//! Náhľad obrázka z bajtov súboru: JPEG sa dekóduje rovno zmenšený (1/2–1/8 v oblasti DCT), ostatné formáty celé
//! a zmenšia sa Lanczosom ([`crate::zmensenie`]); výsledok je vždy 8-bitové sRGB (s alfou, ak ju obrázok má),
//! natočené podľa Exif; profil ICC sa prevedie do sRGB balíkom `farba`, lineárne a plávajúce obrazy sa zakódujú
//! krivkou sRGB (orezanie na 0–1). Spoločné pre prehliadač fotografií (Pohľad) a obrazovky TV (plagáty).

use crate::obraz::{Limity, Model, Obraz, Vzorky};
use crate::{Format, jpeg, zmensenie};
use orchidea_farba::{Prenos, Prevod, Priestor, Zamer};
use orchidea_jadro::{Vysledok, paralel};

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
    /// Cieľ po pásoch 64 riadkov vo vláknach, v páse po dlaždiciach 64 stĺpcov – pri prehodení osí sa zdroj číta
    /// po krátkych úsekoch riadkov, ktoré ostanú v rýchlej pamäti (pri natočení 6 bez dlaždíc každý bod iný riadok).
    fn premiestni<T: Copy + Default + Send + Sync, const K: usize>(
        d: &[T],
        nw: usize,
        nh: usize,
        k: usize,
        w: usize,
        z: &(impl Fn(usize, usize) -> (usize, usize) + Sync),
    ) -> Vec<T> {
        const PAS: usize = 64;
        let mut v = vec![T::default(); nw * nh * k];
        paralel::pre_kusy(&mut v, nw * k * PAS, |kus, data| {
            let riadkov = data.len() / (nw * k).max(1);
            for x0 in (0..nw).step_by(PAS) {
                for dy in 0..riadkov {
                    let y = kus * PAS + dy;
                    let ciel = &mut data[(dy * nw + x0) * k..(dy * nw + (x0 + PAS).min(nw)) * k];
                    for (i, bod) in ciel.chunks_exact_mut(k).enumerate() {
                        let (sx, sy) = z(x0 + i, y);
                        let zdroj = (sy * w + sx) * k;
                        if K > 0 {
                            // známy počet kanálov – kópia bez volania memcpy
                            let b: &mut [T; K] = bod.try_into().expect("bod má K kanálov");
                            *b = d[zdroj..zdroj + K].try_into().expect("bod má K kanálov");
                        } else {
                            bod.copy_from_slice(&d[zdroj..zdroj + k]);
                        }
                    }
                }
            }
        });
        v
    }
    fn podla_kanalov<T: Copy + Default + Send + Sync>(
        d: &[T],
        nw: usize,
        nh: usize,
        k: usize,
        w: usize,
        z: &(impl Fn(usize, usize) -> (usize, usize) + Sync),
    ) -> Vec<T> {
        match k {
            1 => premiestni::<T, 1>(d, nw, nh, k, w, z),
            3 => premiestni::<T, 3>(d, nw, nh, k, w, z),
            4 => premiestni::<T, 4>(d, nw, nh, k, w, z),
            _ => premiestni::<T, 0>(d, nw, nh, k, w, z),
        }
    }
    let vzorky = match &o.vzorky {
        Vzorky::U8(d) => Vzorky::U8(podla_kanalov(d, nw, nh, k, w, &zdroj)),
        Vzorky::U16(d) => Vzorky::U16(podla_kanalov(d, nw, nh, k, w, &zdroj)),
        Vzorky::F32(d) => Vzorky::F32(podla_kanalov(d, nw, nh, k, w, &zdroj)),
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
    // obraz je vlastný – 8-bitové sRGB sa len presunie (bez kópie celej plochy)
    let mut v: Vec<u8> = match o.vzorky {
        Vzorky::U8(d) if !linearne => d,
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

/// Ako [`natoc`], ale vlastný obraz bez natočenia sa vráti bez kópie.
fn natoc_vlastny(o: Obraz) -> Vysledok<Obraz> {
    if (2..=8).contains(&o.metadata.natocenie) { natoc(&o) } else { Ok(o) }
}

/// Obraz na zobrazenie: 8-bitové sRGB (s alfou, ak ju má), natočené podľa Exif.
pub fn na_zobrazenie(o: Obraz) -> Vysledok<Obraz> {
    natoc_vlastny(na_srgb8(o)?)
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
    natoc_vlastny(na_srgb8(o)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Natočenie po pásoch a dlaždiciach vo vláknach = pôvodné natočenie bod po bode (všetky polohy Exif,
    /// 1–5 kanálov, rozmery nie násobky dlaždice).
    #[test]
    fn natocenie_po_dlazdiciach_ako_po_bodoch() {
        for (w, h) in [(1, 1), (3, 2), (67, 130), (129, 65)] {
            for k in 1..=5usize {
                let (model, alfa) = match k {
                    1 => (Model::Siva, false),
                    2 => (Model::Siva, true),
                    3 => (Model::Rgb, false),
                    4 => (Model::Rgb, true),
                    _ => (Model::Cmyk, true),
                };
                let d: Vec<u16> =
                    (0..w * h * k).map(|i| (i as u64 * 2_654_435_761 % 65_521) as u16).collect();
                let mut o = Obraz::novy(w, h, model, alfa, Vzorky::U16(d.clone())).unwrap();
                for n in 1..=8u8 {
                    o.metadata.natocenie = n;
                    let r = natoc(&o).unwrap();
                    let prehod = n >= 5;
                    let (nw, nh) = if prehod { (h, w) } else { (w, h) };
                    assert_eq!((r.sirka, r.vyska, r.metadata.natocenie), (nw, nh, 1));
                    let Vzorky::U16(v) = &r.vzorky else { panic!("16 bitov") };
                    for y in 0..nh {
                        for x in 0..nw {
                            let (sx, sy) = match n {
                                1 => (x, y),
                                2 => (w - 1 - x, y),
                                3 => (w - 1 - x, h - 1 - y),
                                4 => (x, h - 1 - y),
                                5 => (y, x),
                                6 => (y, h - 1 - x),
                                7 => (w - 1 - y, h - 1 - x),
                                _ => (w - 1 - y, x),
                            };
                            let (c, z) = ((y * nw + x) * k, (sy * w + sx) * k);
                            assert_eq!(v[c..c + k], d[z..z + k], "{w}×{h} k {k} natočenie {n} bod {x},{y}");
                        }
                    }
                }
            }
        }
    }
}
