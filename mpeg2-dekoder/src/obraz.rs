// SPDX-License-Identifier: Apache-2.0
//! Dekódovaný obraz: roviny vzoriek a výstup pre prehrávač.

use orchidea_hevc::PopisObrazu;
use std::sync::Arc;

/// Jedna rovina; rozmery sú na celé makrobloky.
#[derive(Debug, Clone, Default)]
pub struct Rovina {
    pub v: Vec<u8>,
    pub sirka: usize,
    pub vyska: usize,
}

/// Jas a dve farby (4:2:0).
#[derive(Debug, Clone, Default)]
pub struct Snimka(pub [Rovina; 3]);

impl Snimka {
    pub fn nova(mb: (usize, usize)) -> Self {
        let rovina =
            |n: usize, v| Rovina { v: vec![v; mb.0 * mb.1 * n * n], sirka: mb.0 * n, vyska: mb.1 * n };
        Self([rovina(16, 16), rovina(8, 128), rovina(8, 128)])
    }

    pub fn mb(&self) -> (usize, usize) {
        (self.0[0].sirka / 16, self.0[0].vyska / 16)
    }
}

/// Obraz na výstupe (8 bitov, 4:2:0).
#[derive(Debug, Clone)]
pub struct Obraz {
    #[doc(hidden)]
    pub snimka: Arc<Snimka>,
    pub sirka: usize,
    pub vyska: usize,
    pub popis: PopisObrazu,
    /// paket, v ktorom sa obraz začal
    pub id: u64,
    /// prekladaný obraz: `Some(true)` = horné pole je skôr; `None` = celá snímka z jedného okamihu
    pub polia: Option<bool>,
}

impl Obraz {
    /// Riadok roviny (0 jas, 1 a 2 farby) len vo viditeľnej šírke.
    pub fn riadok(&self, rovina: usize, y: usize) -> &[u8] {
        let r = &self.snimka.0[rovina];
        &r.v[y * r.sirka..][..if rovina == 0 { self.sirka } else { self.sirka.div_ceil(2) }]
    }

    /// Ako **NV12** (jas, potom striedavo Cb a Cr) s krokmi riadkov `krok_y` a `krok_uv`. Chyba = pamäť nestačí.
    pub fn zapis_nv12(
        &self,
        y: &mut [u8],
        krok_y: usize,
        uv: &mut [u8],
        krok_uv: usize,
    ) -> Result<(), String> {
        let (sc, vc) = (self.sirka.div_ceil(2), self.vyska.div_ceil(2));
        let staci =
            |d: &[u8], krok: usize, s: usize, v: usize| krok >= s && v > 0 && d.len() >= (v - 1) * krok + s;
        if !staci(y, krok_y, self.sirka, self.vyska) || !staci(uv, krok_uv, 2 * sc, vc) {
            return Err(format!("NV12: malá pamäť pre {} × {}", self.sirka, self.vyska));
        }
        for (i, r) in y.chunks_mut(krok_y).take(self.vyska).enumerate() {
            r[..self.sirka].copy_from_slice(self.riadok(0, i));
        }
        for (i, r) in uv.chunks_mut(krok_uv).take(vc).enumerate() {
            let farby = self.riadok(1, i).iter().zip(self.riadok(2, i));
            for (ciel, (b, c)) in r.as_chunks_mut::<2>().0.iter_mut().zip(farby) {
                *ciel = [*b, *c];
            }
        }
        Ok(())
    }

    /// Roviny za sebou (I420), na porovnanie s iným dekodérom.
    pub fn zapis_yuv(&self, ciel: &mut Vec<u8>) {
        for (rovina, vyska) in [(0, self.vyska), (1, self.vyska.div_ceil(2)), (2, self.vyska.div_ceil(2))] {
            for y in 0..vyska {
                ciel.extend_from_slice(self.riadok(rovina, y));
            }
        }
    }
}
