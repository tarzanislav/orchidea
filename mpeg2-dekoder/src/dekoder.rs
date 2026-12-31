// SPDX-License-Identifier: Apache-2.0
//! Z toku na obrazy: hlavičky, dvojice polí, predlohy a poradie zobrazenia.

use crate::bity::Bity;
use crate::hlavicky::{Cast, Druh, HlavickaObrazu, Sekvencia};
use crate::obraz::{Obraz, Snimka};
use crate::rez::Kontext;
use std::sync::Arc;

/// Obraz, ktorý sa práve skladá.
#[derive(Debug)]
struct Rozrobeny {
    snimka: Snimka,
    id: u64,
    b: bool,
    polia: Option<bool>,
    /// ktoré časti sú hotové: bit 0 horné pole, bit 1 dolné
    casti: u8,
}

/// Časť obrazu (snímka alebo pole), ktorej rezy práve chodia.
#[derive(Debug)]
struct Rozrobena {
    h: HlavickaObrazu,
    hotove: Vec<bool>,
}

#[derive(Debug, Default)]
pub struct Dekoder {
    /// hlavička sekvencie, ktorá ešte neplatí, lebo môže pribudnúť jej rozšírenie
    nova: Option<Sekvencia>,
    sekvencia: Option<Sekvencia>,
    hlavicka: Option<HlavickaObrazu>,
    cast: Option<Rozrobena>,
    obraz: Option<Rozrobeny>,
    /// predošlá predloha a posledná predloha
    predlohy: [Option<Arc<Snimka>>; 2],
    /// posledný obraz I alebo P; ukáže sa až po obrazoch B, ktoré prídu za ním
    caka: Option<Obraz>,
    /// obrazy B za prvým I sa dajú dekódovať aj bez predošlých
    uzavreta: bool,
    pamat: Vec<Arc<Snimka>>,
    skryte: Vec<u64>,
    bez_b: bool,
    chyb: u64,
}

/// Úseky medzi začiatočnými kódmi: (kód, obsah).
pub fn useky(d: &[u8]) -> impl Iterator<Item = (u8, &[u8])> {
    let kod = |od: usize| -> Option<usize> {
        let mut i = od + 2;
        // jednotka môže byť len na každom treťom mieste, ostatné netreba pozerať
        while let Some(&x) = d.get(i) {
            i += match x {
                0 => 1,
                1 if d[i - 1] == 0 && d[i - 2] == 0 => return Some(i),
                _ => 3,
            };
        }
        None
    };
    let mut teraz = kod(0);
    std::iter::from_fn(move || {
        let i = teraz?;
        let k = *d.get(i + 1)?;
        teraz = kod(i + 2);
        Some((k, &d[i + 2..teraz.map_or(d.len(), |n| n - 2)]))
    })
}

impl Dekoder {
    pub fn novy() -> Self {
        Self::default()
    }

    /// Ďalšie obrazy v poradí toku. Vráti hotové v poradí zobrazenia; `id` sa vráti s obrazom, ktorý sa v pakete
    /// začal. Chyba = druh obrazu, ktorý dekodér nerobí.
    pub fn paket(&mut self, d: &[u8], id: u64) -> Result<Vec<Obraz>, String> {
        let mut von = Vec::new();
        for (kod, obsah) in useky(d) {
            match kod {
                0x00 => {
                    self.dokonci_cast(&mut von);
                    self.prijmi_sekvenciu(&mut von);
                    self.hlavicka = Some(HlavickaObrazu::citaj(obsah)?);
                }
                0x01..=0xaf => self.rez(kod, obsah, id, &mut von),
                0xb3 => {
                    self.dokonci_cast(&mut von);
                    self.nova = Sekvencia::citaj(obsah);
                }
                0xb5 => self.rozsirenie(obsah)?,
                0xb7 => {
                    self.dokonci_cast(&mut von);
                    von.extend(self.caka.take());
                }
                0xb8 => self.uzavreta = obsah.get(3).is_some_and(|b| b >> 6 & 1 == 1),
                _ => {}
            }
        }
        // ďalší paket môže prísť až o chvíľu; čo je celé, sa môže ukázať hneď
        if self.cast.as_ref().is_some_and(|c| c.hotove.iter().all(|h| *h)) {
            self.dokonci_cast(&mut von);
        }
        Ok(von)
    }

    /// Koniec toku: vydá aj posledné obrazy.
    pub fn koniec(&mut self) -> Vec<Obraz> {
        let mut von = Vec::new();
        self.dokonci_cast(&mut von);
        self.dokonci_obraz(&mut von);
        von.extend(self.caka.take());
        von
    }

    /// Posun v súbore: ďalší paket nenadväzuje. Hlavička sekvencie ostáva.
    pub fn reset(&mut self) {
        let sekvencia = self.nova.take().or(self.sekvencia.take());
        let (pamat, bez_b, chyb) = (std::mem::take(&mut self.pamat), self.bez_b, self.chyb);
        *self = Self { sekvencia, pamat, bez_b, chyb, ..Self::default() };
    }

    /// Obrazy B (nie sú predlohou) sa nedekódujú a nevydajú.
    pub fn preskakuj_b(&mut self, ano: bool) {
        self.bez_b = ano;
    }

    /// Pakety, ktoré vlastný obraz nemajú (druhé pole, preskočený obraz), od posledného zavolania.
    pub fn skryte(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.skryte)
    }

    /// Koľko rezov bolo poškodených alebo chýbalo.
    pub fn chyb(&self) -> u64 {
        self.chyb
    }

    fn rozsirenie(&mut self, d: &[u8]) -> Result<(), String> {
        let b = &mut Bity::nove(d);
        match (b.citaj(4), &mut self.nova, &mut self.hlavicka) {
            (1, Some(s), _) => s.rozsirenie(b),
            (2, Some(s), _) => {
                s.zobrazenie(b);
                Ok(())
            }
            (3, _, _) => {
                if let Some(s) = &mut self.sekvencia {
                    s.nove_matice(b);
                }
                Ok(())
            }
            (8, _, Some(h)) => h.rozsirenie(b),
            _ => Ok(()),
        }
    }

    fn prijmi_sekvenciu(&mut self, von: &mut Vec<Obraz>) {
        let Some(n) = self.nova.take() else { return };
        if self.sekvencia.as_ref().is_some_and(|s| (s.mb(), s.sirka, s.vyska) != (n.mb(), n.sirka, n.vyska)) {
            // iný rozmer: staré predlohy sa už nedajú použiť
            self.dokonci_obraz(von);
            von.extend(self.caka.take());
            self.predlohy = [None, None];
            self.pamat.clear();
        }
        self.sekvencia = Some(n);
    }

    fn nova_snimka(&mut self, mb: (usize, usize)) -> Snimka {
        let volna = self.pamat.iter().position(|s| Arc::strong_count(s) == 1);
        let volna = volna.and_then(|i| Arc::try_unwrap(self.pamat.swap_remove(i)).ok());
        volna.filter(|s| s.mb() == mb).unwrap_or_else(|| Snimka::nova(mb))
    }

    /// Prvý rez časti obrazu.
    fn zacni_cast(&mut self, h: HlavickaObrazu, id: u64, von: &mut Vec<Obraz>) {
        let Some(s) = &self.sekvencia else { return self.skryte.push(id) };
        let (mb, cele) = (s.mb(), s.cele);
        let b = h.druh == Druh::B;
        let bity = match h.cast {
            Cast::Snimka => 3,
            Cast::Pole(p) => 1 << p,
        };
        let druhe = h.pole() && self.obraz.as_ref().is_some_and(|o| o.casti == 3 - bity && o.b == b);
        if !druhe {
            self.dokonci_obraz(von);
            let chyba_predloha = match h.druh {
                Druh::I => false,
                Druh::P => self.predlohy[1].is_none(),
                Druh::B => self.predlohy[1].is_none() || self.predlohy[0].is_none() && !self.uzavreta,
            };
            if chyba_predloha || b && self.bez_b {
                return self.skryte.push(id);
            }
            let polia = match h.cast {
                Cast::Pole(p) => Some(p == 0),
                Cast::Snimka => (!cele && !h.jeden_okamih).then_some(h.horne_skor),
            };
            let snimka = self.nova_snimka(mb);
            self.obraz = Some(Rozrobeny { snimka, id, b, polia, casti: 0 });
        } else if self.obraz.as_ref().is_some_and(|o| o.id != id) {
            self.skryte.push(id);
        }
        let riadkov = if h.pole() { mb.1 / 2 } else { mb.1 };
        self.cast = Some(Rozrobena { h, hotove: vec![false; mb.0 * riadkov] });
    }

    fn rez(&mut self, kod: u8, d: &[u8], id: u64, von: &mut Vec<Obraz>) {
        if let Some(h) = self.hlavicka.take() {
            self.zacni_cast(h, id, von);
        }
        let (Some(c), Some(o)) = (&mut self.cast, &mut self.obraz) else { return };
        let Some(s) = &self.sekvencia else { return };
        let k = kontext(s, &c.h, &self.predlohy, o.casti != 0, c.hotove.len());
        self.chyb += u64::from(k.rez(kod, d, &mut o.snimka, &mut c.hotove).is_err());
    }

    fn dokonci_cast(&mut self, von: &mut Vec<Obraz>) {
        // hlavička bez jediného rezu
        self.hlavicka = None;
        let (Some(c), Some(o), Some(s)) = (self.cast.take(), &mut self.obraz, &self.sekvencia) else {
            return;
        };
        let k = kontext(s, &c.h, &self.predlohy, o.casti != 0, c.hotove.len());
        for a in (0..c.hotove.len()).filter(|a| !c.hotove[*a]) {
            k.nahrad(&mut o.snimka, (a % k.mb.0, a / k.mb.0));
        }
        self.chyb += u64::from(c.hotove.contains(&false));
        o.casti |= match c.h.cast {
            Cast::Snimka => 3,
            Cast::Pole(p) => 1 << p,
        };
        if o.casti == 3 {
            self.dokonci_obraz(von);
        }
    }

    fn dokonci_obraz(&mut self, von: &mut Vec<Obraz>) {
        let (Some(mut o), Some(s)) = (self.obraz.take(), &self.sekvencia) else { return };
        if o.casti == 0 {
            return;
        }
        if o.casti != 3 {
            // chýba jedno pole: jeho riadky sa skopírujú z druhého
            let ma = usize::from(o.casti == 2);
            for r in &mut o.snimka.0 {
                for dvojica in r.v.chunks_exact_mut(2 * r.sirka) {
                    let (horne, dolne) = dvojica.split_at_mut(r.sirka);
                    if ma == 0 { dolne.copy_from_slice(horne) } else { horne.copy_from_slice(dolne) }
                }
            }
        }
        let snimka = Arc::new(o.snimka);
        self.pamat.push(snimka.clone());
        let z = Obraz {
            snimka: snimka.clone(),
            sirka: s.sirka,
            vyska: s.vyska,
            popis: s.popis(),
            id: o.id,
            polia: o.polia,
        };
        if o.b {
            von.push(z);
            return;
        }
        self.predlohy.rotate_left(1);
        self.predlohy[1] = Some(snimka);
        von.extend(self.caka.replace(z));
        if s.bez_oneskorenia {
            von.extend(self.caka.take());
        }
    }
}

/// Predlohy podľa druhu obrazu: P má len poslednú, B predošlú aj poslednú.
fn kontext<'a>(
    s: &'a Sekvencia,
    h: &'a HlavickaObrazu,
    predlohy: &'a [Option<Arc<Snimka>>; 2],
    druhe_pole: bool,
    makroblokov: usize,
) -> Kontext<'a> {
    let [stara, nova] = predlohy.each_ref().map(Option::as_deref);
    let sirka = s.mb().0;
    let predlohy = if h.druh == Druh::B { [stara.or(nova), nova] } else { [nova, None] };
    Kontext { s, h, predlohy, druhe_pole, mb: (sirka, makroblokov / sirka) }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn zaciatocne_kody() {
        let d = [9, 0, 0, 0, 1, 0xb3, 5, 0, 1, 0, 0, 1, 0x00, 7, 0, 0, 1];
        let v: Vec<_> = useky(&d).collect();
        assert_eq!(v, [(0xb3, &[5, 0, 1][..]), (0x00, &[7][..])]);
        assert_eq!(useky(&[0, 0, 1, 1]).collect::<Vec<_>>(), [(1, &[][..])]);
        assert_eq!(useky(&[0, 0]).count() + useky(&[]).count(), 0);
    }
}
