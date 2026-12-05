//! **SBR jedného kanála v rámci** (1024 vzoriek jadra → 2048 výstupných). Zásobníky a časovanie podľa WG11 N5203
//! kap. 5.5 (výťah kap. 16.7): `X_Low` má 40 podvzorkov – 8 z predošlého rámca (`tHFGen`) a 32 nových z analýzy;
//! mriežka obálok je posunutá o `tHFAdj = 2` (generovanie a úprava zapisujú `Y` od podvzorku `rate·tE(0) + 2`);
//! syntéza berie podvzorky `tHFAdj` … `tHFAdj + 31` – nízke pásma z `X_Low`, vysoké z `Y`. Prvých `lTemp` podvzorkov patrí ešte
//! poslednej obálke predošlého rámca (s jeho `kx`); `Y` za koncom rámca sa prenesie.
//!
//! Zmerané v skúške: bez údajov SBR je výstup jadro prevzorkované so ziskom 1 a oneskorením 578 + 6·64 = 962
//! výstupných vzoriek; rozhodca potvrdil posun 0 proti FFmpeg (N5203 so syntézou od podvzorku 0 by dal 1090).
//! **[!]** N5203 píše v kovariancii a generovaní `tHFGen`, sedí `tHFAdj` (H24, potvrdené rozhodcom).

use super::frekvencie::{Tabulky, Zaplaty};
use super::generator::{Predikcia, chirp, generuj, predikcia};
use super::qmf::{AnalyzaQmf, Komplex, PASIEM_ANALYZY, PASIEM_SYNTEZY, SyntezaQmf, SyntezaQmf32};
use super::uprava::{Mriezka, Nastavenia, StavUpravy, Vstup, uprav};
use crate::tabulky::sbr::{PODVZORKY_NA_USEK, T_HF_ADJ, T_HF_GEN};

/// Podvzorkov QMF v rámci 1024.
pub const PODVZORKOV: usize = 32;
/// Od ktorého podvzorku zásobníkov berie syntéza: **`T_HF_ADJ`** (predstih PS v SP 8.A.3, oneskorenie 962) – potvrdené
/// rozhodcom proti FFmpeg (posun 0); N5203 kap. 5.5 píše 0 (oneskorenie 1090) – ostáva ako variant
/// ([`super::varianty`]).
fn posun_syntezy() -> usize {
    super::varianty::posun_syntezy()
}
/// Dĺžka zásobníkov `X_Low` a `Y`.
const ZASOBNIK: usize = T_HF_GEN + PODVZORKOV;

/// Údaje SBR jedného kanála pre jeden rámec (už dekódované a dekvantizované).
#[derive(Debug, Clone, Copy)]
pub struct RamecSbr<'a> {
    pub tabulky: &'a Tabulky,
    pub zaplaty: &'a Zaplaty,
    /// `fTableLim`
    pub obmedzovac: &'a [i32],
    /// štart `k0` (zdrojové pásma predikcie `0 … k0−1`)
    pub k0: i32,
    pub mriezka: &'a Mriezka,
    /// `E_Orig` po obálkach
    pub energie: &'a [Vec<f32>],
    /// `Q_Orig` po šumových prahoch
    pub sum: &'a [Vec<f32>],
    /// `bs_invf_mode` po šumových pásmach
    pub invf: &'a [u8],
    /// `bs_add_harmonic` po pásmach vysokého rozlíšenia
    pub sinusy: &'a [bool],
    pub nastavenia: Nastavenia,
}

/// Stav SBR jedného kanála.
#[derive(Debug, Clone)]
pub struct KanalSbr {
    analyza: AnalyzaQmf,
    synteza: SyntezaQmf,
    /// 32-pásmová syntéza režimu „downsampled“ (vytvorí sa pri prvom použití)
    synteza32: Option<Box<SyntezaQmf32>>,
    x_low: Vec<[Komplex; PASIEM_ANALYZY]>,
    y: Vec<[Komplex; PASIEM_SYNTEZY]>,
    bw: Vec<f32>,
    invf: Vec<u8>,
    uprava: StavUpravy,
    /// `lTemp` a `kTemp` – časť začiatku rámca, ktorú pokrýva posledná obálka predošlého rámca
    l_temp: usize,
    k_temp: usize,
    /// vstup syntézy posledného rámca
    x: Vec<[Komplex; PASIEM_SYNTEZY]>,
}

impl Default for KanalSbr {
    fn default() -> Self {
        Self::novy()
    }
}

impl KanalSbr {
    pub fn novy() -> KanalSbr {
        KanalSbr {
            analyza: AnalyzaQmf::nova(),
            synteza: SyntezaQmf::nova(),
            synteza32: None,
            x_low: vec![[Komplex::NULA; PASIEM_ANALYZY]; ZASOBNIK],
            y: vec![[Komplex::NULA; PASIEM_SYNTEZY]; ZASOBNIK],
            bw: Vec::new(),
            invf: Vec::new(),
            uprava: StavUpravy::default(),
            l_temp: 0,
            k_temp: 0,
            x: Vec::new(),
        }
    }

    /// Reset stavu postupu (zmena hlavičky SBR) – banky QMF a zásobník `X_Low` ostávajú.
    pub fn reset_hlavicky(&mut self) {
        if !super::varianty::reset_zachova_chirp() {
            self.bw.clear();
            self.invf.clear();
        }
        if super::varianty::reset_len_sum_a_vyhladenie() {
            self.uprava.reset_tabuliek();
        } else {
            self.uprava.vynuluj();
            for r in self.y.iter_mut() {
                *r = [Komplex::NULA; PASIEM_SYNTEZY];
            }
        }
    }

    /// Spracuje rámec: `jadro` = 1024 vzoriek AAC jadra, `ramec` = údaje SBR (bez nich len prevzorkované jadro),
    /// `vystup` = 2048 vzoriek.
    pub fn spracuj(&mut self, jadro: &[f32], ramec: Option<&RamecSbr>, vystup: &mut [f32]) {
        self.priprav(jadro, ramec);
        let x = std::mem::take(&mut self.x);
        self.syntetizuj(&x, vystup);
        self.x = x;
    }

    /// Vstup syntézy rámca (32 podvzorkov × 64 pásiem) po [`KanalSbr::priprav`].
    pub fn vstup_syntezy(&self) -> &[[Komplex; PASIEM_SYNTEZY]] {
        &self.x
    }

    /// Pásma QMF 0 … `n − 1` na podvzorkoch 32 … 37 (vstup PS o 6 podvzorkov dopredu, výťah kap. 12.1) – z `X_Low`
    /// v tom istom časovaní ako syntéza [H].
    pub fn dopredu<const N: usize>(&self) -> [[Komplex; N]; 6] {
        std::array::from_fn(|j| {
            std::array::from_fn(|p| self.x_low[(PODVZORKOV + posun_syntezy() + j).min(ZASOBNIK - 1)][p])
        })
    }

    /// Syntéza QMF 32 podvzorkov `x` do `vystup`: 2048 vzoriek (64 pásiem), alebo 1024 vzoriek – režim
    /// „downsampled“ (32-pásmová syntéza z dolných 32 pásiem, [`SyntezaQmf32`]).
    pub fn syntetizuj(&mut self, x: &[[Komplex; PASIEM_SYNTEZY]], vystup: &mut [f32]) {
        if vystup.len() == 32 * PODVZORKOV {
            let s = self.synteza32.get_or_insert_with(|| Box::new(SyntezaQmf32::nova()));
            for (l, r) in x.iter().enumerate().take(PODVZORKOV) {
                s.podvzorok(r, &mut vystup[32 * l..32 * l + 32]);
            }
            return;
        }
        debug_assert_eq!(vystup.len(), 64 * PODVZORKOV);
        for (l, r) in x.iter().enumerate().take(PODVZORKOV) {
            self.synteza.podvzorok(r, &mut vystup[64 * l..64 * l + 64]);
        }
    }

    /// Analýza, generátor a úprava HF → vstup syntézy rámca (`vstup_syntezy`), zásobníky sa posunú.
    pub fn priprav(&mut self, jadro: &[f32], ramec: Option<&RamecSbr>) {
        debug_assert_eq!(jadro.len(), 32 * PODVZORKOV);
        // 1. analýza do X_Low[8 …] (variant: pásma od kx rámca nulové)
        let kx_analyzy = match ramec {
            Some(r) if super::varianty::x_low_len_pod_kx() => (r.tabulky.kx as usize).min(PASIEM_ANALYZY),
            _ => PASIEM_ANALYZY,
        };
        self.x_low.copy_within(PODVZORKOV.., 0);
        for s in 0..PODVZORKOV {
            let mut x = [Komplex::NULA; PASIEM_ANALYZY];
            self.analyza.podvzorok(&jadro[32 * s..32 * s + 32], &mut x);
            x[kx_analyzy..].fill(Komplex::NULA);
            self.x_low[T_HF_GEN + s] = x;
        }
        // 2. generátor a úprava HF
        let mut kx = PASIEM_ANALYZY;
        let mut koniec_hf = 0;
        if let Some(r) = ramec {
            let t = r.tabulky;
            kx = t.kx as usize;
            let nq = t.sumove.len() - 1;
            if self.bw.len() != nq {
                self.bw = vec![0.0; nq];
                self.invf = vec![0; nq];
            }
            for i in 0..nq {
                let teraz = r.invf.get(i).copied().unwrap_or(0);
                self.bw[i] = chirp(teraz, self.invf[i], self.bw[i]);
                self.invf[i] = teraz;
            }
            let pred: Vec<Predikcia> = (0..PASIEM_ANALYZY)
                .map(|p| {
                    if (p as i32) < r.k0 {
                        predikcia(&self.x_low, p, T_HF_ADJ..ZASOBNIK)
                    } else {
                        Predikcia::default()
                    }
                })
                .collect();
            let mr = r.mriezka;
            let od = PODVZORKY_NA_USEK * mr.t_e[0] + T_HF_ADJ;
            koniec_hf = (PODVZORKY_NA_USEK * mr.t_e[mr.t_e.len() - 1] + T_HF_ADJ).min(ZASOBNIK);
            for riadok in self.y.iter_mut().take(koniec_hf).skip(od) {
                *riadok = [Komplex::NULA; PASIEM_SYNTEZY];
            }
            generuj(&self.x_low, &mut self.y, &pred, t, r.zaplaty, &self.bw, od..koniec_hf);
            let vstup = Vstup {
                t,
                obmedzovac: r.obmedzovac,
                mriezka: mr,
                energie: r.energie,
                sum: r.sum,
                sinusy: r.sinusy,
                nastavenia: r.nastavenia,
            };
            uprav(&mut self.y, &vstup, &mut self.uprava);
        }
        // 3. vstup syntézy z podvzorkov 0 … 31 (N5203 kap. 5.5)
        self.x.resize(PODVZORKOV, [Komplex::NULA; PASIEM_SYNTEZY]);
        for l in 0..PODVZORKOV {
            let i = l + posun_syntezy();
            let x = &mut self.x[l];
            *x = [Komplex::NULA; PASIEM_SYNTEZY];
            if ramec.is_none() {
                x[..PASIEM_ANALYZY].copy_from_slice(&self.x_low[i]);
            } else {
                let k_pred = if super::varianty::prekrytie_od_vacsieho_kx() {
                    self.k_temp.max(kx)
                } else {
                    self.k_temp
                };
                let k = if l < self.l_temp { k_pred } else { kx }.min(PASIEM_ANALYZY);
                x[..k].copy_from_slice(&self.x_low[i][..k]);
                x[k..].copy_from_slice(&self.y[i][k..]);
            }
        }
        // 4. prenos Y za koncom rámca
        self.y.copy_within(PODVZORKOV.., 0);
        for r in self.y.iter_mut().skip(ZASOBNIK - PODVZORKOV) {
            *r = [Komplex::NULA; PASIEM_SYNTEZY];
        }
        if ramec.is_some() {
            self.l_temp = koniec_hf.saturating_sub(PODVZORKOV + posun_syntezy());
            self.k_temp = kx;
        } else {
            self.l_temp = 0;
            self.k_temp = 0;
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::super::frekvencie::{f_master, k0, k2, obmedzovac, odvodene, zaplaty};
    use super::*;
    use crate::tabulky::sbr::posun_startu_mpeg;

    /// Bez údajov SBR: výstup = jadro prevzorkované na dvojnásobok, oneskorenie 578 + 6·64 = 962.
    #[test]
    fn bez_sbr_prevzorkovanie_a_oneskorenie() {
        let mut k = KanalSbr::novy();
        let mut vstup = vec![0f32; 1024 * 3];
        vstup[100] = 1.0;
        let mut vystup = vec![0f32; 2048 * 3];
        for r in 0..3 {
            k.spracuj(&vstup[1024 * r..1024 * r + 1024], None, &mut vystup[2048 * r..2048 * r + 2048]);
        }
        let (vrchol, hodnota) = vystup
            .iter()
            .enumerate()
            .fold((0, 0f32), |a, (i, &v)| if v.abs() > a.1.abs() { (i, v) } else { a });
        assert_eq!(vrchol - 200, 1090 - 64 * posun_syntezy());
        assert!((hodnota - 1.0).abs() < 0.01, "{hodnota}");
    }

    /// So SBR: vysoké pásmo dostane energiu podľa obálky, nízke ostane prevzorkované jadro.
    #[test]
    fn so_sbr_vznikne_vysoke_pasmo() {
        let fs = 44_100;
        let k0 = k0(fs, i32::from(posun_startu_mpeg(fs).unwrap()[5]));
        let k2 = k2(fs, 9, k0);
        let t = odvodene(f_master(k0, k2, 2, true).unwrap(), 1, 2, k2).unwrap();
        let z = zaplaty(&t, k0, fs).unwrap();
        let lim = obmedzovac(&t, &z, 2);
        let n_high = t.vysoke.len() - 1;
        let nq = t.sumove.len() - 1;
        let mriezka =
            Mriezka { t_e: vec![0, 8, 16], vysoke: vec![true, true], t_q: vec![0, 8, 16], l_a: None };
        let energia = |e: f32| vec![vec![e; n_high], vec![e; n_high]];
        let mut s = 5u32;
        let jadro: Vec<f32> = (0..1024 * 8)
            .map(|_| {
                s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((s >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 0.5
            })
            .collect();
        let vysoka_energia = |e_orig: f32| {
            let en = energia(e_orig);
            let sum = vec![vec![0.1; nq], vec![0.1; nq]];
            let ramec = RamecSbr {
                tabulky: &t,
                zaplaty: &z,
                obmedzovac: &lim,
                k0,
                mriezka: &mriezka,
                energie: &en,
                sum: &sum,
                invf: &[2, 2, 2, 2, 2],
                sinusy: &[],
                nastavenia: Nastavenia::default(),
            };
            let mut k = KanalSbr::novy();
            let mut vystup = vec![0f32; 2048 * 8];
            for r in 0..8 {
                k.spracuj(
                    &jadro[1024 * r..1024 * r + 1024],
                    Some(&ramec),
                    &mut vystup[2048 * r..2048 * r + 2048],
                );
            }
            // energia v pásme SBR: analýza výstupu 64-pásmovou cestou nie je k dispozícii, preto rozdiel oproti
            // výstupu bez SBR (nízke pásmo je v oboch rovnaké)
            let mut bez = KanalSbr::novy();
            let mut zaklad = vec![0f32; 2048 * 8];
            for r in 0..8 {
                bez.spracuj(&jadro[1024 * r..1024 * r + 1024], None, &mut zaklad[2048 * r..2048 * r + 2048]);
            }
            assert!(vystup.iter().all(|v| v.is_finite()));
            vystup.iter().zip(&zaklad).skip(4096).map(|(a, b)| f64::from(a - b).powi(2)).sum::<f64>()
        };
        let e1 = vysoka_energia(100.0);
        let e2 = vysoka_energia(400.0);
        assert!(e1 > 0.0 && e2 > 2.0 * e1, "{e1} {e2}");
    }
}
