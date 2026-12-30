// SPDX-License-Identifier: Apache-2.0
//! Súbor po strihu bez prekódovania: na začiatku a na spoji má snímky, ktoré sa len dekódujú. Tok HEVC sa rozoberá
//! rovnako ako pre grafickú kartu, len sa nekreslí.

use super::*;
use crate::miesta::Miesta;
use orchidea_hevc::nal::jednotky_annex_b;
use orchidea_hevc::v4l2::{PripravaV4l2, UdalostV4l2};
use orchidea_media::zdroj::PametovyZdroj;
use std::rc::Weak;
use std::sync::Arc;

/// 16 s umelého filmu so skupinami po 4 s, z neho úseky 3,92–7,36 s a 11,52–14,00 s (`lyra_stiahnutie::strih`).
const SUBOR: &[u8] = include_bytes!("../../../skusky/strih/hevc.mkv");

fn subor() -> Box<dyn Kontajner> {
    orchidea_media::otvor(Arc::new(PametovyZdroj::novy(SUBOR.to_vec())), Default::default()).unwrap()
}

/// Časy snímok, ktoré majú byť vidno: dva úseky po 40 ms.
pub(super) fn viditelne() -> Vec<i64> {
    (0..86).map(|n| 98 + n * 40).chain((0..62).map(|n| 3_627 + n * 40)).collect()
}

pub(super) struct Tok {
    priprava: PripravaV4l2,
    miesta: Miesta,
    /// snímky vonku: miesto sa uvoľní, keď ich slučka zahodí
    vonku: Vec<(Weak<()>, u8)>,
    fronta: VecDeque<(i64, PaketVidea)>,
    casy: HashMap<u64, i64>,
    /// kedy je čo hotové
    hotove: VecDeque<(i64, u64, Rc<()>)>,
    skryte: Vec<u64>,
    trvanie: i64,
    volny_o: i64,
    teraz: Rc<Cell<i64>>,
    ponahla: Rc<Cell<bool>>,
    koniec: bool,
}

impl Tok {
    fn novy(ponahla: Rc<Cell<bool>>, teraz: Rc<Cell<i64>>, trvanie: i64) -> Self {
        Self {
            priprava: PripravaV4l2::nova(),
            miesta: Miesta::default(),
            vonku: Vec::new(),
            fronta: VecDeque::new(),
            casy: HashMap::new(),
            hotove: VecDeque::new(),
            skryte: Vec::new(),
            trvanie,
            volny_o: 0,
            teraz,
            ponahla,
            koniec: false,
        }
    }

    fn vybav(&mut self, udalosti: Vec<UdalostV4l2>, kedy: i64) {
        for u in udalosti {
            match u {
                UdalostV4l2::Dekoduj(o) => {
                    if self.miesta.volnych() == 0 && self.casy.len() == 1 {
                        let n = usize::from(o.parametre.sps.sps_max_dec_pic_buffering_minus1);
                        self.miesta = Miesta::nove(n + 2 + 5);
                    }
                    if !o.vystup {
                        self.skryte.push(o.id);
                    }
                    assert!(self.miesta.vyhrad(o.id as u32).is_some(), "obraz nemá kam ísť");
                }
                UdalostV4l2::Vystup(id) => {
                    let (m, s) = (self.miesta.na_zobrazenie(id as u32).unwrap(), Rc::new(()));
                    self.vonku.push((Rc::downgrade(&s), m));
                    self.hotove.push_back((kedy, id, s));
                }
                UdalostV4l2::Vytvor { id, .. } => {
                    let _ = self.miesta.vyhrad_nahradu(id as u32 | 1 << 31);
                }
                UdalostV4l2::Uvolni(id) => self.miesta.uvolni(id as u32 | u32::from(id >> 63 != 0) << 31),
            }
        }
    }

    fn pracuj(&mut self) {
        let t = self.teraz.get();
        let miesta = &mut self.miesta;
        self.vonku.retain(|(s, m)| s.strong_count() > 0 || (miesta.pust(*m), false).1);
        while self.volny_o <= t && (self.casy.is_empty() || self.miesta.volnych() > 0) {
            let Some((prisiel, p)) = self.fronta.pop_front() else { break };
            self.volny_o = self.volny_o.max(prisiel) + self.trvanie;
            self.casy.insert(p.id, p.pts_ns.unwrap() / MS);
            let mut u = Vec::new();
            for n in jednotky_annex_b(&p.data) {
                u.extend(self.priprava.nal_s_id(n, p.id).unwrap());
            }
            u.extend(self.priprava.koniec_paketu());
            self.vybav(u, self.volny_o);
        }
        if self.koniec && self.fronta.is_empty() {
            let u = self.priprava.koniec();
            self.vybav(u, self.volny_o);
        }
    }
}

impl Dekoder for Tok {
    type Snimka = (i64, Rc<()>);
    fn volno(&self) -> bool {
        self.fronta.len() < 6
    }
    fn posli(&mut self, p: PaketVidea, _: bool) {
        self.fronta.push_back((self.teraz.get(), p));
    }
    fn vezmi(&mut self) -> Option<(u64, Self::Snimka)> {
        self.pracuj();
        let (_, id, s) = self.hotove.pop_front_if(|h| h.0 <= self.teraz.get())?;
        Some((id, (self.casy[&id], s)))
    }
    fn skryte(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.skryte)
    }
    fn koniec(&mut self) {
        self.koniec = true;
    }
    fn dokoncil(&self) -> bool {
        self.koniec && self.fronta.is_empty() && self.hotove.is_empty()
    }
    fn posun(&mut self) {
        self.fronta.clear();
        self.hotove.clear();
        self.koniec = false;
        let sady = std::mem::take(&mut self.priprava.sady);
        self.priprava = PripravaV4l2::nova();
        self.priprava.sady = sady;
        self.miesta.uvolni_dekoder();
    }
    fn ponahla(&mut self, ano: bool) {
        self.ponahla.set(ano);
    }
    fn praca(&self) -> (u64, u64) {
        (0, 0)
    }
    fn zlyhal(&self) -> Option<String> {
        None
    }
}

pub(super) fn pokus(trvanie: i64) -> Pokus<Tok> {
    Pokus::s_vyrobou(Box::new(subor), vec![true; 3], None, move |ponahla, teraz, _| {
        Tok::novy(ponahla, teraz, trvanie)
    })
}

/// Skryté snímky nevidno, nerátajú sa ako vynechané a hodiny ani zvuk nezastavia. Pomalší dekodér ich na spoji
/// nestihne za čas, ktorý im strih dal (tu 88 ms); obraz vtedy chvíľu stojí a zvuk potom dobehne.
#[test]
fn skryte_snimky_nevidno_a_nechybaju() {
    for trvanie in [0, MS, 3 * MS] {
        let mut x = pokus(trvanie);
        x.bez(8 * S);
        let s = x.s.stav(x.teraz.get());
        assert_eq!(s.faza, Faza::Skoncene);
        let p = s.pocty;
        assert_eq!((p.vynechanych, p.skokov_hodin, p.podteceni), (0, 0, 0), "{trvanie}: {:?}", s.vynechania);
        let videne = x.snimky();
        assert_eq!(videne.iter().map(|v| v.1).collect::<Vec<_>>(), viditelne());
        // sekundu po spoji obraz zase sedí
        let mieste: Vec<i64> = videne.iter().map(|v| v.0 / MS - v.1).collect();
        assert!((mieste[120] - mieste[40]).abs() <= 17, "{trvanie}: {mieste:?}");
        let stal = (videne[86].0 - videne[85].0) / MS;
        println!("dekódovanie {} ms: na spoji stojí {stal} ms", trvanie / MS);
    }
}
