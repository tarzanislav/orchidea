//! Vrchná vrstva dekodéra: jednotky NAL → obrazy v poradí zobrazenia. Rozpoznanie prvého rezu obrazu (7.4.1.2.4),
//! správa obrazov z balíka `orchidea-h264` (POC, referencie, výstup C.4.5) a dekódovanie rezov.

use crate::makroblok::{DekoderRezu, InfoMb, Referencia, Snimka};
use crate::odblokovanie::{self, ParametreRezu};
use crate::transformacia::Kvantovanie;
use orchidea_h264::nal::typ;
use orchidea_h264::parametre::TypPoc;
use orchidea_h264::{HlavickaNal, HlavickaRezu, Sady, SpravaObrazov, Sps, TypRezu, Udalost};
use orchidea_hevc::rbsp;
use orchidea_jadro::Vysledok;
use std::collections::{HashMap, VecDeque};

/// Obraz na výstupe (pred orezaním; orezanie v jednotkách vzoriek jasu vľavo, vpravo, hore, dole).
#[derive(Debug, Clone)]
pub struct Obraz {
    pub poc: i32,
    pub snimka: Snimka,
    pub orezanie: [u32; 4],
}

impl Obraz {
    pub fn sirka(&self) -> usize {
        self.snimka.sirka - (self.orezanie[0] + self.orezanie[1]) as usize
    }

    pub fn vyska(&self) -> usize {
        self.snimka.vyska - (self.orezanie[2] + self.orezanie[3]) as usize
    }

    /// Orezaný obraz ako surové YUV 4:2:0 (Y, potom Cb, Cr).
    pub fn zapis_yuv(&self, out: &mut Vec<u8>) {
        let s = &self.snimka;
        let [l, _, h, _] = self.orezanie.map(|v| v as usize);
        let (w, v) = (self.sirka(), self.vyska());
        for y in 0..v {
            out.extend_from_slice(&s.y[(h + y) * s.sirka + l..][..w]);
        }
        for rovina in [&s.cb, &s.cr] {
            for y in 0..v / 2 {
                out.extend_from_slice(&rovina[(h / 2 + y) * (s.sirka / 2) + l / 2..][..w / 2]);
            }
        }
    }
}

/// Obraz v pamäti obrazov: POC, vzorky, orezanie a pohybové údaje (pre priamu predikciu).
struct Ulozeny {
    poc: i32,
    snimka: Snimka,
    orezanie: [u32; 4],
    pohyb: Vec<InfoMb>,
}

impl Ulozeny {
    fn obraz(&self) -> Obraz {
        Obraz { poc: self.poc, snimka: self.snimka.clone(), orezanie: self.orezanie }
    }
}

struct Rozpracovany {
    poc: i32,
    id: u32,
    sps: Sps,
    posledny: HlavickaRezu,
    rezov: u32,
    /// parametre odblokovania po rezoch (index = InfoMb::rez)
    rezy: Vec<ParametreRezu>,
    mapa: Vec<InfoMb>,
    snimka: Snimka,
}

/// Dekodér H.264.
#[derive(Default)]
pub struct Dekoder {
    sady: Option<Sady>,
    sprava: Option<SpravaObrazov>,
    /// pamäť obrazov: id → snímka
    obrazy: HashMap<u32, Ulozeny>,
    rozpracovany: Option<Rozpracovany>,
    vystup: VecDeque<Obraz>,
}

impl std::fmt::Debug for Dekoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Dekoder")
            .field("obrazov", &self.obrazy.len())
            .field("vystup", &self.vystup.len())
            .finish()
    }
}

/// Je `r` prvý rez nového obrazu oproti predošlému rezu `p`? (7.4.1.2.4)
fn novy_obraz(p: &HlavickaRezu, r: &HlavickaRezu, sps: &Sps) -> bool {
    p.frame_num != r.frame_num
        || p.pps_id != r.pps_id
        || p.pole != r.pole
        || p.spodne_pole != r.spodne_pole
        || (p.nal.ref_idc == 0) != (r.nal.ref_idc == 0)
        || p.nal.je_idr() != r.nal.je_idr()
        || (r.nal.je_idr() && p.idr_id != r.idr_id)
        || match sps.poc {
            TypPoc::Lsb { .. } => p.poc_lsb != r.poc_lsb || p.delta_poc_spodne != r.delta_poc_spodne,
            TypPoc::Cyklus { .. } => p.delta_poc != r.delta_poc,
            _ => false,
        }
}

impl Dekoder {
    pub fn novy() -> Dekoder {
        Dekoder { sady: Some(Sady::nove()), sprava: Some(SpravaObrazov::nova()), ..Dekoder::default() }
    }

    fn sady(&mut self) -> &mut Sady {
        self.sady.get_or_insert_with(Sady::nove)
    }

    fn sprava(&mut self) -> &mut SpravaObrazov {
        self.sprava.get_or_insert_with(SpravaObrazov::nova)
    }

    /// Jedna jednotka NAL (bez úvodného kódu).
    pub fn nal(&mut self, nal: &[u8]) -> Vysledok<()> {
        let h = HlavickaNal::citaj(nal)?;
        let r = rbsp(&nal[1..]);
        match h.typ {
            typ::SPS | typ::PPS => {
                self.dokonci()?;
                self.sady().pridaj(&h, &r)
            }
            // oddeľovač, SEI a koniec sekvencie či toku začínajú novú prístupovú jednotku (7.4.1.2.3)
            typ::AUD | typ::SEI | typ::EOS | typ::EOB => self.dokonci(),
            _ if h.je_rez() => self.rez(h, &r),
            _ => Ok(()),
        }
    }

    fn rez(&mut self, h: HlavickaNal, r: &[u8]) -> Vysledok<()> {
        let hl = HlavickaRezu::citaj(r, h, self.sady())?;
        if hl.redundantny > 0 {
            return Ok(());
        }
        let (sps, pps) = {
            let (s, p) = self.sady().pre_rez(hl.pps_id)?;
            (s.clone(), p.clone())
        };
        if self.rozpracovany.as_ref().is_some_and(|a| novy_obraz(&a.posledny, &hl, &a.sps)) {
            self.dokonci()?;
        }
        if self.rozpracovany.is_none() {
            // MaxFS úrovne 6.2 (tab. A-1): väčší obraz je poškodený tok – ochrana pamäte
            if sps.sirka_mb * sps.vyska_mb() > 139_264 {
                return Err(orchidea_jadro::Chyba::PoskodeneData(
                    "H.264: obraz väčší ako dovoľuje úroveň 6.2".into(),
                ));
            }
            let z = self.sprava().zacni_obraz(&hl, &sps)?;
            self.udalosti(&z.udalosti, &sps);
            let (w, v) = (sps.sirka() as usize, sps.vyska() as usize);
            let pocet = (sps.sirka_mb * sps.vyska_mb()) as usize;
            self.rozpracovany = Some(Rozpracovany {
                poc: z.poc_snimky(),
                id: z.id,
                sps: sps.clone(),
                posledny: hl.clone(),
                rezov: 0,
                rezy: Vec::new(),
                mapa: vec![InfoMb::default(); pocet],
                snimka: Snimka::nova(w, v),
            });
            let prazdny = Ulozeny {
                poc: z.poc_snimky(),
                snimka: Snimka::nova(0, 0),
                orezanie: sps.orezanie,
                pohyb: Vec::new(),
            };
            self.obrazy.insert(z.id, prazdny);
        }
        let id_zoznamy = match hl.typ {
            TypRezu::I | TypRezu::Si => [Vec::new(), Vec::new()],
            _ => self.sprava().zoznamy(&hl, &sps)?,
        };
        let Dekoder { obrazy, rozpracovany, .. } = self;
        let a = rozpracovany.as_mut().expect("rozpracovaný obraz");
        let zoznamy = id_zoznamy.map(|l| {
            l.iter()
                .map(|o| {
                    o.and_then(|o| {
                        obrazy.get(&o.id).map(|u| Referencia {
                            id: o.id,
                            poc: o.poc,
                            dlhodoby: o.dlhodoby,
                            snimka: &u.snimka,
                            pohyb: &u.pohyb,
                        })
                    })
                })
                .collect()
        });
        let kvant = Kvantovanie::nove(pps.matice.as_ref().or(sps.matice.as_ref()));
        let mut d = DekoderRezu {
            sps: &sps,
            pps: &pps,
            rez: &hl,
            index_rezu: a.rezov,
            mapa: &mut a.mapa,
            snimka: &mut a.snimka,
            zoznamy,
            poc: a.poc,
            kvant: &kvant,
        };
        let v = d.dekoduj(r);
        a.rezy.push(ParametreRezu {
            idc: hl.odblokovanie,
            posun_a: hl.alfa_div2 * 2,
            posun_b: hl.beta_div2 * 2,
            posun_qp_farby: pps.posun_qp_farby,
        });
        a.rezov += 1;
        a.posledny = hl;
        v
    }

    /// Ukončí rozpracovaný obraz (značkovanie, výstup).
    fn dokonci(&mut self) -> Vysledok<()> {
        let Some(mut a) = self.rozpracovany.take() else { return Ok(()) };
        odblokovanie::odblokuj(&mut a.snimka, &a.mapa, &a.rezy, a.sps.sirka_mb as usize);
        if let Some(o) = self.obrazy.get_mut(&a.id) {
            o.snimka = a.snimka;
            o.pohyb = a.mapa;
        }
        let u = self.sprava().ukonci_obraz(&a.sps);
        self.udalosti(&u, &a.sps);
        Ok(())
    }

    fn udalosti(&mut self, u: &[Udalost], sps: &Sps) {
        for u in u {
            match *u {
                Udalost::Vytvor { id, poc } => {
                    // náhradná snímka (8.2.5.2): sivá, pohyb nulový „vnútrosnímkový“
                    let s = Snimka::nova(sps.sirka() as usize, sps.vyska() as usize);
                    let pohyb = vec![InfoMb::default(); (sps.sirka_mb * sps.vyska_mb()) as usize];
                    self.obrazy.insert(id, Ulozeny { poc, snimka: s, orezanie: sps.orezanie, pohyb });
                }
                Udalost::Vystup(id) => {
                    if let Some(u) = self.obrazy.get(&id) {
                        self.vystup.push_back(u.obraz());
                    }
                }
                Udalost::Uvolni(id) => {
                    self.obrazy.remove(&id);
                }
            }
        }
    }

    /// Koniec toku: dokončí obraz a vydá všetky čakajúce.
    pub fn koniec(&mut self) -> Vysledok<()> {
        self.dokonci()?;
        let u = self.sprava().vyprazdni();
        for u in u {
            match u {
                Udalost::Vystup(id) => {
                    if let Some(u) = self.obrazy.get(&id) {
                        self.vystup.push_back(u.obraz());
                    }
                }
                Udalost::Uvolni(id) => {
                    self.obrazy.remove(&id);
                }
                Udalost::Vytvor { .. } => {}
            }
        }
        Ok(())
    }

    /// Ďalší obraz v poradí zobrazenia.
    pub fn obraz(&mut self) -> Option<Obraz> {
        self.vystup.pop_front()
    }
}
