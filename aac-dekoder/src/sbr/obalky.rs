//! **Obálky a šumové prahy SBR** – výťah kap. 7 (ES 201 980 kap. 5.6.2.5; WG11 N5203 kap. 5.3). Z prečítaných
//! rozdielov (Huffman, prvá hodnota pevným počtom bitov) vzniknú celočíselné hodnoty `E(k, l)` a `Q(k, l)`
//! a z nich energie `E_Orig` a pomery šumu `Q_Orig`.
//!
//! - Rozdiel vo frekvencii: kumulatívny súčet od prvej hodnoty.
//! - Rozdiel v čase: k predošlej obálke (pri prvej obálke rámca k poslednej z predošlého rámca); pri inom
//!   rozlíšení sa pásma mapujú cez frekvenčné tabuľky.
//! - Pri väzbe kanálov sa rozdiely druhého kanála (vyváženie) násobia [`KROK_VYVAZENIA`] (N5203 kap. 5.3.4).
//!
//! **[H]** Ak predošlá obálka nesedí s tabuľkami (napr. po resete hlavičky), berie sa ako nulová.

use super::frekvencie::Tabulky;
use crate::tabulky::sbr::{
    KROK_VYVAZENIA, POSUN_SUMOVEHO_PRAHU, POSUN_VYVAZENIA_OBALKY, POSUN_VYVAZENIA_SUMU,
};

/// Jedna obálka v toku: rozdiel v čase (`dt_env = 1`), rozlíšenie (`freq_res`: `true` = vysoké) a prečítané rozdiely
/// (dĺžka `NLow` alebo `NHigh`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rozdiely {
    pub v_case: bool,
    pub vysoke: bool,
    pub hodnoty: Vec<i32>,
}

/// Stav medzi rámcami pre jeden kanál: posledná obálka (s rozlíšením) a posledný šumový prah.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StavObaliek {
    pub obalka: Vec<i32>,
    pub vysoke: bool,
    pub sum: Vec<i32>,
}

impl StavObaliek {
    /// Reset (nový tok, zmena tabuliek).
    pub fn vynuluj(&mut self) {
        *self = StavObaliek::default();
    }
}

/// Hodnota predošlej obálky pre pásmo `k` pri rozlíšení `vysoke` (mapovanie cez tabuľky, výťah kap. 7.1).
pub(crate) fn z_predoslej(t: &Tabulky, pred: &[i32], pred_vysoke: bool, vysoke: bool, k: usize) -> i32 {
    let ocak = if pred_vysoke { t.vysoke.len() - 1 } else { t.nizke.len() - 1 };
    if pred.len() != ocak {
        return 0;
    }
    if pred_vysoke == vysoke {
        return pred[k];
    }
    if !vysoke {
        // teraz nízke, predtým vysoké: i(k) s fTableHigh(i) = fTableLow(k)
        let f = t.nizke[k];
        return t.vysoke.iter().position(|&x| x == f).map_or(0, |i| pred[i.min(pred.len() - 1)]);
    }
    // teraz vysoké, predtým nízke: fTableLow(i) ≤ fTableHigh(k) < fTableLow(i+1)
    let f = t.vysoke[k];
    let i = t.nizke.windows(2).position(|w| w[0] <= f && f < w[1]).unwrap_or(pred.len() - 1);
    pred[i]
}

/// Dekóduje obálky jedného kanála v rámci; `vyvazenie` = druhý kanál pri väzbe (rozdiely × 2). Aktualizuje stav.
pub fn dekoduj_obalky(
    stav: &mut StavObaliek,
    t: &Tabulky,
    obalky: &[Rozdiely],
    vyvazenie: bool,
) -> Vec<Vec<i32>> {
    let krok = if vyvazenie { KROK_VYVAZENIA } else { 1 };
    let mut vysledok: Vec<Vec<i32>> = Vec::with_capacity(obalky.len());
    for o in obalky {
        let n = if o.vysoke { t.vysoke.len() - 1 } else { t.nizke.len() - 1 };
        let mut e = vec![0i32; n];
        let (pred, pred_vysoke) = match vysledok.last() {
            Some(p) => (p.as_slice(), obalky[vysledok.len() - 1].vysoke),
            None => (stav.obalka.as_slice(), stav.vysoke),
        };
        if o.v_case {
            for (k, e) in e.iter_mut().enumerate() {
                *e = z_predoslej(t, pred, pred_vysoke, o.vysoke, k)
                    + krok * o.hodnoty.get(k).copied().unwrap_or(0);
            }
        } else {
            let mut s = 0;
            for (e, d) in e.iter_mut().zip(&o.hodnoty) {
                s += krok * d;
                *e = s;
            }
        }
        vysledok.push(e);
    }
    if let (Some(p), Some(o)) = (vysledok.last(), obalky.last()) {
        stav.obalka = p.clone();
        stav.vysoke = o.vysoke;
    }
    vysledok
}

/// Dekóduje šumové prahy jedného kanála v rámci: `prahy[i] = (v_case, rozdiely)`, dĺžka `NQ`.
pub fn dekoduj_sum(
    stav: &mut StavObaliek,
    t: &Tabulky,
    prahy: &[(bool, Vec<i32>)],
    vyvazenie: bool,
) -> Vec<Vec<i32>> {
    let krok = if vyvazenie { KROK_VYVAZENIA } else { 1 };
    let nq = t.sumove.len() - 1;
    let mut vysledok: Vec<Vec<i32>> = Vec::with_capacity(prahy.len());
    for (v_case, d) in prahy {
        let mut q = vec![0i32; nq];
        if *v_case {
            let pred = vysledok.last().map_or(stav.sum.as_slice(), |p| p.as_slice());
            for (k, q) in q.iter_mut().enumerate() {
                let p = if pred.len() == nq { pred[k] } else { 0 };
                *q = p + krok * d.get(k).copied().unwrap_or(0);
            }
        } else {
            let mut s = 0;
            for (q, d) in q.iter_mut().zip(d) {
                s += krok * d;
                *q = s;
            }
        }
        vysledok.push(q);
    }
    if let Some(p) = vysledok.last() {
        stav.sum = p.clone();
    }
    vysledok
}

/// Krok obálky `amp`: 0,5 pri `amp_res = 0` (1,5 dB), 1 pri `amp_res = 1` (3,0 dB).
fn krok_amp(amp_res: bool) -> f64 {
    if amp_res { 1.0 } else { 0.5 }
}

/// `E_Orig = 64·2^(amp·E)` bez väzby kanálov.
pub fn energia_obalky(e: i32, amp_res: bool) -> f32 {
    (64.0 * (krok_amp(amp_res) * f64::from(e)).exp2()) as f32
}

/// `Q_Orig = 2^(NOISE_FLOOR_OFFSET − Q)` bez väzby kanálov.
pub fn pomer_sumu(q: i32) -> f32 {
    f64::from(POSUN_SUMOVEHO_PRAHU - q).exp2() as f32
}

/// Väzba kanálov: z úrovne `e0` a vyváženia `e1` energie `(ľavý, pravý)` –
/// `E_L = 64·2^(amp·E0 + 1)/(1 + 2^(amp·(P − E1)))`, `E_P = 64·2^(amp·E0 + 1)/(1 + 2^(amp·(E1 − P)))`,
/// `P` = posun vyváženia podľa `amp_res` (výťah kap. 7.2, zhodné s `UN_MAP = 2^−12`).
pub fn energia_vazby(e0: i32, e1: i32, amp_res: bool) -> (f32, f32) {
    let a = krok_amp(amp_res);
    let p = f64::from(POSUN_VYVAZENIA_OBALKY[amp_res as usize]);
    let spolu = 64.0 * (a * f64::from(e0) + 1.0).exp2();
    let x = (a * (f64::from(e1) - p)).exp2();
    ((spolu / (1.0 + 1.0 / x)) as f32, (spolu / (1.0 + x)) as f32)
}

/// Väzba kanálov pre šum: `Q_L = 2^(6 − Q0 + 1)/(1 + 2^(12 − Q1))`, `Q_P = 2^(6 − Q0 + 1)/(1 + 2^(Q1 − 12))`.
/// **[H]** Tvar zhodný s obálkou; ES píše „prevrátený“ tvar (výťah kap. 7.2) – rozhodne FFmpeg.
pub fn pomer_sumu_vazby(q0: i32, q1: i32) -> (f32, f32) {
    let spolu = f64::from(POSUN_SUMOVEHO_PRAHU - q0 + 1).exp2();
    let x = f64::from(q1 - POSUN_VYVAZENIA_SUMU).exp2();
    ((spolu / (1.0 + 1.0 / x)) as f32, (spolu / (1.0 + x)) as f32)
}

#[cfg(test)]
mod skusky {
    use super::super::frekvencie::{f_master, k0, k2, odvodene};
    use super::*;

    fn tabulky() -> Tabulky {
        let fs = 44_100;
        let k0 = k0(fs, 5);
        let k2 = k2(fs, 9, k0);
        odvodene(f_master(k0, k2, 2, true).unwrap(), 1, 2, k2).unwrap()
    }

    #[test]
    fn rozdiely_vo_frekvencii_a_v_case() {
        let t = tabulky();
        let (nh, nl) = (t.vysoke.len() - 1, t.nizke.len() - 1);
        let mut st = StavObaliek::default();
        let o = [
            Rozdiely {
                v_case: false,
                vysoke: true,
                hodnoty: (0..nh as i32).map(|k| if k == 0 { 40 } else { -1 }).collect(),
            },
            Rozdiely { v_case: true, vysoke: true, hodnoty: vec![2; nh] },
        ];
        let e = dekoduj_obalky(&mut st, &t, &o, false);
        assert_eq!(e[0][0], 40);
        assert_eq!(e[0][nh - 1], 40 - (nh as i32 - 1));
        assert!(e[1].iter().zip(&e[0]).all(|(a, b)| a - b == 2));
        assert_eq!((st.obalka.clone(), st.vysoke), (e[1].clone(), true));
        // ďalší rámec: nízke rozlíšenie v čase k vysokému z predošlého rámca (fTableHigh(i) = fTableLow(k))
        let o2 = [Rozdiely { v_case: true, vysoke: false, hodnoty: vec![0; nl] }];
        let e2 = dekoduj_obalky(&mut st, &t, &o2, false);
        for (k, &x) in e2[0].iter().enumerate() {
            let i = t.vysoke.iter().position(|&f| f == t.nizke[k]).unwrap();
            assert_eq!(x, e[1][i]);
        }
        // a späť na vysoké: pásmo k berie nízke pásmo, ktoré ho obsahuje
        let o3 = [Rozdiely { v_case: true, vysoke: true, hodnoty: vec![1; nh] }];
        let e3 = dekoduj_obalky(&mut st, &t, &o3, false);
        for (k, &x) in e3[0].iter().enumerate() {
            let f = t.vysoke[k];
            let i = (0..nl).find(|&i| t.nizke[i] <= f && f < t.nizke[i + 1]).unwrap();
            assert_eq!(x, e2[0][i] + 1);
        }
        // vyváženie: rozdiely × 2; po resete sa v čase pripočíta k nule
        st.vynuluj();
        let e4 = dekoduj_obalky(&mut st, &t, &o3, true);
        assert!(e4[0].iter().all(|&x| x == 2));
    }

    #[test]
    fn sumove_prahy() {
        let t = tabulky();
        let nq = t.sumove.len() - 1;
        let mut st = StavObaliek::default();
        let q = dekoduj_sum(&mut st, &t, &[(false, vec![5; nq]), (true, vec![-1; nq])], false);
        assert_eq!(q[0], (1..=nq as i32).map(|k| 5 * k).collect::<Vec<_>>());
        assert!(q[1].iter().zip(&q[0]).all(|(a, b)| a - b == -1));
        let q2 = dekoduj_sum(&mut st, &t, &[(true, vec![0; nq])], true);
        assert_eq!(q2[0], q[1]);
    }

    #[test]
    fn dekvantizacia() {
        assert_eq!(energia_obalky(0, false), 64.0);
        assert_eq!(energia_obalky(2, false), 128.0);
        assert_eq!(energia_obalky(2, true), 256.0);
        assert_eq!(pomer_sumu(6), 1.0);
        assert_eq!(pomer_sumu(8), 0.25);
        // vyváženie v strede: oba kanály rovnako, súčet = 2·64·2^(amp·E0)
        for amp in [false, true] {
            let p = POSUN_VYVAZENIA_OBALKY[amp as usize];
            let (l, r) = energia_vazby(10, p, amp);
            assert!((l - r).abs() < 1e-3 && (l + r - 2.0 * energia_obalky(10, amp)).abs() < 1e-2, "{l} {r}");
            // pomer kanálov = 2^(amp·(E1 − P)), súčet zachovaný
            let (l, r) = energia_vazby(10, p + 4, amp);
            let a = if amp { 1.0 } else { 0.5 };
            assert!((l / r - (a * 4.0f32).exp2()).abs() < 1e-3);
            assert!((l + r - 2.0 * energia_obalky(10, amp)).abs() < 1e-2);
        }
        let (l, r) = pomer_sumu_vazby(6, 12);
        assert_eq!((l, r), (1.0, 1.0));
        let (l, r) = pomer_sumu_vazby(6, 14);
        assert!((l / r - 4.0).abs() < 1e-6 && (l + r - 2.0).abs() < 1e-6);
    }
}
