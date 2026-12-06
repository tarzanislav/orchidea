//! Škálovanie a spätná transformácia (8.5): bloky 4 × 4 (8.5.12), DC jasu Intra_16x16 (8.5.10) a DC farby
//! 4:2:0 (8.5.11), QP farby (tab. 8-15). Zatiaľ ploché matice kvantovania (weightScale = 16).

/// Poradie cik-cak 4 × 4 pre snímky (8.5.6, tab. 8-13): index skenovania → index v rastri (y · 4 + x).
pub const CIK_CAK_4X4: [usize; 16] = [0, 1, 4, 8, 5, 2, 3, 6, 9, 12, 13, 10, 7, 11, 14, 15];

/// normAdjust4x4 – hodnoty v (8-315): stĺpce pre polohy (párna, párna), (nepárna, nepárna), ostatné.
const V: [[i32; 3]; 6] = [[10, 16, 13], [11, 18, 14], [13, 20, 16], [14, 23, 18], [16, 25, 20], [18, 29, 23]];

/// LevelScale4x4(m, i, j) pri plochej matici (weightScale 16).
pub fn level_scale(m: usize, poloha: usize) -> i32 {
    let (i, j) = (poloha / 4, poloha % 4);
    let k = match (i % 2, j % 2) {
        (0, 0) => 0,
        (1, 1) => 1,
        _ => 2,
    };
    16 * V[m][k]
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

/// Škálovanie koeficientov bloku 4 × 4 v rastri (8.5.12.1); `dc` = už škálovaný DC (Intra_16x16, farba).
pub fn skaluj_4x4(c: &mut [i32; 16], qp: i32, dc: Option<i32>) {
    let (m, e) = ((qp % 6) as usize, i64::from(qp / 6));
    for (p, v) in c.iter_mut().enumerate() {
        if p == 0 && dc.is_some() {
            continue;
        }
        let s = i64::from(*v) * i64::from(level_scale(m, p));
        *v = orez(if qp >= 24 { s << (e - 4) } else { (s + (1 << (3 - e))) >> (4 - e) });
    }
    if let Some(d) = dc {
        c[0] = d;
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

/// DC jasu Intra_16x16 (8.5.10): Hadamardova transformácia matice 4 × 4 (raster blokov 4 × 4) a škálovanie.
pub fn dc_jasu(c: &mut [i32; 16], qp: i32) {
    let mut f = [0i64; 16];
    // riadky
    for i in 0..4 {
        let r: [i64; 4] = std::array::from_fn(|k| i64::from(c[i * 4 + k]));
        f[i * 4] = r[0] + r[1] + r[2] + r[3];
        f[i * 4 + 1] = r[0] + r[1] - r[2] - r[3];
        f[i * 4 + 2] = r[0] - r[1] - r[2] + r[3];
        f[i * 4 + 3] = r[0] - r[1] + r[2] - r[3];
    }
    let ls = i64::from(level_scale((qp % 6) as usize, 0));
    let e = i64::from(qp / 6);
    for j in 0..4 {
        let (a, b, cc, d) = (f[j], f[4 + j], f[8 + j], f[12 + j]);
        let g = [a + b + cc + d, a + b - cc - d, a - b - cc + d, a - b + cc - d];
        for (i, v) in g.iter().enumerate() {
            let s = v * ls;
            c[i * 4 + j] = orez(if qp >= 36 { s << (e - 6) } else { (s + (1 << (5 - e))) >> (6 - e) });
        }
    }
}

/// DC farby 4:2:0 (8.5.11.1, 8.5.11.2): matica 2 × 2 a škálovanie (qP = QP'c).
pub fn dc_farby(c: &mut [i32; 4], qp: i32) {
    let f = [
        c[0] + c[1] + c[2] + c[3],
        c[0] - c[1] + c[2] - c[3],
        c[0] + c[1] - c[2] - c[3],
        c[0] - c[1] - c[2] + c[3],
    ];
    let ls = level_scale((qp % 6) as usize, 0);
    for (v, f) in c.iter_mut().zip(f) {
        *v = ((f * ls) << (qp / 6)) >> 5;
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
    }
}
