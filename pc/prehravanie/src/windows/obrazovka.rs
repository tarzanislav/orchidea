// SPDX-License-Identifier: Apache-2.0
//! **Obrazovka, na ktorej je okno:** má práve zapnuté HDR a aký jas zvládne? Človek môže HDR kedykoľvek vypnúť alebo
//! okno pretiahnuť na inú obrazovku. Systém sa preto pýta stále, ale len lacnými otázkami; obrazovky sa vypisujú, až
//! keď povie, že sa niečo zmenilo.

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dxgi::Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput6};
use windows::Win32::Graphics::Gdi::{HMONITOR, MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows::core::Interface;

const OVERIT_NS: i64 = 250_000_000;
/// Jas, keď ho obrazovka nehovorí alebo nehovorí nič rozumné: bežná úroveň prípravy filmov.
const NEZNAMY_JAS: u32 = 1_000;

/// Kedy ide film v HDR na obrazovku bez prevodu na bežný obraz.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NaHdr {
    #[default]
    Nikdy,
    /// keď má obrazovka, na ktorej je okno, zapnuté HDR
    PodlaObrazovky,
    /// vždy, akoby mala tento najväčší jas (skúška na počítači bez takej obrazovky)
    Vzdy(u32),
}

pub struct Obrazovka {
    kedy: NaHdr,
    zname: Option<Zname>,
    overene_ns: Option<i64>,
}

struct Zname {
    /// zoznam obrazoviek, z ktorého údaj je
    tovaren: IDXGIFactory1,
    monitor: HMONITOR,
    jas: Option<u32>,
}

fn rozumny(jas: f32) -> u32 {
    if (100.0..=10_000.0).contains(&jas) { jas.round() as u32 } else { NEZNAMY_JAS }
}

fn jas_monitora(t: &IDXGIFactory1, m: HMONITOR) -> Option<u32> {
    // SAFETY: platná továreň; vypisuje sa po prvú chybu, teda po koniec zoznamu
    unsafe {
        let karty = (0..).map_while(|i| t.EnumAdapters1(i).ok());
        let mut vystupy = karty.flat_map(|k| (0..).map_while(move |i| k.EnumOutputs(i).ok()));
        let d = vystupy
            .find_map(|v| v.cast::<IDXGIOutput6>().ok()?.GetDesc1().ok().filter(|d| d.Monitor == m))?;
        (d.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020).then(|| rozumny(d.MaxLuminance))
    }
}

impl Obrazovka {
    pub fn nova(kedy: NaHdr) -> Self {
        Self { kedy, zname: None, overene_ns: None }
    }

    /// Najväčší jas v cd/m², s ktorým sa má film v HDR kresliť; `None` = previesť ho na bežný obraz.
    pub fn hdr(&mut self, okno: HWND, t: i64) -> Option<u32> {
        match self.kedy {
            NaHdr::Nikdy => None,
            NaHdr::PodlaObrazovky => self.zapnute(okno, t),
            NaHdr::Vzdy(jas) => Some(jas),
        }
    }

    fn zapnute(&mut self, okno: HWND, t: i64) -> Option<u32> {
        let nedavno = self.overene_ns.is_some_and(|o| (t - o).abs() < OVERIT_NS);
        if !nedavno {
            self.overene_ns = Some(t);
            // SAFETY: neplatné okno dá najbližšiu obrazovku; otázka oknu neposiela správu
            let m = unsafe { MonitorFromWindow(okno, MONITOR_DEFAULTTONEAREST) };
            // SAFETY: platné rozhranie
            let plati = |z: &Zname| z.monitor == m && unsafe { z.tovaren.IsCurrent() }.as_bool();
            if !self.zname.as_ref().is_some_and(plati) {
                // SAFETY: jednoduché vytvorenie objektu
                let tovaren = unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }.ok();
                self.zname = tovaren.map(|t| Zname { jas: jas_monitora(&t, m), monitor: m, tovaren: t });
            }
        }
        self.zname.as_ref()?.jas
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn jas_obrazovky() {
        assert_eq!(
            [0.0, 80.0, 400.4, 1499.0, 99_999.0, f32::NAN].map(rozumny),
            [1000, 1000, 400, 1499, 1000, 1000]
        );
    }

    /// Otázka prejde aj bez okna; CI ani Wine HDR nemajú.
    #[test]
    fn bezna_obrazovka() {
        let mut o = Obrazovka::nova(NaHdr::PodlaObrazovky);
        assert_eq!((o.hdr(HWND::default(), 0), o.hdr(HWND::default(), 1)), (None, None));
        assert!(o.overene_ns == Some(0));
    }
}
