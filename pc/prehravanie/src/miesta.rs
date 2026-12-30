// SPDX-License-Identifier: Apache-2.0
//! Miesta na snímky v pamäti grafickej karty: ktoré je voľné, ktoré drží dekodér a ktoré čaká na zobrazenie.

use std::collections::HashMap;

/// Pevný počet miest. Miesto je voľné, až keď ho pustí dekodér aj zobrazenie.
#[derive(Debug, Clone, Default)]
pub struct Miesta {
    /// koľkokrát je miesto držané
    drzane: Vec<u8>,
    /// snímka dekodéra → jej miesto
    snimky: HashMap<u32, u8>,
    /// odkiaľ sa hľadá voľné – strieda miesta, aby sa neprepisovalo práve pustené
    dalsie: usize,
}

impl Miesta {
    /// Najviac 127 miest (rozhranie karty čísluje siedmimi bitmi).
    pub fn nove(pocet: usize) -> Self {
        Self { drzane: vec![0; pocet.min(127)], ..Self::default() }
    }

    /// Miesto pre novú snímku dekodéra; `None` = všetky sú obsadené a treba počkať na zobrazenie.
    pub fn vyhrad(&mut self, snimka: u32) -> Option<u8> {
        if let Some(&m) = self.snimky.get(&snimka) {
            return Some(m);
        }
        let n = self.drzane.len();
        let m = (0..n).map(|i| (self.dalsie + i) % n).find(|&i| self.drzane[i] == 0)?;
        self.dalsie = m + 1;
        self.drzane[m] = 1;
        self.snimky.insert(snimka, m as u8);
        Some(m as u8)
    }

    /// Miesto pre náhradu predlohy, ktorá v toku chýba. Posledné voľné patrí obrazu, ktorý sa ide dekódovať: bez
    /// náhrady môže byť chybný, bez miesta by sa dekódovanie zastavilo.
    pub fn vyhrad_nahradu(&mut self, snimka: u32) -> Option<u8> {
        if self.volnych() > 1 { self.vyhrad(snimka) } else { None }
    }

    pub fn miesto(&self, snimka: u32) -> Option<u8> {
        self.snimky.get(&snimka).copied()
    }

    /// Dekodér snímku už nepotrebuje.
    pub fn uvolni(&mut self, snimka: u32) {
        if let Some(m) = self.snimky.remove(&snimka) {
            self.pust(m);
        }
    }

    /// Snímka čaká na zobrazenie; vráti jej miesto.
    pub fn na_zobrazenie(&mut self, snimka: u32) -> Option<u8> {
        let m = self.miesto(snimka)?;
        self.drzane[usize::from(m)] += 1;
        Some(m)
    }

    /// Zobrazenie (alebo dekodér) miesto pustilo.
    pub fn pust(&mut self, miesto: u8) {
        if let Some(d) = self.drzane.get_mut(usize::from(miesto)) {
            *d = d.saturating_sub(1);
        }
    }

    /// Po posune: dekodér začína odznova, čakajúce na zobrazenie ostávajú držané.
    pub fn uvolni_dekoder(&mut self) {
        for (_, m) in std::mem::take(&mut self.snimky) {
            self.pust(m);
        }
    }

    pub fn volnych(&self) -> usize {
        self.drzane.iter().filter(|&&d| d == 0).count()
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn miesto_je_volne_az_ked_ho_pustia_obaja() {
        let mut m = Miesta::nove(2);
        let a = m.vyhrad(10);
        assert_eq!((a, m.vyhrad(10), m.volnych()), (Some(0), Some(0), 1), "druhé pole má to isté miesto");
        assert_eq!(m.na_zobrazenie(10), Some(0));
        m.uvolni(10);
        assert_eq!((m.miesto(10), m.volnych()), (None, 1), "ešte sa zobrazuje");
        assert_eq!((m.vyhrad(11), m.vyhrad(12)), (Some(1), None));
        m.pust(0);
        assert_eq!(m.vyhrad(12), Some(0));
        assert_eq!(m.na_zobrazenie(99), None);
    }

    #[test]
    fn nahrada_nevezme_posledne_miesto() {
        let mut m = Miesta::nove(3);
        assert_eq!((m.vyhrad_nahradu(1), m.vyhrad_nahradu(2)), (Some(0), Some(1)));
        assert_eq!((m.vyhrad_nahradu(3), m.vyhrad(4)), (None, Some(2)));
    }

    #[test]
    fn posun_necha_zobrazovane() {
        let mut m = Miesta::nove(3);
        for s in 0..3 {
            m.vyhrad(s);
        }
        m.na_zobrazenie(1);
        m.uvolni_dekoder();
        assert_eq!(m.volnych(), 2);
        m.pust(1);
        m.pust(1);
        m.pust(200);
        assert_eq!(m.volnych(), 3);
    }
}
