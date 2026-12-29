// SPDX-License-Identifier: Apache-2.0
//! Titulky zo súboru: pakety stopy na udalosti s časom. Textové (aj teletext) kreslí stránka, slučka jej dá vždy najbližšie.
//! Obrázkové (PGS z Blu-ray, DVB z vysielania) kreslí prehrávač priamo do snímky, ku ktorej patria.

use super::teletext::Teletext;
use crate::vystup::ObrazoveTitulky;
use orchidea_formaty::dvb_titulky::DekoderDvb;
use orchidea_formaty::pgs::{DekoderPgs, Zobrazenie, segmenty_bloku};
use orchidea_formaty::teletext::strana_titulkov;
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

/// Čo o stope titulkov napísať človeku: druh a jazyk. `None` = také titulky prehrávač nevie.
pub fn popis(s: &Stopa) -> Option<(String, Option<String>)> {
    StopaTitulkov::nova(0, s)?;
    Some(match strana_titulkov(&s.konfiguracia).filter(|_| s.je_teletext()) {
        Some((cislo, jazyk)) => (format!("teletext {cislo}"), Some(jazyk)),
        None if s.je_teletext() => ("teletext".into(), s.jazyk.clone()),
        None => (s.kodek.meno(), s.jazyk.clone()),
    })
}

#[derive(Debug)]
enum Dekoder {
    Pgs(Box<DekoderPgs>),
    Dvb(DekoderDvb),
}

/// Zmena obrázkov v obraze.
#[derive(Debug)]
struct Zmena {
    od_ns: i64,
    titulky: ObrazoveTitulky,
    /// dokedy najneskôr platí, keď dovtedy nepríde ďalšia
    do_ns: Option<i64>,
}

impl Dekoder {
    /// Zmeny z jedného paketu. Poškodené dáta sa vynechajú, ďalšia skupina začne odznova.
    fn paket(&mut self, d: &[u8], od_ns: i64) -> Vec<Zmena> {
        let zmena = |z: Zobrazenie, cez_obraz, do_ns| {
            let platno = (u32::from(z.video.0), u32::from(z.video.1));
            Zmena { od_ns, titulky: ObrazoveTitulky { obrazky: z.obrazky, platno, cez_obraz }, do_ns }
        };
        match self {
            Self::Pgs(p) => {
                let segmenty = segmenty_bloku(d).unwrap_or_default().into_iter();
                let skupiny = segmenty.filter_map(|(druh, d)| p.segment(druh, d, 0).ok().flatten());
                skupiny.map(|z| zmena(z, false, None)).collect()
            }
            Self::Dvb(p) => {
                let strany = p.paket(d).into_iter();
                let dokedy = |s: u8| Some(od_ns + i64::from(s.max(1)) * 1_000_000_000);
                strany.map(|s| zmena(s.zobrazenie, true, dokedy(s.trva_s))).collect()
            }
        }
    }
}

#[derive(Debug)]
enum Druh {
    Text { ass: Option<HlavickaAss>, udalosti: Box<Titulky> },
    Teletext(Box<Teletext>),
    Obraz { dekoder: Dekoder, fronta: VecDeque<Zmena>, zmaz_ns: Option<i64> },
}

#[derive(Debug)]
pub struct StopaTitulkov {
    pub index: usize,
    druh: Druh,
}

impl StopaTitulkov {
    /// `None` = tieto titulky prehrávač zatiaľ nevie (VobSub) alebo to nie sú titulky.
    pub fn nova(index: usize, s: &Stopa) -> Option<Self> {
        let text = |ass: Option<HlavickaAss>, f| Druh::Text {
            udalosti: Box::new(Titulky::prazdne(f, ass.clone())),
            ass,
        };
        let obraz = |dekoder| Druh::Obraz { dekoder, fronta: VecDeque::new(), zmaz_ns: None };
        let druh = match s.kodek {
            Kodek::TextUtf8 => text(None, FormatTitulkov::Srt),
            Kodek::Ass => {
                let h = rozober_hlavicku(&String::from_utf8_lossy(&s.konfiguracia));
                text(Some(h), FormatTitulkov::Ass)
            }
            Kodek::Pgs => obraz(Dekoder::Pgs(Box::default())),
            Kodek::DvbTitulky => obraz(Dekoder::Dvb(DekoderDvb::novy(&s.konfiguracia))),
            // teletext bez strany s titulkami (len správy a program); bez zoznamu strán sa to ukáže, až keď príde
            _ if s.je_teletext()
                && (s.konfiguracia.is_empty() || strana_titulkov(&s.konfiguracia).is_some()) =>
            {
                Druh::Teletext(Box::new(Teletext::novy(&s.konfiguracia)))
            }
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
                Druh::Teletext(x) => pribudlo |= x.paket(&p.data, od),
                Druh::Obraz { dekoder, fronta, .. } => {
                    fronta.extend(dekoder.paket(&p.data, od));
                    let navyse = fronta.len().saturating_sub(NAJVIAC_OBRAZOV);
                    fronta.drain(..navyse);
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
            Druh::Teletext(x) => {
                x.udalosti.iter().filter(|u| u.do_ns > t_ns).take(NAJVIAC).cloned().collect()
            }
            Druh::Obraz { .. } => Vec::new(),
        }
    }

    /// Obrázky, ktoré majú byť v snímke s časom `t_ns`; `None` = nič sa nezmenilo.
    pub fn zmena_obrazu(&mut self, t_ns: i64) -> Option<ObrazoveTitulky> {
        let Druh::Obraz { fronta, zmaz_ns, .. } = &mut self.druh else { return None };
        let mut t = None;
        while let Some(z) = fronta.pop_front_if(|z| z.od_ns <= t_ns) {
            *zmaz_ns = z.do_ns;
            t = Some(z.titulky);
        }
        if zmaz_ns.take_if(|d| *d <= t_ns).is_some() {
            t = Some(ObrazoveTitulky::default());
        }
        t
    }

    pub fn uprac(&mut self, t_ns: i64) {
        match &mut self.druh {
            Druh::Text { udalosti, .. } => {
                udalosti.zahod_skoncene(t_ns - NECHAT_NS);
            }
            Druh::Teletext(x) => x.udalosti.retain(|u| u.do_ns >= t_ns - NECHAT_NS),
            Druh::Obraz { .. } => {}
        }
    }

    pub fn posun(&mut self) {
        match &mut self.druh {
            Druh::Text { udalosti, .. } => udalosti.udalosti.clear(),
            Druh::Teletext(x) => x.posun(),
            Druh::Obraz { dekoder, fronta, zmaz_ns } => {
                match dekoder {
                    Dekoder::Pgs(p) => **p = DekoderPgs::novy(),
                    Dekoder::Dvb(p) => p.zabudni(),
                }
                fronta.clear();
                *zmaz_ns = None;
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
        assert_eq!(t.zmena_obrazu(100).map(|z| z.platno.0), Some(10));
        assert_eq!(t.zmena_obrazu(150), None, "každá zmena len raz");
        assert_eq!(t.zmena_obrazu(1_000).map(|z| z.platno.0), Some(30), "po preskočení platí posledná");
        assert!(t.najblizsie(0).is_empty());
        t.pridaj(vec![paket(500, 40)], 100);
        t.posun();
        assert_eq!(t.zmena_obrazu(9_000), None);
        assert!(StopaTitulkov::nova(0, &Stopa::nova(1, Kodek::VobSub, s.zakladna)).is_none());
    }

    #[test]
    fn titulky_vysielania_vyprsia() {
        // strana na 2 sekundy s jednou oblasťou 8 × 2 vyplnenou farbou 4
        let strana = [
            &[0x20, 0, 0x0F, 0x10, 0, 1, 0, 8, 2, 8, 1, 0, 0, 10, 0, 20][..],
            &[0x0F, 0x11, 0, 1, 0, 10, 1, 8, 0, 8, 0, 2, 8, 0, 0, 0x40, 0xFF],
        ]
        .concat();
        let s = Stopa::nova(3, Kodek::DvbTitulky, Zlomok::novy(1, 90_000).unwrap());
        let mut t = StopaTitulkov::nova(0, &s).unwrap();
        let paket = |s: i64| PaketTitulkov {
            pts_ns: Some(s * 1_000_000_000),
            trvanie_ns: None,
            data: strana.clone(),
        };
        t.pridaj(vec![paket(1), paket(2), paket(9)], 0);
        let mut ukaz = |s: f64| t.zmena_obrazu((s * 1e9) as i64).map(|z| (z.obrazky.len(), z.cez_obraz));
        assert_eq!([ukaz(0.9), ukaz(1.0), ukaz(1.5)], [None, Some((1, true)), None]);
        assert_eq!([ukaz(2.0), ukaz(3.5)], [Some((1, true)), None], "ďalšia strana čas predĺži");
        assert_eq!([ukaz(4.0), ukaz(8.0)], [Some((0, false)), None], "potom titulky raz zmiznú");
        assert_eq!(ukaz(20.0), Some((0, false)), "preskočená strana sa už neukáže");
    }
}
