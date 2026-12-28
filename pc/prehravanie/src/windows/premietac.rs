// SPDX-License-Identifier: Apache-2.0
//! **Premietanie snímok** – vlákno, ktoré kreslí snímku za snímkou v rytme obrazovky a meria, čo sa naozaj ukázalo.
//!
//! Vlákno spí, kým systém nepovie, že chce ďalšiu snímku; pri pozastavení nerobí nič a ostáva stáť posledná snímka.

use super::cas;
use super::grafika::Grafika;
use crate::meranie::{Rytmus, Straty, Vzorka, interval_pre};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::Graphics::Direct3D11::{ID3D11DeviceContext, ID3D11RenderTargetView, ID3D11Texture2D};
use windows::Win32::Graphics::Dwm::{DWM_TIMING_INFO, DwmGetCompositionTimingInfo};
use windows::Win32::Graphics::Dxgi::{
    DXGI_ERROR_FRAME_STATISTICS_DISJOINT, DXGI_FRAME_STATISTICS, DXGI_FRAME_STATISTICS_MEDIA, DXGI_PRESENT,
    IDXGISwapChain2, IDXGISwapChainMedia,
};
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, WaitForSingleObject,
};
use windows::core::{Interface, Result, w};

/// Čo sa má nakresliť. Kreslí do snímky v rozmere videa.
pub trait Kreslic: Send {
    /// `snimka` je poradie od spustenia; `znacka` = práve treba ukázať, že prišiel klik (skúška oneskorenia).
    fn kresli(&mut self, k: &ID3D11DeviceContext, ciel: &ID3D11RenderTargetView, snimka: u64, znacka: bool);
}

/// Namerané od posledného [`Premietac::vezmi`].
#[derive(Debug, Clone)]
pub struct Meranie {
    /// podľa toho, čo hlási systém; pri `odhad` prázdne
    pub straty: Straty,
    /// podľa hodín, nezávisle od systému
    pub rytmus: Rytmus,
    /// koľko snímok obrazovka zobrazila skladaním, priamo z grafickej karty (prekrytie), inak, neúspešne
    pub cesty: [u64; 4],
    /// systém o zobrazených snímkach nič nehlási; platí len počítanie podľa hodín
    pub odhad: bool,
    /// oneskorenie od kliku po jeho ukázanie na obrazovke, v milisekundách
    pub kliky_ms: Vec<f64>,
    pub trvanie_s: f64,
}

impl Meranie {
    fn nove(interval: u32) -> Self {
        Self {
            straty: Straty::nove(interval),
            rytmus: Rytmus::novy(f64::from(interval) * obnova_s()),
            cesty: [0; 4],
            odhad: false,
            kliky_ms: Vec::new(),
            trvanie_s: 0.0,
        }
    }
}

struct Stav {
    hra: bool,
    koniec: bool,
    /// čas kliku (sekundy podľa [`cas`]), ktorý ešte neprišiel na obrazovku
    klik: Option<f64>,
    meranie: Meranie,
    chyba: Option<String>,
}

struct Zdielane {
    stav: Mutex<Stav>,
    zmena: Condvar,
}

impl Zdielane {
    fn stav(&self) -> MutexGuard<'_, Stav> {
        self.stav.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct Premietac {
    z: Arc<Zdielane>,
    vlakno: Option<JoinHandle<()>>,
    interval: u32,
}

/// Obnovovacia frekvencia, s ktorou Windows skladá obrazovku.
pub fn obnov_za_sekundu() -> Option<f64> {
    let mut i = DWM_TIMING_INFO { cbSize: size_of::<DWM_TIMING_INFO>() as u32, ..Default::default() };
    // SAFETY: štruktúra má vyplnenú veľkosť; prázdne okno = celá obrazovka
    unsafe { DwmGetCompositionTimingInfo(HWND::default(), &mut i).ok()? };
    let r = i.rateRefresh;
    (r.uiDenominator > 0 && r.uiNumerator > 0).then(|| f64::from(r.uiNumerator) / f64::from(r.uiDenominator))
}

/// Trvanie jednej obnovy obrazovky v sekundách.
fn obnova_s() -> f64 {
    1.0 / obnov_za_sekundu().unwrap_or(60.0)
}

impl Premietac {
    /// Spustí vlákno v pozastavenom stave.
    pub fn spusti(g: &Grafika, retaz: IDXGISwapChain2, kreslic: Box<dyn Kreslic>) -> Self {
        let interval = interval_pre(obnov_za_sekundu().unwrap_or(60.0));
        let z = Arc::new(Zdielane {
            stav: Mutex::new(Stav {
                hra: false,
                koniec: false,
                klik: None,
                meranie: Meranie::nove(interval),
                chyba: None,
            }),
            zmena: Condvar::new(),
        });
        let (zv, g) = (z.clone(), g.clone());
        let vlakno = thread::spawn(move || {
            if let Err(e) = premietaj(&zv, &g, &retaz, kreslic, interval) {
                zv.stav().chyba = Some(e.to_string());
            }
        });
        Self { z, vlakno: Some(vlakno), interval }
    }

    /// Koľko obnov obrazovky trvá jedna snímka.
    pub fn interval(&self) -> u32 {
        self.interval
    }

    pub fn hraj(&self, ano: bool) {
        self.z.stav().hra = ano;
        self.z.zmena.notify_all();
    }

    /// Klik v čase `kedy` (sekundy podľa [`cas::teraz`]): ukáže sa v najbližšej snímke a zmeria sa, kedy ju bolo vidno.
    pub fn klik(&self, kedy: f64) {
        self.z.stav().klik = Some(kedy);
    }

    /// Vráti namerané a začne merať odznova.
    pub fn vezmi(&self) -> Meranie {
        std::mem::replace(&mut self.z.stav().meranie, Meranie::nove(self.interval))
    }

    pub fn chyba(&self) -> Option<String> {
        self.z.stav().chyba.clone()
    }
}

impl Drop for Premietac {
    fn drop(&mut self) {
        self.z.stav().koniec = true;
        self.z.zmena.notify_all();
        if let Some(v) = self.vlakno.take() {
            let _ = v.join();
        }
    }
}

/// Čo systém hlási o zobrazení poslednej snímky.
enum Hlasenie {
    Vzorka { v: Vzorka, sync_obnova: u32, sync_cas: f64, cesta: Option<usize> },
    Prerusene,
    Nic,
}

fn hlasenie(retaz: &IDXGISwapChain2, media: Option<&IDXGISwapChainMedia>) -> Hlasenie {
    // SAFETY: štruktúry žijú počas volaní, rozhrania sú platné
    unsafe {
        if let Some(m) = media {
            let mut s = DXGI_FRAME_STATISTICS_MEDIA::default();
            match m.GetFrameStatisticsMedia(&mut s) {
                Ok(()) if s.PresentCount > 0 => {
                    return Hlasenie::Vzorka {
                        v: Vzorka { snimka: s.PresentCount, obnova: s.PresentRefreshCount },
                        sync_obnova: s.SyncRefreshCount,
                        sync_cas: cas::z_pocitadla(s.SyncQPCTime),
                        cesta: usize::try_from(s.CompositionMode.0).ok().filter(|&c| c < 4),
                    };
                }
                Err(e) if e.code() == DXGI_ERROR_FRAME_STATISTICS_DISJOINT => return Hlasenie::Prerusene,
                _ => {}
            }
        }
        let mut s = DXGI_FRAME_STATISTICS::default();
        match retaz.GetFrameStatistics(&mut s) {
            Ok(()) if s.PresentCount > 0 => Hlasenie::Vzorka {
                v: Vzorka { snimka: s.PresentCount, obnova: s.PresentRefreshCount },
                sync_obnova: s.SyncRefreshCount,
                sync_cas: cas::z_pocitadla(s.SyncQPCTime),
                cesta: None,
            },
            Err(e) if e.code() == DXGI_ERROR_FRAME_STATISTICS_DISJOINT => Hlasenie::Prerusene,
            _ => Hlasenie::Nic,
        }
    }
}

/// Značka kliku ostane na obraze toľkoto snímok.
const ZNACKA_SNIMOK: u64 = 8;

fn premietaj(
    z: &Zdielane,
    g: &Grafika,
    retaz: &IDXGISwapChain2,
    mut kreslic: Box<dyn Kreslic>,
    interval: u32,
) -> Result<()> {
    let media = retaz.cast::<IDXGISwapChainMedia>().ok();
    let obnova_s = obnova_s();
    // SAFETY: rozhrania sú platné; nultá snímka je v D3D11 vždy tá, do ktorej sa práve kreslí; čakací objekt patrí
    // nám a na konci sa zatvorí
    let (ciel, cakanie, uloha) = unsafe {
        let snimka: ID3D11Texture2D = retaz.GetBuffer(0)?;
        let mut ciel = None;
        g.zariadenie.CreateRenderTargetView(&snimka, None, Some(&mut ciel))?;
        let ciel: ID3D11RenderTargetView = ciel.ok_or_else(windows::core::Error::empty)?;
        let mut poradie = 0u32;
        // prehrávanie má v systéme prednosť pred bežnými vláknami
        let uloha = AvSetMmThreadCharacteristicsW(w!("Playback"), &mut poradie).ok();
        (ciel, retaz.GetFrameLatencyWaitableObject(), uloha)
    };
    let mut n = 0u64;
    let mut znacka_do = 0u64;
    // klik nakreslený v snímke s týmto poradím ešte nevidno na obrazovke
    let mut caka: Option<(u32, f64)> = None;
    let mut zaciatok = cas::teraz();
    let vysledok = loop {
        {
            let mut s = z.stav();
            while !s.hra && !s.koniec {
                s.meranie.straty.pauza();
                s.meranie.rytmus.pauza();
                s = z.zmena.wait(s).unwrap_or_else(PoisonError::into_inner);
                zaciatok = cas::teraz();
            }
            if s.koniec {
                break Ok(());
            }
            if let Some(kedy) = s.klik.take() {
                znacka_do = n + ZNACKA_SNIMOK;
                caka = Some((0, kedy));
            }
        }
        // SAFETY: platný objekt; čas čakania je obmedzený, aby sa vlákno vždy dalo ukončiť
        unsafe { WaitForSingleObject(cakanie, 250) };
        let teraz = cas::teraz();
        kreslic.kresli(&g.kontext, &ciel, n, n < znacka_do);
        n += 1;
        // SAFETY: reťaz patrí tomuto vláknu, kým beží
        let poradie = unsafe {
            if let Err(e) = retaz.Present(interval, DXGI_PRESENT(0)).ok() {
                break Err(e);
            }
            retaz.GetLastPresentCount().unwrap_or(0)
        };
        if let Some((p @ 0, _)) = &mut caka {
            *p = poradie;
        }
        let h = hlasenie(retaz, media.as_ref());
        let mut s = z.stav();
        let m = &mut s.meranie;
        m.trvanie_s += teraz - zaciatok;
        let sekunda = m.trvanie_s;
        zaciatok = teraz;
        m.rytmus.ziadost(teraz, sekunda);
        match h {
            Hlasenie::Vzorka { v, sync_obnova, sync_cas, cesta } => {
                m.straty.vzorka(v, sekunda);
                if let Some(c) = cesta {
                    m.cesty[c] += 1;
                }
                if let Some((p, kedy)) = caka
                    && p != 0
                    && v.snimka.wrapping_sub(p) < u32::MAX / 2
                {
                    // hlásenie smie byť o pár snímok novšie než snímka so značkou
                    let naspat = f64::from(sync_obnova.wrapping_sub(v.obnova))
                        + f64::from(v.snimka.wrapping_sub(p)) * f64::from(interval);
                    // keď systém čas obnovy nedá (virtuálny počítač), platí chvíľa, keď snímku ohlásil
                    let vidno = sync_cas - naspat * obnova_s;
                    let vidno = if (teraz - vidno).abs() < 1.0 { vidno } else { teraz };
                    m.kliky_ms.push((vidno - kedy) * 1000.0);
                    caka = None;
                }
            }
            Hlasenie::Prerusene => m.straty.prerusenie(),
            Hlasenie::Nic => m.odhad = true,
        }
    };
    // SAFETY: vlastné platné objekty, každý sa zatvára raz
    unsafe {
        if let Some(u) = uloha {
            let _ = AvRevertMmThreadCharacteristics(u);
        }
        let _ = CloseHandle(cakanie);
    }
    vysledok
}
