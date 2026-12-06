//! Hlavička rezu H.264 (7.3.3 s ref_pic_list_modification 7.3.3.1, pred_weight_table 7.3.3.2,
//! dec_ref_pic_marking 7.3.3.3) a úložisko parametrických sád.

use crate::nal::{HlavickaNal, typ};
use crate::parametre::{Pps, Sps, TypPoc};
use orchidea_hevc::bity::Citac;
use orchidea_jadro::{Chyba, Vysledok};

fn chyba(t: impl Into<String>) -> Chyba {
    Chyba::PoskodeneData(format!("H.264: {}", t.into()))
}

/// Parametrické sady (najviac 32 SPS a 256 PPS). PPS sa pri zmene svojho SPS rozoberie znova (počet matíc
/// a pravidlo B závisia od SPS).
#[derive(Debug, Clone, Default)]
pub struct Sady {
    sps: Vec<Option<Sps>>,
    pps: Vec<Option<(Pps, Vec<u8>)>>,
}

impl Sady {
    pub fn nove() -> Sady {
        Sady { sps: vec![None; 32], pps: vec![None; 256] }
    }

    /// Pridá SPS alebo PPS z RBSP (bez hlavičky NAL). Iné typy ignoruje.
    pub fn pridaj(&mut self, h: &HlavickaNal, rbsp: &[u8]) -> Vysledok<()> {
        if self.sps.is_empty() {
            *self = Sady::nove();
        }
        match h.typ {
            typ::SPS => {
                let s = Sps::citaj(rbsp)?;
                let id = s.id as usize;
                let zmena = self.sps[id].as_ref() != Some(&s);
                self.sps[id] = Some(s);
                if zmena {
                    // PPS, ktoré na tento SPS ukazujú, znova
                    for i in 0..self.pps.len() {
                        if let Some((p, raw)) = &self.pps[i]
                            && p.sps_id as usize == id
                        {
                            let raw = raw.clone();
                            let sps = &self.sps;
                            self.pps[i] =
                                Pps::citaj(&raw, |k| sps.get(k as usize)?.as_ref()).ok().map(|p| (p, raw));
                        }
                    }
                }
            }
            typ::PPS => {
                let sps = &self.sps;
                let p = Pps::citaj(rbsp, |k| sps.get(k as usize)?.as_ref())?;
                let id = p.id as usize;
                self.pps[id] = Some((p, rbsp.to_vec()));
            }
            _ => {}
        }
        Ok(())
    }

    pub fn sps(&self, id: u32) -> Option<&Sps> {
        self.sps.get(id as usize)?.as_ref()
    }

    pub fn pps(&self, id: u32) -> Option<&Pps> {
        self.pps.get(id as usize)?.as_ref().map(|(p, _)| p)
    }

    /// SPS a PPS pre rez s daným pic_parameter_set_id.
    pub fn pre_rez(&self, pps_id: u32) -> Vysledok<(&Sps, &Pps)> {
        let p = self.pps(pps_id).ok_or_else(|| chyba(format!("chýba PPS {pps_id}")))?;
        let s = self.sps(p.sps_id).ok_or_else(|| chyba(format!("chýba SPS {}", p.sps_id)))?;
        Ok((s, p))
    }
}

/// slice_type % 5 (tab. 7-6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypRezu {
    P,
    B,
    I,
    Sp,
    Si,
}

impl TypRezu {
    /// Rez s medzisnímkovou predikciou (P, SP, B).
    pub fn medzi(self) -> bool {
        matches!(self, TypRezu::P | TypRezu::Sp | TypRezu::B)
    }
}

/// Jedna úprava zoznamu referencií (modification_of_pic_nums_idc 0–2 s hodnotou).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpravaZoznamu {
    /// idc 0: abs_diff_pic_num_minus1 + 1 odčítať
    Odcitaj(u32),
    /// idc 1: abs_diff_pic_num_minus1 + 1 pripočítať
    Pripocitaj(u32),
    /// idc 2: long_term_pic_num
    Dlhodoby(u32),
}

/// Váhy jednej referencie (`None` = predvolené: váha 2^denom, posun 0).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VahaReferencie {
    /// (váha, posun) jasu
    pub jas: Option<(i32, i32)>,
    /// (váha, posun) Cb a Cr
    pub farba: Option<[(i32, i32); 2]>,
}

/// pred_weight_table() – explicitné váhy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vahy {
    pub log2_jas: u32,
    pub log2_farba: u32,
    pub zoznam: [Vec<VahaReferencie>; 2],
}

/// memory_management_control_operation 1–6 (7.4.3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mmco {
    /// 1: krátkodobý obraz (CurrPicNum − (rozdiel + 1)) prestane byť referenčný
    KratkyNeref(u32),
    /// 2: dlhodobý obraz s LongTermPicNum prestane byť referenčný
    DlhyNeref(u32),
    /// 3: krátkodobý obraz (rozdiel) sa stane dlhodobým s LongTermFrameIdx
    NaDlhy { rozdiel: u32, index: u32 },
    /// 4: MaxLongTermFrameIdx = hodnota − 1 (0 = žiadne dlhodobé)
    MaxDlhy(u32),
    /// 5: všetky referencie prestanú byť referenčné, POC a frame_num sa vynulujú
    Vsetko,
    /// 6: aktuálny obraz dostane LongTermFrameIdx
    AktualnyDlhy(u32),
}

/// dec_ref_pic_marking().
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Oznacovanie {
    /// IDR: no_output_of_prior_pics_flag, long_term_reference_flag
    Idr { bez_vystupu_predoslych: bool, dlhodoby: bool },
    /// posuvné okno (adaptive_ref_pic_marking_mode_flag = 0)
    Okno,
    /// adaptívne značkovanie
    Adaptivne(Vec<Mmco>),
}

/// Hlavička rezu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HlavickaRezu {
    pub nal: HlavickaNal,
    pub prvy_mb: u32,
    pub typ: TypRezu,
    pub pps_id: u32,
    /// colour_plane_id (oddelené roviny 4:4:4)
    pub rovina_farby: u8,
    pub frame_num: u32,
    /// field_pic_flag
    pub pole: bool,
    /// bottom_field_flag
    pub spodne_pole: bool,
    pub idr_id: u32,
    pub poc_lsb: u32,
    pub delta_poc_spodne: i32,
    pub delta_poc: [i32; 2],
    pub redundantny: u32,
    /// direct_spatial_mv_pred_flag
    pub priama_priestorova: bool,
    /// num_ref_idx_l0/l1_active_minus1 + 1 (0 pre zoznam, ktorý rez nemá)
    pub referencii: [u32; 2],
    pub upravy: [Vec<UpravaZoznamu>; 2],
    pub vahy: Option<Vahy>,
    /// `None` pri nereferenčnom obraze (nal_ref_idc = 0)
    pub oznacovanie: Option<Oznacovanie>,
    pub cabac_init: u32,
    /// SliceQPY
    pub qp: i32,
    pub sp_prepinanie: bool,
    /// QSY
    pub qs: i32,
    /// disable_deblocking_filter_idc
    pub odblokovanie: u32,
    pub alfa_div2: i32,
    pub beta_div2: i32,
    pub zmena_skupiny: u32,
    /// poloha slice_data() v RBSP v bitoch (pri CABAC pred zarovnaním)
    pub bit_dat: usize,
}

fn citaj_upravy(c: &mut Citac, pole: bool) -> Vysledok<Vec<UpravaZoznamu>> {
    let mut v = Vec::new();
    if !c.bit()? {
        return Ok(v);
    }
    loop {
        match c.ue_najviac(5, "modification_of_pic_nums_idc")? {
            0 => v.push(UpravaZoznamu::Odcitaj(
                c.ue_najviac(if pole { 65535 } else { 32767 }, "abs_diff_pic_num")?,
            )),
            1 => v.push(UpravaZoznamu::Pripocitaj(
                c.ue_najviac(if pole { 65535 } else { 32767 }, "abs_diff_pic_num")?,
            )),
            2 => v.push(UpravaZoznamu::Dlhodoby(c.ue()?)),
            3 => return Ok(v),
            _ => return Err(chyba("modification_of_pic_nums_idc mimo 0–3")),
        }
        if v.len() > 33 {
            return Err(chyba("príliš veľa úprav zoznamu referencií"));
        }
    }
}

fn citaj_vahy(c: &mut Citac, typ_farby: u32, referencii: [u32; 2], b: bool) -> Vysledok<Vahy> {
    let log2_jas = c.ue_najviac(7, "luma_log2_weight_denom")?;
    let log2_farba = if typ_farby != 0 { c.ue_najviac(7, "chroma_log2_weight_denom")? } else { 0 };
    let mut zoznam = [Vec::new(), Vec::new()];
    for (l, z) in zoznam.iter_mut().enumerate().take(1 + usize::from(b)) {
        for _ in 0..referencii[l] {
            let mut v = VahaReferencie::default();
            if c.bit()? {
                v.jas =
                    Some((c.se_rozsah(-128, 127, "luma_weight")?, c.se_rozsah(-128, 127, "luma_offset")?));
            }
            if typ_farby != 0 && c.bit()? {
                let mut f = [(0, 0); 2];
                for x in &mut f {
                    *x = (c.se_rozsah(-128, 127, "chroma_weight")?, c.se_rozsah(-128, 127, "chroma_offset")?);
                }
                v.farba = Some(f);
            }
            z.push(v);
        }
    }
    Ok(Vahy { log2_jas, log2_farba, zoznam })
}

fn citaj_oznacovanie(c: &mut Citac, idr: bool) -> Vysledok<Oznacovanie> {
    if idr {
        return Ok(Oznacovanie::Idr { bez_vystupu_predoslych: c.bit()?, dlhodoby: c.bit()? });
    }
    if !c.bit()? {
        return Ok(Oznacovanie::Okno);
    }
    let mut v = Vec::new();
    loop {
        let m = match c.ue_najviac(6, "memory_management_control_operation")? {
            0 => return Ok(Oznacovanie::Adaptivne(v)),
            1 => Mmco::KratkyNeref(c.ue()?),
            2 => Mmco::DlhyNeref(c.ue()?),
            3 => {
                let rozdiel = c.ue()?;
                Mmco::NaDlhy { rozdiel, index: c.ue_najviac(15, "long_term_frame_idx")? }
            }
            4 => Mmco::MaxDlhy(c.ue_najviac(16, "max_long_term_frame_idx_plus1")?),
            5 => Mmco::Vsetko,
            _ => Mmco::AktualnyDlhy(c.ue_najviac(15, "long_term_frame_idx")?),
        };
        v.push(m);
        if v.len() > 66 {
            return Err(chyba("príliš veľa operácií značkovania"));
        }
    }
}

impl HlavickaRezu {
    /// Hlavička rezu z RBSP jednotky NAL (bez bajtu hlavičky NAL).
    pub fn citaj(rbsp: &[u8], nal: HlavickaNal, sady: &Sady) -> Vysledok<HlavickaRezu> {
        let mut c = Citac::novy(rbsp);
        let prvy_mb = c.ue()?;
        let typ = match c.ue_najviac(9, "slice_type")? % 5 {
            0 => TypRezu::P,
            1 => TypRezu::B,
            2 => TypRezu::I,
            3 => TypRezu::Sp,
            _ => TypRezu::Si,
        };
        if nal.je_idr() && !matches!(typ, TypRezu::I | TypRezu::Si) {
            return Err(chyba("rez IDR nie je I ani SI"));
        }
        let pps_id = c.ue_najviac(255, "pic_parameter_set_id")?;
        let (sps, pps) = sady.pre_rez(pps_id)?;
        if prvy_mb >= sps.sirka_mb * sps.vyska_mb() {
            return Err(chyba(format!("first_mb_in_slice = {prvy_mb} mimo obrazu")));
        }
        let rovina_farby = if sps.oddelene_roviny_farby { c.u(2)? as u8 } else { 0 };
        let frame_num = c.u(sps.log2_max_frame_num)?;
        let (mut pole, mut spodne_pole) = (false, false);
        if !sps.len_snimky {
            pole = c.bit()?;
            if pole {
                spodne_pole = c.bit()?;
            }
        }
        let idr_id = if nal.je_idr() { c.ue_najviac(65535, "idr_pic_id")? } else { 0 };
        let (mut poc_lsb, mut delta_poc_spodne, mut delta_poc) = (0, 0, [0, 0]);
        match &sps.poc {
            TypPoc::Lsb { log2_max_lsb } => {
                poc_lsb = c.u(*log2_max_lsb)?;
                if pps.poc_spodneho_pola && !pole {
                    delta_poc_spodne = c.se()?;
                }
            }
            TypPoc::Cyklus { vzdy_nula: false, .. } => {
                delta_poc[0] = c.se()?;
                if pps.poc_spodneho_pola && !pole {
                    delta_poc[1] = c.se()?;
                }
            }
            _ => {}
        }
        let redundantny = if pps.redundantne { c.ue_najviac(127, "redundant_pic_cnt")? } else { 0 };
        let priama_priestorova = typ == TypRezu::B && c.bit()?;
        let mut referencii = [0, 0];
        if typ.medzi() {
            referencii = pps.referencii;
            if c.bit()? {
                referencii[0] = 1 + c.ue_najviac(31, "num_ref_idx_l0_active_minus1")?;
                if typ == TypRezu::B {
                    referencii[1] = 1 + c.ue_najviac(31, "num_ref_idx_l1_active_minus1")?;
                }
            }
            if typ != TypRezu::B {
                referencii[1] = 0;
            }
            let max = if pole { 32 } else { 16 };
            if referencii[0] > max || referencii[1] > max {
                return Err(chyba("num_ref_idx_active mimo rozsahu"));
            }
        }
        let mut upravy = [Vec::new(), Vec::new()];
        if !matches!(typ, TypRezu::I | TypRezu::Si) {
            upravy[0] = citaj_upravy(&mut c, pole)?;
            if typ == TypRezu::B {
                upravy[1] = citaj_upravy(&mut c, pole)?;
            }
        }
        let vahy = if (pps.vazena_predikcia && matches!(typ, TypRezu::P | TypRezu::Sp))
            || (pps.vazena_bipredikcia == 1 && typ == TypRezu::B)
        {
            Some(citaj_vahy(&mut c, sps.typ_farby(), referencii, typ == TypRezu::B)?)
        } else {
            None
        };
        let oznacovanie =
            if nal.ref_idc != 0 { Some(citaj_oznacovanie(&mut c, nal.je_idr())?) } else { None };
        let cabac_init = if pps.cabac && !matches!(typ, TypRezu::I | TypRezu::Si) {
            c.ue_najviac(2, "cabac_init_idc")?
        } else {
            0
        };
        let qp_min = -6 * (sps.bity_jasu as i32 - 8);
        let qp = pps.qp + c.se()?;
        if !(qp_min..=51).contains(&qp) {
            return Err(chyba(format!("SliceQPY = {qp} mimo rozsahu")));
        }
        let (mut sp_prepinanie, mut qs) = (false, pps.qs);
        if matches!(typ, TypRezu::Sp | TypRezu::Si) {
            if typ == TypRezu::Sp {
                sp_prepinanie = c.bit()?;
            }
            qs += c.se()?;
        }
        let (mut odblokovanie, mut alfa_div2, mut beta_div2) = (0, 0, 0);
        if pps.riadenie_odblokovania {
            odblokovanie = c.ue_najviac(2, "disable_deblocking_filter_idc")?;
            if odblokovanie != 1 {
                alfa_div2 = c.se_rozsah(-6, 6, "slice_alpha_c0_offset_div2")?;
                beta_div2 = c.se_rozsah(-6, 6, "slice_beta_offset_div2")?;
            }
        }
        let mut zmena_skupiny = 0;
        if let Some(sk) = &pps.skupiny_rezov
            && (3..=5).contains(&sk.typ_mapy)
        {
            let jednotiek = sps.sirka_mb * sps.vyska_jednotiek;
            let n = jednotiek.div_ceil(sk.rychlost_zmeny) + 1;
            let bitov = 32 - (n - 1).leading_zeros();
            zmena_skupiny = c.u(bitov)?;
        }
        Ok(HlavickaRezu {
            nal,
            prvy_mb,
            typ,
            pps_id,
            rovina_farby,
            frame_num,
            pole,
            spodne_pole,
            idr_id,
            poc_lsb,
            delta_poc_spodne,
            delta_poc,
            redundantny,
            priama_priestorova,
            referencii,
            upravy,
            vahy,
            oznacovanie,
            cabac_init,
            qp,
            sp_prepinanie,
            qs,
            odblokovanie,
            alfa_div2,
            beta_div2,
            zmena_skupiny,
            bit_dat: c.pozicia(),
        })
    }

    /// Obsahuje mmco 5 (memory_management_control_operation = 5)?
    pub fn ma_mmco5(&self) -> bool {
        matches!(&self.oznacovanie, Some(Oznacovanie::Adaptivne(v)) if v.contains(&Mmco::Vsetko))
    }
}
