// SPDX-License-Identifier: Apache-2.0
//! Grafická karta: zariadenie Direct3D 11, na ktorom sa kreslí aj dekóduje.

use orchidea_hevc::odtlacok::{hex, md5_roviny};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP,
    D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_FLAG, D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
    D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_DESC1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIAdapter, IDXGIAdapter1,
    IDXGIDevice, IDXGIDevice1, IDXGIFactory1, IDXGIFactory2,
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

/// Zariadenie, na ktorom sa dá aj dekódovať.
const S_VIDEOM: D3D11_CREATE_DEVICE_FLAG =
    D3D11_CREATE_DEVICE_FLAG(D3D11_CREATE_DEVICE_BGRA_SUPPORT.0 | D3D11_CREATE_DEVICE_VIDEO_SUPPORT.0);

/// Je to náhradné kreslenie Windows (Microsoft Basic Render Driver), teda nie skutočná grafická karta?
fn kresli_procesor(d: &DXGI_ADAPTER_DESC1) -> bool {
    d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 || (d.VendorId, d.DeviceId) == (0x1414, 0x8c)
}

impl Grafika {
    pub fn nova() -> Result<Self> {
        Self::vytvor(D3D_DRIVER_TYPE_HARDWARE, None, S_VIDEOM)
            .or_else(|_| Self::vytvor(D3D_DRIVER_TYPE_HARDWARE, None, D3D11_CREATE_DEVICE_BGRA_SUPPORT))
            .or_else(|_| Self::vytvor(D3D_DRIVER_TYPE_WARP, None, D3D11_CREATE_DEVICE_BGRA_SUPPORT))
    }

    /// Nové zariadenie na tej istej karte.
    pub fn na_karte(k: &IDXGIAdapter1) -> Result<Self> {
        Self::vytvor(D3D_DRIVER_TYPE_UNKNOWN, Some(&k.cast()?), S_VIDEOM)
    }

    /// Všetky skutočné karty v počítači (notebook máva dve), prvá je tá, na ktorej sa kreslí.
    pub fn karty() -> Vec<IDXGIAdapter1> {
        // SAFETY: továreň je platná, vypisuje sa po prvú chybu, teda po koniec zoznamu
        let vsetky: Vec<_> = unsafe {
            CreateDXGIFactory1::<IDXGIFactory1>()
                .map(|t| (0..).map_while(|i| t.EnumAdapters1(i).ok()).collect())
                .unwrap_or_default()
        };
        // SAFETY: platné rozhranie
        let opis = |k: &IDXGIAdapter1| unsafe { k.GetDesc1() }.ok().filter(|d| !kresli_procesor(d));
        let kresliaca =
            Self::nova().and_then(|g| g.karta()).ok().and_then(|k| opis(&k)).map(|d| d.AdapterLuid);
        let mut v: Vec<_> = vsetky.into_iter().filter_map(|k| Some((opis(&k)?.AdapterLuid, k))).collect();
        v.sort_by_key(|(id, _)| Some(*id) != kresliaca);
        v.dedup_by(|a, b| a.0 == b.0);
        v.into_iter().map(|(_, k)| k).collect()
    }

    /// Odtlačok karty a verzie jej ovládača; typ karty sa z neho nedá prečítať.
    pub fn podpis(k: &IDXGIAdapter1) -> Result<String> {
        // SAFETY: platné rozhranie
        let (d, ovladac) =
            unsafe { (k.GetDesc1()?, k.CheckInterfaceSupport(&IDXGIDevice::IID).unwrap_or(0)) };
        let cisla = [d.VendorId, d.DeviceId, d.SubSysId, d.Revision];
        let mut v: Vec<u8> = cisla.iter().flat_map(|x| x.to_le_bytes()).collect();
        v.extend(ovladac.to_le_bytes());
        Ok(hex(&md5_roviny(&v, v.len(), 1, v.len())))
    }

    fn vytvor(
        druh: D3D_DRIVER_TYPE,
        karta: Option<&IDXGIAdapter>,
        priznaky: D3D11_CREATE_DEVICE_FLAG,
    ) -> Result<Self> {
        let softverova = druh == D3D_DRIVER_TYPE_WARP;
        let urovne =
            [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0];
        let (mut zariadenie, mut kontext) = (None, None);
        // SAFETY: ukazovatele na výstupy sú platné; pri úspechu ich systém vyplní
        unsafe {
            D3D11CreateDevice(
                karta,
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
