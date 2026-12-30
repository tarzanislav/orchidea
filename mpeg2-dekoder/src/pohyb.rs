// SPDX-License-Identifier: Apache-2.0
//! Predikcia pohybu s presnosťou na pol bodu (H.262, 7.6.4).

use crate::obraz::Rovina;

/// Predloha: rovina, prípadne len jej jedno pole.
#[derive(Debug, Clone, Copy)]
pub struct Predloha<'a> {
    pub rovina: &'a Rovina,
    /// `Some(0)` = len horné pole, `Some(1)` = dolné
    pub pole: Option<usize>,
}

/// Kde blok leží a kam ukazuje vektor (v polbodoch).
#[derive(Debug, Clone, Copy)]
pub struct Blok {
    pub x: usize,
    /// riadok v poli, keď je predlohou pole
    pub y: usize,
    pub sirka: usize,
    pub vyska: usize,
    pub vektor: [i32; 2],
    /// medzihodnoty zaokrúhli nadol (len MPEG-4)
    pub nadol: bool,
}

/// Priemer; `hore` = 1 zaokrúhli nahor.
#[inline(always)]
pub fn priemer(a: u8, b: u8, hore: u16) -> u8 {
    ((u16::from(a) + u16::from(b) + hore) >> 1) as u8
}

/// Štyri rohy; `a` a `b` sú susedné riadky dlhšie o jeden bod.
#[inline(always)]
fn stred(a: &[u8], b: &[u8], x: usize, hore: u16) -> u8 {
    ((u16::from(a[x]) + u16::from(a[x + 1]) + u16::from(b[x]) + u16::from(b[x + 1]) + 1 + hore) >> 2) as u8
}

/// Napíše predikciu do `ciel` s krokom riadkov `krok`; `spriemeruj` = druhá predloha k tomu, čo tam už je.
pub fn predikuj(p: Predloha, b: Blok, ciel: &mut [u8], krok: usize, spriemeruj: bool) {
    match b.sirka {
        16 => riadky::<16, 17>(p, b, ciel, krok, spriemeruj),
        _ => riadky::<8, 9>(p, b, ciel, krok, spriemeruj),
    }
}

fn riadky<const N: usize, const M: usize>(
    p: Predloha,
    b: Blok,
    ciel: &mut [u8],
    krok: usize,
    spriemeruj: bool,
) {
    let r = p.rovina;
    let (od, skok) = p.pole.map_or((0, 1), |f| (f as i32, 2));
    let [vx, vy] = b.vektor;
    let (x, y) = (b.x as i32 + (vx >> 1), b.y as i32 + (vy >> 1));
    // za okrajom sa opakuje krajný bod snímky, aj keď je predlohou pole. V MPEG-2 tam ukáže len poškodený tok
    let posledny = r.vyska as i32 - 1;
    let riadok = |i: i32| -> [u8; M] {
        let zaciatok = (od + skok * (y + i)).clamp(0, posledny) as usize * r.sirka;
        let z = &r.v[zaciatok..zaciatok + r.sirka];
        let v_obraze = usize::try_from(x).ok().and_then(|x| z.get(x..)?.first_chunk::<M>());
        match v_obraze {
            Some(s) => *s,
            None => std::array::from_fn(|j| z[(x + j as i32).clamp(0, r.sirka as i32 - 1) as usize]),
        }
    };
    let hore = u16::from(!b.nadol);
    let mut nad = riadok(0);
    for (i, c) in ciel.chunks_mut(krok).take(b.vyska).enumerate() {
        let pod = if vy & 1 == 1 || i + 1 < b.vyska { riadok(i as i32 + 1) } else { nad };
        let nove: [u8; N] = match (vx & 1, vy & 1) {
            (0, 0) => std::array::from_fn(|x| nad[x]),
            (1, 0) => std::array::from_fn(|x| priemer(nad[x], nad[x + 1], hore)),
            (0, _) => std::array::from_fn(|x| priemer(nad[x], pod[x], hore)),
            _ => std::array::from_fn(|x| stred(&nad, &pod, x, hore)),
        };
        if let Some(c) = c.first_chunk_mut::<N>() {
            *c = if spriemeruj { std::array::from_fn(|x| priemer(c[x], nove[x], 1)) } else { nove };
        }
        nad = pod;
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn polbody_a_okraj() {
        let v = (0..32 * 32).map(|i| (i % 32 * 4 + i / 32 * 2) as u8).collect();
        let r = Rovina { v, sirka: 32, vyska: 32 };
        let daj = |pole, vektor| {
            let mut c = [0; 64];
            let b = Blok { x: 8, y: 8, sirka: 8, vyska: 8, vektor, nadol: false };
            predikuj(Predloha { rovina: &r, pole }, b, &mut c, 8, false);
            (c[0], c[7], c[56])
        };
        assert_eq!(daj(None, [0, 0]), (48, 76, 62));
        assert_eq!(daj(None, [-3, 0]), (42, 70, 56));
        assert_eq!(daj(None, [1, 5]), (55, 83, 69));
        // riadky poľa sú v snímke od seba dva
        assert_eq!(daj(Some(1), [0, 0]), (66, 94, 94));
        assert_eq!(daj(Some(0), [0, -1]), (62, 90, 90));
        // ďaleko za okrajom ostane posledný bod
        assert_eq!(daj(None, [900, 0]), (140, 140, 154));
        assert_eq!(daj(None, [-900, -900]), (0, 0, 0));
        let mut c = [100; 64];
        predikuj(
            Predloha { rovina: &r, pole: None },
            Blok { x: 8, y: 8, sirka: 8, vyska: 8, vektor: [0, 0], nadol: false },
            &mut c,
            8,
            true,
        );
        assert_eq!(c[0], 74);
    }
}
