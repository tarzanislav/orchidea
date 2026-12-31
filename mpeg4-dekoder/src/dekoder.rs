// SPDX-License-Identifier: Apache-2.0
//! Z toku na obrazy: hlavičky, časy, predlohy a poradie zobrazenia.

use crate::gmc::Gmc;
use crate::hlavicky::{self, Druh, Farby, HlavickaObrazu, Tok};
use crate::makrobloky::{Casy, Kontext, Pohyb};
use orchidea_mpeg2_dekoder::Obraz;
use orchidea_mpeg2_dekoder::obraz::Snimka;
use orchidea_mpeg2_dekoder::spolocne::{Bity, useky};
use std::sync::Arc;

#[derive(Debug, Default)]
pub struct Dekoder {
    /// verzia, rozsah hodnôt a farby zo spoločnej hlavičky
    objekt: Option<(u32, bool, Option<Farby>)>,
    tok: Option<Tok>,
    /// predošlá predloha a posledná predloha
    predlohy: [Option<Arc<Snimka>>; 2],
    /// pohyb makroblokov poslednej predlohy
    pohyb: Vec<Pohyb>,
    /// posledný obraz I, P alebo S; ukáže sa až po obrazoch B, ktoré prídu za ním
    caka: Option<Obraz>,
    /// obrazy B za prvým I sa dajú dekódovať aj bez predošlých
    uzavreta: bool,
    /// tok obrazy B má, aj keď hlavička tvrdí opak
    ma_b: bool,
    casy: CasyToku,
    pamat: Vec<Arc<Snimka>>,
    skryte: Vec<u64>,
    bez_b: bool,
    chyb: u64,
}

/// Časy obrazov v dieloch sekundy.
#[derive(Debug, Default)]
struct CasyToku {
    /// celé sekundy, od ktorých rátajú obrazy B a od ktorých ostatné
    sekundy: [i64; 2],
    predlohy: [i64; 2],
    /// vzdialenosť snímok, podľa ktorej sa čas prevedie na polia
    snimka: i64,
}

impl CasyToku {
    /// Čas ďalšej predlohy.
    fn predloha(&mut self, h: &HlavickaObrazu, dielov: u32) {
        self.sekundy = [self.sekundy[1], self.sekundy[1] + i64::from(h.sekund)];
        self.predlohy = [self.predlohy[1], self.sekundy[1] * i64::from(dielov) + i64::from(h.diel)];
    }

    /// Miesto obrazu B medzi predlohami; `None` = mimo nich.
    fn obraz_b(&mut self, h: &HlavickaObrazu, dielov: u32) -> Option<Casy> {
        let t = (self.sekundy[0] + i64::from(h.sekund)) * i64::from(dielov) + i64::from(h.diel);
        let [od, po] = self.predlohy;
        if !(od < t && t < po) {
            return None;
        }
        if self.snimka == 0 {
            self.snimka = t - od;
        }
        let snimok = |t: i64| (t + self.snimka / 2) / self.snimka;
        let poli = |t: i64| i32::try_from(2 * (snimok(t) - snimok(od))).ok();
        let (sem_poli, spolu_poli) = (poli(t)?, poli(po)?);
        let polia = if spolu_poli > sem_poli && sem_poli > 1 { (sem_poli, spolu_poli) } else { (2, 4) };
        Some(Casy {
            sem: i32::try_from(t - od).ok()?,
            spolu: i32::try_from(po - od).ok()?,
            sem_poli: polia.0,
            spolu_poli: polia.1,
        })
    }
}

impl Dekoder {
    pub fn novy() -> Self {
        Self::default()
    }

    /// Ďalšie obrazy v poradí toku. Vráti hotové v poradí zobrazenia; `id` sa vráti s obrazom, ktorý v pakete bol.
    /// Hlavičku z kontajnera možno poslať ako paket bez obrazu. Chyba = druh obrazu, ktorý dekodér nerobí.
    pub fn paket(&mut self, d: &[u8], id: u64) -> Result<Vec<Obraz>, String> {
        let mut von = Vec::new();
        for (kod, obsah) in useky(d) {
            match kod {
                0x20..=0x2F => {
                    let t = Tok::citaj(obsah, self.objekt.unwrap_or((1, false, None)))?;
                    self.prijmi_tok(t, &mut von);
                }
                0xB3 => {
                    let (sekundy, uzavreta) = hlavicky::skupina(obsah);
                    self.casy.sekundy[1] = sekundy.into();
                    self.uzavreta = uzavreta;
                }
                0xB5 => self.objekt = Some(hlavicky::objekt(obsah)),
                0xB6 => self.obraz(obsah, id, &mut von),
                _ => {}
            }
        }
        Ok(von)
    }

    /// Koniec toku: vydá aj posledný obraz.
    pub fn koniec(&mut self) -> Vec<Obraz> {
        self.caka.take().into_iter().collect()
    }

    /// Posun v súbore: ďalší paket nenadväzuje. Hlavička toku ostáva.
    pub fn reset(&mut self) {
        let stary = std::mem::take(self);
        *self = Self {
            objekt: stary.objekt,
            tok: stary.tok,
            ma_b: stary.ma_b,
            pamat: stary.pamat,
            bez_b: stary.bez_b,
            chyb: stary.chyb,
            ..Self::default()
        };
    }

    /// Obrazy B (nie sú predlohou) sa nedekódujú a nevydajú.
    pub fn preskakuj_b(&mut self, ano: bool) {
        self.bez_b = ano;
    }

    /// Pakety, ktoré vlastný obraz nemajú (prázdny alebo preskočený obraz), od posledného zavolania.
    pub fn skryte(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.skryte)
    }

    /// Koľko obrazov alebo ich častí bolo poškodených.
    pub fn chyb(&self) -> u64 {
        self.chyb
    }

    fn prijmi_tok(&mut self, t: Tok, von: &mut Vec<Obraz>) {
        if self.tok.as_ref() == Some(&t) {
            return;
        }
        if self.tok.as_ref().is_some_and(|s| (s.sirka, s.vyska) != (t.sirka, t.vyska)) {
            // iný rozmer: staré predlohy sa už nedajú použiť
            von.extend(self.caka.take());
            self.predlohy = [None, None];
            self.pamat.clear();
        }
        self.casy.snimka = 0;
        self.tok = Some(t);
    }

    fn nova_snimka(&mut self, mb: (usize, usize)) -> Snimka {
        let volna = self.pamat.iter().position(|s| Arc::strong_count(s) == 1);
        let volna = volna.and_then(|i| Arc::try_unwrap(self.pamat.swap_remove(i)).ok());
        volna.filter(|s| s.mb() == mb).unwrap_or_else(|| Snimka::nova(mb))
    }

    fn obraz(&mut self, d: &[u8], id: u64, von: &mut Vec<Obraz>) {
        let Some(t) = self.tok.take() else { return self.skryte.push(id) };
        if self.obraz_toku(&t, d, id, von).is_none() {
            self.skryte.push(id);
        }
        self.tok = Some(t);
    }

    /// `None` = obraz sa nedá alebo nemá ukázať.
    fn obraz_toku(&mut self, t: &Tok, d: &[u8], id: u64, von: &mut Vec<Obraz>) -> Option<()> {
        let mut b = Bity::nove(d);
        let Some(h) = HlavickaObrazu::citaj(&mut b, t) else {
            self.chyb += 1;
            return None;
        };
        let je_b = h.druh == Druh::B;
        let mut casy = None;
        if je_b {
            self.ma_b = true;
            casy = self.casy.obraz_b(&h, t.dielov);
        } else {
            self.casy.predloha(&h, t.dielov);
        }
        let chyba_predloha = match h.druh {
            Druh::I => false,
            Druh::P | Druh::S => self.predlohy[1].is_none(),
            Druh::B => self.predlohy[1].is_none() || self.predlohy[0].is_none() && !self.uzavreta,
        };
        if h.prazdny || chyba_predloha || je_b && (self.bez_b || casy.is_none()) {
            return None;
        }
        let mb = t.mb();
        let mut snimka = self.nova_snimka(mb);
        let mut hotove = vec![false; mb.0 * mb.1];
        let mut pohyb = vec![Pohyb::default(); hotove.len()];
        let [stara, nova] = self.predlohy.each_ref().map(Option::as_deref);
        let k = Kontext {
            t,
            h: &h,
            predlohy: if je_b { [stara.or(nova), nova] } else { [nova, None] },
            pohyb_predlohy: if je_b { &self.pohyb } else { &[] },
            casy: casy.unwrap_or_default(),
            gmc: (h.druh == Druh::S).then(|| Gmc::novy(t, &h)),
        };
        self.chyb += k.obraz(b, d, &mut snimka, &mut hotove, &mut pohyb);
        for a in (0..hotove.len()).filter(|a| !hotove[*a]) {
            k.nahrad(&mut snimka, (a % mb.0, a / mb.0));
        }
        let snimka = Arc::new(snimka);
        self.pamat.push(snimka.clone());
        let z = Obraz {
            snimka: snimka.clone(),
            sirka: t.sirka,
            vyska: t.vyska,
            popis: t.popis(),
            id,
            polia: t.prekladany.then_some(h.horne_skor),
        };
        if je_b {
            von.push(z);
            return Some(());
        }
        self.predlohy.rotate_left(1);
        self.predlohy[1] = Some(snimka);
        self.pohyb = pohyb;
        von.extend(self.caka.replace(z));
        if t.bez_oneskorenia && !self.ma_b {
            von.extend(self.caka.take());
        }
        Some(())
    }
}
