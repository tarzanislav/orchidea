//! **Dekorelátor a miešanie PS** – SP-040428 kap. 8.6.1.5–8.6.1.6 s opravami Cor 1 (výťah kap. 12.6–12.9).
//!
//! Na 71 hybridných pod-pásmach (10/20): signál `d_k` vznikne všepriepustným filtrom so zlomkovým oneskorením
//! (pod-pásma 0–29), oneskorením 14 podvzorkov (30–41) alebo 1 podvzorku (42–70), vynásobený ziskom detektora
//! prechodov po pásmach parametrov. Miešanie `l = H11·s + H21·d`, `r = H12·s + H22·d` s maticou Ra (dekodér
//! základnej úrovne – potvrdené proti vzoru ISO `_bl`) alebo Rb (variant, neobmedzený dekodér)
//! z IID a ICC; prvky sa medzi pozíciami obálok lineárne interpolujú, za poslednou sa podržia.
//!
//! **[H]** Zisk detektora prechodov v tvare Cor 1 `G = P_SmoothNrg / (γ·P_SmoothPeakDecayDiffNrg)` (výťah kap. 12.7)
//! – rozhodne FFmpeg. Bez stavov nad najvyšším pásmom SBR (Cor 1 8.A.3) – tam je signál nulový.

use super::hybrid::{DELENYCH_QMF, DOPREDU, HYBRIDNYCH, HybridnaBanka, synteza};
use super::syntax::{PASIEM, PODVZORKOV, RamecPs};
use crate::sbr::qmf::{Komplex, PASIEM_SYNTEZY};
use crate::tabulky::ps::{
    A_SMOOTH, ALFA_UTLMU_SPICKY, ALLPASS_A, ALLPASS_D, ALLPASS_Q, DLHE_ONESKORENIE, F_CENTER_20,
    GAMA_PRECHODU, ICC_RHO, IID_HRUBA_DB, IID_JEMNA_DB, POCET_CLANKOV, Q_FI, ROZMERY_20, SKLON_UTLMU,
};

/// Hybridných pod-pásiem pri 10/20 (`NR_BANDS`).
pub const POD_PASIEM: usize = 71;

/// Pásmo parametrov `b(k)` pre 71 pod-pásiem (tab. 8.22).
pub const PASMO_PARAMETRA: [u8; POD_PASIEM] = {
    let mut b = [0u8; POD_PASIEM];
    let zaciatok: [u8; 10] = [1, 0, 0, 1, 2, 3, 4, 5, 6, 7];
    let mut k = 0;
    while k < 10 {
        b[k] = zaciatok[k];
        k += 1;
    }
    while k < 16 {
        b[k] = (k - 2) as u8;
        k += 1;
    }
    while k < POD_PASIEM {
        b[k] = match k {
            16..=17 => 14,
            18..=20 => 15,
            21..=24 => 16,
            25..=29 => 17,
            30..=41 => 18,
            _ => 19,
        };
        k += 1;
    }
    b
};

/// Matica miešania jedného pásma.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Matica {
    pub h11: f32,
    pub h12: f32,
    pub h21: f32,
    pub h22: f32,
}

impl Matica {
    /// Predvolené parametre (IID 0, ICC 1): obidva kanály = mono.
    pub const MONO: Matica = Matica { h11: 1.0, h12: 1.0, h21: 0.0, h22: 0.0 };

    fn medzi(a: &Matica, b: &Matica, t: f32) -> Matica {
        Matica {
            h11: a.h11 + t * (b.h11 - a.h11),
            h12: a.h12 + t * (b.h12 - a.h12),
            h21: a.h21 + t * (b.h21 - a.h21),
            h22: a.h22 + t * (b.h22 - a.h22),
        }
    }
}

use orchidea_jadro::matematika as mat;

/// arctg len zo základných operácií IEEE 754 (bitovo rovnako na každej platforme – R307; `jadro::matematika` ho
/// nemá): pre |x| > 1 cez π/2 − arctg(1/x), potom dvakrát polovičný uhol `x / (1 + √(1 + x²))` a Taylorov rad.
fn atan(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    let (znamienko, mut a) = (x.signum(), x.abs());
    let doplnok = a > 1.0;
    if doplnok {
        a = 1.0 / a;
    }
    // dve polovičné uhly: |a| ≤ tg(π/16) ≈ 0,199
    for _ in 0..2 {
        a /= 1.0 + (1.0 + a * a).sqrt();
    }
    let (a2, mut clen, mut sucet) = (a * a, a, a);
    for k in 1..20 {
        clen *= -a2;
        sucet += clen / f64::from(2 * k + 1);
    }
    let mut v = 4.0 * sucet;
    if doplnok {
        v = std::f64::consts::FRAC_PI_2 - v;
    }
    znamienko * v
}

/// arccos z [`atan`]: `2·arctg(√((1 − x)/(1 + x)))`, pri x = −1 π.
fn acos(x: f64) -> f64 {
    if x <= -1.0 {
        return std::f64::consts::PI;
    }
    2.0 * atan(((1.0 - x) / (1.0 + x)).max(0.0).sqrt())
}

/// Matica z indexov IID a ICC (kap. 8.6.1.6.2): Ra pri `icc_mode` 0–2, Rb pri 3–5.
pub fn matica(iid: i8, icc: i8, jemna: bool, rb: bool) -> Matica {
    let db = if jemna {
        IID_JEMNA_DB[(i32::from(iid) + 15).clamp(0, 30) as usize]
    } else {
        IID_HRUBA_DB[(i32::from(iid) + 7).clamp(0, 14) as usize]
    };
    let c = mat::mocnina(10.0, db / 20.0);
    let rho = ICC_RHO[(icc.clamp(0, 7)) as usize];
    let s2 = std::f64::consts::SQRT_2;
    let (h11, h12, h21, h22) = if !rb {
        let c1 = s2 / (1.0 + c * c).sqrt();
        let c2 = s2 * c / (1.0 + c * c).sqrt();
        let alfa = 0.5 * acos(rho.clamp(-1.0, 1.0));
        let beta = alfa * (c1 - c2) / s2;
        (
            mat::cos(alfa + beta) * c2,
            mat::cos(beta - alfa) * c1,
            mat::sin(alfa + beta) * c2,
            mat::sin(beta - alfa) * c1,
        )
    } else {
        let rho = rho.max(crate::tabulky::ps::RHO_MIN_RB);
        let mut alfa = if (c - 1.0).abs() > 1e-12 {
            0.5 * atan(2.0 * c * rho / (c * c - 1.0))
        } else {
            std::f64::consts::FRAC_PI_4
        };
        let pol = std::f64::consts::FRAC_PI_2;
        alfa -= (alfa / pol).floor() * pol;
        let cc = c + 1.0 / c;
        let mu = 1.0 + (4.0 * rho * rho - 4.0) / (cc * cc);
        let smu = mu.max(0.0).sqrt();
        let gama = atan(((1.0 - smu) / (1.0 + smu)).max(0.0).sqrt());
        (
            s2 * mat::cos(alfa) * mat::cos(gama),
            s2 * mat::sin(alfa) * mat::cos(gama),
            -s2 * mat::sin(alfa) * mat::sin(gama),
            s2 * mat::cos(alfa) * mat::sin(gama),
        )
    };
    Matica { h11: h11 as f32, h12: h12 as f32, h21: h21 as f32, h22: h22 as f32 }
}

/// Kruhová oneskorovacia linka.
#[derive(Debug, Clone)]
struct Linka {
    d: Vec<Komplex>,
    i: usize,
}

impl Linka {
    fn nova(n: usize) -> Linka {
        Linka { d: vec![Komplex::NULA; n.max(1)], i: 0 }
    }
    /// Vráti hodnotu spred `n` podvzorkov a uloží novú.
    fn posun(&mut self, x: Komplex) -> Komplex {
        let y = self.d[self.i];
        self.d[self.i] = x;
        self.i = (self.i + 1) % self.d.len();
        y
    }
}

/// Všepriepustný filter pod-pásma `k < 30`: `z⁻²·φ·Π (Q·z^−d − A)/(1 − A·Q·z^−d)`.
#[derive(Debug, Clone)]
struct Allpass {
    oneskorenie: Linka,
    fi: Komplex,
    q: [Komplex; POCET_CLANKOV],
    a: [f32; POCET_CLANKOV],
    vstup: [Linka; POCET_CLANKOV],
    vystup: [Linka; POCET_CLANKOV],
}

impl Allpass {
    fn novy(k: usize) -> Allpass {
        let f = if k < 10 { F_CENTER_20[k] } else { k as f64 + 0.5 - 7.0 };
        let r = ROZMERY_20;
        let g = if k > r.zaciatok_utlmu {
            (1.0 - SKLON_UTLMU * (k - r.zaciatok_utlmu) as f64).max(0.0)
        } else {
            1.0
        };
        let ex = |q: f64| {
            let u = -std::f64::consts::PI * q * f;
            Komplex::new(mat::cos(u) as f32, mat::sin(u) as f32)
        };
        Allpass {
            oneskorenie: Linka::nova(2),
            fi: ex(Q_FI),
            q: std::array::from_fn(|m| ex(ALLPASS_Q[m])),
            a: std::array::from_fn(|m| (ALLPASS_A[m] * g) as f32),
            vstup: std::array::from_fn(|m| Linka::nova(ALLPASS_D[m])),
            vystup: std::array::from_fn(|m| Linka::nova(ALLPASS_D[m])),
        }
    }

    fn krok(&mut self, s: Komplex) -> Komplex {
        let mut u = self.oneskorenie.posun(s) * self.fi;
        for m in 0..POCET_CLANKOV {
            let (q, a) = (self.q[m], self.a[m]);
            let u_d = self.vstup[m].posun(u);
            let y_d = self.vystup[m].d[self.vystup[m].i];
            let y = q * u_d - u.krat(a) + (q * y_d).krat(a);
            self.vystup[m].posun(y);
            u = y;
        }
        u
    }
}

/// Stereo PS jedného kanála SBR (stav medzi rámcami).
#[derive(Debug, Clone)]
pub struct StereoPs {
    hybrid: HybridnaBanka,
    allpass: Vec<Allpass>,
    /// oneskorenia pod-pásiem 30–70 (14 alebo 1 podvzorok)
    linky: Vec<Linka>,
    /// detektor prechodov po pásmach parametrov: špička, vyhladený výkon, vyhladený rozdiel
    spicka: [f32; PASIEM],
    vykon: [f32; PASIEM],
    rozdiel: [f32; PASIEM],
    /// matice na konci predošlého rámca
    posledne: [Matica; PASIEM],
}

impl Default for StereoPs {
    fn default() -> Self {
        Self::nove()
    }
}

impl StereoPs {
    pub fn nove() -> StereoPs {
        let r = ROZMERY_20;
        StereoPs {
            hybrid: HybridnaBanka::nova(),
            allpass: (0..r.allpass_pasma).map(Allpass::novy).collect(),
            linky: (r.allpass_pasma..POD_PASIEM)
                .map(|k| Linka::nova(if k < r.kratke_od { DLHE_ONESKORENIE } else { 1 }))
                .collect(),
            spicka: [0.0; PASIEM],
            vykon: [0.0; PASIEM],
            rozdiel: [0.0; PASIEM],
            posledne: [Matica::MONO; PASIEM],
        }
    }

    /// Matice obálok rámca a ich pozície (prázdne = podržať posledné).
    fn matice(ramec: Option<&RamecPs>) -> (Vec<usize>, Vec<[Matica; PASIEM]>) {
        let Some(r) = ramec else { return (Vec::new(), Vec::new()) };
        let m = r
            .iid
            .iter()
            .zip(&r.icc)
            .map(|(iid, icc)| {
                let rb = r.rb && !crate::sbr::varianty::ps_vzdy_ra();
                std::array::from_fn(|b| matica(iid[b], icc[b], r.jemna, rb))
            })
            .collect();
        (r.pozicie.clone(), m)
    }

    /// Spracuje rámec: `x[n][k]` = mono vstup syntézy (32 podvzorkov × 64 pásiem), `dopredu[j][p]` = pásma 0–2
    /// na podvzorkoch 32 … 37 (vstup o 6 dopredu); výsledok do `lavy`, `pravy` (32 × 64).
    pub fn spracuj(
        &mut self,
        x: &[[Komplex; PASIEM_SYNTEZY]],
        dopredu: &[[Komplex; DELENYCH_QMF]; DOPREDU],
        ramec: Option<&RamecPs>,
        lavy: &mut [[Komplex; PASIEM_SYNTEZY]],
        pravy: &mut [[Komplex; PASIEM_SYNTEZY]],
    ) {
        // hybridná analýza pásiem 0–2
        let vstup: [Vec<Komplex>; DELENYCH_QMF] = std::array::from_fn(|p| {
            (0..PODVZORKOV).map(|n| x[n][p]).chain(dopredu.iter().map(|d| d[p])).collect()
        });
        let mut hyb: [Vec<Komplex>; HYBRIDNYCH] = Default::default();
        self.hybrid.analyza(&vstup, &mut hyb);
        let (pozicie, matice) = Self::matice(ramec);
        let mut s = [Komplex::NULA; POD_PASIEM];
        let (alfa, a_s, gama) = (ALFA_UTLMU_SPICKY as f32, A_SMOOTH as f32, GAMA_PRECHODU as f32);
        for n in 0..PODVZORKOV {
            for (k, v) in s.iter_mut().enumerate() {
                *v = if k < HYBRIDNYCH { hyb[k][n] } else { x[n][k - 7] };
            }
            // detektor prechodov
            let mut p = [0f32; PASIEM];
            for (k, v) in s.iter().enumerate() {
                p[usize::from(PASMO_PARAMETRA[k])] += v.energia();
            }
            let mut zisk = [1f32; PASIEM];
            for i in 0..PASIEM {
                self.spicka[i] = if alfa * self.spicka[i] < p[i] { p[i] } else { alfa * self.spicka[i] };
                self.vykon[i] = a_s * p[i] + (1.0 - a_s) * self.vykon[i];
                self.rozdiel[i] = a_s * (self.spicka[i] - p[i]) + (1.0 - a_s) * self.rozdiel[i];
                if gama * self.rozdiel[i] > self.vykon[i] {
                    zisk[i] = self.vykon[i] / (gama * self.rozdiel[i]);
                }
            }
            // matice v čase n
            let h: [Matica; PASIEM] = match pozicie.iter().position(|&pe| pe >= n) {
                _ if pozicie.is_empty() => self.posledne,
                Some(e) => {
                    let (p0, a) = if e == 0 {
                        (-1i64, &self.posledne)
                    } else {
                        (pozicie[e - 1] as i64, &matice[e - 1])
                    };
                    let t = (n as i64 - p0) as f32 / (pozicie[e] as i64 - p0) as f32;
                    std::array::from_fn(|b| Matica::medzi(&a[b], &matice[e][b], t))
                }
                None => *matice.last().unwrap(),
            };
            let mut l = [Komplex::NULA; POD_PASIEM];
            let mut r = [Komplex::NULA; POD_PASIEM];
            for k in 0..POD_PASIEM {
                let b = usize::from(PASMO_PARAMETRA[k]);
                let d = if k < self.allpass.len() {
                    self.allpass[k].krok(s[k])
                } else {
                    self.linky[k - self.allpass.len()].posun(s[k])
                }
                .krat(zisk[b]);
                let m = &h[b];
                l[k] = s[k].krat(m.h11) + d.krat(m.h21);
                r[k] = s[k].krat(m.h12) + d.krat(m.h22);
            }
            let lh: [Komplex; HYBRIDNYCH] = std::array::from_fn(|k| l[k]);
            let rh: [Komplex; HYBRIDNYCH] = std::array::from_fn(|k| r[k]);
            lavy[n] = [Komplex::NULA; PASIEM_SYNTEZY];
            pravy[n] = [Komplex::NULA; PASIEM_SYNTEZY];
            lavy[n][..DELENYCH_QMF].copy_from_slice(&synteza(&lh));
            pravy[n][..DELENYCH_QMF].copy_from_slice(&synteza(&rh));
            lavy[n][DELENYCH_QMF..POD_PASIEM - 7].copy_from_slice(&l[HYBRIDNYCH..]);
            pravy[n][DELENYCH_QMF..POD_PASIEM - 7].copy_from_slice(&r[HYBRIDNYCH..]);
            if n == PODVZORKOV - 1 {
                self.posledne = h;
            }
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn sum(stav: &mut u32) -> f32 {
        *stav = stav.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (*stav >> 8) as f32 / (1u32 << 24) as f32 - 0.5
    }

    fn ramec_vstupu(stav: &mut u32) -> (Vec<[Komplex; PASIEM_SYNTEZY]>, Vec<Komplex>) {
        // 38 podvzorkov pre pásma (aby predstih nadväzoval), použijeme prvých 32 + 6 dopredu
        let x: Vec<[Komplex; PASIEM_SYNTEZY]> = (0..PODVZORKOV + DOPREDU)
            .map(|_| {
                std::array::from_fn(
                    |k| if k < 40 { Komplex::new(sum(stav), sum(stav)) } else { Komplex::NULA },
                )
            })
            .collect();
        (x, Vec::new())
    }

    fn spusti(ps: &mut StereoPs, ramce: usize, ramec: Option<&RamecPs>) -> (f64, f64, f64, f64) {
        let mut s = 11u32;
        let (mut el, mut er, mut ex, mut lr) = (0f64, 0f64, 0f64, 0f64);
        let mut pred: Option<Vec<[Komplex; PASIEM_SYNTEZY]>> = None;
        for r in 0..ramce {
            let (buduci, _) = ramec_vstupu(&mut s);
            let x = pred.take().unwrap_or_else(|| ramec_vstupu(&mut s).0);
            let dopredu: [[Komplex; DELENYCH_QMF]; DOPREDU] =
                std::array::from_fn(|j| std::array::from_fn(|p| buduci[j][p]));
            let mut l = vec![[Komplex::NULA; PASIEM_SYNTEZY]; PODVZORKOV];
            let mut p = vec![[Komplex::NULA; PASIEM_SYNTEZY]; PODVZORKOV];
            ps.spracuj(&x[..PODVZORKOV], &dopredu, ramec, &mut l, &mut p);
            if r >= 2 {
                for n in 0..PODVZORKOV {
                    for k in 3..40 {
                        el += f64::from(l[n][k].energia());
                        er += f64::from(p[n][k].energia());
                        ex += f64::from(x[n][k].energia());
                        lr += f64::from(l[n][k].re * p[n][k].re + l[n][k].im * p[n][k].im);
                    }
                }
            }
            pred = Some(buduci);
        }
        (el, er, ex, lr)
    }

    #[test]
    fn bez_parametrov_mono_v_oboch() {
        let mut ps = StereoPs::nove();
        let mut s = 3u32;
        let (x, _) = ramec_vstupu(&mut s);
        let dopredu = [[Komplex::NULA; DELENYCH_QMF]; DOPREDU];
        let mut l = vec![[Komplex::NULA; PASIEM_SYNTEZY]; PODVZORKOV];
        let mut p = vec![[Komplex::NULA; PASIEM_SYNTEZY]; PODVZORKOV];
        ps.spracuj(&x[..PODVZORKOV], &dopredu, None, &mut l, &mut p);
        for n in 0..PODVZORKOV {
            for k in 3..PASIEM_SYNTEZY {
                assert_eq!(l[n][k], x[n][k]);
                assert_eq!(p[n][k], x[n][k]);
            }
        }
    }

    /// Vlastné arctg a arccos (len operácie IEEE) sa zhodujú so systémovými do 1e-14.
    #[test]
    fn atan_acos_presne() {
        for i in -400..=400 {
            let x = f64::from(i) / 37.0;
            assert!((atan(x) - x.atan()).abs() < 1e-14, "atan({x})");
            let r = (f64::from(i) / 400.0).clamp(-1.0, 1.0);
            assert!((acos(r) - r.acos()).abs() < 1e-14, "acos({r})");
        }
        assert!((atan(1e12) - 1e12f64.atan()).abs() < 1e-14 && atan(0.0) == 0.0);
    }

    #[test]
    fn matice_ra_rb() {
        assert_eq!(matica(0, 0, false, false), Matica::MONO);
        // IID +25 dB (index 7 hrubej mriežky), ICC 1: pomer energií ľavý/pravý = 10^2,5
        let m = matica(7, 0, false, false);
        let pomer = (m.h11 / m.h12).powi(2);
        assert!((10f32.log10() * 10.0 * pomer.log10() / 10f32.log10() - 25.0).abs() < 0.1, "{m:?}");
        // ICC 0 (index 5) pri IID 0: L = (s + d)/√2, R = (s − d)/√2
        let m = matica(0, 5, false, false);
        let h = std::f32::consts::FRAC_1_SQRT_2;
        assert!((m.h11 - h).abs() < 1e-6 && (m.h12 - h).abs() < 1e-6 && (m.h21 - h).abs() < 1e-6);
        assert!((m.h22 + h).abs() < 1e-6, "{m:?}");
        // Rb pri IID 0 a ICC 1: zachová energiu (h11² + h21² + h12² + h22² = 2)
        let m = matica(0, 0, false, true);
        let e = m.h11 * m.h11 + m.h12 * m.h12 + m.h21 * m.h21 + m.h22 * m.h22;
        assert!((e - 2.0).abs() < 1e-4, "{m:?}");
    }

    #[test]
    fn rozdiel_urovni_a_dekorelacia() {
        // IID +7 (25 dB) cez celý rámec: ľavý kanál silnejší o ≈ 25 dB
        let ramec = RamecPs {
            pozicie: vec![31],
            iid: vec![[7; PASIEM]],
            icc: vec![[0; PASIEM]],
            jemna: false,
            rb: false,
            pasiem_34: false,
            ipd_opd: false,
        };
        let (el, er, _, _) = spusti(&mut StereoPs::nove(), 5, Some(&ramec));
        let db = 10.0 * (el / er).log10();
        assert!((db - 25.0).abs() < 1.0, "{db:.1} dB");
        // ICC 0: L a P takmer nekorelované, energia zachovaná
        let ramec = RamecPs {
            pozicie: vec![31],
            iid: vec![[0; PASIEM]],
            icc: vec![[5; PASIEM]],
            jemna: false,
            rb: false,
            pasiem_34: false,
            ipd_opd: false,
        };
        let (el, er, ex, lr) = spusti(&mut StereoPs::nove(), 6, Some(&ramec));
        let korelacia = lr / (el * er).sqrt();
        assert!(korelacia.abs() < 0.25, "korelácia {korelacia:.3}");
        assert!(((el + er) / (2.0 * ex) - 1.0).abs() < 0.2, "energia {el} {er} {ex}");
    }
}
