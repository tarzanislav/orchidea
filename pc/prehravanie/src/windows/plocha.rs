// SPDX-License-Identifier: Apache-2.0
//! **Plocha obrazu pod rozhraním.**
//!
//! Snímky majú rozmer videa, nie okna. Na veľkosť okna ich zväčší až skladanie obrazovky vo Windows, takže pri
//! ťahaní okna ani na celej obrazovke sa nič nevytvára nanovo a nemá čo bliknúť.
//!
//! Dva spôsoby, ako obraz pod stránku dostať; ktorý sa použije, rozhodne skúška:
//! * [`Sposob::Kompozicia`] – vrstva DirectComposition priamo v okne programu, za jeho podradenými oknami;
//! * [`Sposob::Podokno`] – samostatné podradené okno úplne naspodku.
//!
//! Plochu vytvára, posúva a ruší len hlavné vlákno (vlákno okna); snímky do nej posiela [`super::premietac`].

use crate::umiestnenie::Obdlznik;
use std::sync::Once;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::DirectComposition::{
    DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR, DCompositionCreateDevice, IDCompositionDevice,
    IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_MWA_NO_ALT_ENTER, DXGI_MWA_NO_WINDOW_CHANGES, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT, DXGI_SWAP_EFFECT_FLIP_DISCARD,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice, IDXGIOutput, IDXGISwapChain2,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_BOTTOM, RegisterClassExW, SW_HIDE, SW_SHOWNA,
    SWP_NOACTIVATE, SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WNDCLASSEXW, WS_CHILD,
};
use windows::core::{Interface, Result, w};

use super::grafika::Grafika;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sposob {
    Kompozicia,
    Podokno,
}

enum Hostenie {
    Kompozicia { zariadenie: IDCompositionDevice, ciel: IDCompositionTarget, vrstva: IDCompositionVisual },
    Podokno(HWND),
}

pub struct Plocha {
    retaz: IDXGISwapChain2,
    hostenie: Hostenie,
    video: (u32, u32),
}

// SAFETY: Plochu smie používať len vlákno okna (pozri opis modulu); presun medzi vláknami potrebuje len jej majiteľ,
// ktorý ju drží v zdieľanom stave okna. DirectComposition aj DXGI sú navyše voľne použiteľné z viacerých vlákien.
unsafe impl Send for Plocha {}
// SAFETY: ako vyššie; metódy nemenia vnútro štruktúry, len volajú systém.
unsafe impl Sync for Plocha {}

impl Plocha {
    /// Vytvorí skrytú plochu v okne programu. Volať z vlákna okna.
    pub fn nova(g: &Grafika, okno: HWND, sposob: Sposob, video: (u32, u32)) -> Result<Self> {
        let opis = DXGI_SWAP_CHAIN_DESC1 {
            Width: video.0,
            Height: video.1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 3,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            Flags: DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32,
            ..Default::default()
        };
        let tovaren = g.tovaren()?;
        // SAFETY: všetky objekty sú platné, okno patrí tomuto programu a volanie ide z jeho vlákna
        let (retaz, hostenie) = unsafe {
            match sposob {
                Sposob::Kompozicia => {
                    let retaz =
                        tovaren.CreateSwapChainForComposition(&g.zariadenie, &opis, None::<&IDXGIOutput>)?;
                    let zariadenie: IDCompositionDevice =
                        DCompositionCreateDevice(&g.zariadenie.cast::<IDXGIDevice>()?)?;
                    let ciel = zariadenie.CreateTargetForHwnd(okno, false)?;
                    let vrstva = zariadenie.CreateVisual()?;
                    vrstva.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
                    vrstva.SetContent(&retaz)?;
                    (retaz, Hostenie::Kompozicia { zariadenie, ciel, vrstva })
                }
                Sposob::Podokno => {
                    let podokno = podokno(okno)?;
                    let retaz = tovaren
                        .CreateSwapChainForHwnd(&g.zariadenie, podokno, &opis, None, None::<&IDXGIOutput>)
                        .inspect_err(|_| {
                            let _ = DestroyWindow(podokno);
                        })?;
                    let _ = tovaren
                        .MakeWindowAssociation(podokno, DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES);
                    (retaz, Hostenie::Podokno(podokno))
                }
            }
        };
        let retaz: IDXGISwapChain2 = retaz.cast()?;
        // SAFETY: reťaz má príznak čakania; dve pripravené snímky pokryjú krátke zaváhanie procesora
        unsafe { retaz.SetMaximumFrameLatency(2)? };
        Ok(Self { retaz, hostenie, video })
    }

    pub fn video(&self) -> (u32, u32) {
        self.video
    }

    /// Reťaz snímok pre vlákno premietania.
    pub fn retaz(&self) -> IDXGISwapChain2 {
        self.retaz.clone()
    }

    /// Posunie a zväčší obraz v okne.
    pub fn umiestni(&self, kam: Obdlznik) -> Result<()> {
        // SAFETY: objekty sú platné, volá vlákno okna
        unsafe {
            match &self.hostenie {
                Hostenie::Kompozicia { zariadenie, vrstva, .. } => {
                    vrstva.SetTransform2(&windows_numerics::Matrix3x2 {
                        M11: kam.sirka as f32 / self.video.0.max(1) as f32,
                        M12: 0.0,
                        M21: 0.0,
                        M22: kam.vyska as f32 / self.video.1.max(1) as f32,
                        M31: kam.x as f32,
                        M32: kam.y as f32,
                    })?;
                    zariadenie.Commit()
                }
                Hostenie::Podokno(h) => SetWindowPos(
                    *h,
                    Some(HWND_BOTTOM),
                    kam.x,
                    kam.y,
                    kam.sirka.cast_signed(),
                    kam.vyska.cast_signed(),
                    SWP_NOACTIVATE,
                ),
            }
        }
    }

    pub fn ukaz(&self, ano: bool) -> Result<()> {
        // SAFETY: ako vyššie
        unsafe {
            match &self.hostenie {
                Hostenie::Kompozicia { zariadenie, ciel, vrstva } => {
                    if ano {
                        ciel.SetRoot(vrstva)?;
                    } else {
                        ciel.SetRoot(None::<&IDCompositionVisual>)?;
                    }
                    zariadenie.Commit()
                }
                Hostenie::Podokno(h) => {
                    let _ = ShowWindow(*h, if ano { SW_SHOWNA } else { SW_HIDE });
                    Ok(())
                }
            }
        }
    }
}

impl Drop for Plocha {
    fn drop(&mut self) {
        let _ = self.ukaz(false);
        if let Hostenie::Podokno(h) = self.hostenie {
            // SAFETY: okno sme vytvorili my na tomto vlákne
            let _ = unsafe { DestroyWindow(h) };
        }
    }
}

unsafe extern "system" fn sprava(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: predáva nezmenené parametre od systému
    unsafe { DefWindowProcW(h, m, w, l) }
}

/// Podradené okno pre obraz: skryté, naspodku, bez vlastného pozadia (systém do neho nič nekreslí).
fn podokno(rodic: HWND) -> Result<HWND> {
    static TRIEDA: Once = Once::new();
    let meno = w!("ORCHIDEA_OBRAZ");
    // SAFETY: vlastný modul, trieda sa registruje raz a jej obsluha je platná celý čas behu
    unsafe {
        let modul: HINSTANCE = GetModuleHandleW(None)?.into();
        TRIEDA.call_once(|| {
            let t = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(sprava),
                hInstance: modul,
                lpszClassName: meno,
                ..Default::default()
            };
            RegisterClassExW(&t);
        });
        let h = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            meno,
            None,
            WS_CHILD,
            0,
            0,
            16,
            16,
            Some(rodic),
            None,
            Some(modul),
            None,
        )?;
        let _ = SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 16, 16, SWP_NOACTIVATE);
        Ok(h)
    }
}
