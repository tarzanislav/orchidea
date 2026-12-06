//! Vrchná vrstva dekodéra: jednotky NAL → obrazy v poradí zobrazenia. Rozpoznanie prvého rezu obrazu (7.4.1.2.4),
//! správa obrazov z balíka `orchidea-h264` (POC, referencie, výstup C.4.5) a dekódovanie rezov.
//!
//! Dve rozhrania: **prísne** ([`Dekoder::spracuj`], [`Dekoder::dokonci_tok`], [`Dekoder::obraz`]) vracia chyby –
//! pre skúšky bitovej zhody; **prehrávacie** ([`Dekoder::nal`], [`Dekoder::nal_s_id`], [`Dekoder::koniec`],
//! [`Dekoder::reset`], [`Dekoder::preskakuj_nereferencne`]) má rovnaké mená a správanie ako dekodér HEVC
//! (`orchidea_hevc_dekoder::Dekoder`) – chyby sa len počítajú a obrazy sa vydávajú ďalej.

use crate::makroblok::{DekoderRezu, InfoMb, Referencia, Snimka};
use crate::odblokovanie::{self, ParametreRezu};
use crate::transformacia::Kvantovanie;
use orchidea_h264::nal::typ;
use orchidea_h264::parametre::TypPoc;
use orchidea_h264::{HlavickaNal, HlavickaRezu, Sady, SpravaObrazov, Sps, TypRezu, Udalost};
use orchidea_hevc::PopisObrazu;
use orchidea_hevc::rbsp;
use orchidea_jadro::{Chyba, Vysledok};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

/// Obraz na výstupe (8 bitov, 4:2:0). Rozhranie zhodné s `orchidea_hevc_dekoder::Vystup`.
#[derive(Debug, Clone)]
pub struct Obraz {
    pub poc: i32,
    /// neorezaná snímka (zdieľaná s pamäťou obrazov – kópia je lacná)
    pub snimka: Arc<Snimka>,
    /// orezanie v jednotkách vzoriek jasu: vľavo, vpravo, hore, dole
    pub orezanie: [u32; 4],
    popis: PopisObrazu,
    id_paketu: Option<u64>,
}

impl Obraz {
    pub fn poc(&self) -> i32 {
        self.poc
    }

    /// Okno orezania v jase: vľavo, vpravo, hore, dole.
    pub fn okno(&self) -> [usize; 4] {
        self.orezanie.map(|v| v as usize)
    }

    /// Rozmery dekódovaného (neorezaného) obrazu.
    pub fn sirka(&self) -> usize {
        self.snimka.sirka
    }

    pub fn vyska(&self) -> usize {
        self.snimka.vyska
    }

    /// Rozmery orezaného obrazu.
    pub fn sirka_okna(&self) -> usize {
        self.snimka.sirka - (self.orezanie[0] + self.orezanie[1]) as usize
    }

    pub fn vyska_okna(&self) -> usize {
        self.snimka.vyska - (self.orezanie[2] + self.orezanie[3]) as usize
    }

    /// Bitová hĺbka jasu a farby (zatiaľ len 8).
    pub fn bitova_hlbka(&self) -> (u32, u32) {
        (8, 8)
    }

    pub fn bajtov_na_vzorku(&self) -> usize {
        1
    }

    /// Popis obrazu pre zobrazenie z VUI (farby, plný rozsah, pomer strán pixela).
    pub fn popis(&self) -> PopisObrazu {
        self.popis
    }

    /// Značka paketu z [`Dekoder::nal_s_id`] (jednotka NAL s prvým rezom obrazu), inak `None`.
    pub fn id_paketu(&self) -> Option<u64> {
        self.id_paketu
    }

    /// Orezaný obraz ako surové YUV 4:2:0 (Y, potom Cb, Cr).
    pub fn zapis_yuv(&self, ciel: &mut Vec<u8>) {
        self.zapis(ciel, self.okno());
    }

    /// Celý (neorezaný) obraz v tom istom tvare ako [`Obraz::zapis_yuv`].
    pub fn zapis_yuv_cely(&self, ciel: &mut Vec<u8>) {
        self.zapis(ciel, [0; 4]);
    }

    fn zapis(&self, ciel: &mut Vec<u8>, [l, p, h, d]: [usize; 4]) {
        let s = &*self.snimka;
        let (w, v) = (s.sirka - l - p, s.vyska - h - d);
        for y in 0..v {
            ciel.extend_from_slice(&s.y[(h + y) * s.sirka + l..][..w]);
        }
        for rovina in [&s.cb, &s.cr] {
            for y in 0..v / 2 {
                ciel.extend_from_slice(&rovina[(h / 2 + y) * (s.sirka / 2) + l / 2..][..w / 2]);
            }
        }
    }

    /// Orezaný obraz ako **NV12** (rovina Y, potom Cb a Cr striedavo) priamo do pamäte cieľa s krokmi `krok_y`
    /// a `krok_uv`. Chyba (nič sa nezapíše): krok je menší ako šírka alebo pamäť je krátka.
    pub fn zapis_nv12(
        &self,
        y: &mut [u8],
        krok_y: usize,
        uv: &mut [u8],
        krok_uv: usize,
    ) -> Result<(), String> {
        let s = &*self.snimka;
        let [l, _, h, _] = self.okno();
        let (w, v) = (self.sirka_okna(), self.vyska_okna());
        let (wc, vc) = (w.div_ceil(2), v.div_ceil(2));
        let treba = |krok: usize, riadkov: usize, sirka: usize| {
            if riadkov == 0 { 0 } else { (riadkov - 1) * krok + sirka }
        };
        if krok_y < w
            || krok_uv < 2 * wc
            || y.len() < treba(krok_y, v, w)
            || uv.len() < treba(krok_uv, vc, 2 * wc)
        {
            return Err(format!("NV12: malá pamäť alebo krok pre {w} × {v} (krok Y {krok_y}, UV {krok_uv})"));
        }
        for j in 0..v {
            y[j * krok_y..][..w].copy_from_slice(&s.y[(h + j) * s.sirka + l..][..w]);
        }
        let (lc, hc, sc) = (l / 2, h / 2, s.sirka / 2);
        for j in 0..vc {
            let ciel = &mut uv[j * krok_uv..][..2 * wc];
            let (b, r) = (&s.cb[(hc + j) * sc + lc..][..wc], &s.cr[(hc + j) * sc + lc..][..wc]);
            for (i, d) in ciel.chunks_exact_mut(2).enumerate() {
                d[0] = b[i];
                d[1] = r[i];
            }
        }
        Ok(())
    }
}

/// Obraz v pamäti obrazov: POC, vzorky, orezanie, popis, značka a pohybové údaje (pre priamu predikciu).
struct Ulozeny {
    poc: i32,
    snimka: Arc<Snimka>,
    orezanie: [u32; 4],
    popis: PopisObrazu,
    id_paketu: Option<u64>,
    pohyb: Vec<InfoMb>,
    /// nereferenčný obraz preskočený pri prehrávaní – nevydáva sa
    preskoceny: bool,
}

impl Ulozeny {
    fn obraz(&self) -> Option<Obraz> {
        (!self.preskoceny).then(|| Obraz {
            poc: self.poc,
            snimka: self.snimka.clone(),
            orezanie: self.orezanie,
            popis: self.popis,
            id_paketu: self.id_paketu,
        })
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
    /// prehrávanie: obrazy pred prvým IDR alebo obrazom so samými rezmi I sa preskočia
    cakat_na_vstup: bool,
    /// POC vstupného obrazu I bez IDR: obrazy s menším POC (vedúce, odkazujú na chýbajúce obrazy) sa nevydajú
    vstup_poc: Option<i32>,
    preskakovat_nereferencne: bool,
    id_paketu: Option<u64>,
    chyb: u64,
    chyb_mb: u64,
    posledna_chyba: Option<String>,
}

impl std::fmt::Debug for Dekoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Dekoder")
            .field("obrazov", &self.obrazy.len())
            .field("vystup", &self.vystup.len())
            .field("chyb", &self.chyb)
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

/// Popis obrazu z VUI SPS H.264.
fn popis(sps: &Sps) -> PopisObrazu {
    sps.vui
        .as_ref()
        .map_or_else(PopisObrazu::default, |v| PopisObrazu::nove(v.farby, v.plny_rozsah, v.pomer_stran))
}

impl Dekoder {
    pub fn novy() -> Dekoder {
        Dekoder { sady: Some(Sady::nove()), sprava: Some(SpravaObrazov::nova()), ..Dekoder::default() }
    }

    /// Dekodér na prehrávanie: obrazy pred prvým IDR (alebo obrazom so samými rezmi I) sa preskočia – vstup do
    /// vysielania v strede toku.
    pub fn na_prehravanie() -> Dekoder {
        Dekoder { cakat_na_vstup: true, ..Dekoder::novy() }
    }

    fn sady(&mut self) -> &mut Sady {
        self.sady.get_or_insert_with(Sady::nove)
    }

    fn sprava(&mut self) -> &mut SpravaObrazov {
        self.sprava.get_or_insert_with(SpravaObrazov::nova)
    }

    // ---------- prehrávacie rozhranie (ako dekodér HEVC) ----------

    /// Spracuje jednotku NAL (bez štartovacieho kódu) a vráti obrazy pripravené na výstup (v poradí zobrazenia).
    /// Chyba poškodeného toku sa len započíta ([`Dekoder::chyb`]) – rozpracovaný obraz sa vydá s tým, čo sa
    /// podarilo dekódovať.
    pub fn nal(&mut self, nal: &[u8]) -> Vec<Obraz> {
        if let Err(e) = self.spracuj(nal) {
            self.chyb += 1;
            self.posledna_chyba = Some(e.to_string());
        }
        self.vystup.drain(..).collect()
    }

    /// Ako [`Dekoder::nal`], ale obraz, ktorého prvý rez je v tejto jednotke NAL, dostane značku `id`
    /// ([`Obraz::id_paketu`]).
    pub fn nal_s_id(&mut self, nal: &[u8], id: u64) -> Vec<Obraz> {
        self.id_paketu = Some(id);
        let v = self.nal(nal);
        self.id_paketu = None;
        v
    }

    /// Koniec toku: dokončí a vydá všetky obrazy.
    pub fn koniec(&mut self) -> Vec<Obraz> {
        if let Err(e) = self.dokonci_tok() {
            self.chyb += 1;
            self.posledna_chyba = Some(e.to_string());
        }
        self.vystup.drain(..).collect()
    }

    /// Posun v toku: zahodí pamäť obrazov a rozpracovaný obraz bez výstupu; sady parametrov ostávajú. Ďalšie obrazy
    /// sa preskočia až po vstupný bod (IDR alebo obraz so samými rezmi I).
    pub fn reset(&mut self) {
        self.rozpracovany = None;
        self.obrazy.clear();
        self.vystup.clear();
        self.sprava = Some(SpravaObrazov::nova());
        self.cakat_na_vstup = true;
        self.vstup_poc = None;
    }

    /// Prehrávač nestíha: nereferenčné obrazy (nal_ref_idc = 0) sa nedekódujú ani nevydajú. Kedykoľvek.
    pub fn preskakuj_nereferencne(&mut self, ano: bool) {
        self.preskakovat_nereferencne = ano;
    }

    /// Počet chýb poškodeného toku od začiatku.
    pub fn chyb(&self) -> u64 {
        self.chyb
    }

    pub fn posledna_chyba(&self) -> Option<&str> {
        self.posledna_chyba.as_deref()
    }

    // ---------- prísne rozhranie ----------

    /// Jedna jednotka NAL (bez úvodného kódu); obrazy na výstup vyberá [`Dekoder::obraz`].
    pub fn spracuj(&mut self, nal: &[u8]) -> Vysledok<()> {
        let h = HlavickaNal::citaj(nal)?;
        let r = rbsp(&nal[1..]);
        match h.typ {
            typ::SPS | typ::PPS => {
                self.dokonci();
                self.sady().pridaj(&h, &r)
            }
            // oddeľovač, SEI a koniec sekvencie či toku začínajú novú prístupovú jednotku (7.4.1.2.3)
            typ::AUD | typ::SEI | typ::EOS | typ::EOB => {
                self.dokonci();
                Ok(())
            }
            _ if h.je_rez() => self.rez(h, &r),
            _ => Ok(()),
        }
    }

    /// Koniec toku: dokončí obraz a vydá všetky čakajúce.
    pub fn dokonci_tok(&mut self) -> Vysledok<()> {
        self.dokonci();
        let u = self.sprava().vyprazdni();
        for u in u {
            match u {
                Udalost::Vystup(id) => {
                    if let Some(o) = self.obrazy.get(&id).and_then(Ulozeny::obraz) {
                        self.vystup.push_back(o);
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
            self.dokonci();
        }
        if self.rozpracovany.is_none() {
            let vstup = self.cakat_na_vstup;
            if vstup {
                // vstupný bod: IDR alebo obraz, ktorého prvý rez (od začiatku obrazu) je I – otvorená skupina obrazov
                if !(hl.nal.je_idr() || (hl.prvy_mb == 0 && matches!(hl.typ, TypRezu::I | TypRezu::Si))) {
                    return Ok(());
                }
                self.cakat_na_vstup = false;
            }
            if self.preskakovat_nereferencne && hl.nal.ref_idc == 0 {
                return Ok(());
            }
            // MaxFS úrovne 6.2 (tab. A-1): väčší obraz je poškodený tok – ochrana pamäte
            if sps.sirka_mb * sps.vyska_mb() > 139_264 {
                return Err(Chyba::PoskodeneData("H.264: obraz väčší ako dovoľuje úroveň 6.2".into()));
            }
            let z = self.sprava().zacni_obraz(&hl, &sps)?;
            self.udalosti(&z.udalosti, &sps);
            if hl.nal.je_idr() {
                self.vstup_poc = None;
            } else if vstup {
                self.vstup_poc = Some(z.poc_snimky());
            }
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
                snimka: Arc::new(Snimka::nova(0, 0)),
                orezanie: sps.orezanie,
                popis: popis(&sps),
                id_paketu: self.id_paketu,
                pohyb: Vec::new(),
                preskoceny: self.vstup_poc.is_some_and(|p| z.poc_snimky() < p),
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
            cabac_mn: crate::cabac_init::tabulka(),
            prir_qp: 0,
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

    /// Ukončí rozpracovaný obraz (odblokovanie, značkovanie, výstup).
    fn dokonci(&mut self) {
        let Some(mut a) = self.rozpracovany.take() else { return };
        odblokovanie::odblokuj(&mut a.snimka, &a.mapa, &a.rezy, a.sps.sirka_mb as usize);
        self.ukry_chyby(&mut a);
        if let Some(o) = self.obrazy.get_mut(&a.id) {
            o.snimka = Arc::new(a.snimka);
            o.pohyb = a.mapa;
        }
        let u = self.sprava().ukonci_obraz(&a.sps);
        self.udalosti(&u, &a.sps);
    }

    /// Ukrývanie chýb (mimo normy): makrobloky, ktoré sa pre poškodený alebo chýbajúci rez nedekódovali, sa
    /// skopírujú z obrazu s najbližším menším POC (inak ostanú sivé). Platný tok sa tým nemení.
    fn ukry_chyby(&mut self, a: &mut Rozpracovany) {
        if a.mapa.iter().all(|m| m.rez != u32::MAX) {
            return;
        }
        self.chyb_mb += a.mapa.iter().filter(|m| m.rez == u32::MAX).count() as u64;
        let zdroj = self
            .obrazy
            .iter()
            .filter(|(id, u)| {
                **id != a.id
                    && !u.preskoceny
                    && u.snimka.sirka == a.snimka.sirka
                    && u.snimka.vyska == a.snimka.vyska
            })
            .min_by_key(|(_, u)| if u.poc < a.poc { (0, a.poc - u.poc) } else { (1, u.poc - a.poc) })
            .map(|(_, u)| u.snimka.clone());
        let Some(z) = zdroj else { return };
        let (s, w) = (&mut a.snimka, a.sps.sirka_mb as usize);
        let (sw, swc) = (s.sirka, s.sirka / 2);
        for (i, m) in a.mapa.iter().enumerate() {
            if m.rez != u32::MAX {
                continue;
            }
            let (x, y) = ((i % w) * 16, (i / w) * 16);
            for r in 0..16 {
                let o = (y + r) * sw + x;
                s.y[o..o + 16].copy_from_slice(&z.y[o..o + 16]);
            }
            for r in 0..8 {
                let o = (y / 2 + r) * swc + x / 2;
                s.cb[o..o + 8].copy_from_slice(&z.cb[o..o + 8]);
                s.cr[o..o + 8].copy_from_slice(&z.cr[o..o + 8]);
            }
        }
    }

    /// Počet makroblokov nahradených ukrývaním chýb.
    pub fn ukrytych_mb(&self) -> u64 {
        self.chyb_mb
    }

    fn udalosti(&mut self, u: &[Udalost], sps: &Sps) {
        for u in u {
            match *u {
                Udalost::Vytvor { id, poc } => {
                    // náhradná snímka (8.2.5.2): sivá, pohyb nulový „vnútrosnímkový“, nevydáva sa
                    let s = Snimka::nova(sps.sirka() as usize, sps.vyska() as usize);
                    let pohyb = vec![InfoMb::default(); (sps.sirka_mb * sps.vyska_mb()) as usize];
                    let u = Ulozeny {
                        poc,
                        snimka: Arc::new(s),
                        orezanie: sps.orezanie,
                        popis: popis(sps),
                        id_paketu: None,
                        pohyb,
                        preskoceny: true,
                    };
                    self.obrazy.insert(id, u);
                }
                Udalost::Vystup(id) => {
                    if let Some(o) = self.obrazy.get(&id).and_then(Ulozeny::obraz) {
                        self.vystup.push_back(o);
                    }
                }
                Udalost::Uvolni(id) => {
                    self.obrazy.remove(&id);
                }
            }
        }
    }
}
