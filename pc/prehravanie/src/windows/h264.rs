// SPDX-License-Identifier: Apache-2.0
//! **H.264 grafickou kartou**: z paketov kontajnera snímky v pamäti karty, v poradí zobrazenia.

use super::dekoder::Zadanie;
use super::grafika::Grafika;
use super::karta::{Pamat, SnimkaKarty, Vlastnosti};
use crate::dekodovanie::Dekodovac;
use crate::dxva::{self, Bajty};
use crate::farby::Hlbka;
use orchidea_h264::Sps;
use orchidea_h264::hw::{ObrazHw, PripravaHw, UdalostHw};
use orchidea_hevc::PopisObrazu;
use orchidea_hevc::nal::jednotky_annex_b;
use orchidea_jadro::Chyba;
use std::collections::HashMap;
use std::sync::Arc;
use windows::Win32::Graphics::Direct3D11::D3D11_DECODER_PROFILE_H264_VLD_NOFGT;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_NV12;
use windows::core::Result;

/// `ConfigBitstreamRaw` pre krátky opis rezu: hlavičku rezu si karta prečíta sama.
const KRATKE_REZY: u32 = 2;

/// Čo treba vedieť o snímke, kým nie je na rade.
struct Opis {
    id_paketu: u64,
    sps: Arc<Sps>,
    poc: [i32; 2],
}

impl Opis {
    fn vlastnosti(&self) -> Vlastnosti {
        let s = &self.sps;
        let [l, p, h, d] = s.orezanie;
        let v = s.vui.as_ref();
        Vlastnosti {
            okno: [l, h, s.sirka() - l - p, s.vyska() - h - d],
            popis: v.map_or_else(PopisObrazu::default, |v| {
                PopisObrazu::nove(v.farby, v.plny_rozsah, v.pomer_stran)
            }),
            hlbka: Hlbka::Osem,
            horne_skor: (!s.len_snimky).then_some(self.poc[0] <= self.poc[1]),
            hdr: None,
        }
    }
}

pub struct DekoderH264 {
    priprava: PripravaHw,
    pamat: Pamat,
    snimky: HashMap<u32, Opis>,
    udalosti: Vec<UdalostHw>,
    chyb: u64,
}

impl DekoderH264 {
    pub fn novy(g: &Grafika) -> Self {
        Self {
            priprava: PripravaHw::nova(),
            pamat: Pamat::nova(g),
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
                    if let Some(o) = self.snimky.get(&id)
                        && let Some(s) = self.pamat.snimka(id, o.vlastnosti())
                    {
                        von.push((o.id_paketu, s));
                    }
                }
                // chýbajúca snímka nemá obsah ani miesto
                UdalostHw::Vytvor(_) => {}
                UdalostHw::Uvolni(id) => {
                    self.snimky.remove(&id);
                    self.pamat.uvolni(id);
                }
            }
        }
        Ok(())
    }

    fn dekoduj(&mut self, o: &ObrazHw) -> Result<()> {
        let novy = self.pamat.priprav(Zadanie {
            profil: D3D11_DECODER_PROFILE_H264_VLD_NOFGT,
            format: DXGI_FORMAT_NV12,
            sirka: o.sps.sirka(),
            vyska: o.sps.vyska(),
            miest: PripravaHw::miest(&o.sps) as u32,
            rezy: KRATKE_REZY,
            zarovnanie: 16,
        })?;
        if novy {
            self.snimky.clear();
        }
        let miesto = self.pamat.vyhrad(o.id)?;
        if !o.druhe_pole {
            self.snimky.insert(o.id, Opis { id_paketu: o.id_paketu, sps: o.sps.clone(), poc: o.poc });
        } else if let (Some(s), Some(p)) = (self.snimky.get_mut(&o.id), o.pole) {
            s.poc[p] = o.poc[p];
        }
        let cislo = self.pamat.dalsie_cislo();
        let Some(p) = dxva::obraz_h264(o, |id| self.pamat.miesto(id), cislo) else { return Ok(()) };
        let m = dxva::matice_h264(o);
        self.pamat.dekoduj(miesto, p.bajty(), m.bajty(), dxva::rezy(o.rezy.iter().map(|r| r.nal.as_slice())))
    }
}

impl Dekodovac for DekoderH264 {
    type Snimka = SnimkaKarty;

    fn volno(&self) -> bool {
        self.pamat.volno()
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
        self.pamat.posun();
    }
}
