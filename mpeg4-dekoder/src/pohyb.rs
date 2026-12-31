// SPDX-License-Identifier: Apache-2.0
//! Predikcia pohybu s presnosťou na štvrť bodu (ISO/IEC 14496-2, 7.6.2.2). Na polbody je v balíku MPEG-2.

use orchidea_mpeg2_dekoder::spolocne::{Blok, Predloha, predikuj, priemer};

/// Napíše predikciu do `ciel` s krokom riadkov `krok`; vektor je v štvrťbodoch, `spriemeruj` = druhá predloha k tomu,
/// čo tam už je.
pub fn stvrtbody(p: Predloha, b: Blok, ciel: &mut [u8], krok: usize, spriemeruj: bool) {
    if b.vektor.iter().all(|v| v & 3 == 0) {
        return predikuj(p, Blok { vektor: b.vektor.map(|v| v >> 1), ..b }, ciel, krok, spriemeruj);
    }
    match b.sirka {
        16 => blok::<16, 17>(p, b, ciel, krok, spriemeruj),
        _ => blok::<8, 9>(p, b, ciel, krok, spriemeruj),
    }
}

/// Hodnota v polovici medzi štvrtou a piatou vzorkou z ôsmich.
#[inline(always)]
fn polovica(v: [u8; 8], zaokruhli: i32) -> u8 {
    let v = v.map(i32::from);
    let s = 20 * (v[3] + v[4]) - 6 * (v[2] + v[5]) + 3 * (v[1] + v[6]) - (v[0] + v[7]);
    ((s + zaokruhli) >> 5).clamp(0, 255) as u8
}

/// Filter smie použiť len vzorky bloku (posledná má číslo `n`), za okrajom sa zrkadlia.
#[inline(always)]
fn zrkadlo(i: i32, n: i32) -> usize {
    (if i < 0 {
        -1 - i
    } else if i > n {
        2 * n + 1 - i
    } else {
        i
    }) as usize
}

/// `N` = šírka bloku, `M` = `N` + 1.
fn blok<const N: usize, const M: usize>(
    p: Predloha,
    b: Blok,
    ciel: &mut [u8],
    krok: usize,
    spriemeruj: bool,
) {
    let r = p.rovina;
    let (od, skok) = p.pole.map_or((0, 1), |f| (f as i32, 2));
    let [dx, dy] = b.vektor.map(|v| v & 3);
    let (x, y) = (b.x as i32 + (b.vektor[0] >> 2), b.y as i32 + (b.vektor[1] >> 2));
    let zaokruhli = 16 - i32::from(b.nadol);
    let hore = u16::from(!b.nadol);
    let nacitaj = |i: usize| -> [u8; M] {
        let zaciatok = (od + skok * (y + i as i32)).clamp(0, r.vyska as i32 - 1) as usize * r.sirka;
        let z = &r.v[zaciatok..zaciatok + r.sirka];
        match usize::try_from(x).ok().and_then(|x| z.get(x..)?.first_chunk::<M>()) {
            Some(s) => *s,
            None => std::array::from_fn(|j| z[(x + j as i32).clamp(0, r.sirka as i32 - 1) as usize]),
        }
    };
    // vodorovne: riadky bloku, pri zvislom posune o jeden viac
    let vodorovne = |s: &[u8; M]| -> [u8; N] {
        if dx == 0 {
            return std::array::from_fn(|i| s[i]);
        }
        let siroky: [u8; 24] =
            std::array::from_fn(|j| s[zrkadlo((j as i32 - 3).min(N as i32 + 3), N as i32)]);
        let pol: [u8; N] =
            std::array::from_fn(|i| polovica(std::array::from_fn(|j| siroky[i + j]), zaokruhli));
        match dx {
            1 => std::array::from_fn(|i| priemer(pol[i], s[i], hore)),
            3 => std::array::from_fn(|i| priemer(pol[i], s[i + 1], hore)),
            _ => pol,
        }
    };
    let mut z = [[0u8; N]; 17];
    let vyska = b.vyska.min(16);
    for (i, z) in z.iter_mut().enumerate().take(vyska + usize::from(dy != 0)) {
        *z = vodorovne(&nacitaj(i));
    }
    for (i, c) in ciel.chunks_mut(krok).take(vyska).enumerate() {
        let nove: [u8; N] = if dy == 0 {
            z[i]
        } else {
            let okolo: [&[u8; N]; 8] = std::array::from_fn(|j| &z[zrkadlo((i + j) as i32 - 3, vyska as i32)]);
            let pol: [u8; N] = std::array::from_fn(|x| polovica(okolo.map(|r| r[x]), zaokruhli));
            match dy {
                1 => std::array::from_fn(|x| priemer(pol[x], z[i][x], hore)),
                3 => std::array::from_fn(|x| priemer(pol[x], z[i + 1][x], hore)),
                _ => pol,
            }
        };
        if let Some(c) = c.first_chunk_mut::<N>() {
            *c = if spriemeruj { std::array::from_fn(|x| priemer(c[x], nove[x], 1)) } else { nove };
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_mpeg2_dekoder::obraz::Rovina;

    #[test]
    fn stvrtbody_na_ploche_a_na_hrane() {
        // zľava nadol rastúca plocha: medzihodnoty sú priemery
        let r = Rovina {
            v: (0..32 * 32).map(|i| (i % 32 * 4 + i / 32 * 2) as u8).collect(),
            sirka: 32,
            vyska: 32,
        };
        let daj = |vektor, nadol| {
            let mut c = [0; 64];
            let b = Blok { x: 8, y: 8, sirka: 8, vyska: 8, vektor, nadol };
            stvrtbody(Predloha { rovina: &r, pole: None }, b, &mut c, 8, false);
            c[27]
        };
        // bod (11, 11) má hodnotu 66
        assert_eq!([daj([0, 0], false), daj([4, 4], false), daj([-8, 0], false)], [66, 72, 58]);
        assert_eq!([daj([2, 0], false), daj([1, 0], false), daj([3, 0], false)], [68, 67, 69]);
        assert_eq!(
            [daj([0, 2], false), daj([0, 1], false), daj([0, 1], true), daj([0, 3], false)],
            [67, 67, 66, 68]
        );
        assert_eq!(daj([2, 2], false), 69);
        assert_eq!(
            [zrkadlo(-3, 8), zrkadlo(-1, 8), zrkadlo(8, 8), zrkadlo(9, 8), zrkadlo(11, 8)],
            [2, 0, 8, 8, 6]
        );
    }
}
