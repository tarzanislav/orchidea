// SPDX-License-Identifier: Apache-2.0
//! **Snímky v pamäti grafickej karty**, spoločné pre všetky kodeky: kto drží ktoré miesto a kedy sa smie použiť znova.

use super::dekoder::{Davka, Dekoder, Zadanie};
use super::grafika::Grafika;
use crate::dxva::{Bajty, RezKratky};
use crate::farby::Hlbka;
use crate::miesta::Miesta;
use orchidea_farba::hdr;
use orchidea_hevc::PopisObrazu;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use windows::Win32::Foundation::E_OUTOFMEMORY;
use windows::core::{Error, Result};

/// Koľko hotových snímok smie naraz čakať na zobrazenie.
pub const NA_ZOBRAZENIE: usize = 5;

/// Čo treba vedieť na nakreslenie snímky.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vlastnosti {
    /// viditeľná časť dekódovaného obrazu: vľavo, hore, šírka, výška
    pub okno: [u32; 4],
    pub popis: PopisObrazu,
    pub hlbka: Hlbka,
    /// prekladaný obraz: `Some(true)` = horné pole je skôr
    pub horne_skor: Option<bool>,
    /// jas, s akým bol film HDR10 pripravený
    pub hdr: Option<hdr::Parametre>,
}

/// Snímka pripravená na zobrazenie. Kým žije, drží svoje miesto v karte.
pub struct SnimkaKarty {
    /// dekodér, v ktorého textúrach snímka je; pri zmene rozmerov toku žije, kým sa zobrazujú jeho snímky
    pub karta: Arc<Dekoder>,
    pub miesto: u8,
    pub vlastnosti: Vlastnosti,
    miesta: Arc<Mutex<Miesta>>,
}

impl Drop for SnimkaKarty {
    fn drop(&mut self) {
        zamok(&self.miesta).pust(self.miesto);
    }
}

fn zamok(m: &Mutex<Miesta>) -> MutexGuard<'_, Miesta> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Dekodér karty a miesta na jeho snímky.
pub struct Pamat {
    g: Grafika,
    miesta: Arc<Mutex<Miesta>>,
    dekoder: Option<Arc<Dekoder>>,
    cislo_obrazu: u32,
}

impl Pamat {
    pub fn nova(g: &Grafika) -> Self {
        Self { g: g.clone(), miesta: Arc::default(), dekoder: None, cislo_obrazu: 0 }
    }

    /// Pripraví dekodér podľa zadania; `z.miest` je len pre kodek, miesta na zobrazenie sa pridajú. Vráti, či je
    /// dekodér nový (snímky predošlého už nemajú komu slúžiť ako predloha).
    pub fn priprav(&mut self, z: Zadanie) -> Result<bool> {
        let z = Zadanie { miest: z.miest + NA_ZOBRAZENIE as u32, ..z };
        if let Some(d) = &self.dekoder {
            // väčší počet miest nevadí
            let ma = *d.zadanie();
            if ma.miest >= z.miest && ma == (Zadanie { miest: ma.miest, ..z }) {
                return Ok(false);
            }
        }
        self.dekoder = Some(Arc::new(Dekoder::novy(&self.g, z)?));
        // snímky predošlého dekodéra si držia svoje miesta
        self.miesta = Arc::new(Mutex::new(Miesta::nove(z.miest as usize)));
        Ok(true)
    }

    pub fn volno(&self) -> bool {
        self.dekoder.is_none() || zamok(&self.miesta).volnych() > 0
    }

    /// Miesto pre snímku, ktorá sa ide dekódovať.
    pub fn vyhrad(&self, id: u32) -> Result<u8> {
        let plne = || Error::new(E_OUTOFMEMORY, "všetky snímky čakajú na zobrazenie");
        zamok(&self.miesta).vyhrad(id).ok_or_else(plne)
    }

    /// Miesto pre náhradu chýbajúcej predlohy, ak ho možno postrádať.
    pub fn vyhrad_nahradu(&self, id: u32) {
        let _ = zamok(&self.miesta).vyhrad_nahradu(id);
    }

    pub fn miesto(&self, id: u32) -> Option<u8> {
        zamok(&self.miesta).miesto(id)
    }

    /// Dekodér snímku už nepotrebuje.
    pub fn uvolni(&self, id: u32) {
        zamok(&self.miesta).uvolni(id);
    }

    pub fn posun(&self) {
        zamok(&self.miesta).uvolni_dekoder();
    }

    /// Snímka ide na zobrazenie.
    pub fn snimka(&self, id: u32, vlastnosti: Vlastnosti) -> Option<SnimkaKarty> {
        let karta = self.dekoder.clone()?;
        let miesto = zamok(&self.miesta).na_zobrazenie(id)?;
        Some(SnimkaKarty { karta, miesto, vlastnosti, miesta: self.miesta.clone() })
    }

    /// Nenulové poradové číslo ďalšieho obrazu.
    pub fn dalsie_cislo(&mut self) -> u32 {
        self.cislo_obrazu = self.cislo_obrazu.wrapping_add(1).max(1);
        self.cislo_obrazu
    }

    /// Pošle obraz karte. `matice` môžu chýbať.
    pub fn dekoduj(
        &self,
        miesto: u8,
        parametre: &[u8],
        matice: &[u8],
        (tok, rezy): (Vec<u8>, Vec<RezKratky>),
    ) -> Result<()> {
        let Some(d) = &self.dekoder else { return Ok(()) };
        let rezy: Vec<u8> = rezy.iter().flat_map(|r| r.bajty().to_vec()).collect();
        d.dekoduj(miesto, Davka { parametre, matice, rezy: &rezy, tok: &tok })
    }
}
