//! Medzisnímková predikcia vzoriek (8.4.2.2): jas so šesťbodovým filtrom (1, −5, 20, 20, −5, 1) a štvrťvzorkovými
//! polohami (tab. 8-12), farba 4:2:0 bilineárne v osminách vzorky. Súradnice mimo obrazu sa orezávajú na okraj
//! (8-228, 8-229). Zatiaľ 8 bitov a priamočiary výpočet po vzorkách (zrýchlenie v kroku H5).

use crate::makroblok::Snimka;

#[inline]
fn vzorka(p: &[u8], sirka: usize, vyska: usize, x: i32, y: i32) -> i32 {
    let x = x.clamp(0, sirka as i32 - 1) as usize;
    let y = y.clamp(0, vyska as i32 - 1) as usize;
    i32::from(p[y * sirka + x])
}

#[inline]
fn filter(a: i32, b: i32, c: i32, d: i32, e: i32, f: i32) -> i32 {
    a - 5 * b + 20 * c + 20 * d - 5 * e + f
}

/// Predikcia bloku jasu `w × h` na polohe (x0, y0) s vektorom `mv` (štvrtiny vzorky) do `out[w·h]`.
pub fn predikcia_jasu(r: &Snimka, x0: i32, y0: i32, mv: [i16; 2], w: usize, h: usize, out: &mut [i32]) {
    let (mx, my) = (i32::from(mv[0]), i32::from(mv[1]));
    let (xi, yi, fx, fy) = (x0 + (mx >> 2), y0 + (my >> 2), mx & 3, my & 3);
    let p = |x: i32, y: i32| vzorka(&r.y, r.sirka, r.vyska, x, y);
    // medzivýsledky b1 (vodorovne) a h1 (zvislo) bez zaokrúhlenia (8-241, 8-242)
    let b1 =
        |x: i32, y: i32| filter(p(x - 2, y), p(x - 1, y), p(x, y), p(x + 1, y), p(x + 2, y), p(x + 3, y));
    let h1 =
        |x: i32, y: i32| filter(p(x, y - 2), p(x, y - 1), p(x, y), p(x, y + 1), p(x, y + 2), p(x, y + 3));
    let b = |x: i32, y: i32| ((b1(x, y) + 16) >> 5).clamp(0, 255);
    let hh = |x: i32, y: i32| ((h1(x, y) + 16) >> 5).clamp(0, 255);
    let j = |x: i32, y: i32| {
        let j1 = filter(b1(x, y - 2), b1(x, y - 1), b1(x, y), b1(x, y + 1), b1(x, y + 2), b1(x, y + 3));
        ((j1 + 512) >> 10).clamp(0, 255)
    };
    for yy in 0..h {
        for xx in 0..w {
            let (x, y) = (xi + xx as i32, yi + yy as i32);
            // G = p(x, y), H = p(x + 1, y), M = p(x, y + 1); m = hh(x + 1, y), s = b(x, y + 1)
            out[yy * w + xx] = match (fx, fy) {
                (0, 0) => p(x, y),
                (0, 1) => (p(x, y) + hh(x, y) + 1) >> 1,
                (0, 2) => hh(x, y),
                (0, 3) => (p(x, y + 1) + hh(x, y) + 1) >> 1,
                (1, 0) => (p(x, y) + b(x, y) + 1) >> 1,
                (2, 0) => b(x, y),
                (3, 0) => (p(x + 1, y) + b(x, y) + 1) >> 1,
                (1, 1) => (b(x, y) + hh(x, y) + 1) >> 1,
                (3, 1) => (b(x, y) + hh(x + 1, y) + 1) >> 1,
                (1, 3) => (hh(x, y) + b(x, y + 1) + 1) >> 1,
                (3, 3) => (hh(x + 1, y) + b(x, y + 1) + 1) >> 1,
                (2, 1) => (b(x, y) + j(x, y) + 1) >> 1,
                (2, 3) => (j(x, y) + b(x, y + 1) + 1) >> 1,
                (1, 2) => (hh(x, y) + j(x, y) + 1) >> 1,
                (3, 2) => (j(x, y) + hh(x + 1, y) + 1) >> 1,
                _ => j(x, y),
            };
        }
    }
}

/// Predikcia bloku farby `w × h` (rovina `k`: 0 Cb, 1 Cr) na polohe (x0, y0) vo vzorkách farby; `mv` je vektor
/// jasu – pri 4:2:0 v osminách vzorky farby (8-229, 8-266).
#[allow(clippy::too_many_arguments)]
pub fn predikcia_farby(
    r: &Snimka,
    k: usize,
    x0: i32,
    y0: i32,
    mv: [i16; 2],
    w: usize,
    h: usize,
    out: &mut [i32],
) {
    let (mx, my) = (i32::from(mv[0]), i32::from(mv[1]));
    let (xi, yi, fx, fy) = (x0 + (mx >> 3), y0 + (my >> 3), mx & 7, my & 7);
    let rov = if k == 0 { &r.cb } else { &r.cr };
    let (sc, vc) = (r.sirka / 2, r.vyska / 2);
    let p = |x: i32, y: i32| vzorka(rov, sc, vc, x, y);
    for yy in 0..h {
        for xx in 0..w {
            let (x, y) = (xi + xx as i32, yi + yy as i32);
            out[yy * w + xx] = ((8 - fx) * (8 - fy) * p(x, y)
                + fx * (8 - fy) * p(x + 1, y)
                + (8 - fx) * fy * p(x, y + 1)
                + fx * fy * p(x + 1, y + 1)
                + 32)
                >> 6;
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn rampa() -> Snimka {
        let mut s = Snimka::nova(32, 32);
        for y in 0..32 {
            for x in 0..32 {
                s.y[y * 32 + x] = (x * 4 + y) as u8;
            }
        }
        s
    }

    /// Celočíselný vektor kopíruje vzorky; polovičná poloha na lineárnej rampe dá priemer susedov.
    #[test]
    fn cele_a_polovicne() {
        let s = rampa();
        let mut o = [0i32; 16];
        predikcia_jasu(&s, 8, 8, [4, 0], 4, 4, &mut o);
        assert_eq!(o[0], i32::from(s.y[8 * 32 + 9]));
        predikcia_jasu(&s, 8, 8, [2, 0], 4, 4, &mut o);
        // (G + H) / 2 na rampe so sklonom 4: G + 2
        assert_eq!(o[0], i32::from(s.y[8 * 32 + 8]) + 2);
        predikcia_jasu(&s, 8, 8, [0, 2], 4, 4, &mut o);
        // zvislý sklon 1: (G + M + 1) / 2 → zaokrúhlené G + 1 (polovica 0,5 nahor)
        assert_eq!(o[0], i32::from(s.y[8 * 32 + 8]) + 1);
    }

    /// Vektor ďaleko mimo obrazu opakuje okrajové vzorky.
    #[test]
    fn mimo_obrazu() {
        let s = rampa();
        let mut o = [0i32; 4];
        predikcia_jasu(&s, 0, 0, [-400, -400], 2, 2, &mut o);
        assert_eq!(o, [i32::from(s.y[0]); 4]);
        predikcia_farby(&s, 0, 0, 0, [-400, 400], 2, 2, &mut o);
        assert_eq!(o, [128; 4]);
    }
}
