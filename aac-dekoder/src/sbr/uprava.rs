//! **Úprava HF** – výťah kap. 9 (ES 201 980 kap. 5.6.2.7; konštanty a opravy MPEG z WG11 N5203 kap. 5.7). Pre každú
//! obálku: mapovanie prenesených energií a šumu na kanály QMF, odhad súčasnej energie `X_High`, zisk, obmedzovač
//! podľa pásiem `fTableLim`, zosilnenie (boost), vyhladenie ziskov v čase, pridanie šumu `V` a sínusoviek → `Y`.
//!
//! Časové indexy: úsek `s` mriežky zodpovedá podvzorkom QMF od `RATE·s + tHFAdj` (N5203 kap. 5.5); `x_high` je
//! indexovaný podvzorkami v tomto zmysle. `ε = 1` (MPEG).
//!
//! Podľa N5203 kap. 5.7 (výťah kap. 16.8): sínusovka v strede pásma vysokého rozlíšenia od obálky `lA` (ak v predošlom
//! rámci nebola), vetva zisku pre celé pásmo so sínusovkou (`S_Mapped`), `S_M` len v strednom kanáli
//! (`S_IndexMapped` – potvrdené rozhodcom; N5203 `S_Mapped`), `δ(l) = 0` pri `lA` aj `lAPrev` (v zisku, šume aj
//! zosilnení – potvrdené; N5203 v zosilnení len `lA`),
//! index šumu `(indexNoise + j·M + m + 1) mod 512`, fázy sínusoviek, vyhladenie po podvzorkoch okrem `lA` a `lAPrev`
//! (potvrdené rozhodcom; N5203 len `lA`).
//! **[H]/[!] – rozhodne FFmpeg:** v menovateli zosilnenia je tu obmedzená úroveň šumu `Q_MLim²` (N5203 píše `Q_M²`);
//! súčty obmedzovača s posunom `kx` (Cor 1); index sínusovky plynulo po spracovaných podvzorkoch.

use super::frekvencie::Tabulky;
use super::qmf::{Komplex, PASIEM_SYNTEZY};
use crate::tabulky::sbr::{
    EPS_0, FAZA_SINUSOVKY, H_SMOOTH, MAX_ZISK, MAX_ZOSILNENIA, PODVZORKY_NA_USEK, SUM_V, T_HF_ADJ,
    ZISK_OBMEDZOVACA,
};

/// `ε` v zisku (N5203; výťah kap. 9.3).
const EPS: f32 = 1.0;
/// Dĺžka histórie vyhladenia `hSL` (smoothing_mode = 0).
const H_SL: usize = 4;

/// Nastavenia z hlavičky SBR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Nastavenia {
    /// `limiter_gains` 0–3
    pub zisk_obmedzovaca: u8,
    /// `interpol_freq` – odhad energie po kanáloch (inak po pásmach)
    pub interpolacia: bool,
    /// vyhladzovať v čase (`smoothing_mode = 0`)
    pub vyhladzovanie: bool,
}

impl Default for Nastavenia {
    /// Predvolené hodnoty hlavičky (výťah kap. 6.1 [H]): limiter_gains 2, interpol_freq 1, smoothing_mode 1.
    fn default() -> Self {
        Nastavenia { zisk_obmedzovaca: 2, interpolacia: true, vyhladzovanie: false }
    }
}

/// Mriežka jedného kanála v rámci (hranice v časových úsekoch).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mriezka {
    /// hranice obálok `tE(0 … LE)`
    pub t_e: Vec<usize>,
    /// rozlíšenie obálok (`true` = vysoké)
    pub vysoke: Vec<bool>,
    /// hranice šumových prahov `tQ(0 … LQ)`
    pub t_q: Vec<usize>,
    /// prechodová obálka `lA`
    pub l_a: Option<usize>,
}

/// Stav medzi rámcami pre jeden kanál.
#[derive(Debug, Clone, Default)]
pub struct StavUpravy {
    /// posledných `hSL` ziskov a úrovní šumu (najstarší prvý)
    g_temp: Vec<[f32; PASIEM_SYNTEZY]>,
    q_temp: Vec<[f32; PASIEM_SYNTEZY]>,
    index_sumu: usize,
    index_sinusu: usize,
    /// sínusovky v predošlom rámci po pásmach vysokého rozlíšenia
    sinusy: Vec<bool>,
    /// prechod predošlého rámca padol na jeho koniec (`l′A = L′E`) → `lAPrev = 0`
    prechod_na_konci: bool,
}

impl StavUpravy {
    pub fn vynuluj(&mut self) {
        *self = StavUpravy::default();
    }

    /// Reset hlavičky podľa N5203: index šumu 0, história vyhladenia sa naplní ziskom prvej obálky.
    pub fn reset_tabuliek(&mut self) {
        if !super::varianty::reset_zachova_index_sumu() {
            self.index_sumu = 0;
        }
        if !super::varianty::reset_zachova_vyhladenie() {
            self.g_temp.clear();
            self.q_temp.clear();
        }
    }
}

/// Vstupy jedného rámca jedného kanála.
#[derive(Debug, Clone, Copy)]
pub struct Vstup<'a> {
    pub t: &'a Tabulky,
    /// `fTableLim`
    pub obmedzovac: &'a [i32],
    pub mriezka: &'a Mriezka,
    /// `E_Orig` po obálkach (dĺžka podľa rozlíšenia)
    pub energie: &'a [Vec<f32>],
    /// `Q_Orig` po šumových prahoch (dĺžka `NQ`)
    pub sum: &'a [Vec<f32>],
    /// `bs_add_harmonic` po pásmach vysokého rozlíšenia (prázdne = bez sínusoviek)
    pub sinusy: &'a [bool],
    pub nastavenia: Nastavenia,
}

/// Index pásma `i` tabuľky `f`, v ktorom leží kanál `k` (`f[i] ≤ k < f[i+1]`).
fn pasmo(f: &[i32], k: i32) -> usize {
    (0..f.len() - 1).find(|&i| k < f[i + 1]).unwrap_or(f.len() - 2)
}

/// Upraví vysoké pásmo `x_high` na mieste (kanály `kx … kx+M−1`) pre všetky obálky rámca.
pub fn uprav(x_high: &mut [[Komplex; PASIEM_SYNTEZY]], v: &Vstup, stav: &mut StavUpravy) {
    let (t, mr) = (v.t, v.mriezka);
    let (kx, m_pocet) = (t.kx, t.m as usize);
    let n_high = t.vysoke.len() - 1;
    let sinusy_teraz: Vec<bool> = (0..n_high).map(|i| v.sinusy.get(i).copied().unwrap_or(false)).collect();
    let prve_podvz = PODVZORKY_NA_USEK * mr.t_e[0] + T_HF_ADJ;
    let posledne_podvz = PODVZORKY_NA_USEK * mr.t_e[mr.t_e.len() - 1] + T_HF_ADJ;
    let lim_zisk = ZISK_OBMEDZOVACA[usize::from(v.nastavenia.zisk_obmedzovaca & 3)] as f32;
    let obmedzeny_sum = super::varianty::zosilnenie_s_obmedzenym_sumom();
    let sinus_v_pasme = super::varianty::sinusovka_v_celom_pasme();
    let zosilnenie_po_prechode = super::varianty::zosilnenie_bez_sumu_po_prechode();
    let faza_doslovne = super::varianty::faza_sinusovky_doslovne();
    let bez_vyhladenia_po_prechode = super::varianty::bez_vyhladenia_po_prechode();
    for l in 0..mr.vysoke.len() {
        let f = t.podla_rozlisenia(mr.vysoke[l]);
        let prechod = mr.l_a == Some(l);
        let prechod_pred = l == 0 && stav.prechod_na_konci;
        // šumový prah, do ktorého obálka patrí
        let kq = (0..mr.t_q.len() - 1).rfind(|&q| mr.t_q[q] <= mr.t_e[l]).unwrap_or(0);
        let (od, po) =
            (PODVZORKY_NA_USEK * mr.t_e[l] + T_HF_ADJ, PODVZORKY_NA_USEK * mr.t_e[l + 1] + T_HF_ADJ);
        // mapovanie (kap. 9.1) a sínusovky v strede pásiem vysokého rozlíšenia [H]
        let mut e_orig = vec![0f32; m_pocet];
        let mut q_map = vec![0f32; m_pocet];
        let mut s_index = vec![false; m_pocet];
        for m in 0..m_pocet {
            let k = kx + m as i32;
            e_orig[m] = v.energie[l].get(pasmo(f, k)).copied().unwrap_or(0.0);
            q_map[m] = v.sum[kq].get(pasmo(&t.sumove, k)).copied().unwrap_or(0.0);
        }
        for (i, &s) in sinusy_teraz.iter().enumerate() {
            let zaciatok = l >= mr.l_a.unwrap_or(0) || stav.sinusy.get(i).copied().unwrap_or(false);
            if s && zaciatok {
                let stred = (t.vysoke[i] + t.vysoke[i + 1]) / 2 - kx;
                if (0..m_pocet as i32).contains(&stred) {
                    s_index[stred as usize] = true;
                }
            }
        }
        // sínusovka v pásme súčasného rozlíšenia (δS)
        let mut s_v_pasme = vec![false; m_pocet];
        for p in 0..f.len() - 1 {
            let (a, b) = ((f[p] - kx) as usize, (f[p + 1] - kx) as usize);
            if s_index[a..b].iter().any(|&x| x) {
                s_v_pasme[a..b].iter_mut().for_each(|x| *x = true);
            }
        }
        // súčasná obálka (kap. 9.2)
        let pocet = (po - od).max(1) as f32;
        let mut e_curr = vec![0f32; m_pocet];
        for (m, e) in e_curr.iter_mut().enumerate() {
            let k = kx as usize + m;
            *e = (od..po).map(|i| x_high[i][k].energia()).sum::<f32>() / pocet;
        }
        if !v.nastavenia.interpolacia {
            for p in 0..f.len() - 1 {
                let (a, b) = ((f[p] - kx) as usize, (f[p + 1] - kx) as usize);
                let priemer = e_curr[a..b].iter().sum::<f32>() / (b - a) as f32;
                e_curr[a..b].iter_mut().for_each(|e| *e = priemer);
            }
        }
        // šum, sínusovky, zisk (kap. 9.3; N5203 kap. 5.7.4)
        let delta = if prechod || prechod_pred { 0.0 } else { 1.0 };
        let mut q_m = vec![0f32; m_pocet];
        let mut s_m = vec![0f32; m_pocet];
        let mut g = vec![0f32; m_pocet];
        for m in 0..m_pocet {
            let (e, q) = (e_orig[m], q_map[m]);
            q_m[m] = (e * q / (1.0 + q)).sqrt();
            // S_M len v strednom kanáli so sínusovkou (S_IndexMapped, potvrdené); variant: celé pásmo (N5203)
            let so_sinusovkou = if sinus_v_pasme { s_v_pasme[m] } else { s_index[m] };
            s_m[m] = if so_sinusovkou { (e / (1.0 + q)).sqrt() } else { 0.0 };
            g[m] = if s_v_pasme[m] {
                (e / (EPS + e_curr[m]) * q / (1.0 + q)).sqrt()
            } else {
                (e / ((EPS + e_curr[m]) * (1.0 + delta * q))).sqrt()
            };
        }
        // obmedzovač a zosilnenie po pásmach fTableLim
        for p in 0..v.obmedzovac.len() - 1 {
            let (a, b) = ((v.obmedzovac[p] - kx) as usize, (v.obmedzovac[p + 1] - kx) as usize);
            let (se, sc) = (e_orig[a..b].iter().sum::<f32>(), e_curr[a..b].iter().sum::<f32>());
            let g_max = ((EPS_0 as f32 + se) / (EPS_0 as f32 + sc)).sqrt() * lim_zisk;
            let g_max = g_max.min(MAX_ZISK as f32);
            let q_neobmedzene: Vec<f32> = q_m[a..b].to_vec();
            for m in a..b {
                if g[m] > g_max {
                    q_m[m] *= g_max / g[m];
                    g[m] = g_max;
                }
            }
            let mut menovatel = EPS_0 as f32;
            for m in a..b {
                menovatel += e_curr[m] * g[m] * g[m] + s_m[m] * s_m[m];
                if s_m[m] == 0.0 && !prechod && !(zosilnenie_po_prechode && prechod_pred) {
                    // [H] Q_MLim² alebo Q_M² (N5203) – super::varianty
                    let q = if obmedzeny_sum { q_m[m] } else { q_neobmedzene[m - a] };
                    menovatel += q * q;
                }
            }
            let boost = ((EPS_0 as f32 + se) / menovatel).sqrt().min(MAX_ZOSILNENIA as f32);
            for m in a..b {
                g[m] *= boost;
                q_m[m] *= boost;
                s_m[m] *= boost;
            }
        }
        // vyhladenie, šum a sínusovky (kap. 9.4)
        let mut g_riadok = [0f32; PASIEM_SYNTEZY];
        let mut q_riadok = [0f32; PASIEM_SYNTEZY];
        g_riadok[..m_pocet].copy_from_slice(&g);
        q_riadok[..m_pocet].copy_from_slice(&q_m);
        if stav.g_temp.len() != H_SL {
            stav.g_temp = vec![g_riadok; H_SL];
            stav.q_temp = vec![q_riadok; H_SL];
        }
        let vyhladit =
            v.nastavenia.vyhladzovanie && !prechod && !(bez_vyhladenia_po_prechode && prechod_pred);
        for (i, riadok) in x_high.iter_mut().enumerate().take(po).skip(od) {
            stav.g_temp.push(g_riadok);
            stav.q_temp.push(q_riadok);
            let j_rel = i - prve_podvz;
            for m in 0..m_pocet {
                let (gf, qf) = if vyhladit {
                    let n = stav.g_temp.len();
                    let mut gs = 0.0;
                    let mut qs = 0.0;
                    for (j, h) in H_SMOOTH.iter().enumerate() {
                        gs += stav.g_temp[n - 1 - j][m] * *h as f32;
                        qs += stav.q_temp[n - 1 - j][m] * *h as f32;
                    }
                    (gs, qs)
                } else {
                    (g[m], q_m[m])
                };
                let qf = if prechod || prechod_pred || s_m[m] != 0.0 { 0.0 } else { qf };
                let k = kx as usize + m;
                let mut y = riadok[k].krat(gf);
                let (vr, vi) = SUM_V[(stav.index_sumu + j_rel * m_pocet + m + 1) % SUM_V.len()];
                y = y + Komplex::new(qf * vr as f32, qf * vi as f32);
                if s_index[m] {
                    let f = if faza_doslovne { i - T_HF_ADJ } else { j_rel };
                    let (fr, fi) = FAZA_SINUSOVKY[(stav.index_sinusu + f) % 4];
                    let znamienko = if (m as i32 + kx) % 2 == 0 { 1.0 } else { -1.0 };
                    y = y + Komplex::new(s_m[m] * fr as f32, s_m[m] * znamienko * fi as f32);
                }
                riadok[k] = y;
            }
            let n = stav.g_temp.len();
            stav.g_temp.drain(..n - H_SL);
            stav.q_temp.drain(..n - H_SL);
        }
    }
    let spracovane = posledne_podvz - prve_podvz;
    stav.index_sumu = (stav.index_sumu + spracovane * m_pocet) % SUM_V.len();
    stav.index_sinusu = if faza_doslovne {
        (stav.index_sinusu + posledne_podvz - T_HF_ADJ - 1) % 4
    } else {
        (stav.index_sinusu + spracovane) % 4
    };
    stav.sinusy = sinusy_teraz;
    stav.prechod_na_konci = mr.l_a == Some(mr.vysoke.len());
}

#[cfg(test)]
mod skusky {
    use super::super::frekvencie::{f_master, k0, k2, obmedzovac, odvodene, zaplaty};
    use super::*;

    struct Pripad {
        t: Tabulky,
        lim: Vec<i32>,
    }

    fn pripad(limiter_bands: u8) -> Pripad {
        let fs = 44_100;
        let k0 = k0(fs, 5);
        let k2 = k2(fs, 9, k0);
        let t = odvodene(f_master(k0, k2, 2, true).unwrap(), 1, 2, k2).unwrap();
        let z = zaplaty(&t, k0, fs).unwrap();
        let lim = obmedzovac(&t, &z, limiter_bands);
        Pripad { t, lim }
    }

    fn sum(stav: &mut u32) -> f32 {
        *stav = stav.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (*stav >> 8) as f32 / (1u32 << 24) as f32 - 0.5
    }

    /// `X_High` so šumom danej energie v každom kanáli SBR (40 podvzorkov).
    fn vysoke(t: &Tabulky, energia: f32) -> Vec<[Komplex; PASIEM_SYNTEZY]> {
        let mut s = 3u32;
        let a = (energia * 6.0).sqrt(); // rovnomerné (−½, ½): E|x|² = 2/12
        (0..40)
            .map(|_| {
                let mut r = [Komplex::NULA; PASIEM_SYNTEZY];
                for v in r.iter_mut().skip(t.kx as usize).take(t.m as usize) {
                    *v = Komplex::new(a * sum(&mut s), a * sum(&mut s));
                }
                r
            })
            .collect()
    }

    fn energia_kanala(x: &[[Komplex; PASIEM_SYNTEZY]], k: usize, rozsah: std::ops::Range<usize>) -> f32 {
        let n = rozsah.len() as f32;
        rozsah.map(|i| x[i][k].energia()).sum::<f32>() / n
    }

    /// Jedna obálka cez celý rámec, šum zanedbateľný, obmedzovač vypnutý: energia každého kanála = E_Orig pásma.
    #[test]
    fn zisk_dosiahne_obalku() {
        let p = pripad(2);
        let n_high = p.t.vysoke.len() - 1;
        let nq = p.t.sumove.len() - 1;
        let mriezka = Mriezka { t_e: vec![0, 16], vysoke: vec![true], t_q: vec![0, 16], l_a: None };
        let energie: Vec<f32> = (0..n_high).map(|i| 1000.0 * (1.0 + i as f32)).collect();
        let mut x = vysoke(&p.t, 50.0);
        let pred = x.clone();
        let nast = Nastavenia { zisk_obmedzovaca: 3, interpolacia: true, vyhladzovanie: false };
        let vstup = Vstup {
            t: &p.t,
            obmedzovac: &p.lim,
            mriezka: &mriezka,
            energie: std::slice::from_ref(&energie),
            sum: &[vec![1e-6; nq]],
            sinusy: &[],
            nastavenia: nast,
        };
        uprav(&mut x, &vstup, &mut StavUpravy::default());
        for m in 0..p.t.m as usize {
            let k = p.t.kx as usize + m;
            let i = pasmo(&p.t.vysoke, k as i32);
            let e = energia_kanala(&x, k, 2..34);
            assert!((e / energie[i] - 1.0).abs() < 0.03, "kanál {k}: {e} vs {}", energie[i]);
        }
        // mimo rozsah SBR a mimo časový rozsah obálok nezmenené
        assert_eq!(x[1], pred[1]);
        assert_eq!(x[20][p.t.kx as usize - 1], pred[20][p.t.kx as usize - 1]);
    }

    /// Bez `X_High` (nuly) a `Q_Orig = 1`: výstup je len šum; zosilnenie (√2) doplní energiu na E_Orig.
    #[test]
    fn sum_a_zosilnenie() {
        let p = pripad(2);
        let n_high = p.t.vysoke.len() - 1;
        let nq = p.t.sumove.len() - 1;
        let mriezka = Mriezka { t_e: vec![0, 16], vysoke: vec![true], t_q: vec![0, 16], l_a: None };
        let mut x = vec![[Komplex::NULA; PASIEM_SYNTEZY]; 40];
        let vstup = Vstup {
            t: &p.t,
            obmedzovac: &p.lim,
            mriezka: &mriezka,
            energie: &[vec![400.0; n_high]],
            sum: &[vec![1.0; nq]],
            sinusy: &[],
            nastavenia: Nastavenia::default(),
        };
        let mut stav = StavUpravy::default();
        uprav(&mut x, &vstup, &mut stav);
        let (kx, m) = (p.t.kx as usize, p.t.m as usize);
        let e: f32 = (kx..kx + m).map(|k| energia_kanala(&x, k, 2..34)).sum::<f32>() / m as f32;
        assert!((e / 400.0 - 1.0).abs() < 0.1, "priemerná energia {e}");
        assert_eq!(stav.index_sumu, 32 * m % 512);
        // prechodová obálka: bez šumu
        let mut x2 = vec![[Komplex::NULA; PASIEM_SYNTEZY]; 40];
        let mr2 = Mriezka { l_a: Some(0), ..mriezka.clone() };
        let vstup2 = Vstup { mriezka: &mr2, ..vstup };
        uprav(&mut x2, &vstup2, &mut StavUpravy::default());
        assert!(x2.iter().all(|r| r.iter().all(|v| *v == Komplex::NULA)));
    }

    /// Obmedzovač s 0 dB: kanál, ktorý chce oveľa viac než priemer pásma obmedzovača, sa obmedzí.
    #[test]
    fn obmedzovac_zisku() {
        let p = pripad(0); // jedno pásmo obmedzovača cez celý rozsah
        let n_high = p.t.vysoke.len() - 1;
        let nq = p.t.sumove.len() - 1;
        let mriezka = Mriezka { t_e: vec![0, 16], vysoke: vec![true], t_q: vec![0, 16], l_a: None };
        let mut energie = vec![100.0; n_high];
        energie[0] = 1e6;
        let mut x = vysoke(&p.t, 100.0);
        let vstup = Vstup {
            t: &p.t,
            obmedzovac: &p.lim,
            mriezka: &mriezka,
            energie: std::slice::from_ref(&energie),
            sum: &[vec![1e-6; nq]],
            sinusy: &[],
            nastavenia: Nastavenia { zisk_obmedzovaca: 1, interpolacia: true, vyhladzovanie: false },
        };
        uprav(&mut x, &vstup, &mut StavUpravy::default());
        let k = p.t.kx as usize;
        let e = energia_kanala(&x, k, 2..34);
        assert!(e < 0.5e6, "obmedzený kanál {e}");
        // celková energia rozsahu ≤ súčet E_Orig (zosilnenie ju len dorovná)
        let spolu: f32 = (k..k + p.t.m as usize).map(|k| energia_kanala(&x, k, 2..34)).sum();
        let ciel: f32 = (k..k + p.t.m as usize).map(|k| energie[pasmo(&p.t.vysoke, k as i32)]).sum();
        assert!(spolu <= 1.05 * ciel, "{spolu} vs {ciel}");
    }

    /// Vyhladenie: skok zisku medzi obálkami prejde za 4 podvzorky; bez vyhladenia hneď.
    #[test]
    fn vyhladenie_skoku() {
        let p = pripad(2);
        let n_high = p.t.vysoke.len() - 1;
        let nq = p.t.sumove.len() - 1;
        let mriezka =
            Mriezka { t_e: vec![0, 8, 16], vysoke: vec![true, true], t_q: vec![0, 8, 16], l_a: None };
        let jednotka = || {
            let mut r = [Komplex::NULA; PASIEM_SYNTEZY];
            for v in r.iter_mut().skip(p.t.kx as usize).take(p.t.m as usize) {
                *v = Komplex::new(1.0, 0.0);
            }
            vec![r; 40]
        };
        let zisky = |vyhladzovanie: bool| {
            let mut x = jednotka();
            let vstup = Vstup {
                t: &p.t,
                obmedzovac: &p.lim,
                mriezka: &mriezka,
                energie: &[vec![100.0; n_high], vec![10_000.0; n_high]],
                sum: &[vec![1e-9; nq], vec![1e-9; nq]],
                sinusy: &[],
                nastavenia: Nastavenia { zisk_obmedzovaca: 3, interpolacia: true, vyhladzovanie },
            };
            uprav(&mut x, &vstup, &mut StavUpravy::default());
            (0..40).map(|i| x[i][p.t.kx as usize].re).collect::<Vec<f32>>()
        };
        let ostro = zisky(false);
        let hladko = zisky(true);
        // prvá obálka: podvzorky 2..18, druhá 18..34; zisk √(E/(1+ε)) pri E_Curr = 1, zosilnenie √2 dorovná na √E
        assert!(
            (ostro[17] - 10.0).abs() < 0.05 && (ostro[18] - 100.0).abs() < 0.5,
            "{} {}",
            ostro[17],
            ostro[18]
        );
        assert!(hladko[18] > ostro[17] && hladko[18] < ostro[18] && hladko[20] < hladko[22]);
        assert!((hladko[22] - ostro[22]).abs() < 0.01 * ostro[22], "po 4 podvzorkoch ustálené");
    }

    /// Sínusovka: v strede pásma vysokého rozlíšenia pribudne tón (bez šumu v tom kanáli).
    #[test]
    fn sinusovka_v_strede_pasma() {
        let p = pripad(2);
        let n_high = p.t.vysoke.len() - 1;
        let nq = p.t.sumove.len() - 1;
        let mriezka = Mriezka { t_e: vec![0, 16], vysoke: vec![true], t_q: vec![0, 16], l_a: None };
        let mut x = vec![[Komplex::NULA; PASIEM_SYNTEZY]; 40];
        let mut sinusy = vec![false; n_high];
        sinusy[2] = true;
        let vstup = Vstup {
            t: &p.t,
            obmedzovac: &p.lim,
            mriezka: &mriezka,
            energie: &[vec![900.0; n_high]],
            sum: &[vec![0.01; nq]],
            sinusy: &sinusy,
            nastavenia: Nastavenia::default(),
        };
        uprav(&mut x, &vstup, &mut StavUpravy::default());
        let stred = ((p.t.vysoke[2] + p.t.vysoke[3]) / 2) as usize;
        let e = energia_kanala(&x, stred, 2..34);
        assert!(e > 500.0, "sínusovka {e}");
        // konštantná amplitúda, fáza sa točí po štvrtinách
        assert!((x[2][stred].energia() - x[3][stred].energia()).abs() < 1e-3 * e);
    }
}
