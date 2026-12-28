// SPDX-License-Identifier: Apache-2.0
//! Grafická karta: zariadenie Direct3D 11, na ktorom sa kreslí aj dekóduje.

use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1,
    D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_FLAG, D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
    D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_ADAPTER_DESC1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIAdapter, IDXGIAdapter1, IDXGIDevice1, IDXGIFactory2,
};
use windows::core::{Interface, Result};

/// Zariadenie grafickej karty. Kópia ukazuje na to isté zariadenie.
#[derive(Clone)]
pub struct Grafika {
    pub zariadenie: ID3D11Device,
    pub kontext: ID3D11DeviceContext,
    /// kreslí procesor, lebo grafická karta alebo jej ovládač chýba
    pub softverova: bool,
}

/// Je to náhradné kreslenie Windows (Microsoft Basic Render Driver), teda nie skutočná grafická karta?
fn kresli_procesor(d: &DXGI_ADAPTER_DESC1) -> bool {
    d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 || (d.VendorId, d.DeviceId) == (0x1414, 0x8c)
}

impl Grafika {
    pub fn nova() -> Result<Self> {
        let video = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
        Self::vytvor(false, video)
            .or_else(|_| Self::vytvor(false, D3D11_CREATE_DEVICE_BGRA_SUPPORT))
            .or_else(|_| Self::vytvor(true, D3D11_CREATE_DEVICE_BGRA_SUPPORT))
    }

    fn vytvor(softverova: bool, priznaky: D3D11_CREATE_DEVICE_FLAG) -> Result<Self> {
        let druh = if softverova { D3D_DRIVER_TYPE_WARP } else { D3D_DRIVER_TYPE_HARDWARE };
        let urovne =
            [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0];
        let (mut zariadenie, mut kontext) = (None, None);
        // SAFETY: ukazovatele na výstupy sú platné; pri úspechu ich systém vyplní
        unsafe {
            D3D11CreateDevice(
                None::<&IDXGIAdapter>,
                druh,
                HMODULE::default(),
                priznaky,
                Some(&urovne),
                D3D11_SDK_VERSION,
                Some(&mut zariadenie),
                None,
                Some(&mut kontext),
            )?;
        }
        let zariadenie: ID3D11Device = zariadenie.ok_or_else(windows::core::Error::empty)?;
        let kontext: ID3D11DeviceContext = kontext.ok_or_else(windows::core::Error::empty)?;
        // dekodér a kreslenie budú na rôznych vláknach
        if let Ok(m) = kontext.cast::<ID3D11Multithread>() {
            // SAFETY: jednoduché nastavenie zariadenia
            let _ = unsafe { m.SetMultithreadProtected(true) };
        }
        let mut g = Self { zariadenie, kontext, softverova };
        // bez grafickej karty Windows vydá za „hardvérové“ aj zariadenie, kde všetko počíta procesor
        if !softverova {
            // SAFETY: rozhranie patrí práve vytvorenému zariadeniu
            g.softverova = kresli_procesor(&unsafe { g.karta()?.GetDesc1()? });
        }
        Ok(g)
    }

    pub fn karta(&self) -> Result<IDXGIAdapter1> {
        // SAFETY: rozhrania patria platnému zariadeniu
        unsafe { self.zariadenie.cast::<IDXGIDevice1>()?.GetAdapter()?.cast() }
    }

    pub fn tovaren(&self) -> Result<IDXGIFactory2> {
        // SAFETY: ako vyššie
        unsafe { self.karta()?.GetParent() }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn nahradne_kreslenie_nie_je_karta() {
        let d = |vyrobca, zariadenie, priznaky| DXGI_ADAPTER_DESC1 {
            VendorId: vyrobca,
            DeviceId: zariadenie,
            Flags: priznaky,
            ..Default::default()
        };
        assert!(kresli_procesor(&d(0x1414, 0x8c, 0)));
        assert!(kresli_procesor(&d(0x1414, 0x8c, DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32)));
        assert!(!kresli_procesor(&d(0x8086, 0x8c, 0)));
        assert!(!kresli_procesor(&d(0x10de, 0x1234, 0)));
    }
}
