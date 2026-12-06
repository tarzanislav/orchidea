//! Správa obrazov dekodéra H.264: poradie obrazov POC (8.2.1), medzery vo frame_num (8.2.5.2), značkovanie
//! referencií – posuvné okno a MMCO (8.2.5), počiatočné zoznamy referencií a ich úprava (8.2.4) a poradie výstupu
//! z pamäte obrazov (C.4.4, C.4.5). Obrazy sú len identifikátory – vzorky drží dekodér.
//!
//! Zatiaľ len snímky (progresívne a MBAFF); obrazy polí (field_pic_flag = 1) – krok H4.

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
    referencia: Referencia,
    vystup: bool,
}

impl Snimka {
    /// PicOrderCnt(snímka) = Min(TopFieldOrderCnt, BottomFieldOrderCnt).
    fn poc(&self) -> i32 {
        self.poc[0].min(self.poc[1])
    }
}

/// Referenčná snímka v zozname (pre dekodér: id obrazu, POC, dlhodobá).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Odkaz {
    pub id: u32,
    pub poc: i32,
    /// TopFieldOrderCnt, BottomFieldOrderCnt (makrobloky poľa v MBAFF)
    pub poc_poli: [i32; 2],
    pub dlhodoby: bool,
}

/// Výsledok začiatku obrazu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZaciatokObrazu {
    pub id: u32,
    /// TopFieldOrderCnt, BottomFieldOrderCnt
    pub poc: [i32; 2],
    pub udalosti: Vec<Udalost>,
}

impl ZaciatokObrazu {
    /// PicOrderCnt aktuálnej snímky.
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
                let spodne = horne + rez.delta_poc_spodne;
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
                let horne = ocakavany + i64::from(rez.delta_poc[0]);
                let spodne = horne + i64::from(*posun_spodneho_pola) + i64::from(rez.delta_poc[1]);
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
        if rez.pole {
            return Err(chyba("obrazy polí (field_pic_flag = 1) zatiaľ nie sú podporované"));
        }
        self.velkost = sps.velkost_dpb() as usize;
        self.preusporiadanie = sps.vui.as_ref().and_then(|v| v.preusporiadanie).map(|(r, _)| r as usize);
        let mut udalosti = Vec::new();
        let idr = rez.nal.je_idr();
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
            referencny: rez.nal.ref_idc != 0,
            oznacovanie: rez.oznacovanie.clone(),
            idr,
        });
        Ok(ZaciatokObrazu { id, poc, udalosti })
    }

    /// 8.2.5.2 – chýbajúce frame_num (aj bez gaps_in_frame_num_value_allowed_flag – ukrytie chyby).
    fn medzery(&mut self, rez: &HlavickaRezu, sps: &Sps, udalosti: &mut Vec<Udalost>) {
        let max = sps.max_frame_num();
        if rez.frame_num == self.prev_ref_frame_num || rez.frame_num == (self.prev_ref_frame_num + 1) % max {
            return;
        }
        if self.dpb.iter().all(|s| s.referencia == Referencia::Nie) {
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
                referencia: Referencia::Kratka,
                vystup: false,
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
    /// referencia“ (chyba toku – dekodér použije náhradu).
    pub fn zoznamy(&self, rez: &HlavickaRezu, sps: &Sps) -> Vysledok<[Vec<Option<Odkaz>>; 2]> {
        let a = self.aktualny.as_ref().ok_or_else(|| chyba("zoznamy bez začiatku obrazu"))?;
        let max = sps.max_frame_num();
        let odkaz = |s: &Snimka| Odkaz {
            id: s.id,
            poc: s.poc(),
            poc_poli: s.poc,
            dlhodoby: matches!(s.referencia, Referencia::Dlha(_)),
        };
        let kratke = || self.dpb.iter().filter(|s| s.referencia == Referencia::Kratka);
        let mut dlhe: Vec<&Snimka> =
            self.dpb.iter().filter(|s| matches!(s.referencia, Referencia::Dlha(_))).collect();
        dlhe.sort_by_key(|s| match s.referencia {
            Referencia::Dlha(i) => i,
            _ => 0,
        });
        let mut zoznamy = [Vec::new(), Vec::new()];
        match rez.typ {
            TypRezu::P | TypRezu::Sp => {
                let mut k: Vec<&Snimka> = kratke().collect();
                k.sort_by_key(|s| std::cmp::Reverse(Self::wrap(s.frame_num, a.frame_num, max)));
                zoznamy[0] = k.into_iter().chain(dlhe.iter().copied()).map(odkaz).collect();
            }
            TypRezu::B => {
                let poc = a.poc[0].min(a.poc[1]);
                let mut pred: Vec<&Snimka> = kratke().filter(|s| s.poc() < poc).collect();
                pred.sort_by_key(|s| std::cmp::Reverse(s.poc()));
                let mut po: Vec<&Snimka> = kratke().filter(|s| s.poc() > poc).collect();
                po.sort_by_key(|s| s.poc());
                zoznamy[0] = pred.iter().chain(po.iter()).chain(dlhe.iter()).map(|s| odkaz(s)).collect();
                zoznamy[1] = po.iter().chain(pred.iter()).chain(dlhe.iter()).map(|s| odkaz(s)).collect();
                if zoznamy[1].len() > 1 && zoznamy[1] == zoznamy[0] {
                    zoznamy[1].swap(0, 1);
                }
            }
            _ => return Ok([Vec::new(), Vec::new()]),
        }
        let mut vysledok = [Vec::new(), Vec::new()];
        for l in 0..2 {
            let n = rez.referencii[l] as usize;
            if n == 0 {
                continue;
            }
            let mut z: Vec<Option<Odkaz>> = zoznamy[l].iter().copied().map(Some).collect();
            z.resize(n.max(z.len()), None);
            z.truncate(n);
            self.uprav(&mut z, &rez.upravy[l], a.frame_num, max)?;
            vysledok[l] = z;
        }
        Ok(vysledok)
    }

    /// 8.2.4.3 – úprava zoznamu (snímky: CurrPicNum = frame_num, MaxPicNum = MaxFrameNum).
    fn uprav(
        &self,
        z: &mut Vec<Option<Odkaz>>,
        upravy: &[UpravaZoznamu],
        aktualny: u32,
        max: u32,
    ) -> Vysledok<()> {
        let n = z.len();
        let (curr, max) = (i64::from(aktualny), i64::from(max));
        let mut pred = curr;
        for (ref_idx, u) in upravy.iter().enumerate() {
            if ref_idx >= n {
                return Err(chyba("viac úprav zoznamu ako referencií"));
            }
            let hladany: Option<&Snimka> = match *u {
                UpravaZoznamu::Odcitaj(d) | UpravaZoznamu::Pripocitaj(d) => {
                    let d = i64::from(d) + 1;
                    let mut bez_zabalenia =
                        if matches!(u, UpravaZoznamu::Odcitaj(_)) { pred - d } else { pred + d };
                    if bez_zabalenia < 0 {
                        bez_zabalenia += max;
                    } else if bez_zabalenia >= max {
                        bez_zabalenia -= max;
                    }
                    pred = bez_zabalenia;
                    let pic_num = if bez_zabalenia > curr { bez_zabalenia - max } else { bez_zabalenia };
                    self.dpb.iter().find(|s| {
                        s.referencia == Referencia::Kratka
                            && Self::wrap(s.frame_num, aktualny, max as u32) == pic_num
                    })
                }
                UpravaZoznamu::Dlhodoby(cislo) => {
                    self.dpb.iter().find(|s| s.referencia == Referencia::Dlha(cislo))
                }
            };
            let Some(s) = hladany else {
                return Err(chyba("úprava zoznamu ukazuje na chýbajúcu referenciu"));
            };
            let novy = Odkaz {
                id: s.id,
                poc: s.poc(),
                poc_poli: s.poc,
                dlhodoby: matches!(s.referencia, Referencia::Dlha(_)),
            };
            // vloženie na ref_idx a odstránenie tej istej snímky ďalej v zozname (8-37, 8-38)
            z.insert(ref_idx, Some(novy));
            if let Some(i) = z.iter().skip(ref_idx + 1).position(|o| o.is_some_and(|o| o.id == novy.id)) {
                z.remove(ref_idx + 1 + i);
            }
            z.truncate(n);
        }
        Ok(())
    }

    /// Koniec obrazu: značkovanie (8.2.5), uloženie do pamäte obrazov a výstup (C.4.5).
    pub fn ukonci_obraz(&mut self, sps: &Sps) -> Vec<Udalost> {
        let mut udalosti = Vec::new();
        let Some(a) = self.aktualny.take() else { return udalosti };
        let max = sps.max_frame_num();
        let mut referencia = if a.referencny { Referencia::Kratka } else { Referencia::Nie };
        let mut poc = a.poc;
        let mut frame_num = a.frame_num;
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
                        match m {
                            Mmco::KratkyNeref(d) => {
                                let pic_num = i64::from(a.frame_num) - (i64::from(d) + 1);
                                if let Some(s) = self.dpb.iter_mut().find(|s| {
                                    s.referencia == Referencia::Kratka
                                        && Self::wrap(s.frame_num, a.frame_num, max) == pic_num
                                }) {
                                    s.referencia = Referencia::Nie;
                                }
                            }
                            Mmco::DlhyNeref(cislo) => {
                                if let Some(s) =
                                    self.dpb.iter_mut().find(|s| s.referencia == Referencia::Dlha(cislo))
                                {
                                    s.referencia = Referencia::Nie;
                                }
                            }
                            Mmco::NaDlhy { rozdiel, index } => {
                                let pic_num = i64::from(a.frame_num) - (i64::from(rozdiel) + 1);
                                for s in
                                    self.dpb.iter_mut().filter(|s| s.referencia == Referencia::Dlha(index))
                                {
                                    s.referencia = Referencia::Nie;
                                }
                                if let Some(s) = self.dpb.iter_mut().find(|s| {
                                    s.referencia == Referencia::Kratka
                                        && Self::wrap(s.frame_num, a.frame_num, max) == pic_num
                                }) {
                                    s.referencia = Referencia::Dlha(index);
                                }
                            }
                            Mmco::MaxDlhy(m) => {
                                self.max_dlhy = m;
                                for s in &mut self.dpb {
                                    if matches!(s.referencia, Referencia::Dlha(i) if i + 1 > m) {
                                        s.referencia = Referencia::Nie;
                                    }
                                }
                            }
                            Mmco::Vsetko => {
                                for s in &mut self.dpb {
                                    s.referencia = Referencia::Nie;
                                }
                                self.max_dlhy = 0;
                                // 8.2.1: POC aktuálnej snímky voči sebe, frame_num = 0
                                let t = poc[0].min(poc[1]);
                                poc = [poc[0] - t, poc[1] - t];
                                frame_num = 0;
                                self.prev_mmco5 = true;
                                (self.prev_msb, self.prev_lsb) = (0, poc[0]);
                                self.prev_frame_num = 0;
                                self.prev_offset = 0;
                            }
                            Mmco::AktualnyDlhy(index) => {
                                for s in
                                    self.dpb.iter_mut().filter(|s| s.referencia == Referencia::Dlha(index))
                                {
                                    s.referencia = Referencia::Nie;
                                }
                                referencia = Referencia::Dlha(index);
                            }
                        }
                    }
                }
                _ => self.posuvne_okno(sps.max_referencii, a.frame_num, max, &mut udalosti),
            }
            self.prev_ref_frame_num = frame_num;
        }
        if self.prev_mmco5 {
            // C.4.4: mmco 5 → ako IDR (no_output_of_prior_pics_flag sa odvodí ako 0)
            self.vyprazdni_vsetko(true, &mut udalosti);
        }
        let _ = a.idr;
        self.uvolni_nepotrebne(&mut udalosti);
        // aktuálna snímka sa pridá a pamäť sa zmenší na veľkosť DPB (C.4.5.2, C.4.5.3): nereferenčná snímka
        // s najmenším POC sa tak vydá hneď a neuloží
        self.dpb.push(Snimka { id: a.id, frame_num, poc, referencia, vystup: true });
        self.uvolni_miesto(&mut udalosti);
        // výstup čo najskôr: viac čakajúcich ako max_num_reorder_frames (VUI)
        if let Some(r) = self.preusporiadanie {
            while self.dpb.iter().filter(|s| s.vystup).count() > r {
                if !self.vydaj_najmensi(&mut udalosti) {
                    break;
                }
            }
        }
        self.uvolni_nepotrebne(&mut udalosti);
        udalosti
    }

    /// Posuvné okno (8.2.5.3) pred pridaním referenčnej snímky `frame_num`.
    fn posuvne_okno(&mut self, max_referencii: u32, frame_num: u32, max: u32, _udalosti: &mut [Udalost]) {
        let referencii = self.dpb.iter().filter(|s| s.referencia != Referencia::Nie).count();
        if referencii >= max_referencii.max(1) as usize
            && let Some(s) = self
                .dpb
                .iter_mut()
                .filter(|s| s.referencia == Referencia::Kratka)
                .min_by_key(|s| Self::wrap(s.frame_num, frame_num, max))
        {
            s.referencia = Referencia::Nie;
        }
    }

    /// Snímky, ktoré nie sú referencie ani nečakajú na výstup, sa uvoľnia.
    fn uvolni_nepotrebne(&mut self, udalosti: &mut Vec<Udalost>) {
        self.dpb.retain(|s| {
            let ostane = s.vystup || s.referencia != Referencia::Nie;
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
                if let Some(i) = (0..self.dpb.len()).min_by_key(|&i| self.dpb[i].poc()) {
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
        let Some(s) = self.dpb.iter_mut().filter(|s| s.vystup).min_by_key(|s| s.poc()) else { return false };
        s.vystup = false;
        udalosti.push(Udalost::Vystup(s.id));
        true
    }

    /// Všetky čakajúce na výstup (v poradí POC) alebo bez výstupu, potom všetko preč.
    fn vyprazdni_vsetko(&mut self, s_vystupom: bool, udalosti: &mut Vec<Udalost>) {
        if s_vystupom {
            while self.vydaj_najmensi(udalosti) {}
        }
        for s in self.dpb.drain(..) {
            udalosti.push(Udalost::Uvolni(s.id));
        }
    }

    /// Koniec toku: všetko na výstup (C.4.5.3) a uvoľniť.
    pub fn vyprazdni(&mut self) -> Vec<Udalost> {
        let mut udalosti = Vec::new();
        self.vyprazdni_vsetko(true, &mut udalosti);
        udalosti
    }
}
