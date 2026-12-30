//! **Server po spustení neodpovedal** (počítač ešte nie je na Wi-Fi, výpadok u poskytovateľa). Program to skúša sám
//! ďalej, čoraz zriedkavejšie. Odmietnuté prihlásenie sa neopakuje, to musí opraviť človek.

use super::{Obrazovka, Riadenie};
use crate::pracovnik::Poziadavka;
use lyra_iptv::Chyba;
use std::time::{Duration, Instant};

/// Odstupy pokusov v sekundách; posledný platí, kým server neodpovie.
const ODSTUPY_S: [u64; 6] = [3, 7, 15, 30, 60, 300];

#[derive(Default)]
pub(super) struct Spojenie {
    /// server neodpovedá a človek to už vie
    zle: bool,
    pokus: usize,
    kedy: Option<Instant>,
    /// opakovaná otázka je na ceste
    caka: bool,
    /// posledné overenie účtu vyšlo
    overeny: bool,
}

impl Spojenie {
    pub fn zle(&self) -> bool {
        self.zle
    }

    /// Prišlo overenie účtu; `true` = pýtal sa program sám, nie človek.
    pub fn overenie(&mut self, ok: bool) -> bool {
        self.overeny = ok;
        std::mem::take(&mut self.caka)
    }

    /// Naplánuje ďalší pokus; `true` = prvý raz, treba to povedať.
    fn nevyslo(&mut self, teraz: Instant) -> bool {
        if self.kedy.is_none() && !self.caka {
            let s = ODSTUPY_S[self.pokus.min(ODSTUPY_S.len() - 1)];
            self.kedy = Some(teraz + Duration::from_secs(s));
            self.pokus += 1;
        }
        !std::mem::replace(&mut self.zle, true)
    }
}

impl Riadenie {
    /// Účet alebo zoznam staníc sa nedal načítať.
    pub(super) fn nevyslo_spojenie(&mut self, e: &Chyba) {
        let text = match e {
            Chyba::Siet(_) | Chyba::Adresa(_) => {
                "Server neodpovedá. Skontroluj internet, program to skúša sám ďalej.".into()
            }
            _ => crate::rozhranie::text_chyby(e),
        };
        if self.spojenie.nevyslo(Instant::now()) {
            self.hlas(text);
        }
    }

    /// Stanice prišli. Z pamäte môžu prísť aj bez servera, preto rozhoduje overenie účtu.
    pub(super) fn vyslo_spojenie(&mut self) {
        if !self.spojenie.overeny {
            return;
        }
        if std::mem::take(&mut self.spojenie).zle {
            // čo medzitým zlyhalo, sa smie pýtať hneď
            if self.filmy.chyba() {
                self.filmy = super::filmy::Filmy::default();
            }
            self.prave_bezi.zabudni();
            self.program_tv_znova.clear();
            if matches!(self.obrazovka, Obrazovka::Chyba(_)) {
                self.obrazovka = Obrazovka::Uvod;
            }
            self.hlas("Server už odpovedá.");
        }
    }

    /// Za koľko sa má program skúsiť pripojiť znova; kým človek zadáva účet, nepýta sa.
    pub fn dalsi_pokus(&self) -> Option<Duration> {
        let zadava = self.overovany || matches!(self.obrazovka, Obrazovka::Pridanie(..));
        let kedy = self.spojenie.kedy.filter(|_| self.ucet.is_some() && !zadava)?;
        Some(kedy.saturating_duration_since(Instant::now()))
    }

    /// Najneskôr za koľko sa má hlavná slučka pozrieť, čo je nové.
    pub fn dalsi_pohlad(&self) -> Option<Duration> {
        let strih = self.stiahnute.reze().then_some(Duration::from_millis(400));
        self.dalsi_pokus().into_iter().chain(strih).min()
    }

    pub(super) fn skus_pripojit(&mut self) {
        if self.dalsi_pokus() == Some(Duration::ZERO)
            && let Some(u) = self.ucet.clone()
        {
            (self.spojenie.kedy, self.spojenie.caka) = (None, true);
            self.pracovnik.poziadaj(Poziadavka::Over(u));
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn coraz_zriedkavejsie() {
        let (mut s, t) = (Spojenie::default(), Instant::now());
        let mut odstupy = Vec::new();
        for i in 0..8 {
            assert_eq!(s.nevyslo(t), i == 0, "hlási sa raz");
            // účet aj zoznam staníc zlyhajú spolu, je to jeden pokus
            assert!(!s.nevyslo(t));
            odstupy.push((s.kedy.take().unwrap() - t).as_secs());
            s.caka = true;
            assert!(!s.nevyslo(t) && s.kedy.is_none(), "kým je otázka na ceste, neplánuje sa ďalšia");
            assert!(s.overenie(false));
        }
        assert_eq!(odstupy, [3, 7, 15, 30, 60, 300, 300, 300]);
    }
}
