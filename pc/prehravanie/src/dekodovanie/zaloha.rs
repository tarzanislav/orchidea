// SPDX-License-Identifier: Apache-2.0
//! **Pakety na prechod k náhradnému dekodéru.** Keď grafická karta uprostred filmu zlyhá, procesor zopakuje dekódovanie
//! od poslednej kľúčovej snímky a pokračuje presne tam, kde karta skončila. Zvuk o tom nevie a z obrazu nechýba nič.

use orchidea_media::r5::PaketVidea;

/// Viac sa nepamätá; film s dlhším úsekom medzi kľúčovými snímkami by sa aj tak opakoval pridlho.
const NAJVIAC_BAJTOV: usize = 96 << 20;

struct Polozka {
    paket: PaketVidea,
    len_prechod: bool,
    /// snímka z tohto paketu je už vydaná
    vydana: bool,
}

/// Pakety, ktoré predošlý dekodér dostal, od kľúčového po posledný.
#[derive(Default)]
pub struct Zaloha {
    pakety: Vec<Polozka>,
    bajtov: usize,
}

impl Zaloha {
    /// Zapíše paket, ktorý ide do dekodéra. Údaje ostávajú na mieste, nič sa nekopíruje.
    pub fn pridaj(&mut self, paket: PaketVidea, len_prechod: bool) -> &PaketVidea {
        if paket.prerusenie || self.bajtov > NAJVIAC_BAJTOV {
            self.zabudni();
        }
        self.bajtov += paket.data.len();
        self.pakety.push(Polozka { paket, len_prechod, vydana: false });
        &self.pakety[self.pakety.len() - 1].paket
    }

    /// Snímka paketu `id` je von. Od kľúčovej snímky, ktorá je už von, sa dá začať: všetko, čo sa zobrazuje pred ňou,
    /// je von tiež, a staršie pakety netreba.
    pub fn vydana(&mut self, id: u64) {
        let Some(i) = self.pakety.iter().rposition(|p| p.paket.id == id) else { return };
        self.pakety[i].vydana = true;
        if self.pakety[i].paket.klucovy {
            self.bajtov -= self.pakety.drain(..i).map(|p| p.paket.data.len()).sum::<usize>();
        }
    }

    pub fn zabudni(&mut self) {
        self.pakety.clear();
        self.bajtov = 0;
    }

    /// Odovzdá všetko náhradnému dekodéru: paket, či stačí len ako predloha, a či je jeho snímka už vydaná.
    /// `None` = nie je od čoho začať (film je dlhší čas bez kľúčovej snímky).
    pub fn vezmi(&mut self) -> Option<impl Iterator<Item = (PaketVidea, bool, bool)> + use<>> {
        let v = std::mem::take(self).pakety;
        v.first()?
            .paket
            .klucovy
            .then(|| v.into_iter().map(|p| (p.paket, p.len_prechod || p.vydana, p.vydana)))
    }
}
