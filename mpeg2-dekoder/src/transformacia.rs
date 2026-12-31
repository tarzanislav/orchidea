// SPDX-License-Identifier: Apache-2.0
//! Spätná kosínusová transformácia 8 × 8 (H.262, príloha A), rozdelená na párnu a nepárnu časť. Počíta sa v `f32`
//! naraz po osem stĺpcov, čo prekladač zmení na vektorové inštrukcie. Chyba je hlboko pod polovicou stupňa, takže
//! výsledok je zaokrúhlená presná hodnota.

type Osem = [f32; 8];

/// ½·cos(k·π/16)
const C: [f32; 8] =
    [0.5, 0.490_392_64, 0.461_939_77, 0.415_734_8, 0.353_553_38, 0.277_785_12, 0.191_341_71, 0.097_545_16];

#[inline(always)]
fn spolu(k: [(f32, &Osem); 4]) -> Osem {
    std::array::from_fn(|i| {
        k[0].0 * k[0].1[i] + k[1].0 * k[1].1[i] + (k[2].0 * k[2].1[i] + k[3].0 * k[3].1[i])
    })
}

/// Osem jednorozmerných transformácií naraz: vstup aj výstup sú riadky.
#[inline(always)]
fn smer(f: &[Osem; 8]) -> [Osem; 8] {
    let parne = [
        spolu([(C[4], &f[0]), (C[2], &f[2]), (C[4], &f[4]), (C[6], &f[6])]),
        spolu([(C[4], &f[0]), (C[6], &f[2]), (-C[4], &f[4]), (-C[2], &f[6])]),
        spolu([(C[4], &f[0]), (-C[6], &f[2]), (-C[4], &f[4]), (C[2], &f[6])]),
        spolu([(C[4], &f[0]), (-C[2], &f[2]), (C[4], &f[4]), (-C[6], &f[6])]),
    ];
    let neparne = [
        spolu([(C[1], &f[1]), (C[3], &f[3]), (C[5], &f[5]), (C[7], &f[7])]),
        spolu([(C[3], &f[1]), (-C[7], &f[3]), (-C[1], &f[5]), (-C[5], &f[7])]),
        spolu([(C[5], &f[1]), (-C[1], &f[3]), (C[7], &f[5]), (C[3], &f[7])]),
        spolu([(C[7], &f[1]), (-C[5], &f[3]), (C[3], &f[5]), (-C[1], &f[7])]),
    ];
    std::array::from_fn(|n| {
        let (p, q) = if n < 4 { (&parne[n], &neparne[n]) } else { (&parne[7 - n], &neparne[7 - n]) };
        if n < 4 { std::array::from_fn(|i| p[i] + q[i]) } else { std::array::from_fn(|i| p[i] - q[i]) }
    })
}

#[inline(always)]
fn otoc(f: &[Osem; 8]) -> [Osem; 8] {
    std::array::from_fn(|y| std::array::from_fn(|x| f[x][y]))
}

/// Vzorky (alebo rozdiely) z koeficientov po riadkoch.
pub fn spatna(k: &[i16; 64]) -> [i16; 64] {
    vypocet(k, 0.0)
}

/// To isté, ale presná polovica (v rovnomernej ploche MPEG-4 je častá) sa vždy zaokrúhli nahor ako v celočíselnej
/// transformácii kodérov. Obraz sa potom ani po stovkách snímok od kodéra nevzdiali.
pub fn spatna_nahor(k: &[i16; 64]) -> [i16; 64] {
    vypocet(k, 1.0 / 2_048.0)
}

#[inline(always)]
fn vypocet(k: &[i16; 64], pridaj: f32) -> [i16; 64] {
    // pripočítanie 1,5·2^23 zaokrúhli a celé číslo ostane v dolných bitoch
    const POSUN: f32 = 12_582_912.0;
    let f: [Osem; 8] = std::array::from_fn(|y| std::array::from_fn(|x| f32::from(k[y * 8 + x])));
    let v = otoc(&smer(&otoc(&smer(&f))));
    let mut von = [0; 64];
    for (r, z) in von.as_chunks_mut::<8>().0.iter_mut().zip(&v) {
        *r = z.map(|x| (x + pridaj + POSUN).to_bits() as i16);
    }
    von
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::f64::consts::PI;

    /// Presne podľa vzorca z normy.
    fn vzorec(k: &[i16; 64]) -> [f64; 64] {
        let c = |u: usize| if u == 0 { 0.5f64.sqrt() } else { 1.0 };
        let kos = |x: usize, u: usize| ((2 * x + 1) as f64 * u as f64 * PI / 16.0).cos();
        std::array::from_fn(|i| {
            let (x, y) = (i % 8, i / 8);
            let clen = |j: usize| {
                let (u, v) = (j % 8, j / 8);
                c(u) * c(v) * f64::from(k[j]) * kos(x, u) * kos(y, v) / 4.0
            };
            (0..64).map(clen).sum()
        })
    }

    #[test]
    fn polovica_nahor() {
        let plocha = |dc| {
            let mut k = [0; 64];
            k[0] = dc;
            spatna_nahor(&k)[9]
        };
        assert_eq!([4, 12, -4, -12, 5].map(plocha), [1, 2, 0, -1, 1]);
    }

    #[test]
    fn zaokruhlena_presna_hodnota() {
        let mut s = 7u32;
        let mut nahodne = move |rozsah: i32| {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (s >> 8).cast_signed() % (2 * rozsah + 1) - rozsah
        };
        for i in 0..3_000 {
            let rozsah = [5, 300, 2_047][i % 3];
            let vsetky = i % 2 == 0;
            let k: [i16; 64] =
                std::array::from_fn(|j| if vsetky || j < 6 { nahodne(rozsah) as i16 } else { 0 });
            for ((v, h), p) in spatna(&k).iter().zip(spatna_nahor(&k)).zip(vzorec(&k)) {
                assert!(
                    (f64::from(*v) - p).abs() < 0.502 && (f64::from(h) - p).abs() < 0.502,
                    "{v} {h} a {p}"
                );
            }
        }
    }
}
