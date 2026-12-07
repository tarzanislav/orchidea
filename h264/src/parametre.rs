//! Parametrické sady H.264: SPS (7.3.2.1.1) s VUI (E.1.1) a PPS (7.3.2.2) vrátane matíc kvantovania
//! (7.3.2.1.1.1, tab. 7-2). Každá hodnota sa kontroluje voči hraniciam normy.

use orchidea_hevc::bity::Citac;
use orchidea_jadro::{Chyba, Vysledok};

fn chyba(t: impl Into<String>) -> Chyba {
    Chyba::PoskodeneData(format!("H.264: {}", t.into()))
}

/// Predvolená matica 4 × 4 pre vnútrosnímkovú predikciu (tab. 7-3, Default_4x4_Intra) v poradí cik-cak.
pub const PREDVOLENA_4X4_INTRA: [u8; 16] = [6, 13, 13, 20, 20, 20, 28, 28, 28, 28, 32, 32, 32, 37, 37, 42];
/// Default_4x4_Inter v poradí cik-cak.
pub const PREDVOLENA_4X4_INTER: [u8; 16] = [10, 14, 14, 20, 20, 20, 24, 24, 24, 24, 27, 27, 27, 30, 30, 34];
/// Default_8x8_Intra (tab. 7-4) v poradí cik-cak 8 × 8.
pub const PREDVOLENA_8X8_INTRA: [u8; 64] = [
    6, 10, 10, 13, 11, 13, 16, 16, 16, 16, 18, 18, 18, 18, 18, 23, 23, 23, 23, 23, 23, 25, 25, 25, 25, 25,
    25, 25, 27, 27, 27, 27, 27, 27, 27, 27, 29, 29, 29, 29, 29, 29, 29, 31, 31, 31, 31, 31, 31, 33, 33, 33,
    33, 33, 36, 36, 36, 36, 38, 38, 38, 40, 40, 42,
];
/// Default_8x8_Inter v poradí cik-cak 8 × 8.
pub const PREDVOLENA_8X8_INTER: [u8; 64] = [
    9, 13, 13, 15, 13, 15, 17, 17, 17, 17, 19, 19, 19, 19, 19, 21, 21, 21, 21, 21, 21, 22, 22, 22, 22, 22,
    22, 22, 24, 24, 24, 24, 24, 24, 24, 24, 25, 25, 25, 25, 25, 25, 25, 27, 27, 27, 27, 27, 27, 28, 28, 28,
    28, 28, 30, 30, 30, 30, 32, 32, 32, 33, 33, 35,
];

/// Matice kvantovania v poradí cik-cak: 6 matíc 4 × 4 (Y, Cb, Cr vnútro; Y, Cb, Cr medzi) a 6 matíc 8 × 8
/// (Y vnútro, Y medzi, Cb vnútro, Cb medzi, Cr vnútro, Cr medzi – pri 4:2:0 a 4:2:2 sa používajú len prvé dve).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Matice {
    pub m4: [[u8; 16]; 6],
    pub m8: [[u8; 64]; 6],
}

impl Matice {
    /// Plochá matica (Flat_4x4_16, Flat_8x8_16) – keď SPS ani PPS matice neposiela.
    pub fn ploche() -> Matice {
        Matice { m4: [[16; 16]; 6], m8: [[16; 64]; 6] }
    }

    /// Je plochá (všetky prvky 16)?
    pub fn je_plocha(&self) -> bool {
        self.m4.iter().all(|m| m.iter().all(|&v| v == 16))
            && self.m8.iter().all(|m| m.iter().all(|&v| v == 16))
    }
}

/// scaling_list() (7.3.2.1.1.1) – vráti `None`, ak sa má použiť predvolená matica (useDefaultScalingMatrixFlag).
fn citaj_zoznam<const N: usize>(c: &mut Citac) -> Vysledok<Option<[u8; N]>> {
    let mut m = [0u8; N];
    let (mut posledna, mut dalsia) = (8i32, 8i32);
    for (j, prvok) in m.iter_mut().enumerate() {
        if dalsia != 0 {
            let delta = c.se_rozsah(-128, 127, "delta_scale")?;
            dalsia = (posledna + delta + 256) % 256;
            if j == 0 && dalsia == 0 {
                return Ok(None);
            }
        }
        *prvok = if dalsia == 0 { posledna } else { dalsia } as u8;
        posledna = i32::from(*prvok);
    }
    Ok(Some(m))
}

/// Matice zo SPS alebo PPS: `pocet` posielaných zoznamov (zvyšok podľa pravidla záložného výberu), `zaloha` =
/// matice sekvencie pre pravidlo B (PPS pri SPS s maticami), `None` = pravidlo A (tab. 7-2).
fn citaj_matice(c: &mut Citac, pocet: usize, zaloha: Option<&Matice>) -> Vysledok<Matice> {
    let mut m = Matice::ploche();
    for i in 0..12 {
        let pritomna = i < pocet && c.bit()?;
        if i < 6 {
            let precitana = if pritomna { Some(citaj_zoznam::<16>(c)?) } else { None };
            m.m4[i] = match precitana {
                Some(Some(z)) => z,
                // useDefaultScalingMatrixFlag
                Some(None) => {
                    if i < 3 {
                        PREDVOLENA_4X4_INTRA
                    } else {
                        PREDVOLENA_4X4_INTER
                    }
                }
                None => match (i, zaloha) {
                    (0, None) => PREDVOLENA_4X4_INTRA,
                    (3, None) => PREDVOLENA_4X4_INTER,
                    (0 | 3, Some(z)) => z.m4[i],
                    _ => m.m4[i - 1],
                },
            };
        } else {
            let k = i - 6;
            let precitana = if pritomna { Some(citaj_zoznam::<64>(c)?) } else { None };
            m.m8[k] = match precitana {
                Some(Some(z)) => z,
                Some(None) => {
                    if k % 2 == 0 {
                        PREDVOLENA_8X8_INTRA
                    } else {
                        PREDVOLENA_8X8_INTER
                    }
                }
                None => match (k, zaloha) {
                    (0, None) => PREDVOLENA_8X8_INTRA,
                    (1, None) => PREDVOLENA_8X8_INTER,
                    (0 | 1, Some(z)) => z.m8[k],
                    _ => m.m8[k - 2],
                },
            };
        }
    }
    Ok(m)
}

/// Časovanie z VUI: `cas_jednotky / mierka` sekundy na takt (snímka = 2 takty pri fixed_frame_rate).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Casovanie {
    pub cas_jednotky: u32,
    pub mierka: u32,
    pub pevna_frekvencia: bool,
}

/// Užitočné údaje VUI (príloha E).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Vui {
    /// pomer strán pixela (sar_width, sar_height)
    pub pomer_stran: Option<(u16, u16)>,
    pub plny_rozsah: bool,
    /// colour_primaries, transfer_characteristics, matrix_coefficients
    pub farby: Option<(u8, u8, u8)>,
    pub casovanie: Option<Casovanie>,
    /// pic_struct_present_flag (SEI pic_timing nesie pic_struct – prekladané zobrazenie)
    pub pic_struct: bool,
    /// max_num_reorder_frames a max_dec_frame_buffering (bitstream_restriction)
    pub preusporiadanie: Option<(u32, u32)>,
}

/// Pomery strán pixela aspect_ratio_idc 1–16 (tab. E-1).
const POMERY: [(u16, u16); 17] = [
    (0, 0),
    (1, 1),
    (12, 11),
    (10, 11),
    (16, 11),
    (40, 33),
    (24, 11),
    (20, 11),
    (32, 11),
    (80, 33),
    (18, 11),
    (15, 11),
    (64, 33),
    (160, 99),
    (4, 3),
    (3, 2),
    (2, 1),
];

fn preskoc_hrd(c: &mut Citac) -> Vysledok<()> {
    let pocet = c.ue_najviac(31, "cpb_cnt_minus1")? + 1;
    c.u(8)?; // bit_rate_scale, cpb_size_scale
    for _ in 0..pocet {
        c.ue()?; // bit_rate_value_minus1
        c.ue()?; // cpb_size_value_minus1
        c.bit()?; // cbr_flag
    }
    c.u(20)?; // dĺžky oneskorení (4 × 5 bitov)
    Ok(())
}

impl Vui {
    fn citaj(c: &mut Citac) -> Vysledok<Vui> {
        let mut v = Vui::default();
        if c.bit()? {
            let idc = c.u(8)? as usize;
            v.pomer_stran = if idc == 255 {
                Some((c.u(16)? as u16, c.u(16)? as u16))
            } else {
                POMERY.get(idc).copied().filter(|&(a, _)| a != 0)
            };
        }
        if c.bit()? {
            c.bit()?; // overscan_appropriate_flag
        }
        if c.bit()? {
            c.u(3)?; // video_format
            v.plny_rozsah = c.bit()?;
            if c.bit()? {
                v.farby = Some((c.u(8)? as u8, c.u(8)? as u8, c.u(8)? as u8));
            }
        }
        if c.bit()? {
            c.ue()?; // chroma_sample_loc_type_top_field
            c.ue()?; // chroma_sample_loc_type_bottom_field
        }
        if c.bit()? {
            let cas_jednotky = c.u(32)?;
            let mierka = c.u(32)?;
            let pevna_frekvencia = c.bit()?;
            if cas_jednotky > 0 && mierka > 0 {
                v.casovanie = Some(Casovanie { cas_jednotky, mierka, pevna_frekvencia });
            }
        }
        let nal_hrd = c.bit()?;
        if nal_hrd {
            preskoc_hrd(c)?;
        }
        let vcl_hrd = c.bit()?;
        if vcl_hrd {
            preskoc_hrd(c)?;
        }
        if nal_hrd || vcl_hrd {
            c.bit()?; // low_delay_hrd_flag
        }
        v.pic_struct = c.bit()?;
        if c.bit()? {
            c.bit()?; // motion_vectors_over_pic_boundaries_flag
            c.ue()?; // max_bytes_per_pic_denom
            c.ue()?; // max_bits_per_mb_denom
            c.ue()?; // log2_max_mv_length_horizontal
            c.ue()?; // log2_max_mv_length_vertical
            let preusporiadanie = c.ue_najviac(16, "max_num_reorder_frames")?;
            let buffer = c.ue_najviac(16, "max_dec_frame_buffering")?;
            v.preusporiadanie = Some((preusporiadanie, buffer));
        }
        Ok(v)
    }
}

/// Parametre poradia obrazov (pic_order_cnt_type).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypPoc {
    /// typ 0: log2_max_pic_order_cnt_lsb
    Lsb { log2_max_lsb: u32 },
    /// typ 1: cyklus posunov referenčných snímok
    Cyklus { vzdy_nula: bool, posun_nereferencneho: i32, posun_spodneho_pola: i32, posuny: Vec<i32> },
    /// typ 2: poradie = poradie dekódovania
    Dekodovanie,
}

/// Profily s rozšírenou syntaxou SPS (chroma_format_idc, hĺbky, matice) – 7.3.2.1.1.
fn rozsireny_profil(profil: u8) -> bool {
    matches!(profil, 100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128 | 138 | 139 | 134 | 135)
}

/// Sekvenčná parametrická sada (7.3.2.1.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sps {
    pub profil: u8,
    /// constraint_set0_flag … constraint_set5_flag (bit 0 = set0)
    pub obmedzenia: u8,
    pub uroven: u8,
    pub id: u32,
    /// 0 = len jas, 1 = 4:2:0, 2 = 4:2:2, 3 = 4:4:4
    pub chroma_format_idc: u32,
    pub oddelene_roviny_farby: bool,
    pub bity_jasu: u32,
    pub bity_farby: u32,
    /// qpprime_y_zero_transform_bypass_flag
    pub bezstratovy_qp0: bool,
    /// matice zo SPS (`None` = ploché)
    pub matice: Option<Matice>,
    pub log2_max_frame_num: u32,
    pub poc: TypPoc,
    pub max_referencii: u32,
    /// gaps_in_frame_num_value_allowed_flag
    pub medzery_frame_num: bool,
    pub sirka_mb: u32,
    /// PicHeightInMapUnits
    pub vyska_jednotiek: u32,
    /// frame_mbs_only_flag
    pub len_snimky: bool,
    /// mb_adaptive_frame_field_flag (MBAFF)
    pub mbaff: bool,
    pub priama_8x8: bool,
    /// orezanie v jednotkách vzoriek jasu: vľavo, vpravo, hore, dole
    pub orezanie: [u32; 4],
    pub vui: Option<Vui>,
}

impl Sps {
    pub fn citaj(rbsp: &[u8]) -> Vysledok<Sps> {
        let mut c = Citac::novy(rbsp);
        let profil = c.u(8)? as u8;
        // constraint_set0_flag … constraint_set5_flag a 2 rezervované bity → bit i = constraint_set{i}_flag
        let b = c.u(8)? as u8;
        let obmedzenia = (0..6).fold(0u8, |a, i| a | (((b >> (7 - i)) & 1) << i));
        let uroven = c.u(8)? as u8;
        let id = c.ue_najviac(31, "seq_parameter_set_id")?;
        let (mut chroma_format_idc, mut oddelene, mut bity_jasu, mut bity_farby, mut bezstratovy, mut matice) =
            (1, false, 8, 8, false, None);
        if rozsireny_profil(profil) {
            chroma_format_idc = c.ue_najviac(3, "chroma_format_idc")?;
            if chroma_format_idc == 3 {
                oddelene = c.bit()?;
            }
            bity_jasu = 8 + c.ue_najviac(6, "bit_depth_luma_minus8")?;
            bity_farby = 8 + c.ue_najviac(6, "bit_depth_chroma_minus8")?;
            bezstratovy = c.bit()?;
            if c.bit()? {
                let pocet = if chroma_format_idc != 3 { 8 } else { 12 };
                matice = Some(citaj_matice(&mut c, pocet, None)?);
            }
        }
        let log2_max_frame_num = 4 + c.ue_najviac(12, "log2_max_frame_num_minus4")?;
        let poc = match c.ue_najviac(2, "pic_order_cnt_type")? {
            0 => TypPoc::Lsb { log2_max_lsb: 4 + c.ue_najviac(12, "log2_max_pic_order_cnt_lsb_minus4")? },
            1 => {
                let vzdy_nula = c.bit()?;
                let posun_nereferencneho = c.se()?;
                let posun_spodneho_pola = c.se()?;
                let n = c.ue_najviac(255, "num_ref_frames_in_pic_order_cnt_cycle")?;
                let posuny = (0..n).map(|_| c.se()).collect::<Vysledok<Vec<_>>>()?;
                TypPoc::Cyklus { vzdy_nula, posun_nereferencneho, posun_spodneho_pola, posuny }
            }
            _ => TypPoc::Dekodovanie,
        };
        let max_referencii = c.ue_najviac(16, "max_num_ref_frames")?;
        let medzery_frame_num = c.bit()?;
        let sirka_mb = 1 + c.ue_najviac(1023, "pic_width_in_mbs_minus1")?;
        let vyska_jednotiek = 1 + c.ue_najviac(1023, "pic_height_in_map_units_minus1")?;
        let len_snimky = c.bit()?;
        let mbaff = !len_snimky && c.bit()?;
        let priama_8x8 = c.bit()?;
        let mut orezanie = [0u32; 4];
        if c.bit()? {
            // CropUnitX/Y (7-19 až 7-22): pri 4:2:0 2 a 2·(2 − frame_mbs_only_flag)
            let farba = if oddelene { 0 } else { chroma_format_idc };
            let (sx, sy) = match farba {
                1 => (2, 2),
                2 => (2, 1),
                _ => (1, 1),
            };
            let sy = sy * (2 - u32::from(len_snimky));
            for (i, o) in orezanie.iter_mut().enumerate() {
                *o = c.ue_najviac(1 << 16, "frame_crop_offset")? * if i < 2 { sx } else { sy };
            }
        }
        let vui = if c.bit()? { Some(Vui::citaj(&mut c)?) } else { None };
        let s = Sps {
            profil,
            obmedzenia,
            uroven,
            id,
            chroma_format_idc,
            oddelene_roviny_farby: oddelene,
            bity_jasu,
            bity_farby,
            bezstratovy_qp0: bezstratovy,
            matice,
            log2_max_frame_num,
            poc,
            max_referencii,
            medzery_frame_num,
            sirka_mb,
            vyska_jednotiek,
            len_snimky,
            mbaff,
            priama_8x8,
            orezanie,
            vui,
        };
        if s.orezanie[0] + s.orezanie[1] >= s.sirka() || s.orezanie[2] + s.orezanie[3] >= s.vyska() {
            return Err(chyba("orezanie väčšie ako obraz"));
        }
        Ok(s)
    }

    /// ChromaArrayType (0 pri oddelených rovinách farby alebo len jase).
    pub fn typ_farby(&self) -> u32 {
        if self.oddelene_roviny_farby { 0 } else { self.chroma_format_idc }
    }

    /// FrameHeightInMbs.
    pub fn vyska_mb(&self) -> u32 {
        self.vyska_jednotiek * (2 - u32::from(self.len_snimky))
    }

    /// Šírka dekódovaného obrazu (vzorky jasu, pred orezaním).
    pub fn sirka(&self) -> u32 {
        self.sirka_mb * 16
    }

    /// Výška dekódovanej snímky (vzorky jasu, pred orezaním).
    pub fn vyska(&self) -> u32 {
        self.vyska_mb() * 16
    }

    /// MaxFrameNum.
    pub fn max_frame_num(&self) -> u32 {
        1 << self.log2_max_frame_num
    }

    /// Veľkosť pamäte obrazov v snímkach (max_dec_frame_buffering z VUI, inak MaxDpbFrames podľa úrovne – A.3.1).
    pub fn velkost_dpb(&self) -> u32 {
        if let Some((_, b)) = self.vui.as_ref().and_then(|v| v.preusporiadanie) {
            return b.max(self.max_referencii).max(1);
        }
        // MaxDpbMbs podľa tab. A-1
        let max_dpb_mbs: u32 = match self.uroven {
            9 | 10 => 396,
            11 if self.obmedzenia & 0b1000 != 0 && self.profil != 100 => 396, // úroveň 1b
            11 => 900,
            12 | 13 | 20 => 2376,
            21 => 4752,
            22 | 30 => 8100,
            31 => 18000,
            32 => 20480,
            40 | 41 => 32768,
            42 => 34816,
            50 => 110400,
            51 | 52 => 184320,
            _ => 696320,
        };
        (max_dpb_mbs / (self.sirka_mb * self.vyska_mb()).max(1)).clamp(1, 16).max(self.max_referencii)
    }
}

/// Skupiny rezov (FMO, len profil Baseline) – mapa sa zatiaľ nepoužíva; dekodér ich odmietne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkupinyRezov {
    pub pocet: u32,
    pub typ_mapy: u32,
    /// SliceGroupChangeRate (typy 3–5)
    pub rychlost_zmeny: u32,
}

/// Obrazová parametrická sada (7.3.2.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pps {
    pub id: u32,
    pub sps_id: u32,
    /// entropy_coding_mode_flag (CABAC)
    pub cabac: bool,
    /// bottom_field_pic_order_in_frame_present_flag
    pub poc_spodneho_pola: bool,
    pub skupiny_rezov: Option<SkupinyRezov>,
    /// num_ref_idx_l0/l1_default_active_minus1 + 1
    pub referencii: [u32; 2],
    pub vazena_predikcia: bool,
    /// weighted_bipred_idc
    pub vazena_bipredikcia: u32,
    /// 26 + pic_init_qp_minus26
    pub qp: i32,
    pub qs: i32,
    /// chroma_qp_index_offset a second_chroma_qp_index_offset (Cb, Cr)
    pub posun_qp_farby: [i32; 2],
    pub riadenie_odblokovania: bool,
    pub obmedzena_intra: bool,
    pub redundantne: bool,
    pub transformacia_8x8: bool,
    /// matice z PPS (pravidlo B voči SPS); `None` = matice SPS
    pub matice: Option<Matice>,
}

impl Pps {
    /// `sps` – vyhľadanie SPS podľa id (počet matíc závisí od chroma_format_idc, pravidlo B od matíc SPS).
    pub fn citaj<'a>(rbsp: &[u8], sps: impl Fn(u32) -> Option<&'a Sps>) -> Vysledok<Pps> {
        let mut c = Citac::novy(rbsp);
        let id = c.ue_najviac(255, "pic_parameter_set_id")?;
        let sps_id = c.ue_najviac(31, "seq_parameter_set_id")?;
        let cabac = c.bit()?;
        let poc_spodneho_pola = c.bit()?;
        let pocet_skupin = 1 + c.ue_najviac(7, "num_slice_groups_minus1")?;
        let mut skupiny_rezov = None;
        if pocet_skupin > 1 {
            let typ_mapy = c.ue_najviac(6, "slice_group_map_type")?;
            let mut rychlost_zmeny = 1;
            match typ_mapy {
                0 => {
                    for _ in 0..pocet_skupin {
                        c.ue()?; // run_length_minus1
                    }
                }
                2 => {
                    for _ in 0..pocet_skupin - 1 {
                        c.ue()?; // top_left
                        c.ue()?; // bottom_right
                    }
                }
                3..=5 => {
                    c.bit()?; // slice_group_change_direction_flag
                    rychlost_zmeny = 1 + c.ue()?;
                }
                6 => {
                    let jednotiek = 1 + c.ue()?;
                    let bitov = 32 - (pocet_skupin - 1).leading_zeros();
                    for _ in 0..jednotiek {
                        c.u(bitov)?;
                    }
                }
                _ => {}
            }
            skupiny_rezov = Some(SkupinyRezov { pocet: pocet_skupin, typ_mapy, rychlost_zmeny });
        }
        let referencii = [
            1 + c.ue_najviac(31, "num_ref_idx_l0_default")?,
            1 + c.ue_najviac(31, "num_ref_idx_l1_default")?,
        ];
        let vazena_predikcia = c.bit()?;
        let vazena_bipredikcia = c.u(2)?;
        if vazena_bipredikcia > 2 {
            return Err(chyba("weighted_bipred_idc = 3"));
        }
        let qp = 26 + c.se_rozsah(-26 - 48, 25, "pic_init_qp_minus26")?;
        let qs = 26 + c.se_rozsah(-26, 25, "pic_init_qs_minus26")?;
        let cb = c.se_rozsah(-12, 12, "chroma_qp_index_offset")?;
        let riadenie_odblokovania = c.bit()?;
        let obmedzena_intra = c.bit()?;
        let redundantne = c.bit()?;
        let (mut transformacia_8x8, mut matice, mut cr) = (false, None, cb);
        if c.dalsie_data() {
            transformacia_8x8 = c.bit()?;
            if c.bit()? {
                let s = sps(sps_id);
                let farba = s.map_or(1, |s| s.chroma_format_idc);
                let pocet = 6 + if farba != 3 { 2 } else { 6 } * usize::from(transformacia_8x8);
                // pravidlo B: chýbajúce matice z SPS (alebo ploché, ak SPS matice nemá – vtedy pravidlo A)
                let zaloha = s.and_then(|s| s.matice.as_ref());
                matice = Some(citaj_matice(&mut c, pocet, zaloha)?);
            }
            cr = c.se_rozsah(-12, 12, "second_chroma_qp_index_offset")?;
        }
        Ok(Pps {
            id,
            sps_id,
            cabac,
            poc_spodneho_pola,
            skupiny_rezov,
            referencii,
            vazena_predikcia,
            vazena_bipredikcia,
            qp,
            qs,
            posun_qp_farby: [cb, cr],
            riadenie_odblokovania,
            obmedzena_intra,
            redundantne,
            transformacia_8x8,
            matice,
        })
    }
}
