//! Vnútrosnímková predikcia (8.3): bloky jasu 4 × 4 (8.3.1.2, 9 režimov), 8 × 8 s filtrovaním susedov
//! (8.3.2, 9 režimov), 16 × 16 (8.3.3) a farba 4:2:0 (8.3.4). Susedné vzorky sú už pripravené: `hore[0..8]` = p[x, −1] (x 4…7 nahradené p[3, −1], ak chýbajú),
//! `vlavo[0..n]` = p[−1, y], `roh` = p[−1, −1]; `None` = sused nie je dostupný.

/// Susedia bloku pre predikciu.
#[derive(Debug, Clone, Copy)]
pub struct Susedia<'a> {
    pub hore: Option<&'a [i32]>,
    pub vlavo: Option<&'a [i32]>,
    pub roh: Option<i32>,
}

/// Predikcia bloku jasu 4 × 4 v režime `rezim` (Intra4x4PredMode) – výsledok v rastri 4 × 4.
pub fn predikcia_4x4(rezim: u8, s: Susedia, hlbka: u32) -> Option<[i32; 16]> {
    let mut p = [0i32; 16];
    let hore = |x: usize| s.hore.map(|h| h[x]);
    let vlavo = |y: usize| s.vlavo.map(|v| v[y]);
    // p[x, −1] pre x ≥ −1 a p[−1, y] pre y ≥ −1 (−1 = roh)
    let t = |x: i32| -> i32 { if x < 0 { s.roh.unwrap_or(0) } else { hore(x as usize).unwrap_or(0) } };
    let l = |y: i32| -> i32 { if y < 0 { s.roh.unwrap_or(0) } else { vlavo(y as usize).unwrap_or(0) } };
    for y in 0..4i32 {
        for x in 0..4i32 {
            p[(y * 4 + x) as usize] = match rezim {
                0 => t(x),
                1 => l(y),
                2 => continue,
                3 => {
                    if x == 3 && y == 3 {
                        (t(6) + 3 * t(7) + 2) >> 2
                    } else {
                        (t(x + y) + 2 * t(x + y + 1) + t(x + y + 2) + 2) >> 2
                    }
                }
                4 => {
                    if x > y {
                        (t(x - y - 2) + 2 * t(x - y - 1) + t(x - y) + 2) >> 2
                    } else if x < y {
                        (l(y - x - 2) + 2 * l(y - x - 1) + l(y - x) + 2) >> 2
                    } else {
                        (t(0) + 2 * t(-1) + l(0) + 2) >> 2
                    }
                }
                5 => {
                    let z = 2 * x - y;
                    let x2 = x - (y >> 1);
                    match z {
                        0 | 2 | 4 | 6 => (t(x2 - 1) + t(x2) + 1) >> 1,
                        1 | 3 | 5 => (t(x2 - 2) + 2 * t(x2 - 1) + t(x2) + 2) >> 2,
                        -1 => (l(0) + 2 * t(-1) + t(0) + 2) >> 2,
                        _ => (l(y - 1) + 2 * l(y - 2) + l(y - 3) + 2) >> 2,
                    }
                }
                6 => {
                    let z = 2 * y - x;
                    let y2 = y - (x >> 1);
                    match z {
                        0 | 2 | 4 | 6 => (l(y2 - 1) + l(y2) + 1) >> 1,
                        1 | 3 | 5 => (l(y2 - 2) + 2 * l(y2 - 1) + l(y2) + 2) >> 2,
                        -1 => (l(0) + 2 * t(-1) + t(0) + 2) >> 2,
                        _ => (t(x - 1) + 2 * t(x - 2) + t(x - 3) + 2) >> 2,
                    }
                }
                7 => {
                    let x2 = x + (y >> 1);
                    if y % 2 == 0 {
                        (t(x2) + t(x2 + 1) + 1) >> 1
                    } else {
                        (t(x2) + 2 * t(x2 + 1) + t(x2 + 2) + 2) >> 2
                    }
                }
                8 => {
                    let z = x + 2 * y;
                    let y2 = y + (x >> 1);
                    match z {
                        0 | 2 | 4 => (l(y2) + l(y2 + 1) + 1) >> 1,
                        1 | 3 => (l(y2) + 2 * l(y2 + 1) + l(y2 + 2) + 2) >> 2,
                        5 => (l(2) + 3 * l(3) + 2) >> 2,
                        _ => l(3),
                    }
                }
                _ => return None,
            };
        }
    }
    // dostupnosť podľa režimu (8.3.1.2.1 …): chýbajúci sused = poškodený tok
    let potrebuje = |hore: bool, vlavo: bool, roh: bool| {
        (!hore || s.hore.is_some()) && (!vlavo || s.vlavo.is_some()) && (!roh || s.roh.is_some())
    };
    let ok = match rezim {
        0 | 3 | 7 => potrebuje(true, false, false),
        1 | 8 => potrebuje(false, true, false),
        4..=6 => potrebuje(true, true, true),
        _ => true,
    };
    if !ok {
        return None;
    }
    if rezim == 2 {
        let dc = match (s.hore, s.vlavo) {
            (Some(h), Some(v)) => (h[..4].iter().sum::<i32>() + v[..4].iter().sum::<i32>() + 4) >> 3,
            (None, Some(v)) => (v[..4].iter().sum::<i32>() + 2) >> 2,
            (Some(h), None) => (h[..4].iter().sum::<i32>() + 2) >> 2,
            (None, None) => 1 << (hlbka - 1),
        };
        p = [dc; 16];
    }
    Some(p)
}

/// Predikcia bloku jasu 8 × 8 v režime `rezim` (Intra8x8PredMode) – `hore[0..16]` (x 8…15 už nahradené
/// p[7, −1], ak chýbajú), `vlavo[0..8]`, roh; susedia sa najprv filtrujú (8.3.2.2.1). Výsledok v rastri 8 × 8.
pub fn predikcia_8x8(rezim: u8, s: Susedia, hlbka: u32) -> Option<[i32; 64]> {
    // filtrovanie referenčných vzoriek
    let roh = s.roh;
    let hore: Option<[i32; 16]> = s.hore.map(|h| {
        let mut f = [0i32; 16];
        f[0] = match roh {
            Some(r) => (r + 2 * h[0] + h[1] + 2) >> 2,
            None => (3 * h[0] + h[1] + 2) >> 2,
        };
        for x in 1..15 {
            f[x] = (h[x - 1] + 2 * h[x] + h[x + 1] + 2) >> 2;
        }
        f[15] = (h[14] + 3 * h[15] + 2) >> 2;
        f
    });
    let vlavo: Option<[i32; 8]> = s.vlavo.map(|v| {
        let mut f = [0i32; 8];
        f[0] = match roh {
            Some(r) => (r + 2 * v[0] + v[1] + 2) >> 2,
            None => (3 * v[0] + v[1] + 2) >> 2,
        };
        for y in 1..7 {
            f[y] = (v[y - 1] + 2 * v[y] + v[y + 1] + 2) >> 2;
        }
        f[7] = (v[6] + 3 * v[7] + 2) >> 2;
        f
    });
    let roh = roh.map(|r| match (s.hore, s.vlavo) {
        (Some(h), Some(v)) => (h[0] + 2 * r + v[0] + 2) >> 2,
        (Some(h), None) => (3 * r + h[0] + 2) >> 2,
        (None, Some(v)) => (3 * r + v[0] + 2) >> 2,
        (None, None) => r,
    });
    let potrebuje = |h: bool, l: bool, r: bool| {
        (!h || hore.is_some()) && (!l || vlavo.is_some()) && (!r || roh.is_some())
    };
    let ok = match rezim {
        0 | 3 | 7 => potrebuje(true, false, false),
        1 | 8 => potrebuje(false, true, false),
        4..=6 => potrebuje(true, true, true),
        2 => true,
        _ => return None,
    };
    if !ok {
        return None;
    }
    let t = |x: i32| -> i32 { if x < 0 { roh.unwrap_or(0) } else { hore.map_or(0, |h| h[x as usize]) } };
    let l = |y: i32| -> i32 { if y < 0 { roh.unwrap_or(0) } else { vlavo.map_or(0, |v| v[y as usize]) } };
    let mut p = [0i32; 64];
    if rezim == 2 {
        let dc = match (hore, vlavo) {
            (Some(h), Some(v)) => (h[..8].iter().sum::<i32>() + v.iter().sum::<i32>() + 8) >> 4,
            (None, Some(v)) => (v.iter().sum::<i32>() + 4) >> 3,
            (Some(h), None) => (h[..8].iter().sum::<i32>() + 4) >> 3,
            (None, None) => 1 << (hlbka - 1),
        };
        return Some([dc; 64]);
    }
    for y in 0..8i32 {
        for x in 0..8i32 {
            p[(y * 8 + x) as usize] = match rezim {
                0 => t(x),
                1 => l(y),
                3 => {
                    if x == 7 && y == 7 {
                        (t(14) + 3 * t(15) + 2) >> 2
                    } else {
                        (t(x + y) + 2 * t(x + y + 1) + t(x + y + 2) + 2) >> 2
                    }
                }
                4 => {
                    if x > y {
                        (t(x - y - 2) + 2 * t(x - y - 1) + t(x - y) + 2) >> 2
                    } else if x < y {
                        (l(y - x - 2) + 2 * l(y - x - 1) + l(y - x) + 2) >> 2
                    } else {
                        (t(0) + 2 * t(-1) + l(0) + 2) >> 2
                    }
                }
                5 => {
                    let z = 2 * x - y;
                    let x2 = x - (y >> 1);
                    if z >= 0 && z % 2 == 0 {
                        (t(x2 - 1) + t(x2) + 1) >> 1
                    } else if z > 0 {
                        (t(x2 - 2) + 2 * t(x2 - 1) + t(x2) + 2) >> 2
                    } else if z == -1 {
                        (l(0) + 2 * t(-1) + t(0) + 2) >> 2
                    } else {
                        (l(y - 2 * x - 1) + 2 * l(y - 2 * x - 2) + l(y - 2 * x - 3) + 2) >> 2
                    }
                }
                6 => {
                    let z = 2 * y - x;
                    let y2 = y - (x >> 1);
                    if z >= 0 && z % 2 == 0 {
                        (l(y2 - 1) + l(y2) + 1) >> 1
                    } else if z > 0 {
                        (l(y2 - 2) + 2 * l(y2 - 1) + l(y2) + 2) >> 2
                    } else if z == -1 {
                        (l(0) + 2 * t(-1) + t(0) + 2) >> 2
                    } else {
                        (t(x - 2 * y - 1) + 2 * t(x - 2 * y - 2) + t(x - 2 * y - 3) + 2) >> 2
                    }
                }
                7 => {
                    let x2 = x + (y >> 1);
                    if y % 2 == 0 {
                        (t(x2) + t(x2 + 1) + 1) >> 1
                    } else {
                        (t(x2) + 2 * t(x2 + 1) + t(x2 + 2) + 2) >> 2
                    }
                }
                _ => {
                    let z = x + 2 * y;
                    let y2 = y + (x >> 1);
                    if z < 13 && z % 2 == 0 {
                        (l(y2) + l(y2 + 1) + 1) >> 1
                    } else if z < 13 {
                        (l(y2) + 2 * l(y2 + 1) + l(y2 + 2) + 2) >> 2
                    } else if z == 13 {
                        (l(6) + 3 * l(7) + 2) >> 2
                    } else {
                        l(7)
                    }
                }
            };
        }
    }
    Some(p)
}

/// Predikcia jasu 16 × 16 (Intra16x16PredMode 0–3) do `cie[256]`; `None` = chýba potrebný sused.
pub fn predikcia_16x16(rezim: u8, s: Susedia, hlbka: u32, cie: &mut [i32; 256]) -> Option<()> {
    let max = (1 << hlbka) - 1;
    match rezim {
        0 => {
            let h = s.hore?;
            for y in 0..16 {
                cie[y * 16..y * 16 + 16].copy_from_slice(&h[..16]);
            }
        }
        1 => {
            let v = s.vlavo?;
            for y in 0..16 {
                cie[y * 16..y * 16 + 16].fill(v[y]);
            }
        }
        2 => {
            let dc = match (s.hore, s.vlavo) {
                (Some(h), Some(v)) => (h[..16].iter().sum::<i32>() + v[..16].iter().sum::<i32>() + 16) >> 5,
                (None, Some(v)) => (v[..16].iter().sum::<i32>() + 8) >> 4,
                (Some(h), None) => (h[..16].iter().sum::<i32>() + 8) >> 4,
                (None, None) => 1 << (hlbka - 1),
            };
            cie.fill(dc);
        }
        3 => {
            let (h, v, roh) = (s.hore?, s.vlavo?, s.roh?);
            let t = |x: i32| if x < 0 { roh } else { h[x as usize] };
            let l = |y: i32| if y < 0 { roh } else { v[y as usize] };
            let hh: i32 = (0..8).map(|x| (x + 1) * (t(8 + x) - t(6 - x))).sum();
            let vv: i32 = (0..8).map(|y| (y + 1) * (l(8 + y) - l(6 - y))).sum();
            let a = 16 * (l(15) + t(15));
            let (b, c) = ((5 * hh + 32) >> 6, (5 * vv + 32) >> 6);
            for y in 0..16 {
                for x in 0..16 {
                    cie[(y * 16 + x) as usize] = ((a + b * (x - 7) + c * (y - 7) + 16) >> 5).clamp(0, max);
                }
            }
        }
        _ => return None,
    }
    Some(())
}

/// DC farby 8 × 8 pre 4:2:0 (8.3.4.1–8.3.4.3) po blokoch 4 × 4. Ľavý stĺpec po polovicách (riadky 0–3 a 4–7):
/// pri MBAFF s constrained_intra_pred_flag môže byť dostupná len jedna polovica (pár poľa vľavo od snímky).
pub fn dc_farby(hore: Option<&[i32]>, vlavo: [Option<&[i32]>; 2], hlbka: u32, cie: &mut [i32; 64]) {
    let pred = 1 << (hlbka - 1);
    for (by, vl) in vlavo.iter().enumerate() {
        for bx in 0..2 {
            let h = hore.map(|h| h[bx * 4..bx * 4 + 4].iter().sum::<i32>());
            let v = vl.map(|v| v[..4].iter().sum::<i32>());
            let dc = match (bx, by, h, v) {
                // (0, 0) a (1, 1): oba susedia, inak ľavý, inak horný
                (0, 0, Some(h), Some(v)) | (1, 1, Some(h), Some(v)) => (h + v + 4) >> 3,
                // (1, 0): najprv horný
                (1, 0, Some(h), _) => (h + 2) >> 2,
                // (0, 1): najprv ľavý
                (0, 1, _, Some(v)) => (v + 2) >> 2,
                (_, _, _, Some(v)) => (v + 2) >> 2,
                (_, _, Some(h), _) => (h + 2) >> 2,
                _ => pred,
            };
            for y in 0..4 {
                let r = (by * 4 + y) * 8 + bx * 4;
                cie[r..r + 4].fill(dc);
            }
        }
    }
}

/// Predikcia farby 8 × 8 pre 4:2:0 (intra_chroma_pred_mode 0 DC, 1 vodorovná, 2 zvislá, 3 rovina).
pub fn predikcia_farby(rezim: u8, s: Susedia, hlbka: u32, cie: &mut [i32; 64]) -> Option<()> {
    let max = (1 << hlbka) - 1;
    match rezim {
        0 => dc_farby(s.hore, [s.vlavo.map(|v| &v[..4]), s.vlavo.map(|v| &v[4..8])], hlbka, cie),
        1 => {
            let v = s.vlavo?;
            for y in 0..8 {
                cie[y * 8..y * 8 + 8].fill(v[y]);
            }
        }
        2 => {
            let h = s.hore?;
            for y in 0..8 {
                cie[y * 8..y * 8 + 8].copy_from_slice(&h[..8]);
            }
        }
        3 => {
            let (h, v, roh) = (s.hore?, s.vlavo?, s.roh?);
            let t = |x: i32| if x < 0 { roh } else { h[x as usize] };
            let l = |y: i32| if y < 0 { roh } else { v[y as usize] };
            let hh: i32 = (0..4).map(|x| (x + 1) * (t(4 + x) - t(2 - x))).sum();
            let vv: i32 = (0..4).map(|y| (y + 1) * (l(4 + y) - l(2 - y))).sum();
            let a = 16 * (l(7) + t(7));
            let (b, c) = ((34 * hh + 32) >> 6, (34 * vv + 32) >> 6);
            for y in 0..8 {
                for x in 0..8 {
                    cie[(y * 8 + x) as usize] = ((a + b * (x - 3) + c * (y - 3) + 16) >> 5).clamp(0, max);
                }
            }
        }
        _ => return None,
    }
    Some(())
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn dc_bez_susedov() {
        let s = Susedia { hore: None, vlavo: None, roh: None };
        assert_eq!(predikcia_4x4(2, s, 8), Some([128; 16]));
        assert_eq!(predikcia_4x4(0, s, 8), None);
        let mut p = [0; 256];
        assert!(predikcia_16x16(2, s, 8, &mut p).is_some() && p.iter().all(|&v| v == 128));
    }

    /// Zvislá a vodorovná predikcia kopírujú susedov.
    #[test]
    fn zvisla_vodorovna() {
        let h = [1, 2, 3, 4, 5, 6, 7, 8];
        let v = [10, 20, 30, 40];
        let s = Susedia { hore: Some(&h), vlavo: Some(&v), roh: Some(0) };
        let z = predikcia_4x4(0, s, 8).unwrap();
        let w = predikcia_4x4(1, s, 8).unwrap();
        for y in 0..4 {
            assert_eq!(&z[y * 4..y * 4 + 4], &h[..4]);
            assert!(w[y * 4..y * 4 + 4].iter().all(|&p| p == v[y]));
        }
    }
}
