//! **Stereo M/S** (súčet a rozdiel) a **intenzitné stereo** páru kanálov (CPE so spoločným oknom –
//! oba kanály majú rovnaké [`Rozlozenie`]).
//!
//! # M/S
//! Kodér T403 §5.5.2 posiela `M = (L + R)/2`, `S = (L − R)/2`; dekodér to obráti presne:
//! **`L = M + S`, `R = M − S`** (bez činiteľa 1/√2). Robí sa v pásmach, kde je `ms_used` (alebo všade pri
//! `ms_mask_present = 2`), a nie v pásmach šumu ani intenzity – tam má bit `ms_used` iný význam
//! (US 6,766,293 pre šum v oboch kanáloch; šum len v jednom kanáli a intenzita \[H\]).
//!
//! # Intenzita \[H\] – overiť podľa N2203 / konformančných tokov
//! V pásme pravého kanála s knihou 14/15 sa pravý kanál vypočíta z ľavého:
//! **`R[k] = s · 0,5^(¼·poloha) · L[k]`**, kde `s = +1` pre INTENSITY_HCB (15) a `−1` pre INTENSITY_HCB2
//! (14); pri `ms_mask_present = 1` a `ms_used[g][sfb] = 1` sa `s` obráti. Ľavý kanál ostane, ako je.
//! Krok polohy je ako krok škálovacieho faktora (1,5 dB). Princíp (jeden kanál a smer na pásmo) je
//! z literatúry (Herre–Brandenburg–Lederer, AES 96, 1994); presné znamienka a mierka sú \[H\].

use super::{ChybaSpektra, Pasmo, Rozlozenie, mocnina_stvrtiny};
use crate::banka::DLZKA_RAMCA;

/// Maska M/S páru kanálov (`ms_mask_present` a `ms_used[g][sfb]`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MsMaska<'a> {
    /// `ms_mask_present = 0` – M/S sa nepoužíva.
    #[default]
    Ziadna,
    /// `ms_mask_present = 1` – bit na pásmo, pole `[g · krok + sfb]` ([`Rozlozenie::index`]).
    Pasma(&'a [bool]),
    /// `ms_mask_present = 2` – M/S vo všetkých pásmach.
    Vsetky,
}

impl<'a> MsMaska<'a> {
    /// Z poľa `ms_mask_present` (2 bity) a bitov `ms_used` (použijú sa len pri hodnote 1).
    /// Hodnota 3 je rezervovaná → chyba \[H\].
    pub fn z_bitov(ms_mask_present: u8, ms_used: &'a [bool]) -> Result<MsMaska<'a>, ChybaSpektra> {
        match ms_mask_present {
            0 => Ok(MsMaska::Ziadna),
            1 => Ok(MsMaska::Pasma(ms_used)),
            2 => Ok(MsMaska::Vsetky),
            _ => Err(ChybaSpektra::ZlaMsMaska),
        }
    }

    /// Je M/S zapnuté v pásme `i` (`g · krok + sfb`)?
    pub fn pouzite(&self, i: usize) -> bool {
        match self {
            MsMaska::Ziadna => false,
            MsMaska::Pasma(bity) => bity.get(i).copied().unwrap_or(false),
            MsMaska::Vsetky => true,
        }
    }

    /// Obráti bit `ms_used` znamienko intenzity v pásme `i`? Len pri `ms_mask_present = 1` \[H\].
    pub fn obrat_intenzitu(&self, i: usize) -> bool {
        matches!(self, MsMaska::Pasma(_)) && self.pouzite(i)
    }

    fn over(&self, rozlozenie: &Rozlozenie<'_>) -> Result<(), ChybaSpektra> {
        match self {
            MsMaska::Pasma(bity) => rozlozenie.over_dlzku(bity.len()),
            _ => Ok(()),
        }
    }
}

/// Stereo M/S páru: v pásmach s M/S (a bez šumu a intenzity) `L = M + S`, `R = M − S`.
pub fn ms_stereo(
    lavy: &mut [f32; DLZKA_RAMCA],
    pravy: &mut [f32; DLZKA_RAMCA],
    rozlozenie: &Rozlozenie<'_>,
    pasma_lave: &[Pasmo],
    pasma_prave: &[Pasmo],
    maska: MsMaska<'_>,
) -> Result<(), ChybaSpektra> {
    rozlozenie.over_dlzku(pasma_lave.len())?;
    rozlozenie.over_dlzku(pasma_prave.len())?;
    maska.over(rozlozenie)?;
    if maska == MsMaska::Ziadna {
        return Ok(());
    }
    rozlozenie.pre_kazde(|i, rozsah| {
        let (l, r) = (pasma_lave[i], pasma_prave[i]);
        if !maska.pouzite(i) || l.je_sum() || r.je_sum() || l.je_intenzita() || r.je_intenzita() {
            return;
        }
        for (m, s) in lavy[rozsah.clone()].iter_mut().zip(&mut pravy[rozsah]) {
            let (mm, ss) = (*m, *s);
            *m = mm + ss;
            *s = mm - ss;
        }
    });
    Ok(())
}

/// Intenzitné stereo: v pásmach pravého kanála [`Pasmo::Intenzita`] `R = ±0,5^(¼·poloha)·L` \[H\].
pub fn intenzitne_stereo(
    lavy: &[f32; DLZKA_RAMCA],
    pravy: &mut [f32; DLZKA_RAMCA],
    rozlozenie: &Rozlozenie<'_>,
    pasma_prave: &[Pasmo],
    maska: MsMaska<'_>,
) -> Result<(), ChybaSpektra> {
    rozlozenie.over_dlzku(pasma_prave.len())?;
    maska.over(rozlozenie)?;
    rozlozenie.pre_kazde(|i, rozsah| {
        let Pasmo::Intenzita { poloha, protifaza } = pasma_prave[i] else { return };
        let mut mierka = mocnina_stvrtiny(-(poloha as i32));
        if protifaza != maska.obrat_intenzitu(i) {
            mierka = -mierka;
        }
        for (r, &l) in pravy[rozsah.clone()].iter_mut().zip(&lavy[rozsah]) {
            *r = mierka * l;
        }
    });
    Ok(())
}

/// Celé stereo páru: najprv [`ms_stereo`], potom [`intenzitne_stereo`].
pub fn stereo(
    lavy: &mut [f32; DLZKA_RAMCA],
    pravy: &mut [f32; DLZKA_RAMCA],
    rozlozenie: &Rozlozenie<'_>,
    pasma_lave: &[Pasmo],
    pasma_prave: &[Pasmo],
    maska: MsMaska<'_>,
) -> Result<(), ChybaSpektra> {
    ms_stereo(lavy, pravy, rozlozenie, pasma_lave, pasma_prave, maska)?;
    intenzitne_stereo(lavy, pravy, rozlozenie, pasma_prave, maska)
}
