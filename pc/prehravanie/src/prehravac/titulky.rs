// SPDX-License-Identifier: Apache-2.0
//! Titulky zo súboru: pakety stopy na udalosti s časom. Textové kreslí stránka, slučka jej dá vždy najbližšie.
//! Obrázkové (PGS z Blu-ray) kreslí prehrávač priamo do snímky, ku ktorej patria.

use orchidea_formaty::pgs::{DekoderPgs, Zobrazenie, segmenty_bloku};
use orchidea_media::prehravanie::PaketTitulkov;
use orchidea_media::stopa::{Kodek, Stopa};
use orchidea_media::titulky::ass::{HlavickaAss, rozober_hlavicku};
use orchidea_media::titulky::pakety::{koniec_udalosti, udalost_paketu};
use orchidea_media::titulky::vtt::RiadokVtt;
use orchidea_media::titulky::{FormatTitulkov, Poloha, Titulky, Titulok};
use std::collections::VecDeque;

/// Najviac toľko udalostí sa posiela stránke naraz.
const NAJVIAC: usize = 20;
/// Najviac čakajúcich skupín obrázkov.
const NAJVIAC_OBRAZOV: usize = 64;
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
enum Druh {
    Text { ass: Option<HlavickaAss>, udalosti: Box<Titulky> },
    Obraz { dekoder: Box<DekoderPgs>, fronta: VecDeque<(i64, Zobrazenie)> },
}

#[derive(Debug)]
pub struct StopaTitulkov {
    pub index: usize,
    druh: Druh,
}

impl StopaTitulkov {
    /// `None` = tieto titulky prehrávač zatiaľ nevie (DVB, VobSub) alebo to nie sú titulky.
    pub fn nova(index: usize, s: &Stopa) -> Option<Self> {
        let text = |ass: Option<HlavickaAss>, f| Druh::Text {
            udalosti: Box::new(Titulky::prazdne(f, ass.clone())),
            ass,
        };
        let druh = match s.kodek {
            Kodek::TextUtf8 => text(None, FormatTitulkov::Srt),
            Kodek::Ass => {
                let h = rozober_hlavicku(&String::from_utf8_lossy(&s.konfiguracia));
                text(Some(h), FormatTitulkov::Ass)
            }
            Kodek::Pgs => Druh::Obraz { dekoder: Box::default(), fronta: VecDeque::new() },
            _ => return None,
        };
        Some(Self { index, druh })
    }

    /// Pridá pakety; `zaciatok_ns` = začiatok diela na časovej osi média. Vráti, či pribudol text.
    pub fn pridaj(&mut self, pakety: Vec<PaketTitulkov>, zaciatok_ns: i64) -> bool {
        let mut pribudlo = false;
        for p in pakety {
            let Some(od) = p.pts_ns.map(|t| t - zaciatok_ns) else { continue };
            match &mut self.druh {
                Druh::Text { ass, udalosti } => {
                    let konci = koniec_udalosti(od, p.trvanie_ns);
                    if let Some(t) = udalost_paketu(ass.as_ref(), &p.data, od, konci) {
                        pribudlo |= udalosti.vloz(t);
                    }
                }
                Druh::Obraz { dekoder, fronta } => {
                    // poškodený paket sa vynechá, ďalšia skupina začne odznova
                    for (druh, d) in segmenty_bloku(&p.data).unwrap_or_default() {
                        if let Ok(Some(z)) = dekoder.segment(druh, d, 0) {
                            if fronta.len() >= NAJVIAC_OBRAZOV {
                                fronta.pop_front();
                            }
                            fronta.push_back((od, z));
                        }
                    }
                }
            }
        }
        pribudlo
    }

    /// Textové titulky, ktoré v čase `t_ns` (od začiatku diela) ešte neskončili.
    pub fn najblizsie(&self, t_ns: i64) -> Vec<Titulok> {
        match &self.druh {
            Druh::Text { udalosti, .. } => {
                udalosti.udalosti.iter().filter(|u| u.do_ns > t_ns).take(NAJVIAC).cloned().collect()
            }
            Druh::Obraz { .. } => Vec::new(),
        }
    }

    /// Obrázky, ktoré majú byť v snímke s časom `t_ns`; `None` = nič sa nezmenilo.
    pub fn zmena_obrazu(&mut self, t_ns: i64) -> Option<Zobrazenie> {
        let Druh::Obraz { fronta, .. } = &mut self.druh else { return None };
        let mut z = None;
        while let Some((_, nove)) = fronta.pop_front_if(|(od, _)| *od <= t_ns) {
            z = Some(nove);
        }
        z
    }

    pub fn uprac(&mut self, t_ns: i64) {
        if let Druh::Text { udalosti, .. } = &mut self.druh {
            udalosti.zahod_skoncene(t_ns - NECHAT_NS);
        }
    }

    pub fn posun(&mut self) {
        match &mut self.druh {
            Druh::Text { udalosti, .. } => udalosti.udalosti.clear(),
            Druh::Obraz { dekoder, fronta } => {
                **dekoder = DekoderPgs::novy();
                fronta.clear();
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod skusky {
    use super::*;
    use orchidea_jadro::Zlomok;

    /// Skupina PGS bez obrázkov (zmazanie titulkov) pre video `sirka` × 1080.
    fn skupina(sirka: u16) -> Vec<u8> {
        let mut pcs = [sirka.to_be_bytes(), 1080u16.to_be_bytes()].concat();
        pcs.extend([0x10, 0, 1, 0x80, 0, 0, 0]);
        let mut d = vec![0x16, 0, pcs.len() as u8];
        d.extend(pcs);
        d.extend([0x80, 0, 0]);
        d
    }

    #[test]
    fn obrazkove_titulky_idu_so_snimkou() {
        let s = Stopa::nova(3, Kodek::Pgs, Zlomok::novy(1, 1_000).unwrap());
        let mut t = StopaTitulkov::nova(2, &s).unwrap();
        let paket = |pts, sirka| PaketTitulkov { pts_ns: Some(pts), trvanie_ns: None, data: skupina(sirka) };
        // časová os média začína na 100; poškodený paket nič nepokazí
        let zly = PaketTitulkov { pts_ns: Some(150), trvanie_ns: None, data: vec![0x16, 9, 9, 1] };
        assert!(!t.pridaj(vec![paket(200, 10), zly, paket(300, 20), paket(400, 30)], 100));
        assert_eq!(t.zmena_obrazu(99), None);
        assert_eq!(t.zmena_obrazu(100).map(|z| z.video.0), Some(10));
        assert_eq!(t.zmena_obrazu(150), None, "každá zmena len raz");
        assert_eq!(t.zmena_obrazu(1_000).map(|z| z.video.0), Some(30), "po preskočení platí posledná");
        assert!(t.najblizsie(0).is_empty());
        t.pridaj(vec![paket(500, 40)], 100);
        t.posun();
        assert_eq!(t.zmena_obrazu(9_000), None);
        assert!(StopaTitulkov::nova(0, &Stopa::nova(1, Kodek::DvbTitulky, s.zakladna)).is_none());
    }
}
