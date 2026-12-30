// SPDX-License-Identifier: Apache-2.0
//! Systém sám ohlási, že sa zmenil predvolený zvukový výstup alebo pribudol či zmizol iný (pripojené slúchadlá). Pýtať sa ho dookola by na chvíľu
//! zdržalo vlákno, ktoré ukazuje obraz.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::{
    DEVICE_STATE, EDataFlow, ERole, IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl,
    MMDeviceEnumerator, eConsole, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::core::{PCWSTR, Result, implement};

/// Hlásenia chodia na vlákne systému, preto sa tu len zdvihne príznak.
#[implement(IMMNotificationClient)]
struct Prijemca(Arc<AtomicBool>);

impl IMMNotificationClient_Impl for Prijemca_Impl {
    fn OnDefaultDeviceChanged(&self, smer: EDataFlow, uloha: ERole, _: &PCWSTR) -> Result<()> {
        if smer == eRender && uloha == eConsole {
            self.0.store(true, Ordering::Relaxed);
        }
        Ok(())
    }
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.0.store(true, Ordering::Relaxed);
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

/// Prihlásenie na hlásenia; platí, kým žije.
pub struct Strazca {
    zariadenia: IMMDeviceEnumerator,
    prijemca: IMMNotificationClient,
    zmena: Arc<AtomicBool>,
}

impl Strazca {
    /// Vlákno musí mať zapnutý COM ([`super::zvuk::Com`]).
    pub fn novy() -> Result<Self> {
        let zmena = Arc::new(AtomicBool::new(false));
        let prijemca: IMMNotificationClient = Prijemca(zmena.clone()).into();
        // SAFETY: platné rozhrania; odhlási sa v Drop
        unsafe {
            let zariadenia: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            zariadenia.RegisterEndpointNotificationCallback(&prijemca)?;
            Ok(Self { zariadenia, prijemca, zmena })
        }
    }

    /// Zmenilo sa niečo na výstupoch od predošlého pýtania?
    pub fn zmena(&self) -> bool {
        self.zmena.swap(false, Ordering::Relaxed)
    }
}

impl Drop for Strazca {
    fn drop(&mut self) {
        // SAFETY: to isté prihlásenie; systém pred návratom dokončí rozbehnuté hlásenie
        let _ = unsafe { self.zariadenia.UnregisterEndpointNotificationCallback(&self.prijemca) };
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod skusky {
    use super::*;
    use windows::Win32::Media::Audio::DEVICE_STATE_ACTIVE;
    use windows::core::w;

    #[test]
    fn hlasi_len_vystup_pre_filmy() {
        let _com = super::super::zvuk::Com::zapni().unwrap();
        // počítač bez zvukovej služby (niektoré virtuálne stroje) nemá čo strážiť
        let Ok(s) = Strazca::novy() else { return };
        assert!(!s.zmena());
        for (smer, ma) in [(windows::Win32::Media::Audio::eCapture, false), (eRender, true)] {
            // SAFETY: vlastné rozhranie, text žije počas volania
            unsafe { s.prijemca.OnDefaultDeviceChanged(smer, eConsole, w!("x")).unwrap() };
            assert_eq!((s.zmena(), s.zmena()), (ma, false));
        }
        // SAFETY: ako vyššie
        unsafe { s.prijemca.OnDeviceStateChanged(w!("x"), DEVICE_STATE_ACTIVE).unwrap() };
        assert!(s.zmena(), "vybraný výstup sa mohol vrátiť");
    }
}
