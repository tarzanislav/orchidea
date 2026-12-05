//! **Generátor HF** – výťah kap. 8 (ES 201 980 kap. 5.6.2.6). Pre každé zdrojové nízke pásmo QMF sa odhadne
//! predikcia 2. rádu kovariančnou metódou (koeficienty `α0`, `α1`), chirp `bwFac` podľa režimu inverznej filtrácie
//! (`invf_mode`) určí, koľko z predikcie sa odčíta, a záplaty skopírujú pásma nahor:
//! `X_High(k, l) = X_Low(p, l) + bwFac·α0(p)·X_Low(p, l−1) + bwFac²·α1(p)·X_Low(p, l−2)`.
//!
//! **[H] hodnoty, ktoré ES neuvádza** (výťah kap. 8, 14 bod 10): tabuľka `newBw` ([`NOVE_BW`]), horná hranica
//! `bwFac` ([`MAX_BW`]) a časové posuny (`tHFGen`, `tHFAdj`) – posuny určuje volajúci cez rozsahy indexov. Rozhodne
//! text MPEG alebo FFmpeg ako rozhodca.

use super::frekvencie::{Tabulky, Zaplaty};
use super::qmf::{Komplex, PASIEM_ANALYZY, PASIEM_SYNTEZY};
use crate::tabulky::sbr::{CHIRP_NARAST, CHIRP_POKLES, CHIRP_PRAH, EPS_INV, HRANICA_ALFA};

/// Koeficienty predikcie 2. rádu jedného nízkeho pásma.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Predikcia {
    pub a0: Komplex,
    pub a1: Komplex,
}

/// Komplexné číslo v `f64` pre súčty kovariancie.
#[derive(Debug, Clone, Copy, Default)]
struct K64 {
    re: f64,
    im: f64,
}

impl K64 {
    fn z(x: Komplex) -> K64 {
        K64 { re: f64::from(x.re), im: f64::from(x.im) }
    }
    /// `a·conj(b)`
    fn krat_zdr(a: K64, b: K64) -> K64 {
        K64 { re: a.re * b.re + a.im * b.im, im: a.im * b.re - a.re * b.im }
    }
    fn krat(a: K64, b: K64) -> K64 {
        K64 { re: a.re * b.re - a.im * b.im, im: a.re * b.im + a.im * b.re }
    }
    fn plus(a: K64, b: K64) -> K64 {
        K64 { re: a.re + b.re, im: a.im + b.im }
    }
    fn minus(a: K64, b: K64) -> K64 {
        K64 { re: a.re - b.re, im: a.im - b.im }
    }
    fn zdr(self) -> K64 {
        K64 { re: self.re, im: -self.im }
    }
    fn abs(self) -> f64 {
        self.re.hypot(self.im)
    }
    fn deleno(self, d: f64) -> K64 {
        K64 { re: self.re / d, im: self.im / d }
    }
    fn do_f32(self) -> Komplex {
        Komplex::new(self.re as f32, self.im as f32)
    }
}

/// Predikcia pásma `pasmo` z kovariancie `φ(i,j) = Σ_n X(n−i)·conj(X(n−j))` cez `n` v `rozsah` (indexy do `x_low`,
/// začiatok ≥ 2). `d = 0` alebo `φ(1,1) = 0` dá nulové koeficienty; `|α| ≥ 4` vynuluje oba (kap. 5.6.2.6).
pub fn predikcia(
    x_low: &[[Komplex; PASIEM_ANALYZY]],
    pasmo: usize,
    rozsah: std::ops::Range<usize>,
) -> Predikcia {
    debug_assert!(rozsah.start >= 2);
    let mut phi = [[K64::default(); 3]; 3];
    for n in rozsah {
        let x = [K64::z(x_low[n][pasmo]), K64::z(x_low[n - 1][pasmo]), K64::z(x_low[n - 2][pasmo])];
        for (i, xi) in x.iter().enumerate() {
            for j in 1..3 {
                phi[i][j] = K64::plus(phi[i][j], K64::krat_zdr(*xi, x[j]));
            }
        }
    }
    let (p01, p02, p11, p12, p22) = (phi[0][1], phi[0][2], phi[1][1].re, phi[1][2], phi[2][2].re);
    let d = p22 * p11 - (p12.re * p12.re + p12.im * p12.im) / (1.0 + EPS_INV);
    let a1 = if d != 0.0 {
        K64::minus(K64::krat(p01, p12), K64::krat(p02, K64 { re: p11, im: 0.0 })).deleno(d)
    } else {
        K64::default()
    };
    let a0 = if p11 != 0.0 { K64::plus(p01, K64::krat(a1, p12.zdr())).deleno(-p11) } else { K64::default() };
    if a0.abs() >= HRANICA_ALFA || a1.abs() >= HRANICA_ALFA {
        return Predikcia::default();
    }
    Predikcia { a0: a0.do_f32(), a1: a1.do_f32() }
}

/// Režim inverznej filtrácie (`invf_mode`, 2 bity): 0 žiadna, 1 nízka, 2 stredná, 3 silná.
pub type RezimInvf = u8;

/// **[H, výťah kap. 8 – z pamäti]** `newBw[predošlý][súčasný]` podľa `invf_mode`.
pub const NOVE_BW: [[f32; 4]; 4] =
    [[0.0, 0.6, 0.9, 0.98], [0.6, 0.75, 0.9, 0.98], [0.0, 0.75, 0.9, 0.98], [0.0, 0.75, 0.9, 0.98]];

/// **[H]** Horná hranica `bwFac` v MPEG (výťah kap. 8).
pub const MAX_BW: f32 = 0.996_093_75;

/// Chirp jedného šumového pásma: z režimu teraz a v predošlom rámci a predošlého `bwFac′` (na začiatku 0).
pub fn chirp(teraz: RezimInvf, predtym: RezimInvf, bw_predtym: f32) -> f32 {
    let nove = NOVE_BW[usize::from(predtym & 3)][usize::from(teraz & 3)];
    let [a, b] = if nove < bw_predtym { CHIRP_POKLES } else { CHIRP_NARAST };
    let temp = a as f32 * nove + b as f32 * bw_predtym;
    if temp < CHIRP_PRAH as f32 { 0.0 } else { temp.min(MAX_BW) }
}

/// Šumové pásmo, do ktorého patrí kanál `k` (hranice `t.sumove`); mimo rozsah posledné.
pub fn sumove_pasmo(t: &Tabulky, k: i32) -> usize {
    let n = t.sumove.len() - 1;
    (0..n).find(|&g| k < t.sumove[g + 1]).unwrap_or(n - 1)
}

/// Vygeneruje vysoké pásmo pre časové indexy `rozsah` (rovnaké indexy v `x_low` aj `x_high`, začiatok ≥ 2):
/// každá záplata skopíruje kanály `zaciatok … zaciatok + pocet − 1` na `kx + Σ predošlých … `, s predikciou zdroja
/// a `bwFac` šumového pásma cieľového kanála ([H] – výťah kap. 8). Ostatné kanály `x_high` nemení.
pub fn generuj(
    x_low: &[[Komplex; PASIEM_ANALYZY]],
    x_high: &mut [[Komplex; PASIEM_SYNTEZY]],
    pred: &[Predikcia],
    t: &Tabulky,
    z: &Zaplaty,
    bw: &[f32],
    rozsah: std::ops::Range<usize>,
) {
    debug_assert!(rozsah.start >= 2);
    let mut k = t.kx;
    for (&pocet, &zaciatok) in z.pocet.iter().zip(&z.zaciatok) {
        for x in 0..pocet {
            let (p, ciel) = ((zaciatok + x) as usize, k as usize);
            let g = bw[sumove_pasmo(t, k)];
            let Predikcia { a0, a1 } = pred[p];
            let (c0, c1) = (a0.krat(g), a1.krat(g * g));
            for l in rozsah.clone() {
                x_high[l][ciel] = x_low[l][p] + c0 * x_low[l - 1][p] + c1 * x_low[l - 2][p];
            }
            k += 1;
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::super::frekvencie::{f_master, k0, k2, odvodene, zaplaty};
    use super::*;

    /// Jednoduchý generátor pseudonáhodných čísel (len pre skúšky).
    fn sum(stav: &mut u32) -> f32 {
        *stav = stav.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (*stav >> 8) as f32 / (1u32 << 24) as f32 - 0.5
    }

    /// Proces AR(2) `X(n) = b1·X(n−1) + b2·X(n−2) + w(n)` – predikcia má dať `α0 ≈ −b1`, `α1 ≈ −b2`
    /// a vybieliť ho (zvyšok ≈ energia budiaceho šumu).
    #[test]
    fn predikcia_ar2() {
        // póly 0,7·e^(0,5i) a 0,5·e^(1,2i) (stabilný proces): b1 = p1 + p2, b2 = −p1·p2
        let (p1, p2) = (
            Komplex::new(0.7 * 0.5f32.cos(), 0.7 * 0.5f32.sin()),
            Komplex::new(0.5 * 1.2f32.cos(), 0.5 * 1.2f32.sin()),
        );
        let (b1, b2) = (p1 + p2, (p1 * p2).krat(-1.0));
        let mut x = vec![[Komplex::NULA; PASIEM_ANALYZY]; 4000];
        let mut s = 7u32;
        let mut e_w = 0.0f64;
        for n in 2..x.len() {
            let w = Komplex::new(sum(&mut s), sum(&mut s));
            e_w += f64::from(w.energia());
            x[n][5] = b1 * x[n - 1][5] + b2 * x[n - 2][5] + w;
        }
        let p = predikcia(&x, 5, 100..4000);
        let blizko = |a: Komplex, b: Komplex| (a - b).energia().sqrt() < 0.03;
        assert!(blizko(p.a0, b1.krat(-1.0)), "{p:?}");
        assert!(blizko(p.a1, b2.krat(-1.0)), "{p:?}");
        let (mut e_x, mut e_r) = (0.0f64, 0.0f64);
        for n in 100..4000 {
            let r = x[n][5] + p.a0 * x[n - 1][5] + p.a1 * x[n - 2][5];
            e_x += f64::from(x[n][5].energia());
            e_r += f64::from(r.energia());
        }
        assert!(e_r < e_x / 3.0 && e_r < 1.05 * e_w * 3900.0 / 3998.0, "x {e_x}, zvyšok {e_r}, šum {e_w}");
        // ticho → nulové koeficienty; ostatné pásma netknuté
        assert_eq!(predikcia(&x, 6, 2..50), Predikcia::default());
    }

    /// Takmer deterministický signál s pólmi mimo jednotkovej kružnice by dal `|α| ≥ 4` → nuly.
    #[test]
    fn predikcia_hranica_alfa() {
        let mut x = vec![[Komplex::NULA; PASIEM_ANALYZY]; 40];
        for (n, r) in x.iter_mut().enumerate() {
            r[0] = Komplex::new(3f32.powi(n as i32 % 12), 0.0);
        }
        let p = predikcia(&x, 0, 2..12);
        assert!(p.a0.energia() < 16.0 && p.a1.energia() < 16.0, "{p:?}");
    }

    #[test]
    fn chirp_prechody() {
        assert_eq!(chirp(0, 0, 0.0), 0.0);
        // silná filtrácia z ticha: 0,90625·0,98 a potom sa blíži k 0,98
        let b1 = chirp(3, 0, 0.0);
        assert!((b1 - 0.888_125).abs() < 1e-6, "{b1}");
        let b2 = chirp(3, 3, b1);
        assert!(b2 > b1 && b2 < 0.98);
        // pokles: 0,75·nové + 0,25·predošlé; pod 1/64 → 0
        let b3 = chirp(1, 3, 0.98);
        assert!((b3 - (0.75 * 0.75 + 0.25 * 0.98)).abs() < 1e-6, "{b3}");
        assert_eq!(chirp(0, 3, 0.05), 0.0);
        assert!((chirp(1, 0, 0.0) - 0.90625 * 0.6).abs() < 1e-6);
        assert!(chirp(3, 3, 1.0) <= MAX_BW);
    }

    #[test]
    fn generovanie_zaplatami() {
        let fs = 44_100;
        let k0 = k0(fs, 5);
        let k2 = k2(fs, 9, k0);
        let t = odvodene(f_master(k0, k2, 2, true).unwrap(), 1, 2, k2).unwrap();
        let z = zaplaty(&t, k0, fs).unwrap();
        let mut x_low = vec![[Komplex::NULA; PASIEM_ANALYZY]; 20];
        for (l, r) in x_low.iter_mut().enumerate() {
            for (k, v) in r.iter_mut().enumerate() {
                *v = Komplex::new(k as f32 + 0.01 * l as f32, -(l as f32));
            }
        }
        let mut x_high = vec![[Komplex::new(9.0, 9.0); PASIEM_SYNTEZY]; 20];
        let pred =
            vec![Predikcia { a0: Komplex::new(0.5, 0.0), a1: Komplex::new(0.25, 0.0) }; PASIEM_ANALYZY];
        let nq = t.sumove.len() - 1;
        // bwFac = 0 → čistá kópia podľa záplat
        generuj(&x_low, &mut x_high, &pred, &t, &z, &vec![0.0; nq], 2..20);
        let mut k = t.kx as usize;
        for (&pocet, &zaciatok) in z.pocet.iter().zip(&z.zaciatok) {
            for x in 0..pocet as usize {
                for l in 2..20 {
                    assert_eq!(x_high[l][k], x_low[l][zaciatok as usize + x]);
                }
                k += 1;
            }
        }
        assert_eq!(k as i32, t.kx + t.m);
        assert_eq!(x_high[5][t.kx as usize - 1], Komplex::new(9.0, 9.0), "pod kx netknuté");
        assert_eq!(x_high[1][t.kx as usize], Komplex::new(9.0, 9.0), "mimo rozsah netknuté");
        // bwFac = 1 → pridá α0·X(l−1) + α1·X(l−2)
        generuj(&x_low, &mut x_high, &pred, &t, &z, &vec![1.0; nq], 2..20);
        let p = z.zaciatok[0] as usize;
        let ocak = x_low[7][p] + x_low[6][p].krat(0.5) + x_low[5][p].krat(0.25);
        assert!((x_high[7][t.kx as usize] - ocak).energia() < 1e-8);
        assert_eq!(sumove_pasmo(&t, t.kx), 0);
        assert_eq!(sumove_pasmo(&t, t.kx + t.m - 1), nq - 1);
    }
}
