// SPDX-License-Identifier: Apache-2.0
//! **Titulky čítané zvlášť.** Keď sú titulky posunuté, treba tie, ktoré sú v súbore inde, než kde sa práve číta obraz.
//! Zo súboru na disku ich preto podľa jeho zoznamu číta druhé otvorenie; obraz a zvuk to nezdržuje.

use super::MS;
use orchidea_jadro::Zlomok;
use orchidea_media::cas::na_ns;
use orchidea_media::kontajner::{Kontajner, PolohaPaketu};
use orchidea_media::prehravanie::PaketTitulkov;

/// Titulok, ktorý má byť vidno, sa mohol začať o toľko skôr.
const SPAT_NS: i64 = 30_000 * MS;
/// O toľko skôr, než majú byť vidno, sa titulky prečítajú.
const DOPREDU_NS: i64 = 5_000 * MS;
/// Najviac toľko paketov naraz.
const NARAZ: usize = 100;

#[derive(Debug)]
pub(super) struct Vopred {
    k: Box<dyn Kontajner>,
    stopa: usize,
    zakladna: Zlomok,
    polohy: Vec<PolohaPaketu>,
    dalsia: usize,
}

impl Vopred {
    /// `None` = súbor zoznam tejto stopy nemá.
    pub fn novy(k: Box<dyn Kontajner>, stopa: usize) -> Option<Self> {
        let polohy = k.polohy_stopy(stopa)?;
        let zakladna = k.stopy().get(stopa)?.zakladna;
        Some(Self { k, stopa, zakladna, polohy, dalsia: 0 })
    }

    pub fn stopa(&self) -> usize {
        self.stopa
    }

    /// Titulky budú treba od času `na_ns` (časová os média).
    pub fn posun(&mut self, na_ns: i64) {
        self.dalsia = self.polohy.partition_point(|p| p.cas_ns < na_ns - SPAT_NS);
    }

    /// Ďalšie pakety, ktoré budú čoskoro na rade.
    pub fn pakety(&mut self, teraz_ns: i64) -> Vec<PaketTitulkov> {
        let nove = self.polohy[self.dalsia..].iter().take(NARAZ);
        let nove = nove.take_while(|p| p.cas_ns <= teraz_ns + DOPREDU_NS).copied().collect::<Vec<_>>();
        self.dalsia += nove.len();
        let citaj = |p: PolohaPaketu| {
            // nečitateľný titulok sa vynechá
            let p = self.k.paket_na(self.stopa, &p).ok().flatten()?;
            Some(PaketTitulkov {
                pts_ns: p.pts.and_then(|x| na_ns(x, self.zakladna)),
                trvanie_ns: p.trvanie.and_then(|x| na_ns(x, self.zakladna)),
                data: p.data,
            })
        };
        nove.into_iter().filter_map(citaj).collect()
    }
}
