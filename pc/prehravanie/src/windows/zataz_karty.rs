// SPDX-License-Identifier: Apache-2.0
//! Vyťaženie grafickej karty z počítadiel systému – tie isté čísla, aké ukazuje Správca úloh.

use crate::meranie::{MotorKarty, vytazenie_karty};
use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
};
use windows::core::w;

/// Otvorené počítadlo. Vyrobiť ho trvá aj desatiny sekundy, preto len keď si človek otvorí údaje, a nie na vlákne okna.
pub struct ZatazKarty {
    dopyt: PDH_HQUERY,
    pocitadlo: PDH_HCOUNTER,
}

// SAFETY: číslo dopytu nie je viazané na vlákno; naraz ho používa len držiteľ
unsafe impl Send for ZatazKarty {}

impl ZatazKarty {
    /// `None` = systém počítadlo grafickej karty nemá.
    pub fn nova() -> Option<Self> {
        let mut z = Self { dopyt: PDH_HQUERY::default(), pocitadlo: PDH_HCOUNTER::default() };
        // SAFETY: výstupy sú platné; po neúspechu dopyt zatvorí Drop
        let v = unsafe {
            if PdhOpenQueryW(None, 0, &mut z.dopyt) != 0 {
                std::mem::forget(z);
                return None;
            }
            let cesta = w!(r"\GPU Engine(*)\Utilization Percentage");
            PdhAddEnglishCounterW(z.dopyt, cesta, 0, &mut z.pocitadlo) | PdhCollectQueryData(z.dopyt)
        };
        (v == 0).then_some(z)
    }

    /// Najvyťaženejšia kresliaca a dekódovacia časť karty od predošlého pýtania, v percentách.
    pub fn zmeraj(&mut self) -> Option<MotorKarty> {
        let (mut bajtov, mut poloziek) = (0u32, 0u32);
        // SAFETY: prvé volanie len zistí veľkosť; druhé dostane pamäť aspoň takú veľkú a zarovnanú na 8 bajtov, texty
        // mien ležia v nej a čítajú sa, kým žije
        unsafe {
            if PdhCollectQueryData(self.dopyt) != 0 {
                return None;
            }
            let v = PdhGetFormattedCounterArrayW(
                self.pocitadlo,
                PDH_FMT_DOUBLE,
                &mut bajtov,
                &mut poloziek,
                None,
            );
            if v != PDH_MORE_DATA {
                return None;
            }
            let mut pamat = vec![0u64; (bajtov as usize).div_ceil(8)];
            let kam = pamat.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            let v = PdhGetFormattedCounterArrayW(
                self.pocitadlo,
                PDH_FMT_DOUBLE,
                &mut bajtov,
                &mut poloziek,
                Some(kam),
            );
            if v != 0 {
                return None;
            }
            let polozky = std::slice::from_raw_parts(kam, poloziek as usize);
            Some(vytazenie_karty(
                polozky
                    .iter()
                    .filter(|p| p.FmtValue.CStatus == 0)
                    .filter_map(|p| Some((p.szName.to_string().ok()?, p.FmtValue.Anonymous.doubleValue))),
            ))
        }
    }
}

impl Drop for ZatazKarty {
    fn drop(&mut self) {
        // SAFETY: vlastný otvorený dopyt, zatvára sa raz aj so svojím počítadlom
        let _ = unsafe { PdhCloseQuery(self.dopyt) };
    }
}
