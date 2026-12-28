// SPDX-License-Identifier: Apache-2.0
//! **H.264 grafickou kartou**: z paketov kontajnera snímky v pamäti karty, v poradí zobrazenia.

use super::dekoder::{Davka, Dekoder, Zadanie};
use super::grafika::Grafika;
use crate::dxva::{self, Bajty, RezKratky};
use crate::miesta::Miesta;
use orchidea_h264::Sps;
use orchidea_h264::hw::{ObrazHw, PripravaHw, UdalostHw};
use std::collections::HashMap;
use std::sync::Arc;
use windows::Win32::Foundation::E_OUTOFMEMORY;
use windows::Win32::Graphics::Direct3D11::D3D11_DECODER_PROFILE_H264_VLD_NOFGT;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_NV12;
use windows::core::{Error, Result};

/// Koľko hotových snímok smie naraz čakať na zobrazenie.
pub const NA_ZOBRAZENIE: usize = 5;
/// Krátky opis rezu: hlavičku rezu si karta prečíta sama (\[H\] hodnota podľa špecifikácie DXVA pre H.264).
const KRATKE_REZY: u32 = 2;

/// Snímka pripravená na zobrazenie. Po zobrazení treba miesto pustiť ([`DekoderH264::pust`]).
#[derive(Clone)]
pub struct SnimkaKarty {
    /// označenie paketu, z ktorého je
    pub id_paketu: u64,
    /// dekodér, v ktorého textúrach snímka je; pri zmene rozmerov toku žije, kým sa zobrazujú jeho snímky
    pub karta: Arc<Dekoder>,
    pub miesto: u8,
    pub sps: Arc<Sps>,
    pub poc: [i32; 2],
}

pub struct DekoderH264 {
    g: Grafika,
    priprava: PripravaHw,
    miesta: Miesta,
    dekoder: Option<Arc<Dekoder>>,
    cislo_obrazu: u32,
    /// čo treba vedieť o snímke, kým nie je na rade
    snimky: HashMap<u32, SnimkaKarty>,
    udalosti: Vec<UdalostHw>,
    chyb: u64,
}

impl DekoderH264 {
    pub fn novy(g: &Grafika) -> Self {
        Self {
            g: g.clone(),
            priprava: PripravaHw::nova(),
            miesta: Miesta::default(),
            dekoder: None,
            cislo_obrazu: 0,
            snimky: HashMap::new(),
            udalosti: Vec::new(),
            chyb: 0,
        }
    }

    /// Je miesto na ďalší paket? Keď nie, treba najprv zobraziť a pustiť snímku.
    pub fn volno(&self) -> bool {
        self.dekoder.is_none() || self.miesta.volnych() > 0
    }

    /// Jeden paket kontajnera (celý obraz), jednotky NAL bez štartovacích kódov.
    pub fn paket<'a>(
        &mut self,
        nal: impl Iterator<Item = &'a [u8]>,
        id: u64,
        von: &mut Vec<SnimkaKarty>,
    ) -> Result<()> {
        for n in nal {
            // chybná jednotka obraz poškodí, ale prehrávanie nezastaví
            self.chyb += u64::from(self.priprava.nal(n, id, &mut self.udalosti).is_err());
        }
        self.priprava.koniec_paketu(&mut self.udalosti);
        self.vybav(von)
    }

    /// Koniec súboru: vydá všetko, čo ešte čaká.
    pub fn koniec(&mut self, von: &mut Vec<SnimkaKarty>) -> Result<()> {
        self.priprava.koniec(&mut self.udalosti);
        self.vybav(von)
    }

    /// Posun: dekodér karty ostáva, len sa zabudnú referencie. Už vydané snímky treba pustiť ako obvykle.
    pub fn posun(&mut self) {
        self.priprava.reset();
        self.udalosti.clear();
        self.snimky.clear();
        self.miesta.uvolni_dekoder();
    }

    /// Snímka sa už nezobrazuje.
    pub fn pust(&mut self, s: &SnimkaKarty) {
        if self.dekoder.as_ref().is_some_and(|d| Arc::ptr_eq(d, &s.karta)) {
            self.miesta.pust(s.miesto);
        }
    }

    /// Koľko jednotiek toku bolo chybných alebo mimo podporovaného rozsahu.
    pub fn chyb(&self) -> u64 {
        self.chyb
    }

    fn vybav(&mut self, von: &mut Vec<SnimkaKarty>) -> Result<()> {
        for u in std::mem::take(&mut self.udalosti) {
            match u {
                UdalostHw::Dekoduj(o) => self.dekoduj(&o)?,
                UdalostHw::Vystup(id) => {
                    if let Some(s) = self.snimky.get(&id)
                        && self.miesta.na_zobrazenie(id).is_some()
                    {
                        von.push(s.clone());
                    }
                }
                // chýbajúca snímka nemá obsah ani miesto
                UdalostHw::Vytvor(_) => {}
                UdalostHw::Uvolni(id) => {
                    self.snimky.remove(&id);
                    self.miesta.uvolni(id);
                }
            }
        }
        Ok(())
    }

    fn dekoduj(&mut self, o: &ObrazHw) -> Result<()> {
        let karta = self.karta_pre(&o.sps)?;
        let miesto = self
            .miesta
            .vyhrad(o.id)
            .ok_or_else(|| Error::new(E_OUTOFMEMORY, "všetky snímky čakajú na zobrazenie"))?;
        if !o.druhe_pole {
            self.snimky.insert(
                o.id,
                SnimkaKarty {
                    id_paketu: o.id_paketu,
                    miesto,
                    karta: karta.clone(),
                    sps: o.sps.clone(),
                    poc: o.poc,
                },
            );
        } else if let (Some(s), Some(p)) = (self.snimky.get_mut(&o.id), o.pole) {
            s.poc[p] = o.poc[p];
        }
        // nula znamená „bez čísla“
        self.cislo_obrazu = self.cislo_obrazu.wrapping_add(1).max(1);
        let Some(p) = dxva::obraz_h264(o, |id| self.miesta.miesto(id), self.cislo_obrazu) else {
            return Ok(());
        };
        let m = dxva::matice_h264(o);
        let (tok, rezy) = dxva::rezy(o.rezy.iter().map(|r| r.nal.as_slice()));
        let rezy: Vec<u8> = rezy.iter().flat_map(|r: &RezKratky| r.bajty().to_vec()).collect();
        karta.dekoduj(miesto, Davka { parametre: p.bajty(), matice: m.bajty(), rezy: &rezy, tok: &tok })
    }

    /// Dekodér karty podľa rozmerov toku; pri zmene rozmerov sa vyrobí nový.
    fn karta_pre(&mut self, sps: &Sps) -> Result<Arc<Dekoder>> {
        let (sirka, vyska) = (sps.sirka(), sps.vyska());
        let miest = PripravaHw::miest(sps) + NA_ZOBRAZENIE;
        if let Some(d) = &self.dekoder {
            let z = d.zadanie();
            if z.sirka == sirka && z.vyska == vyska && z.miest as usize >= miest {
                return Ok(d.clone());
            }
        }
        let d = Arc::new(Dekoder::novy(
            &self.g,
            Zadanie {
                profil: D3D11_DECODER_PROFILE_H264_VLD_NOFGT,
                format: DXGI_FORMAT_NV12,
                sirka,
                vyska,
                miest: miest as u32,
                rezy: KRATKE_REZY,
            },
        )?);
        self.miesta = Miesta::nove(miest);
        self.snimky.clear();
        self.dekoder = Some(d.clone());
        Ok(d)
    }
}
