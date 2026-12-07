//! Škálovanie a spätná transformácia (8.5): bloky 4 × 4 (8.5.12) a 8 × 8 (8.5.13), DC jasu Intra_16x16
//! (8.5.10) a DC farby 4:2:0 (8.5.11), QP farby (tab. 8-15), matice kvantovania (weightScale, 8.5.9).

use orchidea_h264::parametre::Matice;

/// Poradie cik-cak 4 × 4 pre snímky (8.5.6, tab. 8-13): index skenovania → index v rastri (y · 4 + x).
pub const CIK_CAK_4X4: [usize; 16] = [0, 1, 4, 8, 5, 2, 3, 6, 9, 12, 13, 10, 7, 11, 14, 15];

/// Poradie cik-cak 8 × 8 pre snímky (8.5.7, tab. 8-14): index skenovania → index v rastri (y · 8 + x).
pub const CIK_CAK_8X8: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7,
    14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39,
    46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// Poradie poľa 4 × 4 pre makrobloky poľa (8.5.6, tab. 8-13, riadok „field“): index skenovania → raster.
pub const POLE_4X4: [usize; 16] = [0, 4, 1, 8, 12, 5, 9, 13, 2, 6, 10, 14, 3, 7, 11, 15];

/// Poradie poľa 8 × 8 pre makrobloky poľa (8.5.7, tab. 8-14, riadok „field“): index skenovania → raster.
pub const POLE_8X8: [usize; 64] = [
    0, 8, 16, 1, 9, 24, 32, 17, 2, 25, 40, 48, 56, 33, 10, 3, 18, 41, 49, 57, 26, 11, 4, 19, 34, 42, 50, 58,
    27, 12, 5, 20, 35, 43, 51, 59, 28, 13, 6, 21, 36, 44, 52, 60, 29, 14, 22, 37, 45, 53, 61, 30, 7, 15, 38,
    46, 54, 62, 23, 31, 39, 47, 55, 63,
];

/// normAdjust4x4 – hodnoty v (8-315): stĺpce pre polohy (párna, párna), (nepárna, nepárna), ostatné.
const V4: [[i32; 3]; 6] =
    [[10, 16, 13], [11, 18, 14], [13, 20, 16], [14, 23, 18], [16, 25, 20], [18, 29, 23]];

/// normAdjust8x8 – hodnoty v (8-318).
const V8: [[i32; 6]; 6] = [
    [20, 18, 32, 19, 25, 24],
    [22, 19, 35, 21, 28, 26],
    [26, 23, 42, 24, 33, 31],
    [28, 25, 45, 26, 35, 33],
    [32, 28, 51, 30, 40, 38],
    [36, 32, 58, 34, 46, 43],
];

fn norm4(m: usize, i: usize, j: usize) -> i32 {
    V4[m][match (i % 2, j % 2) {
        (0, 0) => 0,
        (1, 1) => 1,
        _ => 2,
    }]
}

fn norm8(m: usize, i: usize, j: usize) -> i32 {
    let k = match (i % 4, j % 4) {
        (0, 0) => 0,
        (1 | 3, 1 | 3) => 1,
        (2, 2) => 2,
        (0, 1 | 3) | (1 | 3, 0) => 3,
        (0, 2) | (2, 0) => 4,
        _ => 5,
    };
    V8[m][k]
}

/// LevelScale4x4 a LevelScale8x8 (8-315 až 8-319) pre všetky matice: [matica][qP % 6][poloha v rastri].
/// Matice 4 × 4: 0–2 vnútro Y, Cb, Cr; 3–5 medzi Y, Cb, Cr. Matice 8 × 8: 0 vnútro Y, 1 medzi Y.
#[derive(Debug, Clone)]
pub struct Kvantovanie {
    pub ls4: [[[i32; 16]; 6]; 6],
    pub ls8: [[[i32; 64]; 6]; 2],
}

impl Kvantovanie {
    pub fn nove(matice: Option<&Matice>) -> Kvantovanie {
        let ploche = Matice::ploche();
        let mt = matice.unwrap_or(&ploche);
        let mut k = Kvantovanie { ls4: [[[0; 16]; 6]; 6], ls8: [[[0; 64]; 6]; 2] };
        for (i, ls) in k.ls4.iter_mut().enumerate() {
            for (m, r) in ls.iter_mut().enumerate() {
                for (s, &p) in CIK_CAK_4X4.iter().enumerate() {
                    r[p] = i32::from(mt.m4[i][s]) * norm4(m, p / 4, p % 4);
                }
            }
        }
        for (i, ls) in k.ls8.iter_mut().enumerate() {
            for (m, r) in ls.iter_mut().enumerate() {
                for (s, &p) in CIK_CAK_8X8.iter().enumerate() {
                    r[p] = i32::from(mt.m8[i][s]) * norm8(m, p / 8, p % 8);
                }
            }
        }
        k
    }
}

/// QPc z qPi (tab. 8-15).
pub fn qp_farby(qpi: i32) -> i32 {
    const T: [i32; 22] =
        [29, 30, 31, 32, 32, 33, 34, 34, 35, 35, 36, 36, 37, 37, 37, 38, 38, 38, 39, 39, 39, 39];
    if qpi < 30 { qpi } else { T[(qpi.min(51) - 30) as usize] }
}

/// Hranica medzivýsledkov: v platnom toku sú škálované koeficienty v rozsahu ±2^(7 + bitDepth) (8.5.12);
/// poškodený tok sa oreže, aby transformácia nepretiekla.
const HRANICA: i64 = 1 << 20;

fn orez(v: i64) -> i32 {
    v.clamp(-HRANICA, HRANICA) as i32
}

/// Škálovanie koeficientov bloku 4 × 4 v rastri (8.5.12.1) s LevelScale4x4 `ls`; `dc` = už škálovaný DC.
pub fn skaluj_4x4(c: &mut [i32; 16], qp: i32, dc: Option<i32>, ls: &[[i32; 16]; 6]) {
    let (l, e) = (&ls[(qp % 6) as usize], i64::from(qp / 6));
    // väčšina koeficientov je nulová – nula ostáva nulou
    for (p, v) in c.iter_mut().enumerate() {
        if *v == 0 || (p == 0 && dc.is_some()) {
            continue;
        }
        let s = i64::from(*v) * i64::from(l[p]);
        *v = orez(if qp >= 24 { s << (e - 4) } else { (s + (1 << (3 - e))) >> (4 - e) });
    }
    if let Some(d) = dc {
        c[0] = d;
    }
}

/// Škálovanie koeficientov bloku 8 × 8 v rastri (8.5.13.1).
pub fn skaluj_8x8(c: &mut [i32; 64], qp: i32, ls: &[[i32; 64]; 6]) {
    let (l, e) = (&ls[(qp % 6) as usize], i64::from(qp / 6));
    for (p, v) in c.iter_mut().enumerate() {
        if *v == 0 {
            continue;
        }
        let s = i64::from(*v) * i64::from(l[p]);
        *v = orez(if qp >= 36 { s << (e - 6) } else { (s + (1 << (5 - e))) >> (6 - e) });
    }
}

/// Spätná transformácia 4 × 4 (8.5.12.2) – výsledok r = (h + 32) >> 6 v rastri.
pub fn transformuj_4x4(d: &mut [i32; 16]) {
    let mut f = [0i32; 16];
    for i in 0..4 {
        let r = &d[i * 4..i * 4 + 4];
        let (e0, e1) = (r[0] + r[2], r[0] - r[2]);
        let (e2, e3) = ((r[1] >> 1) - r[3], r[1] + (r[3] >> 1));
        f[i * 4] = e0 + e3;
        f[i * 4 + 1] = e1 + e2;
        f[i * 4 + 2] = e1 - e2;
        f[i * 4 + 3] = e0 - e3;
    }
    for j in 0..4 {
        let (g0, g1, g2, g3) = (f[j], f[4 + j], f[8 + j], f[12 + j]);
        let (e0, e1) = (g0 + g2, g0 - g2);
        let (e2, e3) = ((g1 >> 1) - g3, g1 + (g3 >> 1));
        d[j] = (e0 + e3 + 32) >> 6;
        d[4 + j] = (e1 + e2 + 32) >> 6;
        d[8 + j] = (e1 - e2 + 32) >> 6;
        d[12 + j] = (e0 - e3 + 32) >> 6;
    }
}

/// Jednorozmerná transformácia 8 bodov (8-325 až 8-348).
fn riadok8(d: [i32; 8]) -> [i32; 8] {
    let e0 = d[0] + d[4];
    let e1 = -d[3] + d[5] - d[7] - (d[7] >> 1);
    let e2 = d[0] - d[4];
    let e3 = d[1] + d[7] - d[3] - (d[3] >> 1);
    let e4 = (d[2] >> 1) - d[6];
    let e5 = -d[1] + d[7] + d[5] + (d[5] >> 1);
    let e6 = d[2] + (d[6] >> 1);
    let e7 = d[3] + d[5] + d[1] + (d[1] >> 1);
    let f0 = e0 + e6;
    let f1 = e1 + (e7 >> 2);
    let f2 = e2 + e4;
    let f3 = e3 + (e5 >> 2);
    let f4 = e2 - e4;
    let f5 = (e3 >> 2) - e5;
    let f6 = e0 - e6;
    let f7 = e7 - (e1 >> 2);
    [f0 + f7, f2 + f5, f4 + f3, f6 + f1, f6 - f1, f4 - f3, f2 - f5, f0 - f7]
}

/// Spätná transformácia 8 × 8 (8.5.13.2) – výsledok r = (m + 32) >> 6 v rastri.
pub fn transformuj_8x8(d: &mut [i32; 64]) {
    for i in 0..8 {
        let r = riadok8(std::array::from_fn(|j| d[i * 8 + j]));
        d[i * 8..i * 8 + 8].copy_from_slice(&r);
    }
    for j in 0..8 {
        let s = riadok8(std::array::from_fn(|i| d[i * 8 + j]));
        for (i, v) in s.iter().enumerate() {
            d[i * 8 + j] = (v + 32) >> 6;
        }
    }
}

/// DC jasu Intra_16x16 (8.5.10): Hadamardova transformácia matice 4 × 4 (raster blokov 4 × 4) a škálovanie
/// s LevelScale4x4(qP % 6, 0, 0) matice vnútro Y.
pub fn dc_jasu(c: &mut [i32; 16], qp: i32, ls: &[[i32; 16]; 6]) {
    let mut f = [0i64; 16];
    // riadky
    for i in 0..4 {
        let r: [i64; 4] = std::array::from_fn(|k| i64::from(c[i * 4 + k]));
        f[i * 4] = r[0] + r[1] + r[2] + r[3];
        f[i * 4 + 1] = r[0] + r[1] - r[2] - r[3];
        f[i * 4 + 2] = r[0] - r[1] - r[2] + r[3];
        f[i * 4 + 3] = r[0] - r[1] + r[2] - r[3];
    }
    let l = i64::from(ls[(qp % 6) as usize][0]);
    let e = i64::from(qp / 6);
    for j in 0..4 {
        let (a, b, cc, d) = (f[j], f[4 + j], f[8 + j], f[12 + j]);
        let g = [a + b + cc + d, a + b - cc - d, a - b - cc + d, a - b + cc - d];
        for (i, v) in g.iter().enumerate() {
            let s = v * l;
            c[i * 4 + j] = orez(if qp >= 36 { s << (e - 6) } else { (s + (1 << (5 - e))) >> (6 - e) });
        }
    }
}

/// DC farby 4:2:0 (8.5.11.1, 8.5.11.2): matica 2 × 2 a škálovanie (qP = QP'c) s LevelScale4x4 matice farby.
pub fn dc_farby(c: &mut [i32; 4], qp: i32, ls: &[[i32; 16]; 6]) {
    let k: [i64; 4] = c.map(i64::from);
    let f = [
        k[0] + k[1] + k[2] + k[3],
        k[0] - k[1] + k[2] - k[3],
        k[0] + k[1] - k[2] - k[3],
        k[0] - k[1] - k[2] + k[3],
    ];
    let l = i64::from(ls[(qp % 6) as usize][0]);
    for (v, f) in c.iter_mut().zip(f) {
        *v = orez(((f * l) << (qp / 6)) >> 5);
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn qp_farby_hranice() {
        assert_eq!(
            (qp_farby(0), qp_farby(29), qp_farby(30), qp_farby(39), qp_farby(51)),
            (0, 29, 29, 35, 39)
        );
    }

    /// Samotný DC 64 (po škálovaní) dá po transformácii rovnomerný blok (64 + 32) >> 6 = 1.
    #[test]
    fn transformacia_dc() {
        let mut d = [0i32; 16];
        d[0] = 64;
        transformuj_4x4(&mut d);
        assert!(d.iter().all(|&v| v == 1));
        let mut d = [0i32; 64];
        d[0] = 64;
        transformuj_8x8(&mut d);
        assert!(d.iter().all(|&v| v == 1));
    }

    /// Poradie cik-cak 8 × 8 je permutácia a ploché matice dávajú 16 · normAdjust.
    #[test]
    fn cik_cak_a_matice() {
        for t in [&CIK_CAK_8X8[..], &POLE_8X8[..]] {
            let mut v = t.to_vec();
            v.sort_unstable();
            assert_eq!(v, (0..64).collect::<Vec<_>>());
        }
        let mut v = POLE_4X4.to_vec();
        v.sort_unstable();
        assert_eq!(v, (0..16).collect::<Vec<_>>());
        // pole 4 × 4 ide najprv dolu (c10 = riadok 1), pole 8 × 8 končí rovnako ako cik-cak
        assert_eq!((POLE_4X4[1], POLE_8X8[1], POLE_8X8[63]), (4, 8, 63));
        let k = Kvantovanie::nove(None);
        assert_eq!(
            (k.ls4[0][0][0], k.ls4[3][5][5], k.ls8[1][0][0], k.ls8[0][5][9]),
            (160, 464, 320, 16 * 32)
        );
    }
}
