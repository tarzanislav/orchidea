// SPDX-License-Identifier: Apache-2.0
//! **Plátno prehrávača**: snímku z dekodéra nakreslí do plochy pod stránkou a odovzdá obrazovke.

use super::grafika::Grafika;
use super::h264::SnimkaKarty;
use super::obraz::{KresleneVideo, Roviny};
use super::plocha::Plocha;
use crate::dekodovanie::Pozicana;
use crate::softver::SnimkaPamate;
use crate::umiestnenie::zobrazeny_rozmer;
use crate::vystup::Platno;
use orchidea_hevc::PopisObrazu;
use std::sync::Arc;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D11::{ID3D11RenderTargetView, ID3D11Texture2D};
use windows::Win32::Graphics::Dxgi::{DXGI_PRESENT, IDXGISwapChain2};
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::core::{Error, Result};

/// Najviac toľko sa čaká, kým obrazovka prevezme predošlé snímky; potom sa skúsi pri ďalšej obnove.
const CAKANIE_MS: u32 = 4;

/// Snímka z jedného z dekodérov.
pub enum Snimka {
    Karta(SnimkaKarty),
    Pamat(SnimkaPamate),
}

impl Snimka {
    /// Viditeľná časť dekódovaného obrazu: vľavo, hore, šírka, výška.
    fn okno(&self) -> [u32; 4] {
        match self {
            Self::Karta(s) => s.okno(),
            Self::Pamat(s) => [0, 0, s.sirka, s.vyska],
        }
    }

    fn popis(&self) -> PopisObrazu {
        match self {
            Self::Karta(s) => s.popis(),
            Self::Pamat(s) => s.popis,
        }
    }
}

pub struct PlatnoPlochy {
    g: Grafika,
    plocha: Arc<Plocha>,
    retaz: IDXGISwapChain2,
    /// obrazovka môže prevziať ďalšiu snímku
    volno: HANDLE,
    /// voľné miesto je už zabraté, ale snímka sa doň ešte nedala
    zabrate: bool,
    video: Option<KresleneVideo>,
    ciel: Option<(ID3D11RenderTargetView, (u32, u32))>,
    /// tvar obrazu z kontajnera, keď ho má; inak platí tvar bodu z videa
    tvar: Option<(u32, u32)>,
}

impl PlatnoPlochy {
    pub fn nove(g: &Grafika, plocha: Arc<Plocha>) -> Self {
        let retaz = plocha.retaz();
        // SAFETY: reťaz má príznak čakania; objekt patrí nám a zatvorí sa v Drop
        let volno = unsafe { retaz.GetFrameLatencyWaitableObject() };
        Self { g: g.clone(), plocha, retaz, volno, zabrate: false, video: None, ciel: None, tvar: None }
    }

    pub fn nastav_tvar(&mut self, tvar: Option<(u32, u32)>) {
        self.tvar = tvar.filter(|t| t.0 > 0 && t.1 > 0);
    }

    fn nahraj(&mut self, s: &Snimka) -> Result<()> {
        let k = &self.g.kontext;
        match s {
            Snimka::Karta(s) => {
                let z = s.karta.zadanie();
                if !self.video.as_ref().is_some_and(|v| v.je_z_karty() && v.rozmer() == (z.sirka, z.vyska)) {
                    self.video = Some(KresleneVideo::z_karty(&self.g, z.sirka, z.vyska)?);
                }
                if let Some(v) = &self.video {
                    v.nahraj_z_karty(k, &s.karta, s.miesto);
                }
            }
            Snimka::Pamat(s) => {
                if !self.video.as_ref().is_some_and(|v| !v.je_z_karty() && v.rozmer() == (s.sirka, s.vyska)) {
                    self.video = Some(KresleneVideo::z_pamate(&self.g, s.sirka, s.vyska)?);
                }
                if let Some(v) = &self.video {
                    let (krok_jasu, krok_farby) = (s.krok(), s.krok());
                    v.nahraj_z_pamate(k, Roviny { jas: s.jas(), krok_jasu, farba: s.farba(), krok_farby });
                }
            }
        }
        Ok(())
    }

    fn priprav_ciel(&mut self, rozmer: (u32, u32), popis: &PopisObrazu) -> Result<()> {
        if self.ciel.as_ref().is_none_or(|c| c.1 != rozmer) {
            // reťaz sa dá zväčšiť, až keď jej snímku nikto nedrží, ani v odložených príkazoch karty
            self.ciel = None;
            // SAFETY: odpojí ciele a dokončí príkazy vlastného zariadenia
            unsafe {
                self.g.kontext.OMSetRenderTargets(None, None);
                self.g.kontext.Flush();
            }
        }
        let zobrazene = self.tvar.unwrap_or_else(|| zobrazeny_rozmer(rozmer, popis.pomer_stran));
        self.plocha.zmen_video(rozmer, zobrazene)?;
        if self.ciel.is_none() {
            let mut c = None;
            // SAFETY: nultá snímka je v D3D11 vždy tá, do ktorej sa práve kreslí
            unsafe {
                let t: ID3D11Texture2D = self.retaz.GetBuffer(0)?;
                self.g.zariadenie.CreateRenderTargetView(&t, None, Some(&mut c))?;
            }
            self.ciel = Some((c.ok_or_else(Error::empty)?, rozmer));
        }
        Ok(())
    }

    fn vykresli(&mut self, s: &Snimka) -> Result<()> {
        let (okno, popis) = (s.okno(), s.popis());
        let rozmer = (okno[2], okno[3]);
        self.nahraj(s)?;
        self.priprav_ciel(rozmer, &popis)?;
        if let (Some(v), Some((c, _))) = (&self.video, &self.ciel) {
            v.kresli(&self.g.kontext, c, rozmer, okno, &popis);
        }
        // SAFETY: platná reťaz
        unsafe { self.retaz.Present(1, DXGI_PRESENT(0)).ok() }
    }
}

impl Platno<Pozicana<Snimka>> for PlatnoPlochy {
    fn ukaz(&mut self, s: &Pozicana<Snimka>) -> std::result::Result<bool, String> {
        let Some(s) = s.snimka() else { return Ok(true) };
        // SAFETY: vlastný platný objekt, krátke čakanie
        if !self.zabrate && unsafe { WaitForSingleObject(self.volno, CAKANIE_MS) } != WAIT_OBJECT_0 {
            return Ok(false);
        }
        self.zabrate = true;
        self.vykresli(s).map_err(|e| format!("obraz sa nedá nakresliť: {e}"))?;
        self.zabrate = false;
        Ok(true)
    }
}

impl Drop for PlatnoPlochy {
    fn drop(&mut self) {
        // SAFETY: vlastný objekt, zatvára sa raz
        let _ = unsafe { CloseHandle(self.volno) };
    }
}
