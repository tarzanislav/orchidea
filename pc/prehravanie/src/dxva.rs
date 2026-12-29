// SPDX-License-Identifier: Apache-2.0
//! **Údaje pre dekodér grafickej karty** (DXVA) z obrazu pripraveného balíkom `h264`.
//!
//! Rozloženie štruktúr určuje rozhranie Windows; skúšky ho porovnávajú s číslami z prekladača jazyka C. Význam polí,
//! ktoré majú meno prvku syntaxe, dáva norma ITU-T H.264; ostatné „DirectX Video Acceleration Specification for
//! H.264/AVC Decoding“ (Microsoft, 2010). Čísla častí pri poliach sú z tohto dokumentu.

use orchidea_h264::hw::ObrazHw;
use orchidea_h264::parametre::TypPoc;

/// Neobsadená položka zoznamu referencií.
const NIC: u8 = 0xff;
/// Obsadená položka, ktorá nemá plochu (3.2): snímka chýba v toku, ale číslovanie referencií s ňou počíta.
const BEZ_PLOCHY: u8 = 0x7f;
/// `Reserved16Bits`: údaje zodpovedajú konečnej verzii špecifikácie (4.2).
const KONECNA_VERZIA: u16 = 3;
/// Bity v `polia`.
mod bit {
    pub const POLE: u16 = 1;
    pub const MBAFF: u16 = 1 << 1;
    pub const CHROMA: u16 = 4;
    pub const REFERENCNY: u16 = 1 << 6;
    pub const OBMEDZENE_VNUTRO: u16 = 1 << 7;
    pub const VAHY_P: u16 = 1 << 8;
    pub const VAHY_B: u16 = 9;
    pub const MB_ZA_SEBOU: u16 = 1 << 11;
    pub const LEN_SNIMKY: u16 = 1 << 12;
    pub const TRANSFORMACIA_8X8: u16 = 1 << 13;
    pub const B_NAJMENEJ_8X8: u16 = 1 << 14;
    pub const LEN_VNUTRO: u16 = 1 << 15;
}

/// `DXVA_PicParams_H264`
#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct ObrazH264 {
    sirka_mb_1: u16,
    vyska_mb_1: u16,
    aktualny: u8,
    max_referencii: u8,
    polia: u16,
    hlbka_jasu_8: u8,
    hlbka_farby_8: u8,
    rezerva: u16,
    cislo: u32,
    referencie: [u8; 16],
    poc: [i32; 2],
    poc_referencii: [[i32; 2]; 16],
    qs_26: i8,
    posun_qp_cb: i8,
    posun_qp_cr: i8,
    pokracovanie: u8,
    qp_26: i8,
    referencii_l0_1: u8,
    referencii_l1_1: u8,
    rezerva_a: u8,
    cisla_referencii: [u16; 16],
    pouzite_polia: u32,
    neexistuju: u16,
    frame_num: u16,
    log2_frame_num_4: u8,
    typ_poc: u8,
    log2_poc_lsb_4: u8,
    delta_poc_nula: u8,
    priama_8x8: u8,
    cabac: u8,
    poc_spodneho_pola: u8,
    skupin_rezov_1: u8,
    typ_mapy: u8,
    riadenie_odblokovania: u8,
    redundantne: u8,
    rezerva_b: u8,
    zmena_skupiny_1: u16,
    mapa_skupin: [u8; 810],
}

/// `DXVA_Qmatrix_H264`
#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct MaticeH264 {
    m4: [[u8; 16]; 6],
    m8: [[u8; 64]; 2],
}

/// `DXVA_Slice_H264_Short` (rovnaký tvar má `DXVA_Slice_HEVC_Short`)
#[repr(C, packed)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RezKratky {
    zaciatok: u32,
    bajtov: u32,
    rozdelenie: u16,
}

/// Obsah štruktúry ako bajty pre zásobník karty.
pub trait Bajty: Copy {
    fn bajty(&self) -> &[u8]
    where
        Self: Sized;
}

macro_rules! bajty {
    ($($t:ty),*) => {$(
        impl Bajty for $t {
            #[allow(unsafe_code)]
            fn bajty(&self) -> &[u8] {
                // SAFETY: štruktúra je `repr(C, packed)` z celých čísel, nemá medzery ani neplatné hodnoty
                unsafe { std::slice::from_raw_parts((&raw const *self).cast::<u8>(), size_of::<Self>()) }
            }
        }
    )*};
}
bajty!(ObrazH264, MaticeH264, RezKratky, crate::dxva_hevc::ObrazHevc, crate::dxva_hevc::MaticeHevc);

/// Parametre obrazu. `miesto` dá poradie snímky v poli textúr; `cislo` je nenulové poradové číslo obrazu.
/// `None`, keď aktuálna snímka miesto nemá.
pub fn obraz_h264(o: &ObrazHw, miesto: impl Fn(u32) -> Option<u8>, cislo: u32) -> Option<ObrazH264> {
    let (s, p) = (&*o.sps, &*o.pps);
    let zapni = |ano: bool, b: u16| if ano { b } else { 0 };
    let polia = zapni(o.pole.is_some(), bit::POLE)
        | zapni(o.mbaff(), bit::MBAFF)
        | (s.chroma_format_idc as u16 & 3) << bit::CHROMA
        | zapni(o.referencny, bit::REFERENCNY)
        | zapni(p.obmedzena_intra, bit::OBMEDZENE_VNUTRO)
        | zapni(p.vazena_predikcia, bit::VAHY_P)
        | (p.vazena_bipredikcia as u16 & 3) << bit::VAHY_B
        // skupiny rezov ani ľubovoľné poradie rezov príprava neprepustí
        | bit::MB_ZA_SEBOU
        | zapni(s.len_snimky, bit::LEN_SNIMKY)
        | zapni(p.transformacia_8x8, bit::TRANSFORMACIA_8X8)
        // MinLumaBiPredSize8x8 (tab. A-4): od úrovne 3.1
        | zapni(s.uroven >= 31, bit::B_NAJMENEJ_8X8)
        | zapni(o.len_vnutro(), bit::LEN_VNUTRO);
    let mut referencie = [NIC; 16];
    let mut poc_referencii = [[0; 2]; 16];
    let mut cisla_referencii = [0; 16];
    let (mut pouzite_polia, mut neexistuju) = (0, 0);
    let mut i = 0;
    // obsadená položka musí mať aspoň jedno pole „použité ako predloha“ (4.2, poznámky na konci)
    for r in o.referencie.iter().filter(|r| r.polia != [false; 2]) {
        let plocha = if r.neexistuje { Some(BEZ_PLOCHY) } else { miesto(r.id) };
        let Some(m) = plocha else { continue };
        if i == 16 {
            break;
        }
        referencie[i] = (m & 0x7f) | u8::from(r.dlhodoba) << 7;
        // poradie poľa, ktoré už nie je predlohou, musí byť 0
        poc_referencii[i] = std::array::from_fn(|k| if r.polia[k] { r.poc[k] } else { 0 });
        cisla_referencii[i] = r.cislo as u16;
        pouzite_polia |= (u32::from(r.polia[0]) | u32::from(r.polia[1]) << 1) << (2 * i);
        neexistuju |= u16::from(r.neexistuje) << i;
        i += 1;
    }
    let (typ_poc, log2_poc_lsb_4, delta_poc_nula) = match &s.poc {
        TypPoc::Lsb { log2_max_lsb } => (0, log2_max_lsb.saturating_sub(4) as u8, 0),
        TypPoc::Cyklus { vzdy_nula, .. } => (1, 0, u8::from(*vzdy_nula)),
        TypPoc::Dekodovanie => (2, 0, 0),
    };
    Some(ObrazH264 {
        sirka_mb_1: s.sirka_mb.saturating_sub(1) as u16,
        // aj pri poli výška celej snímky
        vyska_mb_1: s.vyska_mb().saturating_sub(1) as u16,
        aktualny: (miesto(o.id)? & 0x7f) | u8::from(o.pole == Some(1)) << 7,
        max_referencii: s.max_referencii as u8,
        polia,
        hlbka_jasu_8: s.bity_jasu.saturating_sub(8) as u8,
        hlbka_farby_8: s.bity_farby.saturating_sub(8) as u8,
        rezerva: KONECNA_VERZIA,
        cislo,
        referencie,
        poc: match o.pole {
            None => o.poc,
            Some(0) => [o.poc[0], 0],
            Some(_) => [0, o.poc[1]],
        },
        poc_referencii,
        qs_26: (p.qs - 26) as i8,
        posun_qp_cb: p.posun_qp_farby[0] as i8,
        posun_qp_cr: p.posun_qp_farby[1] as i8,
        // nasledujúce polia sú platné
        pokracovanie: 1,
        qp_26: (p.qp - 26) as i8,
        referencii_l0_1: p.referencii[0].saturating_sub(1) as u8,
        referencii_l1_1: p.referencii[1].saturating_sub(1) as u8,
        rezerva_a: 0,
        cisla_referencii,
        pouzite_polia,
        neexistuju,
        frame_num: o.frame_num as u16,
        log2_frame_num_4: s.log2_max_frame_num.saturating_sub(4) as u8,
        typ_poc,
        log2_poc_lsb_4,
        delta_poc_nula,
        priama_8x8: u8::from(s.priama_8x8),
        cabac: u8::from(p.cabac),
        poc_spodneho_pola: u8::from(p.poc_spodneho_pola),
        skupin_rezov_1: 0,
        typ_mapy: 0,
        riadenie_odblokovania: u8::from(p.riadenie_odblokovania),
        redundantne: u8::from(p.redundantne),
        rezerva_b: 0,
        zmena_skupiny_1: 0,
        mapa_skupin: [0; 810],
    })
}

/// Matice kvantovania v poradí, v akom sú v toku (cik-cak, 5.2); posielajú sa vždy, ploché majú všade 16.
pub fn matice_h264(o: &ObrazHw) -> MaticeH264 {
    match o.matice() {
        Some(m) => MaticeH264 { m4: m.m4, m8: [m.m8[0], m.m8[1]] },
        None => MaticeH264 { m4: [[16; 16]; 6], m8: [[16; 64]; 2] },
    }
}

/// Zásobník toku má dĺžku v násobkoch toľkoto bajtov, doplnený nulami (6.0).
const ZAROVNANIE: usize = 128;

/// Rezy obrazu za sebou, každý so štartovacím kódom, a ich poloha.
pub fn rezy<'a>(nal: impl Iterator<Item = &'a [u8]>) -> (Vec<u8>, Vec<RezKratky>) {
    let (mut tok, mut v) = (Vec::new(), Vec::new());
    for n in nal {
        let zaciatok = tok.len();
        tok.extend([0, 0, 1]);
        tok.extend(n);
        v.push(RezKratky { zaciatok: zaciatok as u32, bajtov: (tok.len() - zaciatok) as u32, rozdelenie: 0 });
    }
    let vypln = tok.len().next_multiple_of(ZAROVNANIE) - tok.len();
    tok.resize(tok.len() + vypln, 0);
    if let Some(r) = v.last_mut() {
        r.bajtov += vypln as u32;
    }
    (tok, v)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod skusky {
    use super::*;
    use orchidea_h264::hw::{PripravaHw, UdalostHw};
    use std::mem::offset_of;

    /// Čísla z `sizeof` a `offsetof` prekladača C nad systémovou hlavičkou.
    #[test]
    fn rozlozenie_ako_v_jazyku_c() {
        assert_eq!(
            (size_of::<ObrazH264>(), size_of::<MaticeH264>(), size_of::<RezKratky>()),
            (1040, 224, 10)
        );
        assert_eq!(offset_of!(ObrazH264, aktualny), 4);
        assert_eq!(offset_of!(ObrazH264, polia), 6);
        assert_eq!(offset_of!(ObrazH264, hlbka_jasu_8), 8);
        assert_eq!(offset_of!(ObrazH264, rezerva), 10);
        assert_eq!(offset_of!(ObrazH264, cislo), 12);
        assert_eq!(offset_of!(ObrazH264, referencie), 16);
        assert_eq!(offset_of!(ObrazH264, poc), 32);
        assert_eq!(offset_of!(ObrazH264, poc_referencii), 40);
        assert_eq!(offset_of!(ObrazH264, qs_26), 168);
        assert_eq!(offset_of!(ObrazH264, pokracovanie), 171);
        assert_eq!(offset_of!(ObrazH264, qp_26), 172);
        assert_eq!(offset_of!(ObrazH264, cisla_referencii), 176);
        assert_eq!(offset_of!(ObrazH264, pouzite_polia), 208);
        assert_eq!(offset_of!(ObrazH264, neexistuju), 212);
        assert_eq!(offset_of!(ObrazH264, frame_num), 214);
        assert_eq!(offset_of!(ObrazH264, log2_frame_num_4), 216);
        assert_eq!(offset_of!(ObrazH264, skupin_rezov_1), 223);
        assert_eq!(offset_of!(ObrazH264, zmena_skupiny_1), 228);
        assert_eq!(offset_of!(ObrazH264, mapa_skupin), 230);
        // bity: hodnoty wBitFields z prekladača C
        assert_eq!((bit::POLE, bit::MBAFF, 3 << bit::CHROMA, bit::REFERENCNY), (0x1, 0x2, 0x30, 0x40));
        assert_eq!((bit::OBMEDZENE_VNUTRO, bit::VAHY_P, 3 << bit::VAHY_B), (0x80, 0x100, 0x600));
        assert_eq!((bit::MB_ZA_SEBOU, bit::LEN_SNIMKY, bit::TRANSFORMACIA_8X8), (0x800, 0x1000, 0x2000));
        assert_eq!((bit::B_NAJMENEJ_8X8, bit::LEN_VNUTRO), (0x4000, 0x8000));
    }

    fn obrazy(tok: &[u8]) -> Vec<ObrazHw> {
        let (mut p, mut u) = (PripravaHw::nova(), Vec::new());
        for n in orchidea_hevc::nal::jednotky_annex_b(tok) {
            assert!(p.nal(n, 0, &mut u).is_ok());
        }
        p.koniec(&mut u);
        u.into_iter().filter_map(|u| if let UdalostHw::Dekoduj(o) = u { Some(*o) } else { None }).collect()
    }

    #[test]
    fn parametre_zo_skutocneho_toku() {
        let o = obrazy(include_bytes!("../../../h264-dekoder/skusky/mini_h.264"));
        assert!(o.len() > 2);
        // miesta naschvál posunuté, aby sa nepomýlili s identifikátormi
        let m = |id: u32| Some(id as u8 + 5);
        let p = obraz_h264(&o[0], m, 1).unwrap();
        let (polia, referencie, pouzite) = (p.polia, p.referencie, p.pouzite_polia);
        assert_eq!(p.aktualny, 5);
        assert_ne!(polia & bit::LEN_VNUTRO, 0);
        assert_eq!((referencie, pouzite), ([NIC; 16], 0), "prvý obraz nemá na čo odkazovať");
        let o1 = &o[1];
        let p = obraz_h264(o1, m, 2).unwrap();
        let (polia, cisla, pouzite) = (p.polia, p.cisla_referencii, p.pouzite_polia);
        assert_eq!(polia & bit::LEN_VNUTRO, 0);
        assert_eq!((p.aktualny, p.referencie[0], p.referencie[1]), (6, 5, NIC));
        assert_eq!((cisla[0], pouzite), (0, 0b11));
        assert_eq!({ p.frame_num }, o1.frame_num as u16);
        assert_eq!(obraz_h264(o1, |_| None, 2).map(|p| p.aktualny), None);
        assert_eq!(p.bajty().len(), 1040);
        assert_eq!(p.bajty()[0], (o1.sps.sirka_mb - 1) as u8);
    }

    /// Predloha s jedným použitým poľom, chýbajúca snímka a snímka, ktorá už predlohou nie je.
    #[test]
    fn neuplne_predlohy() {
        let o = obrazy(include_bytes!("../../../h264-dekoder/skusky/mini_h.264"));
        let mut x = o[1].clone();
        let r = x.referencie[0];
        x.referencie = vec![r; 4];
        x.referencie[0].polia = [false; 2];
        (x.referencie[1].polia, x.referencie[1].poc) = ([false, true], [40, 41]);
        (x.referencie[2].neexistuje, x.referencie[2].cislo) = (true, 9);
        let p = obraz_h264(&x, |id| Some(id as u8 + 5), 2).unwrap();
        let (r, poc, cisla) = (p.referencie, p.poc_referencii, p.cisla_referencii);
        assert_eq!((r[0], poc[0]), (5, [0, 41]));
        assert_eq!((r[1], cisla[1]), (BEZ_PLOCHY, 9));
        assert_eq!((r[2], r[3], poc[3]), (5, NIC, [0, 0]));
        assert_eq!(({ p.pouzite_polia }, { p.neexistuju }), (0b11_11_10, 0b010));
    }

    #[test]
    fn tok_rezov() {
        let (a, b) = ([0x65u8; 200], [0x41u8; 10]);
        let (tok, r) = rezy([&a[..], &b[..]].into_iter());
        assert_eq!(tok.len(), 256);
        assert_eq!(r[0], RezKratky { zaciatok: 0, bajtov: 203, rozdelenie: 0 });
        assert_eq!(r[1], RezKratky { zaciatok: 203, bajtov: 53, rozdelenie: 0 });
        assert_eq!((&tok[..4], &tok[203..207]), (&[0, 0, 1, 0x65][..], &[0, 0, 1, 0x41][..]));
        assert!(tok[216..].iter().all(|&b| b == 0));
        assert_eq!(rezy(std::iter::empty()), (Vec::new(), Vec::new()));
    }
}
