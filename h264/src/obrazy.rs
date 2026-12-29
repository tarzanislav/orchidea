//! Správa obrazov dekodéra H.264: poradie obrazov POC (8.2.1), medzery vo frame_num (8.2.5.2), značkovanie
//! referencií – posuvné okno a MMCO (8.2.5), počiatočné zoznamy referencií a ich úprava (8.2.4) a poradie výstupu
//! z pamäte obrazov (C.4.4, C.4.5). Obrazy sú len identifikátory – vzorky drží dekodér.
//!
//! Snímky (progresívne a MBAFF) aj obrazy polí (field_pic_flag = 1): dve polia jednej snímky zdieľajú id
//! (druhé pole sa dekóduje do tej istej snímky), referencie a zoznamy po poliach (8.2.4.2.2, 8.2.4.2.4, 8.2.4.2.5).

use crate::parametre::{Sps, TypPoc};
use crate::rez::{HlavickaRezu, Mmco, Oznacovanie, TypRezu, UpravaZoznamu};
use orchidea_jadro::{Chyba, Vysledok};

fn chyba(t: impl Into<String>) -> Chyba {
    Chyba::PoskodeneData(format!("H.264: {}", t.into()))
}

/// Udalosť pre dekodér (v poradí).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Udalost {
    /// chýbajúca snímka pre medzeru vo frame_num (8.2.5.2) – dekodér vytvorí náhradnú, nevydáva sa
    Vytvor { id: u32, poc: i32 },
    /// obraz na výstup (poradie zobrazenia)
    Vystup(u32),
    /// obraz už netreba (nie je referencia ani nečaká na výstup) – pamäť sa môže uvoľniť
    Uvolni(u32),
}

/// Stav referencie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Referencia {
    Nie,
    Kratka,
    /// LongTermFrameIdx
    Dlha(u32),
}

#[derive(Debug, Clone)]
struct Snimka {
    id: u32,
    frame_num: u32,
    /// TopFieldOrderCnt, BottomFieldOrderCnt
    poc: [i32; 2],
    /// stav referencie horného a dolného poľa
    referencia: [Referencia; 2],
    /// dekódované polia (snímka: obe)
    ma: [bool; 2],
    vystup: bool,
    /// prvé pole čaká na druhé – snímka sa ešte nevydá
    caka_pole: bool,
    /// náhrada za chýbajúce frame_num (8.2.5.2) – vzorky toku neobsahuje
    neexistuje: bool,
}

/// Referenčná snímka v pamäti obrazov tak, ako ju potrebuje hardvérový dekodér ([`crate::hw`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StavReferencie {
    pub id: u32,
    pub dlhodoba: bool,
    /// frame_num, pri dlhodobej LongTermFrameIdx
    pub cislo: u32,
    /// TopFieldOrderCnt, BottomFieldOrderCnt dekódovaných polí, aj keď už pole nie je referenciou (poradie B ho
    /// potrebuje); pole, ktoré ešte neprišlo, má hodnotu druhého
    pub poc: [i32; 2],
    /// ktoré polia (horné, dolné) sú referenciou
    pub polia: [bool; 2],
    pub neexistuje: bool,
}

impl Snimka {
    /// PicOrderCnt (8-1): snímka alebo pár polí Min(Top, Bottom), samotné pole jeho POC.
    fn poc(&self) -> i32 {
        match self.ma {
            [true, false] => self.poc[0],
            [false, true] => self.poc[1],
            _ => self.poc[0].min(self.poc[1]),
        }
    }

    /// Stav snímky ako celku pre dekódovanie snímok: obe polia dekódované a označené rovnako.
    fn ref_snimky(&self) -> Referencia {
        if self.ma == [true, true] && self.referencia[0] == self.referencia[1] {
            self.referencia[0]
        } else {
            Referencia::Nie
        }
    }

    /// Aspoň jedno pole je referencia.
    fn je_referencia(&self) -> bool {
        self.referencia.iter().any(|&r| r != Referencia::Nie)
    }

    fn ma_kratku(&self) -> bool {
        self.referencia.contains(&Referencia::Kratka)
    }

    /// LongTermFrameIdx, ak má aspoň jedno pole dlhodobé.
    fn dlhy_index(&self) -> Option<u32> {
        self.referencia.iter().find_map(|r| if let Referencia::Dlha(i) = *r { Some(i) } else { None })
    }

    fn nastav(&mut self, r: Referencia) {
        self.referencia = [r, r];
    }
}

/// Referenčná snímka v zozname (pre dekodér: id obrazu, POC, dlhodobá).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Odkaz {
    pub id: u32,
    /// PicOrderCnt snímky alebo poľa
    pub poc: i32,
    /// TopFieldOrderCnt, BottomFieldOrderCnt (makrobloky poľa v MBAFF)
    pub poc_poli: [i32; 2],
    pub dlhodoby: bool,
    /// pole snímky (0 horné, 1 dolné) pri dekódovaní obrazu poľa, inak None
    pub parita: Option<usize>,
}

/// Výsledok začiatku obrazu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZaciatokObrazu {
    pub id: u32,
    /// TopFieldOrderCnt, BottomFieldOrderCnt (pri poli obe rovnaké – POC poľa)
    pub poc: [i32; 2],
    /// obraz poľa: parita (0 horné, 1 dolné)
    pub pole: Option<usize>,
    /// druhé pole snímky, ktorá už je v pamäti obrazov (id prvého poľa)
    pub druhe_pole: bool,
    pub udalosti: Vec<Udalost>,
}

impl ZaciatokObrazu {
    /// PicOrderCnt aktuálneho obrazu (snímky alebo poľa).
    pub fn poc_snimky(&self) -> i32 {
        self.poc[0].min(self.poc[1])
    }
}

#[derive(Debug, Clone)]
struct Aktualny {
    id: u32,
    frame_num: u32,
    poc: [i32; 2],
    referencny: bool,
    oznacovanie: Option<Oznacovanie>,
    idr: bool,
    /// obraz poľa: parita
    pole: Option<usize>,
    /// druhé pole snímky v pamäti obrazov
    druhe: bool,
}

/// Správa obrazov dekodéra (DPB podľa prílohy C, výstup v poradí POC).
#[derive(Debug, Clone, Default)]
pub struct SpravaObrazov {
    dpb: Vec<Snimka>,
    aktualny: Option<Aktualny>,
    dalsie_id: u32,
    // POC typ 0
    prev_msb: i32,
    prev_lsb: i32,
    // POC typ 1 a 2
    prev_frame_num: u32,
    prev_offset: i64,
    /// PrevRefFrameNum (8.2.5.2)
    prev_ref_frame_num: u32,
    /// MaxLongTermFrameIdx + 1 (0 = žiadne dlhodobé)
    max_dlhy: u32,
    velkost: usize,
    preusporiadanie: Option<usize>,
    /// predošlý obraz mal mmco 5
    prev_mmco5: bool,
}

impl SpravaObrazov {
    pub fn nova() -> SpravaObrazov {
        SpravaObrazov::default()
    }

    fn nove_id(&mut self) -> u32 {
        let id = self.dalsie_id;
        self.dalsie_id = self.dalsie_id.wrapping_add(1);
        id
    }

    /// Referencie platné pre práve začatý obraz: krátkodobé od najnovšej, potom dlhodobé podľa LongTermFrameIdx. Pri
    /// druhom poli je medzi nimi aj snímka s prvým poľom, ak je referenčné. Snímka, ktorej jedno pole je krátkodobé
    /// a druhé dlhodobé (medzi MMCO dvoch polí), je uvedená dvakrát.
    pub fn referencie(&self, sps: &Sps) -> Vec<StavReferencie> {
        let aktualny = self.aktualny.as_ref().map_or(0, |a| a.frame_num);
        let stav = |s: &Snimka, dlhodoba: bool, cislo: u32, r: Referencia| StavReferencie {
            id: s.id,
            dlhodoba,
            cislo,
            poc: s.poc,
            polia: [s.referencia[0] == r, s.referencia[1] == r],
            neexistuje: s.neexistuje,
        };
        let mut kratke: Vec<StavReferencie> = self
            .dpb
            .iter()
            .filter(|s| s.ma_kratku())
            .map(|s| stav(s, false, s.frame_num, Referencia::Kratka))
            .collect();
        kratke.sort_by_key(|s| std::cmp::Reverse(Self::wrap(s.cislo, aktualny, sps.max_frame_num())));
        let mut dlhe: Vec<StavReferencie> = self
            .dpb
            .iter()
            .filter_map(|s| s.dlhy_index().map(|i| stav(s, true, i, Referencia::Dlha(i))))
            .collect();
        dlhe.sort_by_key(|s| s.cislo);
        kratke.append(&mut dlhe);
        kratke
    }

    /// Bude obraz s touto hlavičkou rezu druhým poľom čakajúcej snímky? Bez zmeny stavu, podmienka ako
    /// v [`SpravaObrazov::zacni_obraz`] (3.30, 3.31).
    pub fn bude_druhe_pole(&self, rez: &HlavickaRezu) -> bool {
        let Some(p) = rez.pole.then_some(usize::from(rez.spodne_pole)) else {
            return false;
        };
        let referencny = rez.nal.ref_idc != 0;
        self.aktualny.is_none()
            && !rez.nal.je_idr()
            && self.dpb.iter().any(|s| {
                s.caka_pole && !s.ma[p] && s.frame_num == rez.frame_num && s.je_referencia() == referencny
            })
    }

    /// POC aktuálneho obrazu (8.2.1).
    fn poc(&mut self, rez: &HlavickaRezu, sps: &Sps) -> [i32; 2] {
        let idr = rez.nal.je_idr();
        let ref_idc = rez.nal.ref_idc;
        let max_fn = i64::from(sps.max_frame_num());
        match &sps.poc {
            TypPoc::Lsb { log2_max_lsb } => {
                let max_lsb = 1i32 << log2_max_lsb;
                let (prev_msb, prev_lsb) = if idr { (0, 0) } else { (self.prev_msb, self.prev_lsb) };
                let lsb = rez.poc_lsb as i32;
                let msb = if lsb < prev_lsb && prev_lsb - lsb >= max_lsb / 2 {
                    prev_msb + max_lsb
                } else if lsb > prev_lsb && lsb - prev_lsb > max_lsb / 2 {
                    prev_msb - max_lsb
                } else {
                    prev_msb
                };
                let horne = msb + lsb;
                // pole (8-4, 8-5): horné aj dolné pole majú PicOrderCntMsb + pic_order_cnt_lsb
                let spodne = if rez.pole { horne } else { horne + rez.delta_poc_spodne };
                if ref_idc != 0 {
                    // prevPicOrderCntMsb/Lsb pre ďalší obraz (pri mmco 5 sa upraví v ukonci_obraz)
                    (self.prev_msb, self.prev_lsb) = (msb, lsb);
                }
                [horne, spodne]
            }
            TypPoc::Cyklus { vzdy_nula: _, posun_nereferencneho, posun_spodneho_pola, posuny } => {
                let offset = self.frame_num_offset(rez, max_fn);
                let n = posuny.len() as i64;
                let mut abs = if n != 0 { offset + i64::from(rez.frame_num) } else { 0 };
                if ref_idc == 0 && abs > 0 {
                    abs -= 1;
                }
                let mut ocakavany = 0i64;
                if abs > 0 {
                    let cyklus = (abs - 1) / n;
                    let v_cykle = ((abs - 1) % n) as usize;
                    let za_cyklus: i64 = posuny.iter().map(|&p| i64::from(p)).sum();
                    ocakavany =
                        cyklus * za_cyklus + posuny[..=v_cykle].iter().map(|&p| i64::from(p)).sum::<i64>();
                }
                if ref_idc == 0 {
                    ocakavany += i64::from(*posun_nereferencneho);
                }
                // pole (8-10): horné expected + delta[0], dolné expected + posun + delta[0]
                let horne = ocakavany + i64::from(rez.delta_poc[0]);
                let spodne = if !rez.pole {
                    horne + i64::from(*posun_spodneho_pola) + i64::from(rez.delta_poc[1])
                } else if rez.spodne_pole {
                    ocakavany + i64::from(*posun_spodneho_pola) + i64::from(rez.delta_poc[0])
                } else {
                    horne
                };
                if rez.pole && rez.spodne_pole {
                    return [spodne as i32, spodne as i32];
                }
                [horne as i32, spodne as i32]
            }
            TypPoc::Dekodovanie => {
                let offset = self.frame_num_offset(rez, max_fn);
                let t = if idr {
                    0
                } else if ref_idc == 0 {
                    2 * (offset + i64::from(rez.frame_num)) - 1
                } else {
                    2 * (offset + i64::from(rez.frame_num))
                };
                [t as i32, t as i32]
            }
        }
    }

    /// FrameNumOffset (8-6, 8-11) – uloží sa ako prevFrameNumOffset pre ďalší obraz.
    fn frame_num_offset(&mut self, rez: &HlavickaRezu, max_fn: i64) -> i64 {
        let offset = if rez.nal.je_idr() {
            0
        } else {
            let prev = if self.prev_mmco5 { 0 } else { self.prev_offset };
            if self.prev_frame_num > rez.frame_num { prev + max_fn } else { prev }
        };
        self.prev_offset = offset;
        offset
    }

    /// Začiatok obrazu – volá sa s hlavičkou prvého rezu: POC, medzery vo frame_num, uvoľnenie pamäte pred
    /// dekódovaním (C.4.4) pri IDR a mmco 5 predošlého obrazu.
    pub fn zacni_obraz(&mut self, rez: &HlavickaRezu, sps: &Sps) -> Vysledok<ZaciatokObrazu> {
        if self.aktualny.is_some() {
            return Err(chyba("nový obraz pred ukončením predošlého"));
        }
        self.velkost = sps.velkost_dpb() as usize;
        self.preusporiadanie = sps.vui.as_ref().and_then(|v| v.preusporiadanie).map(|(r, _)| r as usize);
        let mut udalosti = Vec::new();
        let idr = rez.nal.je_idr();
        // druhé pole páru (3.30, 3.31): predošlý obraz bolo prvé pole opačnej parity s tým istým frame_num, oba
        // referenčné alebo oba nereferenčné, druhé nie je IDR
        let pole = rez.pole.then_some(usize::from(rez.spodne_pole));
        let referencny = rez.nal.ref_idc != 0;
        let mut druhe = None;
        for s in self.dpb.iter_mut().filter(|s| s.caka_pole) {
            s.caka_pole = false;
            if let Some(p) = pole
                && !idr
                && !s.ma[p]
                && s.frame_num == rez.frame_num
                && s.je_referencia() == referencny
            {
                druhe = Some(s.id);
            }
        }
        if let Some(id) = druhe {
            // druhé pole: POC poľa, bez medzier a bez uvoľnenia pamäte
            let poc = self.poc(rez, sps);
            self.prev_frame_num = rez.frame_num;
            self.prev_mmco5 = false;
            if let Some(s) = self.dpb.iter_mut().find(|s| s.id == id) {
                s.caka_pole = true;
            }
            self.aktualny = Some(Aktualny {
                id,
                frame_num: rez.frame_num,
                poc,
                referencny,
                oznacovanie: rez.oznacovanie.clone(),
                idr,
                pole,
                druhe: true,
            });
            return Ok(ZaciatokObrazu { id, poc, pole, druhe_pole: true, udalosti });
        }
        // nespárované prvé pole sa už môže vydať
        self.uvolni_miesto(&mut udalosti);
        if idr {
            // C.4.4: no_output_of_prior_pics_flag → bez výstupu, inak všetko na výstup
            let bez_vystupu =
                matches!(rez.oznacovanie, Some(Oznacovanie::Idr { bez_vystupu_predoslych: true, .. }));
            self.vyprazdni_vsetko(!bez_vystupu, &mut udalosti);
            self.max_dlhy = 0;
            self.prev_ref_frame_num = 0;
        } else {
            self.medzery(rez, sps, &mut udalosti);
        }
        let poc = self.poc(rez, sps);
        let id = self.nove_id();
        self.prev_frame_num = rez.frame_num;
        self.prev_mmco5 = false;
        self.aktualny = Some(Aktualny {
            id,
            frame_num: rez.frame_num,
            poc,
            referencny,
            oznacovanie: rez.oznacovanie.clone(),
            idr,
            pole,
            druhe: false,
        });
        Ok(ZaciatokObrazu { id, poc, pole, druhe_pole: false, udalosti })
    }

    /// 8.2.5.2 – chýbajúce frame_num (aj bez gaps_in_frame_num_value_allowed_flag – ukrytie chyby).
    fn medzery(&mut self, rez: &HlavickaRezu, sps: &Sps, udalosti: &mut Vec<Udalost>) {
        let max = sps.max_frame_num();
        if rez.frame_num == self.prev_ref_frame_num || rez.frame_num == (self.prev_ref_frame_num + 1) % max {
            return;
        }
        if self.dpb.iter().all(|s| !s.je_referencia()) {
            return; // začiatok toku bez IDR – nie je od čoho počítať
        }
        let mut f = (self.prev_ref_frame_num + 1) % max;
        let mut pocet = 0;
        while f != rez.frame_num && pocet < 16 {
            let id = self.nove_id();
            let poc = 0; // POC chýbajúcich snímok sa nepoužíva (8.2.5.2)
            udalosti.push(Udalost::Vytvor { id, poc });
            self.posuvne_okno(sps.max_referencii, f, max, udalosti);
            self.uvolni_nepotrebne(udalosti);
            self.dpb.push(Snimka {
                id,
                frame_num: f,
                poc: [poc, poc],
                referencia: [Referencia::Kratka; 2],
                ma: [true, true],
                vystup: false,
                caka_pole: false,
                neexistuje: true,
            });
            self.uvolni_miesto(udalosti);
            self.prev_ref_frame_num = f;
            f = (f + 1) % max;
            pocet += 1;
        }
    }

    /// FrameNumWrap snímky voči aktuálnemu frame_num.
    fn wrap(frame_num: u32, aktualny: u32, max: u32) -> i64 {
        if frame_num > aktualny { i64::from(frame_num) - i64::from(max) } else { i64::from(frame_num) }
    }

    /// Zoznamy referencií rezu (8.2.4): počiatočné poradie a úprava; dĺžka = num_ref_idx_active, `None` = „žiadna
    /// referencia“ (chyba toku – dekodér použije náhradu). Pri obraze poľa sú položky polia (Odkaz::parita).
    pub fn zoznamy(&self, rez: &HlavickaRezu, sps: &Sps) -> Vysledok<[Vec<Option<Odkaz>>; 2]> {
        let a = self.aktualny.as_ref().ok_or_else(|| chyba("zoznamy bez začiatku obrazu"))?;
        let max = sps.max_frame_num();
        let zoznamy = match a.pole {
            None => self.zoznamy_snimok(a, rez, max),
            Some(p) => self.zoznamy_poli(a, rez, max, p),
        };
        let Some(zoznamy) = zoznamy else { return Ok([Vec::new(), Vec::new()]) };
        let mut vysledok = [Vec::new(), Vec::new()];
        for l in 0..2 {
            let n = rez.referencii[l] as usize;
            if n == 0 {
                continue;
            }
            let mut z: Vec<Option<Odkaz>> = zoznamy[l].iter().copied().map(Some).collect();
            z.resize(n.max(z.len()), None);
            z.truncate(n);
            self.uprav(&mut z, &rez.upravy[l], a, max)?;
            vysledok[l] = z;
        }
        Ok(vysledok)
    }

    fn odkaz_snimky(s: &Snimka) -> Odkaz {
        Odkaz {
            id: s.id,
            poc: s.poc(),
            poc_poli: s.poc,
            dlhodoby: matches!(s.ref_snimky(), Referencia::Dlha(_)),
            parita: None,
        }
    }

    fn odkaz_pola(s: &Snimka, p: usize) -> Odkaz {
        Odkaz {
            id: s.id,
            poc: s.poc[p],
            poc_poli: s.poc,
            dlhodoby: matches!(s.referencia[p], Referencia::Dlha(_)),
            parita: Some(p),
        }
    }

    /// Počiatočné zoznamy pre snímku (8.2.4.2.1, 8.2.4.2.3): len snímky s oboma poľami referenčnými.
    fn zoznamy_snimok(&self, a: &Aktualny, rez: &HlavickaRezu, max: u32) -> Option<[Vec<Odkaz>; 2]> {
        let kratke = || self.dpb.iter().filter(|s| s.ref_snimky() == Referencia::Kratka);
        let mut dlhe: Vec<&Snimka> =
            self.dpb.iter().filter(|s| matches!(s.ref_snimky(), Referencia::Dlha(_))).collect();
        dlhe.sort_by_key(|s| s.dlhy_index());
        let mut zoznamy = [Vec::new(), Vec::new()];
        match rez.typ {
            TypRezu::P | TypRezu::Sp => {
                let mut k: Vec<&Snimka> = kratke().collect();
                k.sort_by_key(|s| std::cmp::Reverse(Self::wrap(s.frame_num, a.frame_num, max)));
                zoznamy[0] = k.into_iter().chain(dlhe.iter().copied()).map(Self::odkaz_snimky).collect();
            }
            TypRezu::B => {
                let poc = a.poc[0].min(a.poc[1]);
                let mut pred: Vec<&Snimka> = kratke().filter(|s| s.poc() < poc).collect();
                pred.sort_by_key(|s| std::cmp::Reverse(s.poc()));
                let mut po: Vec<&Snimka> = kratke().filter(|s| s.poc() > poc).collect();
                po.sort_by_key(|s| s.poc());
                zoznamy[0] =
                    pred.iter().chain(po.iter()).chain(dlhe.iter()).map(|s| Self::odkaz_snimky(s)).collect();
                zoznamy[1] =
                    po.iter().chain(pred.iter()).chain(dlhe.iter()).map(|s| Self::odkaz_snimky(s)).collect();
                if zoznamy[1].len() > 1 && zoznamy[1] == zoznamy[0] {
                    zoznamy[1].swap(0, 1);
                }
            }
            _ => return None,
        }
        Some(zoznamy)
    }

    /// Počiatočné zoznamy pre pole (8.2.4.2.2, 8.2.4.2.4): zoznamy snímok s aspoň jedným referenčným poľom (aj prvé
    /// pole aktuálnej snímky), potom striedanie parity od parity aktuálneho poľa (8.2.4.2.5).
    fn zoznamy_poli(&self, a: &Aktualny, rez: &HlavickaRezu, max: u32, p: usize) -> Option<[Vec<Odkaz>; 2]> {
        let kratka = |s: &Snimka, q: usize| s.ma[q] && s.referencia[q] == Referencia::Kratka;
        let dlha = |s: &Snimka, q: usize| s.ma[q] && matches!(s.referencia[q], Referencia::Dlha(_));
        let kratke = || self.dpb.iter().filter(|s| s.ma_kratku());
        let mut dlhe: Vec<&Snimka> = self.dpb.iter().filter(|s| s.dlhy_index().is_some()).collect();
        dlhe.sort_by_key(|s| s.dlhy_index());
        // POC položky: len referenčné polia (pozn. 3 – prvé pole aktuálnej snímky jeho POC)
        let poc_polozky = |s: &Snimka| -> i32 {
            match (kratka(s, 0), kratka(s, 1)) {
                (true, false) => s.poc[0],
                (false, true) => s.poc[1],
                _ => s.poc(),
            }
        };
        let dlhe_polia = Self::striedaj(&dlhe, p, dlha);
        let mut zoznamy = [Vec::new(), Vec::new()];
        match rez.typ {
            TypRezu::P | TypRezu::Sp => {
                let mut k: Vec<&Snimka> = kratke().collect();
                k.sort_by_key(|s| std::cmp::Reverse(Self::wrap(s.frame_num, a.frame_num, max)));
                zoznamy[0] = Self::striedaj(&k, p, kratka).into_iter().chain(dlhe_polia).collect();
            }
            TypRezu::B => {
                let poc = a.poc[p];
                let mut pred: Vec<&Snimka> = kratke().filter(|s| poc_polozky(s) <= poc).collect();
                pred.sort_by_key(|s| std::cmp::Reverse(poc_polozky(s)));
                let mut po: Vec<&Snimka> = kratke().filter(|s| poc_polozky(s) > poc).collect();
                po.sort_by_key(|s| poc_polozky(s));
                let l0: Vec<&Snimka> = pred.iter().chain(po.iter()).copied().collect();
                let l1: Vec<&Snimka> = po.iter().chain(pred.iter()).copied().collect();
                zoznamy[0] =
                    Self::striedaj(&l0, p, kratka).into_iter().chain(dlhe_polia.iter().copied()).collect();
                zoznamy[1] = Self::striedaj(&l1, p, kratka).into_iter().chain(dlhe_polia).collect();
                if zoznamy[1].len() > 1 && zoznamy[1] == zoznamy[0] {
                    zoznamy[1].swap(0, 1);
                }
            }
            _ => return None,
        }
        Some(zoznamy)
    }

    /// 8.2.4.2.5: polia zo zoznamu snímok striedavo podľa parity, od parity `p`; chýbajúce pole sa preskočí, po
    /// vyčerpaní jednej parity zvyšné polia druhej v poradí snímok.
    fn striedaj(snimky: &[&Snimka], p: usize, ok: impl Fn(&Snimka, usize) -> bool) -> Vec<Odkaz> {
        let mut out = Vec::new();
        let mut ix = [0usize; 2];
        let mut q = p;
        loop {
            while ix[q] < snimky.len() && !ok(snimky[ix[q]], q) {
                ix[q] += 1;
            }
            if ix[q] < snimky.len() {
                out.push(Self::odkaz_pola(snimky[ix[q]], q));
                ix[q] += 1;
                q ^= 1;
                continue;
            }
            // táto parita sa minula: zvyšok druhej
            let r = q ^ 1;
            for s in &snimky[ix[r]..] {
                if ok(s, r) {
                    out.push(Self::odkaz_pola(s, r));
                }
            }
            break;
        }
        out
    }

    /// PicNum snímky alebo poľa `q` (8.2.4.1) voči aktuálnemu obrazu.
    fn pic_num(s: &Snimka, q: usize, a: &Aktualny, max: u32) -> i64 {
        let w = Self::wrap(s.frame_num, a.frame_num, max);
        match a.pole {
            None => w,
            Some(p) => 2 * w + i64::from(q == p),
        }
    }

    /// LongTermPicNum snímky alebo poľa `q`.
    fn long_term_pic_num(i: u32, q: usize, a: &Aktualny) -> i64 {
        match a.pole {
            None => i64::from(i),
            Some(p) => 2 * i64::from(i) + i64::from(q == p),
        }
    }

    /// Krátkodobá referencia s PicNum `x`: (index v DPB, pole) – pri snímke pole 0.
    fn najdi_kratku(&self, x: i64, a: &Aktualny, max: u32) -> Option<(usize, usize)> {
        (0..self.dpb.len()).find_map(|i| {
            let s = &self.dpb[i];
            match a.pole {
                None => (s.ref_snimky() == Referencia::Kratka && Self::pic_num(s, 0, a, max) == x)
                    .then_some((i, 0)),
                Some(_) => (0..2)
                    .find(|&q| {
                        s.ma[q] && s.referencia[q] == Referencia::Kratka && Self::pic_num(s, q, a, max) == x
                    })
                    .map(|q| (i, q)),
            }
        })
    }

    /// Dlhodobá referencia s LongTermPicNum `x`.
    fn najdi_dlhu(&self, x: i64, a: &Aktualny) -> Option<(usize, usize)> {
        (0..self.dpb.len()).find_map(|i| {
            let s = &self.dpb[i];
            match a.pole {
                None => match s.ref_snimky() {
                    Referencia::Dlha(j) if i64::from(j) == x => Some((i, 0)),
                    _ => None,
                },
                Some(_) => (0..2).find(|&q| {
                    s.ma[q] && matches!(s.referencia[q], Referencia::Dlha(j) if Self::long_term_pic_num(j, q, a) == x)
                }).map(|q| (i, q)),
            }
        })
    }

    /// 8.2.4.3 – úprava zoznamu: CurrPicNum = frame_num (snímka) alebo 2 · frame_num + 1 (pole), MaxPicNum podobne.
    fn uprav(
        &self,
        z: &mut Vec<Option<Odkaz>>,
        upravy: &[UpravaZoznamu],
        a: &Aktualny,
        max: u32,
    ) -> Vysledok<()> {
        let n = z.len();
        let (curr, max_pic) = match a.pole {
            None => (i64::from(a.frame_num), i64::from(max)),
            Some(_) => (2 * i64::from(a.frame_num) + 1, 2 * i64::from(max)),
        };
        let mut pred = curr;
        for (ref_idx, u) in upravy.iter().enumerate() {
            if ref_idx >= n {
                return Err(chyba("viac úprav zoznamu ako referencií"));
            }
            let hladany = match *u {
                UpravaZoznamu::Odcitaj(d) | UpravaZoznamu::Pripocitaj(d) => {
                    let d = i64::from(d) + 1;
                    let mut bez_zabalenia =
                        if matches!(u, UpravaZoznamu::Odcitaj(_)) { pred - d } else { pred + d };
                    if bez_zabalenia < 0 {
                        bez_zabalenia += max_pic;
                    } else if bez_zabalenia >= max_pic {
                        bez_zabalenia -= max_pic;
                    }
                    pred = bez_zabalenia;
                    let pic_num = if bez_zabalenia > curr { bez_zabalenia - max_pic } else { bez_zabalenia };
                    self.najdi_kratku(pic_num, a, max)
                }
                UpravaZoznamu::Dlhodoby(cislo) => self.najdi_dlhu(i64::from(cislo), a),
            };
            let Some((i, q)) = hladany else {
                return Err(chyba("úprava zoznamu ukazuje na chýbajúcu referenciu"));
            };
            let s = &self.dpb[i];
            let novy = if a.pole.is_some() { Self::odkaz_pola(s, q) } else { Self::odkaz_snimky(s) };
            // vloženie na ref_idx a odstránenie toho istého obrazu ďalej v zozname (8-37, 8-38)
            z.insert(ref_idx, Some(novy));
            if let Some(j) = z
                .iter()
                .skip(ref_idx + 1)
                .position(|o| o.is_some_and(|o| o.id == novy.id && o.parita == novy.parita))
            {
                z.remove(ref_idx + 1 + j);
            }
            z.truncate(n);
        }
        Ok(())
    }

    /// Koniec obrazu: značkovanie (8.2.5), uloženie do pamäte obrazov a výstup (C.4.5). Prvé pole sa uloží ako
    /// snímka s jedným poľom (čaká na druhé), druhé pole sa doplní do tej istej snímky.
    pub fn ukonci_obraz(&mut self, sps: &Sps) -> Vec<Udalost> {
        let mut udalosti = Vec::new();
        let Some(a) = self.aktualny.take() else { return udalosti };
        let max = sps.max_frame_num();
        let mut referencia = if a.referencny { Referencia::Kratka } else { Referencia::Nie };
        let mut poc = a.poc;
        let mut frame_num = a.frame_num;
        // druhé pole s krátkodobým prvým poľom bez MMCO: rovnaké označenie, bez posuvného okna (8.2.5.3)
        let prve_kratke = a.druhe
            && self
                .dpb
                .iter()
                .find(|s| s.id == a.id)
                .is_some_and(|s| s.referencia.contains(&Referencia::Kratka));
        if a.referencny {
            match &a.oznacovanie {
                Some(Oznacovanie::Idr { dlhodoby, .. }) => {
                    if *dlhodoby {
                        referencia = Referencia::Dlha(0);
                        self.max_dlhy = 1;
                    } else {
                        self.max_dlhy = 0;
                    }
                }
                Some(Oznacovanie::Adaptivne(operacie)) => {
                    for &m in operacie {
                        self.mmco(m, &a, max, &mut referencia, &mut poc, &mut frame_num);
                    }
                }
                _ => {
                    if !(a.druhe && prve_kratke) {
                        self.posuvne_okno(sps.max_referencii, a.frame_num, max, &mut udalosti);
                    }
                }
            }
            self.prev_ref_frame_num = frame_num;
        }
        if self.prev_mmco5 {
            // C.4.4: mmco 5 → ako IDR (no_output_of_prior_pics_flag sa odvodí ako 0)
            let ponechat = a.druhe.then_some(a.id);
            self.vyprazdni_okrem(ponechat, &mut udalosti);
        }
        let _ = a.idr;
        self.uvolni_nepotrebne(&mut udalosti);
        match (a.pole, a.druhe) {
            (Some(p), true) => {
                if let Some(s) = self.dpb.iter_mut().find(|s| s.id == a.id) {
                    s.ma[p] = true;
                    s.poc[p] = poc[p];
                    s.referencia[p] = referencia;
                    s.caka_pole = false;
                    if self.prev_mmco5 {
                        s.frame_num = 0;
                    }
                }
            }
            (Some(p), false) => {
                // prvé pole: snímka s jedným poľom, čaká na druhé (C.4.5.2)
                let mut sn = Snimka {
                    id: a.id,
                    frame_num,
                    poc: [poc[p]; 2],
                    referencia: [Referencia::Nie; 2],
                    ma: [false; 2],
                    vystup: true,
                    caka_pole: true,
                    neexistuje: false,
                };
                sn.ma[p] = true;
                sn.referencia[p] = referencia;
                self.dpb.push(sn);
            }
            (None, _) => {
                // aktuálna snímka sa pridá a pamäť sa zmenší na veľkosť DPB (C.4.5.2, C.4.5.3): nereferenčná snímka
                // s najmenším POC sa tak vydá hneď a neuloží
                self.dpb.push(Snimka {
                    id: a.id,
                    frame_num,
                    poc,
                    referencia: [referencia; 2],
                    ma: [true, true],
                    vystup: true,
                    caka_pole: false,
                    neexistuje: false,
                });
            }
        }
        self.uvolni_miesto(&mut udalosti);
        // výstup čo najskôr: viac čakajúcich ako max_num_reorder_frames (VUI)
        if let Some(r) = self.preusporiadanie {
            while self.dpb.iter().filter(|s| s.vystup && !s.caka_pole).count() > r {
                if !self.vydaj_najmensi(&mut udalosti) {
                    break;
                }
            }
        }
        self.uvolni_nepotrebne(&mut udalosti);
        udalosti
    }

    /// Jedna operácia MMCO (8.2.5.4) pre snímku alebo pole aktuálneho obrazu `a`.
    fn mmco(
        &mut self,
        m: Mmco,
        a: &Aktualny,
        max: u32,
        referencia: &mut Referencia,
        poc: &mut [i32; 2],
        frame_num: &mut u32,
    ) {
        let curr = match a.pole {
            None => i64::from(a.frame_num),
            Some(_) => 2 * i64::from(a.frame_num) + 1,
        };
        // pole snímky v pamäti, ktoré patrí k aktuálnemu obrazu (prvé pole tej istej snímky)
        let vlastna = |s: &Snimka| a.druhe && s.id == a.id;
        match m {
            Mmco::KratkyNeref(d) => {
                if let Some((i, q)) = self.najdi_kratku(curr - (i64::from(d) + 1), a, max) {
                    match a.pole {
                        None => self.dpb[i].nastav(Referencia::Nie),
                        Some(_) => self.dpb[i].referencia[q] = Referencia::Nie,
                    }
                }
            }
            Mmco::DlhyNeref(cislo) => {
                if let Some((i, q)) = self.najdi_dlhu(i64::from(cislo), a) {
                    match a.pole {
                        None => self.dpb[i].nastav(Referencia::Nie),
                        Some(_) => self.dpb[i].referencia[q] = Referencia::Nie,
                    }
                }
            }
            Mmco::NaDlhy { rozdiel, index } => {
                let ciel = self.najdi_kratku(curr - (i64::from(rozdiel) + 1), a, max);
                // LongTermFrameIdx už pridelený inej snímke (alebo poľu inej snímky) → nepoužívaná
                for (i, s) in self.dpb.iter_mut().enumerate() {
                    if ciel.is_some_and(|(c, _)| c == i) && a.pole.is_some() {
                        continue;
                    }
                    for r in &mut s.referencia {
                        if *r == Referencia::Dlha(index) {
                            *r = Referencia::Nie;
                        }
                    }
                }
                if let Some((i, q)) = ciel {
                    match a.pole {
                        None => self.dpb[i].nastav(Referencia::Dlha(index)),
                        Some(_) => self.dpb[i].referencia[q] = Referencia::Dlha(index),
                    }
                }
            }
            Mmco::MaxDlhy(mx) => {
                self.max_dlhy = mx;
                for s in &mut self.dpb {
                    for r in &mut s.referencia {
                        if matches!(*r, Referencia::Dlha(i) if i + 1 > mx) {
                            *r = Referencia::Nie;
                        }
                    }
                }
            }
            Mmco::Vsetko => {
                for s in &mut self.dpb {
                    s.nastav(Referencia::Nie);
                }
                self.max_dlhy = 0;
                // 8.2.1: POC aktuálneho obrazu voči sebe (tempPicOrderCnt = PicOrderCnt(CurrPic)), frame_num = 0
                let t = match a.pole {
                    None => poc[0].min(poc[1]),
                    Some(p) => poc[p],
                };
                *poc = [poc[0] - t, poc[1] - t];
                *frame_num = 0;
                self.prev_mmco5 = true;
                // prevPicOrderCntLsb: TopFieldOrderCnt, pri dolnom poli 0 (8.2.1.1)
                let lsb = if a.pole == Some(1) { 0 } else { poc[0] };
                (self.prev_msb, self.prev_lsb) = (0, lsb);
                self.prev_frame_num = 0;
                self.prev_offset = 0;
            }
            Mmco::AktualnyDlhy(index) => {
                for s in self.dpb.iter_mut().filter(|s| !vlastna(s)) {
                    for r in &mut s.referencia {
                        if *r == Referencia::Dlha(index) {
                            *r = Referencia::Nie;
                        }
                    }
                }
                *referencia = Referencia::Dlha(index);
            }
        }
    }

    /// Posuvné okno (8.2.5.3) pred pridaním referenčného obrazu `frame_num`: počítajú sa snímky, páry a nespárované
    /// polia s aspoň jedným referenčným poľom.
    fn posuvne_okno(&mut self, max_referencii: u32, frame_num: u32, max: u32, _udalosti: &mut [Udalost]) {
        let referencii = self.dpb.iter().filter(|s| s.je_referencia()).count();
        if referencii >= max_referencii.max(1) as usize
            && let Some(s) = self
                .dpb
                .iter_mut()
                .filter(|s| s.ma_kratku())
                .min_by_key(|s| Self::wrap(s.frame_num, frame_num, max))
        {
            for r in &mut s.referencia {
                if *r == Referencia::Kratka {
                    *r = Referencia::Nie;
                }
            }
        }
    }

    /// Snímky, ktoré nie sú referencie ani nečakajú na výstup, sa uvoľnia.
    fn uvolni_nepotrebne(&mut self, udalosti: &mut Vec<Udalost>) {
        self.dpb.retain(|s| {
            let ostane = s.vystup || s.caka_pole || s.je_referencia();
            if !ostane {
                udalosti.push(Udalost::Uvolni(s.id));
            }
            ostane
        });
    }

    /// Kým je v pamäti viac snímok ako jej veľkosť, vydá snímku s najmenším POC (C.4.5.3 „bumping“).
    fn uvolni_miesto(&mut self, udalosti: &mut Vec<Udalost>) {
        while self.dpb.len() > self.velkost.max(1) {
            if !self.vydaj_najmensi(udalosti) {
                // plná pamäť len referencií (chyba toku) – najstaršia referencia preč
                if let Some(i) =
                    (0..self.dpb.len()).filter(|&i| !self.dpb[i].caka_pole).min_by_key(|&i| self.dpb[i].poc())
                {
                    let s = self.dpb.remove(i);
                    udalosti.push(Udalost::Uvolni(s.id));
                } else {
                    break;
                }
            }
            self.uvolni_nepotrebne(udalosti);
        }
    }

    /// Vydá čakajúcu snímku s najmenším POC; `false` = nič nečaká.
    fn vydaj_najmensi(&mut self, udalosti: &mut Vec<Udalost>) -> bool {
        let Some(s) = self.dpb.iter_mut().filter(|s| s.vystup && !s.caka_pole).min_by_key(|s| s.poc()) else {
            return false;
        };
        s.vystup = false;
        udalosti.push(Udalost::Vystup(s.id));
        true
    }

    /// Všetky čakajúce na výstup (v poradí POC) alebo bez výstupu, potom všetko preč.
    fn vyprazdni_vsetko(&mut self, s_vystupom: bool, udalosti: &mut Vec<Udalost>) {
        for s in &mut self.dpb {
            s.caka_pole = false;
        }
        if s_vystupom {
            while self.vydaj_najmensi(udalosti) {}
        }
        for s in self.dpb.drain(..) {
            udalosti.push(Udalost::Uvolni(s.id));
        }
    }

    /// Ako [`Self::vyprazdni_vsetko`] s výstupom, ale snímka `ponechat` (prvé pole aktuálneho obrazu pri mmco 5
    /// v druhom poli) ostane.
    fn vyprazdni_okrem(&mut self, ponechat: Option<u32>, udalosti: &mut Vec<Udalost>) {
        let Some(id) = ponechat else {
            self.vyprazdni_vsetko(true, udalosti);
            return;
        };
        let i = self.dpb.iter().position(|s| s.id == id);
        let vlastna = i.map(|i| self.dpb.remove(i));
        self.vyprazdni_vsetko(true, udalosti);
        if let Some(v) = vlastna {
            self.dpb.push(v);
        }
    }

    /// Koniec toku: všetko na výstup (C.4.5.3) a uvoľniť.
    pub fn vyprazdni(&mut self) -> Vec<Udalost> {
        let mut udalosti = Vec::new();
        self.vyprazdni_vsetko(true, &mut udalosti);
        udalosti
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn snimka(id: u32, ref_pol: [bool; 2]) -> Snimka {
        let r = |b: bool| if b { Referencia::Kratka } else { Referencia::Nie };
        Snimka {
            id,
            frame_num: id,
            poc: [2 * id as i32, 2 * id as i32 + 1],
            referencia: [r(ref_pol[0]), r(ref_pol[1])],
            ma: [true, true],
            vystup: false,
            caka_pole: false,
            neexistuje: false,
        }
    }

    /// 8.2.4.2.5: striedanie parity od parity aktuálneho poľa, chýbajúce pole sa preskočí, po vyčerpaní jednej
    /// parity zvyšok druhej v poradí snímok.
    #[test]
    fn striedanie_poli() {
        let s = [
            snimka(5, [true, true]),
            snimka(4, [false, true]),
            snimka(3, [true, true]),
            snimka(2, [true, false]),
        ];
        let r: Vec<&Snimka> = s.iter().collect();
        let ok = |s: &Snimka, q: usize| s.referencia[q] == Referencia::Kratka;
        let z: Vec<(u32, usize)> =
            SpravaObrazov::striedaj(&r, 1, ok).iter().map(|o| (o.id, o.parita.unwrap())).collect();
        // dolné pole: 5d, 5h, 4d, 3h, 3d, 2h
        assert_eq!(z, vec![(5, 1), (5, 0), (4, 1), (3, 0), (3, 1), (2, 0)]);
        let z: Vec<(u32, usize)> =
            SpravaObrazov::striedaj(&r, 0, ok).iter().map(|o| (o.id, o.parita.unwrap())).collect();
        // horné pole: 5h, 5d, 3h, 4d, 2h, 3d
        assert_eq!(z, vec![(5, 0), (5, 1), (3, 0), (4, 1), (2, 0), (3, 1)]);
        // len horné polia: po vyčerpaní dolných zvyšok horných
        let t = [snimka(7, [true, false]), snimka(6, [true, false])];
        let r: Vec<&Snimka> = t.iter().collect();
        let z: Vec<(u32, usize)> =
            SpravaObrazov::striedaj(&r, 1, ok).iter().map(|o| (o.id, o.parita.unwrap())).collect();
        assert_eq!(z, vec![(7, 0), (6, 0)]);
    }

    /// Stav snímky z polí: referencia snímky len pri oboch poliach rovnakých, POC snímky = Min.
    #[test]
    fn snimka_z_poli() {
        let mut s = snimka(1, [true, true]);
        assert_eq!((s.ref_snimky(), s.poc()), (Referencia::Kratka, 2));
        s.referencia[1] = Referencia::Nie;
        assert_eq!(s.ref_snimky(), Referencia::Nie);
        assert!(s.je_referencia() && s.ma_kratku());
        s.ma = [false, true];
        assert_eq!(s.poc(), 3);
    }
}
