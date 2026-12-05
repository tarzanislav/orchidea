//! **Hybridná banka 10/20** – SP-040428 kap. 8.6.1.3, obr. 8.3, tab. 8.10–8.11 (výťah kap. 12.5). Pásmo QMF 0 sa
//! rozdelí 8 filtrami typu A (`Q = 8`, komplexná modulácia), pásma 1 a 2 po 2 filtroch typu B (`Q = 2`, kosínus);
//! z pásma 0 vznikne 6 pod-pásiem (`G2 + G5`, `G3 + G4` sa sčítajú), spolu 10 hybridných pod-pásiem; pásma QMF
//! 3–63 sú pod-pásma 10–70. Filtre majú lineárnu fázu s oneskorením 6 podvzorkov; v HE-AAC sa vstup berie
//! o 6 podvzorkov dopredu (príloha 8.A.3), takže hybridná banka oneskorenie nepridáva. Syntéza = súčet pod-pásiem.

use crate::sbr::qmf::Komplex;
use crate::tabulky::ps::{DLZKA_PROTOTYPU, ONESKORENIE_HYBRIDU, PROTOTYP_20_Q2, PROTOTYP_20_Q8};

/// Počet hybridných pod-pásiem z pásiem QMF 0–2.
pub const HYBRIDNYCH: usize = 10;
/// Pásiem QMF, ktoré sa delia.
pub const DELENYCH_QMF: usize = 3;
/// Podvzorkov dopredu potrebných na vstupe (oneskorenie filtrov).
pub const DOPREDU: usize = ONESKORENIE_HYBRIDU;

/// Analýza hybridnej banky so stavom (posledných 6 podvzorkov pásiem 0–2 z predošlého rámca).
#[derive(Debug, Clone)]
pub struct HybridnaBanka {
    /// filtre `[pod-pásmo][koeficient]` pre pásmo 0 (8 typu A) a pásma 1, 2 (2 typu B)
    typ_a: [[Komplex; DLZKA_PROTOTYPU]; 8],
    typ_b: [[f32; DLZKA_PROTOTYPU]; 2],
    /// história vstupu: `[pásmo][j]`, j = 0 … 5 (najstarší prvý)
    historia: [[Komplex; DOPREDU]; DELENYCH_QMF],
}

impl Default for HybridnaBanka {
    fn default() -> Self {
        Self::nova()
    }
}

impl HybridnaBanka {
    pub fn nova() -> HybridnaBanka {
        let mut typ_a = [[Komplex::NULA; DLZKA_PROTOTYPU]; 8];
        for (q, f) in typ_a.iter_mut().enumerate() {
            for (n, c) in f.iter_mut().enumerate() {
                let uhol = 2.0 * std::f64::consts::PI / 8.0 * (q as f64 + 0.5) * (n as f64 - 6.0);
                *c = Komplex::new(
                    (PROTOTYP_20_Q8[n] * orchidea_jadro::matematika::cos(uhol)) as f32,
                    (PROTOTYP_20_Q8[n] * orchidea_jadro::matematika::sin(uhol)) as f32,
                );
            }
        }
        let mut typ_b = [[0f32; DLZKA_PROTOTYPU]; 2];
        for (q, f) in typ_b.iter_mut().enumerate() {
            for (n, c) in f.iter_mut().enumerate() {
                let uhol = 2.0 * std::f64::consts::PI / 2.0 * q as f64 * (n as f64 - 6.0);
                *c = (PROTOTYP_20_Q2[n] * orchidea_jadro::matematika::cos(uhol)) as f32;
            }
        }
        HybridnaBanka { typ_a, typ_b, historia: [[Komplex::NULA; DOPREDU]; DELENYCH_QMF] }
    }

    pub fn vynuluj(&mut self) {
        self.historia = [[Komplex::NULA; DOPREDU]; DELENYCH_QMF];
    }

    /// Analýza rámca: `vstup[p][j]` = pásmo QMF `p` (0–2), podvzorky `j = 0 … n + 5` (n výstupných a 6 dopredu);
    /// `vystup[k][n]` = hybridné pod-pásma 0–9. História sa posunie o `n`.
    pub fn analyza(&mut self, vstup: &[Vec<Komplex>; DELENYCH_QMF], vystup: &mut [Vec<Komplex>; HYBRIDNYCH]) {
        let n_vyst = vstup[0].len() - DOPREDU;
        for v in vystup.iter_mut() {
            v.clear();
            v.resize(n_vyst, Komplex::NULA);
        }
        for (p, vp) in vstup.iter().enumerate() {
            // rozšírený vstup: história (6) + rámec s predstihom
            let ext: Vec<Komplex> = self.historia[p].iter().chain(vp.iter()).copied().collect();
            for n in 0..n_vyst {
                // výstup v čase n: Σ_t G(t)·x(n + 6 − t), x(j) = ext[j + 6]
                let x = |t: usize| ext[n + 2 * DOPREDU - t];
                if p == 0 {
                    let mut g = [Komplex::NULA; 8];
                    for (q, gq) in g.iter_mut().enumerate() {
                        for t in 0..DLZKA_PROTOTYPU {
                            *gq = *gq + self.typ_a[q][t] * x(t);
                        }
                    }
                    let k = [g[6], g[7], g[0], g[1], g[2] + g[5], g[3] + g[4]];
                    for (i, v) in k.iter().enumerate() {
                        vystup[i][n] = *v;
                    }
                } else {
                    let mut g = [Komplex::NULA; 2];
                    for (q, gq) in g.iter_mut().enumerate() {
                        for t in 0..DLZKA_PROTOTYPU {
                            *gq = *gq + x(t).krat(self.typ_b[q][t]);
                        }
                    }
                    let (a, b) = if p == 1 { (6, 7) } else { (8, 9) };
                    // pásmo 1: G1 → s6, G0 → s7; pásmo 2: G0 → s8, G1 → s9 (obr. 8.3)
                    if p == 1 {
                        vystup[a][n] = g[1];
                        vystup[b][n] = g[0];
                    } else {
                        vystup[a][n] = g[0];
                        vystup[b][n] = g[1];
                    }
                }
            }
            // história = posledných 6 podvzorkov rámca (bez predstihu)
            self.historia[p].copy_from_slice(&vp[n_vyst - DOPREDU..n_vyst]);
        }
    }
}

/// Syntéza: súčet hybridných pod-pásiem späť do pásiem QMF 0–2.
pub fn synteza(s: &[Komplex; HYBRIDNYCH]) -> [Komplex; DELENYCH_QMF] {
    let mut q0 = Komplex::NULA;
    for v in &s[..6] {
        q0 = q0 + *v;
    }
    [q0, s[6] + s[7], s[8] + s[9]]
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Súčet pod-pásiem každého pásma QMF = vstup bez oneskorenia (vstup o 6 dopredu); cez hranicu rámcov tiež.
    #[test]
    #[allow(clippy::needless_range_loop)]
    fn analyza_a_synteza_bez_oneskorenia() {
        let mut h = HybridnaBanka::nova();
        let signal = |p: usize, j: usize| {
            let t = j as f32;
            Komplex::new((0.3 * t + p as f32).sin(), (0.17 * t * (p + 1) as f32).cos())
        };
        let mut vystup: [Vec<Komplex>; HYBRIDNYCH] = Default::default();
        for r in 0..3 {
            let vstup: [Vec<Komplex>; DELENYCH_QMF] =
                std::array::from_fn(|p| (0..32 + DOPREDU).map(|j| signal(p, 32 * r + j)).collect());
            h.analyza(&vstup, &mut vystup);
            if r == 0 {
                continue; // prvý rámec má nulovú históriu
            }
            for n in 0..32 {
                let s: [Komplex; HYBRIDNYCH] = std::array::from_fn(|k| vystup[k][n]);
                let q = synteza(&s);
                for (p, x) in q.iter().enumerate() {
                    let ocak = signal(p, 32 * r + n);
                    assert!((*x - ocak).energia() < 1e-8, "rámec {r}, n {n}, pásmo {p}: {x:?} vs {ocak:?}");
                }
            }
        }
    }

    /// Pod-pásma pásma 0 delia spektrum: komplexná exponenciála s kladnou frekvenciou ide najmä do jedného.
    #[test]
    fn selektivita_pod_pasiem() {
        let mut h = HybridnaBanka::nova();
        // frekvencia v strede filtra q = 1 (G1 → s3): ω = 2π/8·1,5
        let w = 2.0 * std::f32::consts::PI / 8.0 * 1.5;
        let vstup: [Vec<Komplex>; DELENYCH_QMF] = std::array::from_fn(|p| {
            (0..32 + DOPREDU)
                .map(|j| {
                    if p == 0 {
                        Komplex::new((w * j as f32).cos(), (w * j as f32).sin())
                    } else {
                        Komplex::NULA
                    }
                })
                .collect()
        });
        let mut vystup: [Vec<Komplex>; HYBRIDNYCH] = Default::default();
        h.analyza(&vstup, &mut vystup);
        let e: Vec<f32> = (0..6).map(|k| vystup[k][20..32].iter().map(|v| v.energia()).sum()).collect();
        let max = e.iter().cloned().fold(0.0, f32::max);
        assert_eq!(e.iter().position(|&x| x == max), Some(3), "{e:?}");
        assert!(e.iter().enumerate().all(|(k, &x)| k == 3 || x < 0.3 * max), "{e:?}");
    }
}
