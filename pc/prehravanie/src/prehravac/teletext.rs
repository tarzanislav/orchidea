// SPDX-License-Identifier: Apache-2.0
//! Teletextové titulky ako udalosti s časom. Vysielanie nepovie, dokedy titulok platí: skončí, keď príde iný alebo
//! prázdna strana.

use super::MS;
use orchidea_formaty::teletext::{DekoderTeletextu, StranaTeletextu};
use orchidea_media::titulky::vtt::{NastavenieVtt, RiadokVtt};
use orchidea_media::titulky::{Format, Poloha, Titulok, Usek};
use std::collections::VecDeque;

/// Titulok bez ďalšej správy (výpadok príjmu) po takom čase zmizne.
const NAJDLHSIE_NS: i64 = 30_000 * MS;
/// Opakovanie toho istého titulku ho predĺži, až keď by inak čoskoro zmizol.
const PREDLZIT_NS: i64 = 10_000 * MS;
const NAJVIAC: usize = 100;
/// Farby teletextu od čiernej po bielu; biela je bežná farba titulkov, preto sa neuvádza.
const FARBY: [u32; 8] =
    [0xff, 0xff40_40ff, 0x40ff_40ff, 0xffff_40ff, 0x6080_ffff, 0xff60_ffff, 0x40ff_ffff, 0xffff_ffff];
/// Riadky nad stredom obrazovky.
const HORNE: u8 = 12;

#[derive(Debug)]
pub(super) struct Teletext {
    dekoder: DekoderTeletextu,
    pub udalosti: VecDeque<Titulok>,
}

fn titulok(s: StranaTeletextu, od_ns: i64) -> Titulok {
    let hore = s.riadky.iter().all(|r| r.cislo <= HORNE);
    let usek = |(farba, text): (u8, String)| {
        let farba = FARBY.get(usize::from(farba)).copied().filter(|&f| f != FARBY[7]);
        Usek { text, format: Format { farba, ..Format::default() } }
    };
    let riadky = s.riadky.into_iter().map(|r| r.useky.into_iter().map(usek).collect()).collect();
    let hore =
        NastavenieVtt { riadok: hore.then_some(RiadokVtt::Percenta(10.0)), ..NastavenieVtt::default() };
    let poloha = if hore.riadok.is_some() { Poloha::Vtt(hore) } else { Poloha::Predvolena };
    Titulok { od_ns, do_ns: od_ns + NAJDLHSIE_NS, riadky, poloha, id: None }
}

impl Teletext {
    pub fn novy(deskriptor: &[u8]) -> Self {
        Self { dekoder: DekoderTeletextu::novy(deskriptor), udalosti: VecDeque::new() }
    }

    /// Vráti, či sa titulky zmenili.
    pub fn paket(&mut self, d: &[u8], od_ns: i64) -> bool {
        let mut zmena = false;
        for s in self.dekoder.paket(d) {
            let novy = titulok(s, od_ns);
            let bezi = self.udalosti.back_mut().filter(|t| t.do_ns > od_ns);
            match bezi {
                Some(t) if t.riadky == novy.riadky => {
                    if t.do_ns - od_ns < PREDLZIT_NS {
                        t.do_ns = novy.do_ns;
                        zmena = true;
                    }
                    continue;
                }
                Some(t) => {
                    t.do_ns = od_ns;
                    zmena = true;
                }
                None => {}
            }
            if !novy.riadky.is_empty() {
                self.udalosti.push_back(novy);
                zmena = true;
            }
        }
        while self.udalosti.len() > NAJVIAC {
            self.udalosti.pop_front();
        }
        zmena
    }

    pub fn posun(&mut self) {
        self.udalosti.clear();
        self.dekoder.zabudni();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod skusky {
    use super::super::titulky::{StopaTitulkov, je_hore, popis};
    use super::*;
    use orchidea_jadro::Zlomok;
    use orchidea_media::prehravanie::PaketTitulkov;
    use orchidea_media::stopa::{Kodek, Stopa};

    const S: i64 = 1_000 * MS;

    /// Paket so stranou 888 a jedným riadkom, za ňou hlavička, ktorá ju ukončí.
    fn strana(riadok: u8, text: &str) -> Vec<u8> {
        let h8 = |n: u8| {
            [0x15, 0x02, 0x49, 0x5E, 0x64, 0x73, 0x38, 0x2F, 0xD0, 0xC7, 0x8C, 0x9B, 0xA1, 0xB6, 0xFD, 0xEA]
                [usize::from(n)]
        };
        let parita = |b: u8| if b.count_ones().is_multiple_of(2) { b | 0x80 } else { b };
        let hlavicka = |strana: u8| {
            let mut r = vec![0x15, 0x15];
            r.extend([strana & 15, strana >> 4, 0, 8, 0, 8, 0, 6].map(h8));
            r
        };
        let mut obsah = vec![h8((riadok & 1) << 3), h8(riadok >> 1)];
        obsah.extend([&[0x0B, 0x0B][..], text.as_bytes(), &[0x0A, 0x0A]].concat().iter().map(|&b| parita(b)));
        let mut v = vec![0x10];
        for mut r in [hlavicka(0x88), obsah, hlavicka(0xFF)] {
            r.resize(42, parita(b' '));
            v.extend([3, 0x2C, 0xE7, 0xE4]);
            v.extend(r.iter().map(|b| b.reverse_bits()));
        }
        v
    }

    #[test]
    fn titulok_trva_po_dalsi() {
        let mut s = Stopa::nova(7, Kodek::Neznamy("teletext".into()), Zlomok::novy(1, 90_000).unwrap());
        s.konfiguracia = b"slk\x10\x88".to_vec();
        assert_eq!(popis(&s), Some(("teletext 888".into(), Some("slk".into()))));
        let mut t = StopaTitulkov::nova(0, &s).unwrap();
        let mut daj = |cas: i64, riadok, text: &str| {
            t.pridaj(
                vec![PaketTitulkov { pts_ns: Some(cas), trvanie_ns: None, data: strana(riadok, text) }],
                0,
            );
            let v = t.najblizsie(0);
            v.iter().map(|u| (u.od_ns / S, u.do_ns / S, u.text(), je_hore(u))).collect::<Vec<_>>()
        };
        assert_eq!(daj(S, 21, "\x06prvy"), [(1, 31, "prvy".into(), false)]);
        assert_eq!(daj(3 * S, 21, "\x06prvy").len(), 1, "opakovanie nie je nový titulok");
        assert_eq!(daj(25 * S, 21, "\x06prvy")[0].1, 55, "dlhý titulok sa predĺži");
        let v = daj(28 * S, 3, "druhy");
        assert_eq!(v, [(1, 28, "prvy".into(), false), (28, 58, "druhy".into(), true)]);
        assert_eq!(daj(30 * S, 3, " ")[1].1, 30, "prázdna strana titulok ukončí");
        t.posun();
        assert!(t.najblizsie(0).is_empty());
        // len správy a program, bez titulkov
        s.konfiguracia = b"slk\x09\x00".to_vec();
        assert_eq!(popis(&s), None);
        assert!(StopaTitulkov::nova(0, &s).is_none());
    }
}
