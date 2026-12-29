//! **Príprava obrazov pre hardvérový dekodér** (grafická karta PC, neskôr iný dekodér s vlastnou entropiou).
//!
//! Z jednotiek NAL urobí obrazy: parametrické sady, poradie, referencie v pamäti obrazov a rezy tak, ako prišli.
//! Kartu, ovládač ani operačný systém nepozná; prevod na jej štruktúry robí volajúci. Správa obrazov je tá istá
//! ([`SpravaObrazov`]) ako v softvérovom dekodéri, takže poradie výstupu aj referencie sú rovnaké.
//!
//! Snímka z dvoch polí príde ako dva obrazy s rovnakým `id` – dekódujú sa do toho istého miesta.

use crate::nal::{HlavickaNal, typ};
use crate::obrazy::{Odkaz, SpravaObrazov, StavReferencie, Udalost};
use crate::parametre::{Matice, Pps, Sps};
use crate::rez::{HlavickaRezu, Sady, TypRezu};
use crate::rozsah;
use orchidea_hevc::rbsp;
use orchidea_jadro::{Chyba, Vysledok};
use std::collections::HashSet;
use std::sync::Arc;

/// Najviac makroblokov v snímke (MaxFS úrovne 6.2, tab. A-1); väčší obraz je poškodený tok.
const NAJVIAC_MB: u32 = 139_264;

/// Rez obrazu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RezHw {
    pub hlavicka: HlavickaRezu,
    /// celá jednotka NAL s hlavičkou a ochrannými bajtmi, bez štartovacieho kódu
    pub nal: Vec<u8>,
    /// zoznamy referencií L0 a L1 po úpravách; karta si ich skladá sama, potrebné sú pre staršie rozhrania a kontrolu
    pub zoznamy: [Vec<Option<Odkaz>>; 2],
}

/// Obraz (snímka alebo pole) pripravený na dekódovanie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObrazHw {
    /// miesto v pamäti obrazov; druhé pole má to isté ako prvé
    pub id: u32,
    /// označenie paketu, z ktorého je prvý rez snímky
    pub id_paketu: u64,
    pub sps: Arc<Sps>,
    pub pps: Arc<Pps>,
    pub frame_num: u32,
    /// TopFieldOrderCnt, BottomFieldOrderCnt; pri poli platí len jeho hodnota
    pub poc: [i32; 2],
    /// `None` = snímka, inak pole (0 horné, 1 dolné)
    pub pole: Option<usize>,
    pub druhe_pole: bool,
    /// obraz bude referenciou (nal_ref_idc ≠ 0)
    pub referencny: bool,
    pub referencie: Vec<StavReferencie>,
    pub rezy: Vec<RezHw>,
}

impl ObrazHw {
    /// Všetky rezy sú bez medzisnímkovej predikcie.
    pub fn len_vnutro(&self) -> bool {
        self.rezy.iter().all(|r| !r.hlavicka.typ.medzi())
    }

    /// Matice kvantovania, ktoré pre obraz platia; `None` = ploché.
    pub fn matice(&self) -> Option<&Matice> {
        self.pps.matice.as_ref().or(self.sps.matice.as_ref())
    }

    /// Snímka z makroblokov, ktoré sa smú prepínať medzi snímkou a poľami (MBAFF).
    pub fn mbaff(&self) -> bool {
        self.sps.mbaff && self.pole.is_none()
    }
}

/// Čo má dekodér urobiť, v tomto poradí.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UdalostHw {
    Dekoduj(Box<ObrazHw>),
    /// chýbajúca snímka: vyhradiť miesto bez obsahu, nezobrazuje sa
    Vytvor(u32),
    /// snímka je na rade v poradí zobrazenia
    Vystup(u32),
    /// miesto sa smie použiť znova (keď sa už snímka ani nezobrazuje)
    Uvolni(u32),
}

/// Je `r` prvý rez nového obrazu oproti predošlému rezu `p`? (7.4.1.2.4)
pub fn novy_obraz(p: &HlavickaRezu, r: &HlavickaRezu, sps: &Sps) -> bool {
    use crate::parametre::TypPoc;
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

/// Príprava toku. Začína (aj po [`PripravaHw::reset`]) na najbližšom vstupnom bode: IDR alebo obraz z rezov I.
#[derive(Debug, Clone, Default)]
pub struct PripravaHw {
    sady: Sady,
    sprava: SpravaObrazov,
    aktualny: Option<ObrazHw>,
    /// tok už prešiel vstupným bodom
    zacal: bool,
    /// po vstupe obrazom I (nie IDR): POC vstupného obrazu; staršie obrazy odkazujú pred vstup a nezobrazujú sa
    vstup_poc: Option<i32>,
    /// snímky, ktoré sa nemajú zobraziť
    skryte: HashSet<u32>,
}

impl PripravaHw {
    pub fn nova() -> Self {
        Self { sady: Sady::nove(), sprava: SpravaObrazov::nova(), ..Self::default() }
    }

    /// Posun v súbore: pamäť obrazov sa zahodí bez výstupu, parametrické sady ostanú.
    pub fn reset(&mut self) {
        *self = Self { sady: std::mem::take(&mut self.sady), ..Self::nova() };
    }

    /// Jedna jednotka NAL bez štartovacieho kódu. Chybný rez sa vynechá (chyba sa vráti) a príprava pokračuje.
    pub fn nal(&mut self, nal: &[u8], id_paketu: u64, u: &mut Vec<UdalostHw>) -> Vysledok<()> {
        let h = HlavickaNal::citaj(nal)?;
        rozsah::nal_v_rozsahu(h.typ)?;
        match h.typ {
            typ::AUD | typ::SEI | typ::EOS | typ::EOB => self.ukonci(u),
            typ::SPS => {
                self.ukonci(u);
                let r = rbsp(&nal[1..]);
                rozsah::over_sps(&Sps::citaj(&r)?)?;
                self.sady.pridaj(&h, &r)?;
            }
            typ::PPS => {
                self.ukonci(u);
                self.sady.pridaj(&h, &rbsp(&nal[1..]))?;
            }
            _ if h.je_rez() => self.rez(h, nal, id_paketu, u)?,
            _ => {}
        }
        Ok(())
    }

    /// Koniec paketu z kontajnera: paket nesie celé obrazy, preto netreba čakať na začiatok ďalšieho.
    pub fn koniec_paketu(&mut self, u: &mut Vec<UdalostHw>) {
        self.ukonci(u);
    }

    /// Koniec toku: posledný obraz a všetko, čo ešte čaká na zobrazenie.
    pub fn koniec(&mut self, u: &mut Vec<UdalostHw>) {
        self.ukonci(u);
        let z = self.sprava.vyprazdni();
        self.preved(z, u);
    }

    /// Koľko miest na snímky treba: pamäť obrazov podľa úrovne a práve dekódovaná snímka.
    pub fn miest(sps: &Sps) -> usize {
        sps.velkost_dpb() as usize + 1
    }

    fn preved(&mut self, z: Vec<Udalost>, u: &mut Vec<UdalostHw>) {
        for x in z {
            match x {
                Udalost::Vytvor { id, .. } => u.push(UdalostHw::Vytvor(id)),
                Udalost::Vystup(id) if self.skryte.contains(&id) => {}
                Udalost::Vystup(id) => u.push(UdalostHw::Vystup(id)),
                Udalost::Uvolni(id) => {
                    self.skryte.remove(&id);
                    u.push(UdalostHw::Uvolni(id));
                }
            }
        }
    }

    fn ukonci(&mut self, u: &mut Vec<UdalostHw>) {
        if let Some(o) = self.aktualny.take() {
            let sps = o.sps.clone();
            u.push(UdalostHw::Dekoduj(Box::new(o)));
            let z = self.sprava.ukonci_obraz(&sps);
            self.preved(z, u);
        }
    }

    fn rez(&mut self, h: HlavickaNal, nal: &[u8], id_paketu: u64, u: &mut Vec<UdalostHw>) -> Vysledok<()> {
        let hl = HlavickaRezu::citaj(&rbsp(&nal[1..]), h, &self.sady)?;
        if hl.redundantny > 0 {
            return Ok(());
        }
        let novy = match &self.aktualny {
            Some(a) => a.rezy.last().is_none_or(|p| novy_obraz(&p.hlavicka, &hl, &a.sps)),
            None => true,
        };
        if novy {
            self.ukonci(u);
            if !self.zacni(&hl, id_paketu, u)? {
                return Ok(());
            }
        }
        if let Some(a) = &mut self.aktualny {
            let zoznamy = if hl.typ.medzi() { self.sprava.zoznamy(&hl, &a.sps)? } else { Default::default() };
            a.rezy.push(RezHw { hlavicka: hl, nal: nal.to_vec(), zoznamy });
        }
        Ok(())
    }

    /// Začne nový obraz; `false` = obraz sa vynechá.
    fn zacni(&mut self, hl: &HlavickaRezu, id_paketu: u64, u: &mut Vec<UdalostHw>) -> Vysledok<bool> {
        let (sps, pps) = {
            let (s, p) = self.sady.pre_rez(hl.pps_id)?;
            (Arc::new(s.clone()), Arc::new(p.clone()))
        };
        if pps.skupiny_rezov.as_ref().is_some_and(|s| s.pocet > 1) {
            return Err(Chyba::MimoRozsahu("H.264: skupiny rezov (FMO)".into()));
        }
        if sps.sirka_mb.saturating_mul(sps.vyska_mb()) > NAJVIAC_MB {
            return Err(Chyba::PoskodeneData("H.264: obraz väčší ako dovoľuje úroveň 6.2".into()));
        }
        let idr = hl.nal.je_idr();
        let vstup = !self.zacal;
        if vstup && !(idr || (hl.prvy_mb == 0 && matches!(hl.typ, TypRezu::I | TypRezu::Si))) {
            return Ok(false);
        }
        // nereferenčný obraz pred vstupným by sa nezobrazil a nikto ho nepotrebuje
        if let Some(v) = self.vstup_poc
            && hl.nal.ref_idc == 0
            && !self.sprava.bude_druhe_pole(hl)
            && self.sprava.clone().zacni_obraz(hl, &sps)?.poc_snimky() < v
        {
            return Ok(false);
        }
        let z = self.sprava.zacni_obraz(hl, &sps)?;
        self.zacal = true;
        let poc = match z.pole {
            Some(p) => z.poc[p],
            None => z.poc_snimky(),
        };
        if idr {
            self.vstup_poc = None;
        } else if vstup {
            self.vstup_poc = Some(poc);
        } else if !z.druhe_pole && self.vstup_poc.is_some_and(|v| poc < v) {
            self.skryte.insert(z.id);
        }
        self.preved(z.udalosti, u);
        self.aktualny = Some(ObrazHw {
            id: z.id,
            id_paketu,
            referencie: if hl.nal.je_idr() { Vec::new() } else { self.sprava.referencie(&sps) },
            sps,
            pps,
            frame_num: hl.frame_num,
            poc: z.poc,
            pole: z.pole,
            druhe_pole: z.druhe_pole,
            referencny: hl.nal.ref_idc != 0,
            rezy: Vec::new(),
        });
        Ok(true)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::skusky::HIGH;

    fn priprav(p: &mut PripravaHw, tok: &[&[u8]], po_paketoch: bool) -> Vec<UdalostHw> {
        let mut u = Vec::new();
        for (i, n) in tok.iter().enumerate() {
            p.nal(n, i as u64, &mut u).unwrap();
            if po_paketoch {
                p.koniec_paketu(&mut u);
            }
        }
        u
    }

    fn obrazy(u: &[UdalostHw]) -> Vec<&ObrazHw> {
        u.iter().filter_map(|x| if let UdalostHw::Dekoduj(o) = x { Some(&**o) } else { None }).collect()
    }

    fn vystup(u: &[UdalostHw]) -> Vec<u32> {
        u.iter().filter_map(|x| if let UdalostHw::Vystup(i) = x { Some(*i) } else { None }).collect()
    }

    #[test]
    fn obrazy_referencie_a_poradie() {
        let mut p = PripravaHw::nova();
        let mut u = priprav(&mut p, &HIGH, false);
        p.koniec(&mut u);
        let o = obrazy(&u);
        assert_eq!(o.len(), 8);
        assert!(o[0].len_vnutro() && o[0].referencie.is_empty() && o[0].referencny);
        assert_eq!(o[0].rezy[0].nal, HIGH[2], "rez ide na kartu tak, ako prišiel");
        assert_eq!(o[0].id_paketu, 2);
        assert!(!o[1].len_vnutro());
        // tretí obraz odkazuje na prvé dva: krátkodobé, od najnovšieho frame_num
        let r = &o[2].referencie;
        assert_eq!(r.iter().map(|r| r.id).collect::<Vec<_>>(), [o[1].id, o[0].id]);
        assert!(r.iter().all(|r| !r.dlhodoba && r.polia == [true, true] && !r.neexistuje));
        assert_eq!((r[0].cislo, r[0].poc), (o[1].frame_num, o[1].poc));
        // zobrazuje sa v poradí POC a každé miesto sa uvoľní práve raz
        let poc: Vec<i32> =
            vystup(&u).iter().map(|i| o.iter().find(|o| o.id == *i).map_or(-1, |o| o.poc[0])).collect();
        assert_eq!(poc.len(), 8);
        assert!(poc.is_sorted(), "{poc:?}");
        let mut volne: Vec<u32> =
            u.iter().filter_map(|x| if let UdalostHw::Uvolni(i) = x { Some(*i) } else { None }).collect();
        volne.sort_unstable();
        assert_eq!(volne, (0..8).collect::<Vec<_>>());
        assert!(PripravaHw::miest(&o[0].sps) >= 5);
    }

    #[test]
    fn cely_paket_netreba_cakat() {
        let (mut a, mut b) = (PripravaHw::nova(), PripravaHw::nova());
        let mut u = priprav(&mut a, &HIGH, false);
        a.koniec(&mut u);
        let mut v = priprav(&mut b, &HIGH, true);
        assert_eq!(obrazy(&v).len(), 8, "každý obraz vyšiel hneď so svojím paketom");
        b.koniec(&mut v);
        assert_eq!(u, v);
    }

    #[test]
    fn po_posune_od_vstupneho_bodu() {
        let mut p = PripravaHw::nova();
        priprav(&mut p, &HIGH, true);
        p.reset();
        // sady ostali, rezy P a B pred vstupným bodom sa vynechajú
        assert!(priprav(&mut p, &HIGH[3..], true).is_empty());
        let u = priprav(&mut p, &HIGH[2..4], true);
        assert_eq!(obrazy(&u).len(), 2);
        assert_eq!(obrazy(&u)[0].id, 0);
    }

    #[test]
    fn poskodene_jednotky_nezastavia_pripravu() {
        let mut p = PripravaHw::nova();
        let mut u = Vec::new();
        assert!(p.nal(&[], 0, &mut u).is_err());
        assert!(p.nal(&HIGH[2][..10], 0, &mut u).is_err(), "rez bez parametrických sád");
        for n in &HIGH[..3] {
            p.nal(n, 1, &mut u).unwrap();
        }
        assert!(p.nal(&[0x41], 2, &mut u).is_err());
        p.koniec(&mut u);
        assert_eq!(obrazy(&u).len(), 1);
    }
}
