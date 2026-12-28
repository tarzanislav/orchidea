// SPDX-License-Identifier: Apache-2.0
//! Textové titulky zo súboru: pakety stopy na udalosti s časom. Kreslí ich stránka, slučka jej dá vždy najbližšie.

use orchidea_media::prehravanie::PaketTitulkov;
use orchidea_media::stopa::{Kodek, Stopa};
use orchidea_media::titulky::ass::{HlavickaAss, rozober_hlavicku};
use orchidea_media::titulky::pakety::{koniec_udalosti, udalost_paketu};
use orchidea_media::titulky::vtt::RiadokVtt;
use orchidea_media::titulky::{FormatTitulkov, Poloha, Titulky, Titulok};

/// Najviac toľko udalostí sa posiela stránke naraz.
const NAJVIAC: usize = 20;
/// Skončené titulky sa ešte chvíľu držia, kvôli malému posunu dozadu.
const NECHAT_NS: i64 = 10_000_000_000;

/// Je celý titulok kurzívou (myšlienky, hlas mimo obrazu)?
pub fn je_kurzivou(t: &Titulok) -> bool {
    let mut useky = t.riadky.iter().flatten().filter(|u| !u.text.trim().is_empty()).peekable();
    useky.peek().is_some() && useky.all(|u| u.format.kurziva)
}

/// Patrí titulok hore (dole je v obraze nápis)?
pub fn je_hore(t: &Titulok) -> bool {
    match &t.poloha {
        Poloha::Predvolena => false,
        Poloha::Ass(p) => p.zarovnanie >= 7,
        Poloha::Vtt(n) => match n.riadok {
            Some(RiadokVtt::Percenta(p)) => p < 50.0,
            Some(RiadokVtt::Cislo(r)) => (0..8).contains(&r),
            None => false,
        },
    }
}

#[derive(Debug)]
pub struct StopaTitulkov {
    pub index: usize,
    ass: Option<HlavickaAss>,
    udalosti: Titulky,
}

impl StopaTitulkov {
    /// `None` = tieto titulky nie sú text (obrázkové DVB, PGS, VobSub).
    pub fn nova(index: usize, s: &Stopa) -> Option<Self> {
        let ass = match s.kodek {
            Kodek::TextUtf8 => None,
            Kodek::Ass => Some(rozober_hlavicku(&String::from_utf8_lossy(&s.konfiguracia))),
            _ => return None,
        };
        let format = if ass.is_some() { FormatTitulkov::Ass } else { FormatTitulkov::Srt };
        Some(Self { index, udalosti: Titulky::prazdne(format, ass.clone()), ass })
    }

    /// Pridá pakety; `zaciatok_ns` = začiatok diela na časovej osi média. Vráti, či niečo pribudlo.
    pub fn pridaj(&mut self, pakety: Vec<PaketTitulkov>, zaciatok_ns: i64) -> bool {
        let mut pribudlo = false;
        for p in pakety {
            let Some(od) = p.pts_ns.map(|t| t - zaciatok_ns) else { continue };
            let konci = koniec_udalosti(od, p.trvanie_ns);
            if let Some(t) = udalost_paketu(self.ass.as_ref(), &p.data, od, konci) {
                pribudlo |= self.udalosti.vloz(t);
            }
        }
        pribudlo
    }

    /// Titulky, ktoré v čase `t_ns` (od začiatku diela) ešte neskončili.
    pub fn najblizsie(&self, t_ns: i64) -> Vec<Titulok> {
        self.udalosti.udalosti.iter().filter(|u| u.do_ns > t_ns).take(NAJVIAC).cloned().collect()
    }

    pub fn uprac(&mut self, t_ns: i64) {
        self.udalosti.zahod_skoncene(t_ns - NECHAT_NS);
    }

    pub fn posun(&mut self) {
        self.udalosti.udalosti.clear();
    }
}
