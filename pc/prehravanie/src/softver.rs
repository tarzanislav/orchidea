// SPDX-License-Identifier: Apache-2.0
//! **Dekódovanie procesorom** vlastným dekodérom H.264 – keď to grafická karta nevie alebo jej ovládač chýba.
//!
//! HEVC tu nie je: softvérový dekodér HEVC má v projekte výnimku len pre krabičky (R214).

use crate::dekodovanie::Dekodovac;
use orchidea_h264::Sps;
use orchidea_h264::nal::typ;
use orchidea_h264::rozsah::over_sps;
use orchidea_h264_dekoder::{Dekoder, Obraz};
use orchidea_hevc::nal::jednotky_annex_b;
use orchidea_hevc::{PopisObrazu, rbsp};
use std::sync::{Arc, Mutex, PoisonError};

/// Koľko hotových snímok smie naraz čakať na zobrazenie.
const NAJVIAC_SNIMOK: usize = 8;

/// Pamäť po zobrazených snímkach; ďalšia snímka ju použije znova.
type Zasoba = Mutex<Vec<Vec<u8>>>;

/// Viditeľná časť snímky v tvare NV12: jas a za ním striedavo Cb a Cr.
pub struct SnimkaPamate {
    pub sirka: u32,
    pub vyska: u32,
    pub popis: PopisObrazu,
    /// prekladaný obraz: `Some(true)` = horné pole je skôr
    pub polia: Option<bool>,
    data: Vec<u8>,
    zasoba: Arc<Zasoba>,
}

fn krok(sirka: u32) -> usize {
    sirka.div_ceil(2) as usize * 2
}

impl SnimkaPamate {
    /// Bajtov na riadok jasu aj farby.
    pub fn krok(&self) -> usize {
        krok(self.sirka)
    }

    pub fn jas(&self) -> &[u8] {
        &self.data[..self.krok() * self.vyska as usize]
    }

    pub fn farba(&self) -> &[u8] {
        &self.data[self.krok() * self.vyska as usize..]
    }
}

impl Drop for SnimkaPamate {
    fn drop(&mut self) {
        let data = std::mem::take(&mut self.data);
        self.zasoba.lock().unwrap_or_else(PoisonError::into_inner).push(data);
    }
}

pub struct SoftverH264 {
    dekoder: Dekoder,
    zasoba: Arc<Zasoba>,
    len_prechod: bool,
}

impl Default for SoftverH264 {
    fn default() -> Self {
        Self { dekoder: Dekoder::na_prehravanie(), zasoba: Arc::default(), len_prechod: false }
    }
}

impl SoftverH264 {
    fn vydaj(&self, obrazy: Vec<Obraz>, von: &mut Vec<(u64, SnimkaPamate)>) {
        for o in obrazy {
            let (sirka, vyska) = (o.sirka_okna() as u32, o.vyska_okna() as u32);
            let Some(id) = o.id_paketu().filter(|_| sirka > 0 && vyska > 0) else { continue };
            let (k, v) = (krok(sirka), vyska as usize);
            let mut data =
                self.zasoba.lock().unwrap_or_else(PoisonError::into_inner).pop().unwrap_or_default();
            data.resize(k * (v + v.div_ceil(2)), 0);
            let (jas, farba) = data.split_at_mut(k * v);
            // počká, kým sa obraz dodekóduje
            let zapisane = o.zapis_nv12(jas, k, farba, k).is_ok();
            let s = SnimkaPamate {
                sirka,
                vyska,
                popis: o.popis(),
                polia: o.polia,
                data,
                zasoba: self.zasoba.clone(),
            };
            if zapisane {
                von.push((id, s));
            }
        }
    }
}

/// Druh obrazu, ktorý dekodér nerobí (napríklad 10 bitov). On ho len potichu preskočí a film by ostal stáť; takto
/// prehrávač vie, že má hrať aspoň zvuk a povedať prečo.
fn v_rozsahu(nal: &[u8]) -> Result<(), String> {
    match nal.split_first() {
        Some((h, d)) if h & 31 == typ::SPS => {
            Sps::citaj(&rbsp(d)).map_or(Ok(()), |s| over_sps(&s)).map_err(|m| m.to_string())
        }
        _ => Ok(()),
    }
}

impl Dekodovac for SoftverH264 {
    type Snimka = SnimkaPamate;

    fn volno(&self) -> bool {
        // každá živá snímka drží jeden odkaz na zásobu
        Arc::strong_count(&self.zasoba) <= NAJVIAC_SNIMOK
    }

    fn paket(
        &mut self,
        data: &[u8],
        id: u64,
        len_prechod: bool,
        von: &mut Vec<(u64, SnimkaPamate)>,
    ) -> Result<(), String> {
        if len_prechod != self.len_prechod {
            self.len_prechod = len_prechod;
            self.dekoder.preskakuj_nereferencne(len_prechod);
        }
        for n in jednotky_annex_b(data) {
            v_rozsahu(n)?;
            let obrazy = self.dekoder.nal_s_id(n, id);
            self.vydaj(obrazy, von);
        }
        Ok(())
    }

    fn koniec(&mut self, von: &mut Vec<(u64, SnimkaPamate)>) -> Result<(), String> {
        let obrazy = self.dekoder.koniec();
        self.vydaj(obrazy, von);
        Ok(())
    }

    fn posun(&mut self) {
        self.dekoder.reset();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod skusky {
    use super::*;

    /// Celý malý tok (48 × 32, s obrazmi B) cez rozhranie prehrávača: rovnaké snímky ako priamo z dekodéra.
    #[test]
    fn rovnake_snimky_ako_dekoder() {
        let tok = include_bytes!("../../../h264-dekoder/skusky/mini_b.264");
        let nal = jednotky_annex_b(tok);
        let mut priamo = Vec::new();
        let mut d = Dekoder::na_prehravanie();
        let mut obrazy: Vec<Obraz> =
            nal.iter().enumerate().flat_map(|(i, n)| d.nal_s_id(n, i as u64)).collect();
        obrazy.extend(d.koniec());
        for o in &obrazy {
            let mut v = vec![0; 48 * 48];
            let (y, uv) = v.split_at_mut(48 * 32);
            o.zapis_nv12(y, 48, uv, 48).unwrap();
            priamo.push((o.id_paketu().unwrap(), v));
        }
        assert!(priamo.len() > 2);

        let mut s = SoftverH264::default();
        let mut nase = Vec::new();
        // druhý prechod po posune musí dať to isté a použiť vrátenú pamäť
        for _ in 0..2 {
            let mut von = Vec::new();
            for (i, n) in nal.iter().enumerate() {
                let mut paket = vec![0, 0, 0, 1];
                paket.extend_from_slice(n);
                s.paket(&paket, i as u64, false, &mut von).unwrap();
            }
            s.koniec(&mut von).unwrap();
            nase = von.iter().map(|(id, o)| (*id, [o.jas(), o.farba()].concat())).collect();
            assert_eq!(s.volno(), von.len() < NAJVIAC_SNIMOK);
            drop(von);
            assert!(s.volno());
            s.posun();
        }
        assert_eq!(nase, priamo);
        assert!(s.zasoba.lock().unwrap().len() <= priamo.len(), "pamäť sa používa znova");
    }

    /// Film s 10 bitmi (H.264 High 10) dekodér nerobí; prehrávač sa to musí dozvedieť hneď.
    #[test]
    fn druh_obrazu_mimo_rozsahu() {
        let sada = [
            0, 0, 0, 1, 0x67, 0x6e, 0x00, 0x0c, 0xa6, 0xcd, 0x94, 0x14, 0x19, 0xf9, 0xf0, 0x11, 0x00, 0x00,
            0x03, 0x00, 0x01, 0x00, 0x00, 0x03, 0x00, 0x32, 0x0f, 0x14, 0x29, 0x96,
        ];
        let mut von = Vec::new();
        let e = SoftverH264::default().paket(&sada, 1, false, &mut von).unwrap_err();
        assert!(e.contains("110") && von.is_empty(), "{e}");
    }
}
