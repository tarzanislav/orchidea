// SPDX-License-Identifier: Apache-2.0
//! **GMC** – pohyb celého obrazu (ISO/IEC 14496-2, 7.8): posun, otočenie, priblíženie a skosenie opísané jedným až
//! tromi bodmi. Miesto v predlohe je pre každý bod obrazu iné a medzi vzorkami sa počíta lineárne.

use crate::hlavicky::{HlavickaObrazu, Tok};
use orchidea_mpeg2_dekoder::obraz::Rovina;

/// Miesto v predlohe = (posun + x · po[0] + y · po[1]) >> delenie, v dieloch bodu.
#[derive(Debug, Clone, Copy, Default)]
struct Os {
    posun: i64,
    po: [i64; 2],
}

#[derive(Debug)]
pub struct Gmc {
    /// jas a farba, pre každú vodorovná a zvislá os
    osi: [[Os; 2]; 2],
    delenie: [u32; 2],
    /// bod má 2^presnost dielov
    presnost: u32,
    nadol: bool,
}

/// Podiel zaokrúhlený na najbližšie celé číslo, polovica od nuly.
fn podiel(a: i64, b: i64) -> i64 {
    (a + a.signum() * (b >> 1)) / b
}

impl Gmc {
    pub fn novy(t: &Tok, h: &HlavickaObrazu) -> Self {
        let dielov = 2i64 << t.presnost;
        let bodov = t.gmc.unwrap_or(0);
        let d = h.draha.map(|v| v.map(|x| i64::from(x) * dielov / 2));
        let mut g =
            Self { osi: [[Os::default(); 2]; 2], delenie: [0; 2], presnost: t.presnost + 1, nadol: h.nadol };
        if bodov < 2 {
            for (os, d0) in d[0].into_iter().enumerate() {
                let mut po = [0; 2];
                po[os] = dielov;
                g.osi[0][os] = Os { posun: d0, po };
                g.osi[1][os] = Os { posun: (d0 >> 1) | (d0 & 1), po };
            }
            return g;
        }
        // body sa prepočítajú na najbližšiu mocninu dvoch, aby sa potom delilo len posunom
        let r = 16 / dielov;
        let (w, v) = (t.sirka as i64, t.vyska as i64);
        let [alfa, beta] = [t.sirka, t.vyska].map(|n| n.next_power_of_two().ilog2());
        let (w2, v2) = (1i64 << alfa, 1i64 << beta);
        let ro = r.ilog2();
        // zmena miesta o w2 bodov vpravo a o v2 bodov nadol, v šestnástinách
        let vpravo = [0, 1].map(|os| podiel(w * r * d[0][os] + w2 * r * d[1][os], w));
        let nadol = [0, 1].map(|os| podiel(v * r * d[0][os] + v2 * r * d[2][os], v));
        let zaklad = d[0].map(|x| r * x);
        let (delenie, nasobok) = if bodov == 2 {
            (alfa + ro, 1)
        } else {
            let mensie = alfa.min(beta);
            (alfa + beta + ro - mensie, v2 >> mensie)
        };
        let na_bod = [0, 1].map(|os| {
            let x = (vpravo[os] - zaklad[os] + if os == 0 { 16 * w2 } else { 0 }) * nasobok;
            let y = if bodov == 2 {
                // otočenie a priblíženie: zvislá zmena vyplýva z vodorovnej
                if os == 0 { zaklad[1] - vpravo[1] } else { vpravo[0] - zaklad[0] + 16 * w2 }
            } else {
                (nadol[os] - zaklad[os] + if os == 1 { 16 * v2 } else { 0 }) * (w2 >> alfa.min(beta))
            };
            [x, y]
        });
        g.delenie = [delenie, delenie + 2];
        for os in 0..2 {
            let [x, y] = na_bod[os];
            g.osi[0][os] = Os { posun: (d[0][os] << delenie) + (1 << (delenie - 1)), po: [x, y] };
            // vzorka farby leží medzi štyrmi bodmi jasu
            g.osi[1][os] = Os {
                posun: x + y + 2 * w2 * nasobok * zaklad[os] - 16 * w2 * nasobok + (1 << (delenie + 1)),
                po: [4 * x, 4 * y],
            };
        }
        g
    }

    /// Predikcia štvorca `n` × `n` na mieste (x, y); `rovina` 0 = jas.
    pub fn predikuj(
        &self,
        r: &Rovina,
        rovina: usize,
        (x, y): (usize, usize),
        n: usize,
        ciel: &mut [u8],
        krok: usize,
    ) {
        let i = rovina.min(1);
        let (osi, delenie) = (&self.osi[i], self.delenie[i]);
        let dielov = 1i64 << self.presnost;
        let zaokruhli = ((dielov * dielov) >> 1) - i64::from(self.nadol);
        let vzorka = |x: i64, y: i64| {
            let (x, y) = (x.clamp(0, r.sirka as i64 - 1), y.clamp(0, r.vyska as i64 - 1));
            i64::from(r.v[y as usize * r.sirka + x as usize])
        };
        for (dy, c) in ciel.chunks_mut(krok).take(n).enumerate() {
            for (dx, c) in c.iter_mut().take(n).enumerate() {
                let kde = [0, 1].map(|os| {
                    let o = &osi[os];
                    (o.posun + (x + dx) as i64 * o.po[0] + (y + dy) as i64 * o.po[1]) >> delenie
                });
                let [cx, cy] = kde.map(|k| k >> self.presnost);
                let [zx, zy] = kde.map(|k| k & (dielov - 1));
                let hore = (dielov - zx) * vzorka(cx, cy) + zx * vzorka(cx + 1, cy);
                let dole = (dielov - zx) * vzorka(cx, cy + 1) + zx * vzorka(cx + 1, cy + 1);
                *c = (((dielov - zy) * hore + zy * dole + zaokruhli) >> (2 * self.presnost)) as u8;
            }
        }
    }

    /// Priemerný vektor makrobloku pre predpoveď susedných vektorov, v polbodoch alebo štvrťbodoch.
    pub fn vektor(&self, (mx, my): (usize, usize), stvrt: bool, f: u32) -> [i32; 2] {
        let hranica = 16i64 << f;
        [0, 1].map(|os| {
            let o = &self.osi[0][os];
            let mut spolu = 0;
            for i in 0..256usize {
                let (x, y) = (mx * 16 + i % 16, my * 16 + i / 16);
                let kde = (o.posun + x as i64 * o.po[0] + y as i64 * o.po[1]) >> self.delenie[0];
                spolu += kde - ([x, y][os] << self.presnost) as i64;
            }
            // diely bodu → polbody (štvrťbody), polovica sa zaokrúhli od nuly
            let bitov = self.presnost + 7 - u32::from(stvrt);
            let v = (spolu + (1 << (bitov - 1)) - i64::from(spolu < 0)) >> bitov;
            v.clamp(-hranica, hranica - 1) as i32
        })
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn podiely() {
        assert_eq!([podiel(7, 2), podiel(-7, 2), podiel(6, 4), podiel(-5, 4)], [4, -4, 2, -1]);
    }
}
