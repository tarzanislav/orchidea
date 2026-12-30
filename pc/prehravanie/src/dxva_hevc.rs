// SPDX-License-Identifier: Apache-2.0
//! **HEVC pre dekodér grafickej karty** (DXVA) z obrazu, ktorý pripravil balík `hevc` – tá istá príprava, akú
//! používajú krabičky s hardvérovým dekodérom.
//!
//! Rozloženie štruktúr určuje rozhranie Windows; skúšky ho porovnávajú s číslami z prekladača jazyka C. Polia majú
//! význam prvkov syntaxe normy ITU-T H.265; ostatné opisuje „DirectX Video Acceleration Specification for HEVC“
//! (Microsoft).

use orchidea_hevc::v4l2::{
    self as v, DPB_ENTRY_LONG_TERM_REFERENCE, MaticaV4l2, ObrazV4l2, diagonalny_prechod,
};

/// Neobsadená položka zoznamu.
const NIC: u8 = 0xff;
/// `slice_type` rezu I
const REZ_I: u8 = 2;

/// `DXVA_PicParams_HEVC`
#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct ObrazHevc {
    sirka_min_cb: u16,
    vyska_min_cb: u16,
    format: u16,
    aktualny: u8,
    max_dpb_1: u8,
    log2_min_cb_3: u8,
    log2_rozdiel_cb: u8,
    log2_min_tb_2: u8,
    log2_rozdiel_tb: u8,
    hlbka_inter: u8,
    hlbka_intra: u8,
    sad_kratkodobych: u8,
    dlhodobych_v_sps: u8,
    ref_l0_1: u8,
    ref_l1_1: u8,
    qp_26: i8,
    delty_zdrojovej_sady: u8,
    bity_sady_v_reze: u16,
    rezerva_2: u16,
    nastroje: u32,
    vlastnosti: u32,
    qp_cb: i8,
    qp_cr: i8,
    stlpcov_1: u8,
    riadkov_1: u8,
    sirky_1: [u16; 19],
    vysky_1: [u16; 21],
    hlbka_qp_delta: u8,
    beta_2: i8,
    tc_2: i8,
    log2_spajanie_2: u8,
    poc: i32,
    referencie: [u8; 15],
    rezerva_5: u8,
    poc_referencii: [i32; 15],
    st_pred: [u8; 8],
    st_po: [u8; 8],
    lt: [u8; 8],
    rezerva_6: u16,
    rezerva_7: u16,
    cislo: u32,
}

/// `DXVA_Qmatrix_HEVC`
#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct MaticeHevc {
    m4: [[u8; 16]; 6],
    m8: [[u8; 64]; 6],
    m16: [[u8; 64]; 6],
    m32: [[u8; 64]; 2],
    dc16: [u8; 6],
    dc32: [u8; 2],
}

/// Bity `format`, `nastroje` a `vlastnosti` v poradí štruktúry.
mod bit {
    pub const BEZ_PREUSPORIADANIA: u16 = 1 << 13;
    // nastroje: príznaky SPS a PPS na svojich miestach
    pub const MATICE: u32 = 1;
    pub const AMP: u32 = 1 << 1;
    pub const SAO: u32 = 1 << 2;
    pub const PCM: u32 = 1 << 3;
    pub const PCM_JAS: u32 = 4;
    pub const PCM_FARBA: u32 = 8;
    pub const PCM_MIN: u32 = 12;
    pub const PCM_ROZDIEL: u32 = 14;
    pub const PCM_BEZ_FILTRA: u32 = 1 << 16;
    pub const DLHODOBE: u32 = 1 << 17;
    pub const TMVP: u32 = 1 << 18;
    pub const SILNE_VYHLADENIE: u32 = 1 << 19;
    pub const ZAVISLE_REZY: u32 = 1 << 20;
    pub const PRIZNAK_VYSTUPU: u32 = 1 << 21;
    pub const BITY_NAVYSE: u32 = 22;
    pub const SKRYTE_ZNAMIENKA: u32 = 1 << 25;
    pub const CABAC_INIT: u32 = 1 << 26;
    // vlastnosti obrazu
    pub const IRAP: u32 = 1 << 16;
    pub const IDR: u32 = 1 << 17;
    pub const LEN_VNUTRO: u32 = 1 << 18;
}

/// Príznaky PPS v poradí, v akom idú v `vlastnosti` od najnižšieho bitu.
const VLASTNOSTI_PPS: [u64; 16] = [
    v::PPS_FLAG_CONSTRAINED_INTRA_PRED,
    v::PPS_FLAG_TRANSFORM_SKIP_ENABLED,
    v::PPS_FLAG_CU_QP_DELTA_ENABLED,
    v::PPS_FLAG_PPS_SLICE_CHROMA_QP_OFFSETS_PRESENT,
    v::PPS_FLAG_WEIGHTED_PRED,
    v::PPS_FLAG_WEIGHTED_BIPRED,
    v::PPS_FLAG_TRANSQUANT_BYPASS_ENABLED,
    v::PPS_FLAG_TILES_ENABLED,
    v::PPS_FLAG_ENTROPY_CODING_SYNC_ENABLED,
    v::PPS_FLAG_UNIFORM_SPACING,
    v::PPS_FLAG_LOOP_FILTER_ACROSS_TILES_ENABLED,
    v::PPS_FLAG_PPS_LOOP_FILTER_ACROSS_SLICES_ENABLED,
    v::PPS_FLAG_DEBLOCKING_FILTER_OVERRIDE_ENABLED,
    v::PPS_FLAG_PPS_DISABLE_DEBLOCKING_FILTER,
    v::PPS_FLAG_LISTS_MODIFICATION_PRESENT,
    v::PPS_FLAG_SLICE_SEGMENT_HEADER_EXTENSION_PRESENT,
];

fn nastroje(o: &ObrazV4l2) -> u32 {
    let (s, p) = (&o.parametre.sps, &o.parametre.pps);
    let sps = |f: u64, b: u32| if s.flags & f != 0 { b } else { 0 };
    let pps = |f: u64, b: u32| if p.flags & f != 0 { b } else { 0 };
    sps(v::SPS_FLAG_SCALING_LIST_ENABLED, bit::MATICE)
        | sps(v::SPS_FLAG_AMP_ENABLED, bit::AMP)
        | sps(v::SPS_FLAG_SAMPLE_ADAPTIVE_OFFSET, bit::SAO)
        | sps(v::SPS_FLAG_PCM_ENABLED, bit::PCM)
        | u32::from(s.pcm_sample_bit_depth_luma_minus1 & 15) << bit::PCM_JAS
        | u32::from(s.pcm_sample_bit_depth_chroma_minus1 & 15) << bit::PCM_FARBA
        | u32::from(s.log2_min_pcm_luma_coding_block_size_minus3 & 3) << bit::PCM_MIN
        | u32::from(s.log2_diff_max_min_pcm_luma_coding_block_size & 3) << bit::PCM_ROZDIEL
        | sps(v::SPS_FLAG_PCM_LOOP_FILTER_DISABLED, bit::PCM_BEZ_FILTRA)
        | sps(v::SPS_FLAG_LONG_TERM_REF_PICS_PRESENT, bit::DLHODOBE)
        | sps(v::SPS_FLAG_SPS_TEMPORAL_MVP_ENABLED, bit::TMVP)
        | sps(v::SPS_FLAG_STRONG_INTRA_SMOOTHING_ENABLED, bit::SILNE_VYHLADENIE)
        | pps(v::PPS_FLAG_DEPENDENT_SLICE_SEGMENT_ENABLED, bit::ZAVISLE_REZY)
        | pps(v::PPS_FLAG_OUTPUT_FLAG_PRESENT, bit::PRIZNAK_VYSTUPU)
        | u32::from(p.num_extra_slice_header_bits & 7) << bit::BITY_NAVYSE
        | pps(v::PPS_FLAG_SIGN_DATA_HIDING_ENABLED, bit::SKRYTE_ZNAMIENKA)
        | pps(v::PPS_FLAG_CABAC_INIT_PRESENT, bit::CABAC_INIT)
}

/// Parametre obrazu. `miesto` dá poradie snímky v poli textúr; `cislo` je nenulové poradové číslo obrazu.
/// `None`, keď aktuálna snímka miesto nemá.
pub fn obraz_hevc(o: &ObrazV4l2, miesto: impl Fn(u64) -> Option<u8>, cislo: u32) -> Option<ObrazHevc> {
    let (s, p, d) = (&o.parametre.sps, &o.parametre.pps, &o.parametre.dekodovanie);
    let log2_min_cb = u32::from(s.log2_min_luma_coding_block_size_minus3) + 3;
    let format = u16::from(s.chroma_format_idc & 3)
        | u16::from(s.flags & v::SPS_FLAG_SEPARATE_COLOUR_PLANE != 0) << 2
        | u16::from(s.bit_depth_luma_minus8 & 7) << 3
        | u16::from(s.bit_depth_chroma_minus8 & 7) << 6
        | u16::from(s.log2_max_pic_order_cnt_lsb_minus4 & 15) << 9
        | if s.sps_max_num_reorder_pics == 0 { bit::BEZ_PREUSPORIADANIA } else { 0 };
    let mut vlastnosti = 0;
    for (i, f) in VLASTNOSTI_PPS.iter().enumerate() {
        vlastnosti |= u32::from(p.flags & f != 0) << i;
    }
    if d.flags & v::DECODE_FLAG_IRAP_PIC != 0 {
        vlastnosti |= bit::IRAP;
    }
    if d.flags & v::DECODE_FLAG_IDR_PIC != 0 {
        vlastnosti |= bit::IDR;
    }
    if o.parametre.rezy.iter().all(|r| r.slice_type == REZ_I) {
        vlastnosti |= bit::LEN_VNUTRO;
    }
    // poradie v `dpb` ostáva, preto naň ukazujú aj sady referencií
    let mut referencie = [NIC; 15];
    let mut poc_referencii = [0; 15];
    for (i, r) in d.dpb.iter().take(usize::from(d.num_active_dpb_entries).min(15)).enumerate() {
        let Some(m) = miesto(r.timestamp) else { continue };
        referencie[i] = (m & 0x7f) | u8::from(r.flags & DPB_ENTRY_LONG_TERM_REFERENCE != 0) << 7;
        poc_referencii[i] = r.pic_order_cnt_val;
    }
    // sada smie ukazovať len na obsadené položky a medzi nimi nesmie byť medzera
    let sada = |z: &[u8], n: u8| -> [u8; 8] {
        let obsadena = |r: &&u8| referencie.get(usize::from(**r)).is_some_and(|&m| m != NIC);
        let mut platne = z.iter().take(usize::from(n)).filter(obsadena);
        std::array::from_fn(|_| platne.next().copied().unwrap_or(NIC))
    };
    Some(ObrazHevc {
        sirka_min_cb: s.pic_width_in_luma_samples >> log2_min_cb,
        vyska_min_cb: s.pic_height_in_luma_samples >> log2_min_cb,
        format,
        aktualny: miesto(o.id)? & 0x7f,
        max_dpb_1: s.sps_max_dec_pic_buffering_minus1,
        log2_min_cb_3: s.log2_min_luma_coding_block_size_minus3,
        log2_rozdiel_cb: s.log2_diff_max_min_luma_coding_block_size,
        log2_min_tb_2: s.log2_min_luma_transform_block_size_minus2,
        log2_rozdiel_tb: s.log2_diff_max_min_luma_transform_block_size,
        hlbka_inter: s.max_transform_hierarchy_depth_inter,
        hlbka_intra: s.max_transform_hierarchy_depth_intra,
        sad_kratkodobych: s.num_short_term_ref_pic_sets,
        dlhodobych_v_sps: s.num_long_term_ref_pics_sps,
        ref_l0_1: p.num_ref_idx_l0_default_active_minus1,
        ref_l1_1: p.num_ref_idx_l1_default_active_minus1,
        qp_26: p.init_qp_minus26,
        delty_zdrojovej_sady: d.num_delta_pocs_of_ref_rps_idx,
        bity_sady_v_reze: d.short_term_ref_pic_set_size,
        rezerva_2: 0,
        nastroje: nastroje(o),
        vlastnosti,
        qp_cb: p.pps_cb_qp_offset,
        qp_cr: p.pps_cr_qp_offset,
        stlpcov_1: p.num_tile_columns_minus1,
        riadkov_1: p.num_tile_rows_minus1,
        sirky_1: std::array::from_fn(|i| u16::from(p.column_width_minus1[i])),
        vysky_1: std::array::from_fn(|i| u16::from(p.row_height_minus1[i])),
        hlbka_qp_delta: p.diff_cu_qp_delta_depth,
        beta_2: p.pps_beta_offset_div2,
        tc_2: p.pps_tc_offset_div2,
        log2_spajanie_2: p.log2_parallel_merge_level_minus2,
        poc: d.pic_order_cnt_val,
        referencie,
        rezerva_5: 0,
        poc_referencii,
        st_pred: sada(&d.poc_st_curr_before, d.num_poc_st_curr_before),
        st_po: sada(&d.poc_st_curr_after, d.num_poc_st_curr_after),
        lt: sada(&d.poc_lt_curr, d.num_poc_lt_curr),
        rezerva_6: 0,
        rezerva_7: 0,
        cislo,
    })
}

/// Matice kvantovania v poradí, v akom idú v toku (uhlopriečne, `ScalingList` normy); príprava ich dáva po riadkoch.
/// Posielajú sa, len keď ich tok používa.
pub fn matice_hevc(m: &MaticaV4l2) -> MaticeHevc {
    let (d4, d8) = (diagonalny_prechod(4), diagonalny_prechod(8));
    let m4 = |z: &[u8; 16]| std::array::from_fn(|i| z[d4[i].1 * 4 + d4[i].0]);
    let m8 = |z: &[u8; 64]| std::array::from_fn(|i| z[d8[i].1 * 8 + d8[i].0]);
    MaticeHevc {
        m4: m.scaling_list_4x4.each_ref().map(m4),
        m8: m.scaling_list_8x8.each_ref().map(m8),
        m16: m.scaling_list_16x16.each_ref().map(m8),
        m32: m.scaling_list_32x32.each_ref().map(m8),
        dc16: m.scaling_list_dc_coef_16x16,
        dc32: m.scaling_list_dc_coef_32x32,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod skusky {
    use super::*;
    use crate::dxva::Bajty;
    use orchidea_hevc::nal::jednotky_annex_b;
    use orchidea_hevc::v4l2::{PripravaV4l2, UdalostV4l2};
    use std::mem::offset_of;

    /// Skrytý obraz (súbor po strihu) má v hlavičke rezu bit navyše. Karta hlavičku číta sama, musí o ňom vedieť.
    #[test]
    fn skryty_obraz_ma_priznak_vystupu() {
        use orchidea_media::zdroj::PametovyZdroj;
        let subor = include_bytes!("../skusky/strih/hevc.mkv");
        let k =
            orchidea_media::otvor(std::sync::Arc::new(PametovyZdroj::novy(&subor[..])), Default::default())
                .unwrap();
        let mut p =
            orchidea_media::prehravanie::Prehravanie::otvor(k, &Default::default(), &Default::default())
                .unwrap();
        let (mut pr, mut skrytych, mut vidno) = (PripravaV4l2::nova(), 0, 0);
        while let Some(x) = p.dalsi_paket_videa().unwrap() {
            let mut u: Vec<_> =
                jednotky_annex_b(&x.data).iter().flat_map(|n| pr.nal_s_id(n, x.id).unwrap()).collect();
            u.extend(pr.koniec_paketu());
            for o in u.iter().filter_map(|u| if let UdalostV4l2::Dekoduj(o) = u { Some(o) } else { None }) {
                let priznak = obraz_hevc(o, |_| Some(0), 1).unwrap().nastroje & bit::PRIZNAK_VYSTUPU != 0;
                assert_eq!(priznak, !o.vystup);
                *(if o.vystup { &mut vidno } else { &mut skrytych }) += 1;
            }
        }
        assert_eq!((vidno, skrytych), (148, 188));
    }

    /// Čísla z `sizeof` a `offsetof` prekladača C nad systémovou hlavičkou.
    #[test]
    fn rozlozenie_ako_v_jazyku_c() {
        assert_eq!((size_of::<ObrazHevc>(), size_of::<MaticeHevc>()), (232, 1000));
        assert_eq!(offset_of!(ObrazHevc, format), 4);
        assert_eq!(offset_of!(ObrazHevc, aktualny), 6);
        assert_eq!(offset_of!(ObrazHevc, qp_26), 18);
        assert_eq!(offset_of!(ObrazHevc, bity_sady_v_reze), 20);
        assert_eq!(offset_of!(ObrazHevc, nastroje), 24);
        assert_eq!(offset_of!(ObrazHevc, vlastnosti), 28);
        assert_eq!(offset_of!(ObrazHevc, qp_cb), 32);
        assert_eq!(offset_of!(ObrazHevc, sirky_1), 36);
        assert_eq!(offset_of!(ObrazHevc, vysky_1), 74);
        assert_eq!(offset_of!(ObrazHevc, hlbka_qp_delta), 116);
        assert_eq!(offset_of!(ObrazHevc, poc), 120);
        assert_eq!(offset_of!(ObrazHevc, referencie), 124);
        assert_eq!(offset_of!(ObrazHevc, poc_referencii), 140);
        assert_eq!(offset_of!(ObrazHevc, st_pred), 200);
        assert_eq!(offset_of!(ObrazHevc, lt), 216);
        assert_eq!(offset_of!(ObrazHevc, cislo), 228);
        // bity: hodnoty z prekladača C
        assert_eq!(bit::BEZ_PREUSPORIADANIA, 0x2000);
        assert_eq!((bit::MATICE, bit::PCM, 1 << bit::PCM_JAS, 1 << bit::PCM_FARBA), (0x1, 0x8, 0x10, 0x100));
        assert_eq!(
            (1 << bit::PCM_MIN, 1 << bit::PCM_ROZDIEL, bit::PCM_BEZ_FILTRA),
            (0x1000, 0x4000, 0x10000)
        );
        assert_eq!((bit::DLHODOBE, bit::ZAVISLE_REZY, 1 << bit::BITY_NAVYSE), (0x20000, 0x100000, 0x400000));
        assert_eq!((bit::SKRYTE_ZNAMIENKA, bit::CABAC_INIT), (0x200_0000, 0x400_0000));
        assert_eq!((bit::IRAP, bit::IDR, bit::LEN_VNUTRO), (0x10000, 0x20000, 0x40000));
        let miesto = |f| VLASTNOSTI_PPS.iter().position(|&x| x == f);
        assert_eq!(miesto(v::PPS_FLAG_UNIFORM_SPACING), Some(9));
        assert_eq!(miesto(v::PPS_FLAG_DEBLOCKING_FILTER_OVERRIDE_ENABLED), Some(12));
        assert_eq!(miesto(v::PPS_FLAG_SLICE_SEGMENT_HEADER_EXTENSION_PRESENT), Some(15));
    }

    fn obrazy(tok: &[u8]) -> Vec<ObrazV4l2> {
        let (mut p, mut u) = (PripravaV4l2::nova(), Vec::new());
        for (i, n) in jednotky_annex_b(tok).into_iter().enumerate() {
            u.extend(p.nal_s_id(n, i as u64).unwrap());
        }
        u.extend(p.koniec());
        u.into_iter().filter_map(|u| if let UdalostV4l2::Dekoduj(o) = u { Some(*o) } else { None }).collect()
    }

    #[test]
    fn parametre_zo_skutocneho_toku() {
        // 64 × 48, x265 s obrazmi B a maticami kvantovania
        let o = obrazy(include_bytes!("../skusky/mini.265"));
        assert!(o.len() > 4);
        let ids: Vec<u64> = o.iter().map(|o| o.id).collect();
        let m = |id: u64| ids.iter().position(|&x| x == id).map(|i| i as u8 + 3);
        let p = obraz_hevc(&o[0], m, 1).unwrap();
        let (s, vyska, vlastnosti) = (p.sirka_min_cb, p.vyska_min_cb, p.vlastnosti);
        assert_eq!((s, vyska, p.aktualny), (8, 6, 3), "najmenší blok 8 × 8");
        assert_eq!(
            vlastnosti & (bit::IRAP | bit::IDR | bit::LEN_VNUTRO),
            bit::IRAP | bit::IDR | bit::LEN_VNUTRO
        );
        assert_eq!((p.referencie, p.st_pred), ([NIC; 15], [NIC; 8]));
        assert_eq!(p.bajty().len(), 232);

        // každý ďalší obraz: sady ukazujú na referencie so správnym POC (pred menším, po väčším)
        let mut zo_zadu = 0;
        for x in &o[1..] {
            let p = obraz_hevc(x, m, 2).unwrap();
            let (poc, pocy) = (p.poc, p.poc_referencii);
            for (sada, pred) in [(p.st_pred, true), (p.st_po, false)] {
                for r in sada.into_iter().filter(|&r| r != NIC) {
                    assert_ne!(p.referencie[usize::from(r)], NIC);
                    assert_eq!(pocy[usize::from(r)] < poc, pred);
                    zo_zadu += u32::from(!pred);
                }
            }
            assert!(p.st_pred[0] != NIC || p.st_po[0] != NIC);
        }
        assert!(zo_zadu > 0, "tok má obrazy B");
        // snímka bez miesta sa do sád nedostane
        let p = obraz_hevc(&o[1], |id| (id == o[1].id).then_some(0), 2).unwrap();
        assert_eq!((p.referencie, p.st_pred), ([NIC; 15], [NIC; 8]));
    }

    #[test]
    fn matice_v_poradi_toku() {
        let mut m = MaticaV4l2 {
            scaling_list_4x4: [[16; 16]; 6],
            scaling_list_8x8: [[16; 64]; 6],
            scaling_list_16x16: [[16; 64]; 6],
            scaling_list_32x32: [[16; 64]; 2],
            scaling_list_dc_coef_16x16: [1, 2, 3, 4, 5, 6],
            scaling_list_dc_coef_32x32: [7, 8],
        };
        // riadky 4 × 4: 0 1 2 3 / 4 5 6 7 / …; uhlopriečne nahor doprava 0, 4, 1, 8, 5, 2 …
        m.scaling_list_4x4[0] = std::array::from_fn(|i| i as u8);
        let v = matice_hevc(&m);
        assert_eq!(v.m4[0][..6], [0, 4, 1, 8, 5, 2]);
        assert_eq!((v.dc16, v.dc32), ([1, 2, 3, 4, 5, 6], [7, 8]));
        assert_eq!(v.bajty()[999], 8);
    }
}
