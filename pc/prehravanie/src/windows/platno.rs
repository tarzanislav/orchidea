// SPDX-License-Identifier: Apache-2.0
//! **Plátno prehrávača**: snímku z dekodéra nakreslí do plochy pod stránkou a odovzdá obrazovke.

use super::grafika::Grafika;
use super::h264::SnimkaKarty;
use super::obraz::{KresleneVideo, Kreslenie, Pole, Roviny};
use super::plocha::Plocha;
use super::titulky::KresleneTitulky;
use crate::dekodovanie::Pozicana;
use crate::farby::Hlbka;
use crate::softver::SnimkaPamate;
use crate::umiestnenie::zobrazeny_rozmer;
use crate::vystup::{Platno, Ukazane};
use orchidea_farba::prekladanie::{self, Rovina};
use orchidea_formaty::pgs::Zobrazenie;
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

    /// Ktoré pole sa ukáže prvé; `None` = obraz nie je prekladaný.
    fn prve_pole(&self) -> Option<Pole> {
        let horne = match self {
            Self::Karta(s) => s.horne_skor(),
            Self::Pamat(s) => s.polia,
        };
        horne.map(|h| if h { Pole::Horne } else { Pole::Dolne })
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
    kreslenie: Kreslenie,
    titulky: KresleneTitulky,
    video: Option<KresleneVideo>,
    ciel: Option<(ID3D11RenderTargetView, (u32, u32))>,
    /// čo sa má nakresliť ako druhé pole poslednej snímky
    druhe: Option<(Pole, [u32; 4], PopisObrazu)>,
    /// tvar obrazu z kontajnera, keď ho má; inak platí tvar bodu z videa
    tvar: Option<(u32, u32)>,
}

impl PlatnoPlochy {
    pub fn nove(g: &Grafika, plocha: Arc<Plocha>) -> Result<Self> {
        let kreslenie = Kreslenie::nove(g)?;
        let retaz = plocha.retaz();
        // SAFETY: reťaz má príznak čakania; objekt patrí nám a zatvorí sa v Drop
        let volno = unsafe { retaz.GetFrameLatencyWaitableObject() };
        Ok(Self {
            g: g.clone(),
            plocha,
            retaz,
            volno,
            zabrate: false,
            kreslenie,
            titulky: KresleneTitulky::nove(g)?,
            video: None,
            ciel: None,
            druhe: None,
            tvar: None,
        })
    }

    pub fn nastav_tvar(&mut self, tvar: Option<(u32, u32)>) {
        self.tvar = tvar.filter(|t| t.0 > 0 && t.1 > 0);
    }

    fn nahraj(&mut self, s: &Snimka, prekladana: bool) -> Result<()> {
        let (kartou, rozmer) = match s {
            Snimka::Karta(s) => (true, (s.karta.zadanie().sirka, s.karta.zadanie().vyska)),
            Snimka::Pamat(s) => (false, (s.sirka, s.vyska)),
        };
        let hlbka = Hlbka::Osem;
        let v = match self.video.take().filter(|v| v.sedi(kartou, rozmer, hlbka)) {
            Some(v) => v,
            None if kartou => KresleneVideo::z_karty(&self.kreslenie, rozmer, hlbka)?,
            None => KresleneVideo::z_pamate(&self.kreslenie, rozmer, hlbka)?,
        };
        let v = self.video.insert(v);
        match s {
            Snimka::Karta(s) => v.nahraj_z_karty(&s.karta, s.miesto, prekladana),
            Snimka::Pamat(s) => {
                let krok = s.krok();
                match s.polia.filter(|_| !prekladana) {
                    None => {
                        let r = Roviny { jas: s.jas(), krok_jasu: krok, farba: s.farba(), krok_farby: krok };
                        v.nahraj_z_pamate(r, prekladana)
                    }
                    // bez grafickej karty: jedno pole rozloží procesor, je to oveľa lacnejšie než program karty
                    Some(horne_skor) => {
                        let pole = prekladanie::poradie(horne_skor)[0];
                        let rozloz = |vzorky, vyska| {
                            prekladanie::bob(&Rovina { vzorky, sirka: krok, vyska, krok }, pole)
                        };
                        let vyska = s.vyska as usize;
                        let (jas, farba) = (rozloz(s.jas(), vyska), rozloz(s.farba(), vyska.div_ceil(2)));
                        v.nahraj_z_pamate(
                            Roviny { jas: &jas, krok_jasu: krok, farba: &farba, krok_farby: krok },
                            false,
                        )
                    }
                }
            }
        }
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

    /// Nakreslí poslednú prevzatú snímku a odovzdá ju obrazovke.
    fn odovzdaj(&mut self, okno: [u32; 4], popis: &PopisObrazu, pole: Option<Pole>) -> Result<()> {
        self.priprav_ciel((okno[2], okno[3]), popis)?;
        if let (Some(v), Some((c, _))) = (&self.video, &self.ciel) {
            v.kresli(c, okno, popis, pole);
            self.titulky.kresli(c, (okno[2], okno[3]));
        }
        // SAFETY: platná reťaz
        unsafe { self.retaz.Present(1, DXGI_PRESENT(0)).ok()? };
        self.zabrate = false;
        Ok(())
    }

    /// Môže obrazovka prevziať ďalšiu snímku?
    fn volno(&mut self) -> bool {
        // SAFETY: vlastný platný objekt, krátke čakanie
        self.zabrate =
            self.zabrate || unsafe { WaitForSingleObject(self.volno, CAKANIE_MS) } == WAIT_OBJECT_0;
        self.zabrate
    }
}

fn chyba(e: Error) -> String {
    format!("obraz sa nedá nakresliť: {e}")
}

impl Platno<Pozicana<Snimka>> for PlatnoPlochy {
    fn ukaz(&mut self, s: &Pozicana<Snimka>) -> std::result::Result<Ukazane, String> {
        let Some(s) = s.snimka() else { return Ok(Ukazane::Cela) };
        if !self.volno() {
            return Ok(Ukazane::Nie);
        }
        // polia rozkladá program karty; keď karta nie je, dvojnásobok snímok by procesor nestihol
        let pole = s.prve_pole().filter(|_| !self.g.softverova);
        let (okno, popis) = (s.okno(), s.popis());
        self.nahraj(s, pole.is_some()).map_err(chyba)?;
        self.odovzdaj(okno, &popis, pole).map_err(chyba)?;
        self.druhe = pole.map(|p| (p.druhe(), okno, popis));
        Ok(if self.druhe.is_some() { Ukazane::PrvePole } else { Ukazane::Cela })
    }

    fn ukaz_druhe_pole(&mut self) -> std::result::Result<bool, String> {
        let Some((pole, okno, popis)) = self.druhe else { return Ok(true) };
        if !self.volno() {
            return Ok(false);
        }
        self.druhe = None;
        self.odovzdaj(okno, &popis, Some(pole)).map_err(chyba)?;
        Ok(true)
    }

    fn obrazove_titulky(&mut self, z: Zobrazenie) {
        // bez titulkov sa film dá pozerať ďalej
        let _ = self.titulky.nastav(&z);
    }
}

impl Drop for PlatnoPlochy {
    fn drop(&mut self) {
        // SAFETY: vlastný objekt, zatvára sa raz
        let _ = unsafe { CloseHandle(self.volno) };
    }
}
