// SPDX-License-Identifier: Apache-2.0
//! **H.264 grafickou kartou**: z paketov kontajnera snímky v pamäti karty, v poradí zobrazenia.

use super::dekoder::{Davka, Dekoder, Zadanie};
use super::grafika::Grafika;
use crate::dekodovanie::Dekodovac;
use crate::dxva::{self, Bajty, RezKratky};
use crate::miesta::Miesta;
use orchidea_h264::Sps;
use orchidea_h264::hw::{ObrazHw, PripravaHw, UdalostHw};
use orchidea_hevc::PopisObrazu;
use orchidea_hevc::nal::jednotky_annex_b;
use orchidea_jadro::Chyba;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use windows::Win32::Foundation::E_OUTOFMEMORY;
use windows::Win32::Graphics::Direct3D11::D3D11_DECODER_PROFILE_H264_VLD_NOFGT;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_NV12;
use windows::core::{Error, Result};

/// Koľko hotových snímok smie naraz čakať na zobrazenie.
pub const NA_ZOBRAZENIE: usize = 5;
/// Krátky opis rezu: hlavičku rezu si karta prečíta sama (\[H\] hodnota podľa špecifikácie DXVA pre H.264).
const KRATKE_REZY: u32 = 2;

/// Snímka pripravená na zobrazenie. Kým žije, drží svoje miesto v karte.
pub struct SnimkaKarty {
    /// dekodér, v ktorého textúrach snímka je; pri zmene rozmerov toku žije, kým sa zobrazujú jeho snímky
    pub karta: Arc<Dekoder>,
    pub miesto: u8,
    pub sps: Arc<Sps>,
    pub poc: [i32; 2],
    miesta: Arc<Mutex<Miesta>>,
}

impl SnimkaKarty {
    /// Viditeľná časť dekódovaného obrazu: vľavo, hore, šírka, výška.
    pub fn okno(&self) -> [u32; 4] {
        let [l, p, h, d] = self.sps.orezanie;
        [l, h, self.sps.sirka() - l - p, self.sps.vyska() - h - d]
    }

    /// Prekladaný obraz: je horné pole skôr? `None` = progresívny.
    pub fn horne_skor(&self) -> Option<bool> {
        (!self.sps.len_snimky).then_some(self.poc[0] <= self.poc[1])
    }

    pub fn popis(&self) -> PopisObrazu {
        let v = self.sps.vui.as_ref();
        v.map_or_else(PopisObrazu::default, |v| PopisObrazu::nove(v.farby, v.plny_rozsah, v.pomer_stran))
    }
}

impl Drop for SnimkaKarty {
    fn drop(&mut self) {
        zamok(&self.miesta).pust(self.miesto);
    }
}

fn zamok(m: &Mutex<Miesta>) -> MutexGuard<'_, Miesta> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Čo treba vedieť o snímke, kým nie je na rade.
struct Opis {
    id_paketu: u64,
    sps: Arc<Sps>,
    poc: [i32; 2],
}

pub struct DekoderH264 {
    g: Grafika,
    priprava: PripravaHw,
    miesta: Arc<Mutex<Miesta>>,
    dekoder: Option<Arc<Dekoder>>,
    cislo_obrazu: u32,
    snimky: HashMap<u32, Opis>,
    udalosti: Vec<UdalostHw>,
    chyb: u64,
}

impl DekoderH264 {
    pub fn novy(g: &Grafika) -> Self {
        Self {
            g: g.clone(),
            priprava: PripravaHw::nova(),
            miesta: Arc::default(),
            dekoder: None,
            cislo_obrazu: 0,
            snimky: HashMap::new(),
            udalosti: Vec::new(),
            chyb: 0,
        }
    }

    /// Koľko jednotiek toku bolo chybných.
    pub fn chyb(&self) -> u64 {
        self.chyb
    }

    fn vybav(&mut self, von: &mut Vec<(u64, SnimkaKarty)>) -> Result<()> {
        for u in std::mem::take(&mut self.udalosti) {
            match u {
                UdalostHw::Dekoduj(o) => self.dekoduj(&o)?,
                UdalostHw::Vystup(id) => {
                    let Some((s, karta)) = self.snimky.get(&id).zip(self.dekoder.clone()) else { continue };
                    let Some(miesto) = zamok(&self.miesta).na_zobrazenie(id) else { continue };
                    let (sps, poc, miesta) = (s.sps.clone(), s.poc, self.miesta.clone());
                    von.push((s.id_paketu, SnimkaKarty { karta, miesto, sps, poc, miesta }));
                }
                // chýbajúca snímka nemá obsah ani miesto
                UdalostHw::Vytvor(_) => {}
                UdalostHw::Uvolni(id) => {
                    self.snimky.remove(&id);
                    zamok(&self.miesta).uvolni(id);
                }
            }
        }
        Ok(())
    }

    fn dekoduj(&mut self, o: &ObrazHw) -> Result<()> {
        let karta = self.karta_pre(&o.sps)?;
        let miesto = zamok(&self.miesta)
            .vyhrad(o.id)
            .ok_or_else(|| Error::new(E_OUTOFMEMORY, "všetky snímky čakajú na zobrazenie"))?;
        if !o.druhe_pole {
            self.snimky.insert(o.id, Opis { id_paketu: o.id_paketu, sps: o.sps.clone(), poc: o.poc });
        } else if let (Some(s), Some(p)) = (self.snimky.get_mut(&o.id), o.pole) {
            s.poc[p] = o.poc[p];
        }
        // nula znamená „bez čísla“
        self.cislo_obrazu = self.cislo_obrazu.wrapping_add(1).max(1);
        let parametre = {
            let m = zamok(&self.miesta);
            dxva::obraz_h264(o, |id| m.miesto(id), self.cislo_obrazu)
        };
        let Some(p) = parametre else { return Ok(()) };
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
        // snímky predošlého dekodéra si držia svoje miesta
        self.miesta = Arc::new(Mutex::new(Miesta::nove(miest)));
        self.snimky.clear();
        self.dekoder = Some(d.clone());
        Ok(d)
    }
}

impl Dekodovac for DekoderH264 {
    type Snimka = SnimkaKarty;

    fn volno(&self) -> bool {
        self.dekoder.is_none() || zamok(&self.miesta).volnych() > 0
    }

    fn paket(
        &mut self,
        data: &[u8],
        id: u64,
        _len_prechod: bool,
        von: &mut Vec<(u64, SnimkaKarty)>,
    ) -> std::result::Result<(), String> {
        for n in jednotky_annex_b(data) {
            let Err(e) = self.priprava.nal(n, id, &mut self.udalosti) else { continue };
            // obraz alebo parametre, ktoré karta nevie: ďalej procesorom
            let nevie = matches!(n.first().map(|b| b & 31), Some(1..=5 | 7));
            if nevie && matches!(e, Chyba::MimoRozsahu(_)) {
                return Err(e.to_string());
            }
            // chybná jednotka obraz poškodí, ale prehrávanie nezastaví
            self.chyb += 1;
        }
        self.priprava.koniec_paketu(&mut self.udalosti);
        self.vybav(von).map_err(|e| e.to_string())
    }

    fn koniec(&mut self, von: &mut Vec<(u64, SnimkaKarty)>) -> std::result::Result<(), String> {
        self.priprava.koniec(&mut self.udalosti);
        self.vybav(von).map_err(|e| e.to_string())
    }

    /// Dekodér karty ostáva, len sa zabudnú referencie.
    fn posun(&mut self) {
        self.priprava.reset();
        self.udalosti.clear();
        self.snimky.clear();
        zamok(&self.miesta).uvolni_dekoder();
    }
}
