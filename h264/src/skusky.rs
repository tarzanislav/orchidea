//! Skúšky rozboru na malých tokoch z x264 (48 × 32, 48 × 64 MBAFF); očakávané hodnoty overené nezávisle
//! (FFmpeg `trace_headers`).

use crate::nal::{HlavickaNal, typ};
use crate::parametre::TypPoc;
use crate::rez::{HlavickaRezu, Oznacovanie, Sady, TypRezu};
use orchidea_hevc::rbsp;

/// HIGH: jednotky NAL bez SEI, rezy skrátené na hlavičku (prvých 40 bajtov)
pub(crate) const HIGH: [&[u8]; 10] = [
    &[
        0x67, 0x64, 0x00, 0x0A, 0xAC, 0xD9, 0x4D, 0x6C, 0x04, 0x40, 0x00, 0x00, 0x03, 0x00, 0x40, 0x00, 0x00,
        0x0C, 0x83, 0xC4, 0x89, 0x65, 0x80,
    ],
    &[0x68, 0xEB, 0xEF, 0x2C],
    &[
        0x65, 0x88, 0x84, 0x00, 0x9F, 0xE9, 0xD7, 0xAD, 0x5A, 0x6C, 0xC8, 0x5A, 0x6E, 0x75, 0xA6, 0x35, 0xA8,
        0x43, 0xDC, 0x7D, 0x59, 0xE0, 0x13, 0x22, 0x8F, 0x26, 0x6D, 0xEE, 0x32, 0xE6, 0xC7, 0x36, 0x0B, 0x97,
        0xB3, 0xD7, 0x04, 0x5E, 0x38, 0xCA,
    ],
    &[0x41, 0x9A, 0x23, 0x6C, 0x4D, 0xFF, 0x37, 0xC0, 0x81, 0xBE, 0x60],
    &[0x41, 0x9E, 0x41, 0x78, 0x8E, 0xFF, 0xA8, 0x81],
    &[0x01, 0x9E, 0x62, 0x6A, 0x42, 0x1F, 0xAA, 0x80],
    &[
        0x41, 0x9A, 0x66, 0x49, 0xA8, 0x41, 0x68, 0x99, 0x4C, 0x08, 0xCF, 0xCD, 0xD0, 0x46, 0x9F, 0x3F, 0x33,
        0x6A, 0xEC, 0x4F, 0x92, 0x9B, 0x3F, 0xF2, 0x9A, 0xB1, 0x25, 0xE1, 0x8F, 0x25, 0xC3, 0xF1, 0x08, 0x0A,
        0xD0, 0x0C, 0x2D, 0xFF, 0x4C, 0x4E,
    ],
    &[
        0x41, 0x9E, 0x84, 0x45, 0x11, 0x2C, 0x21, 0xFF, 0xFE, 0xFD, 0x55, 0xFD, 0x33, 0x68, 0x19, 0xFD, 0x01,
        0x95, 0x0D, 0x0E, 0xA4, 0x69, 0xEE, 0xED, 0xFD, 0xE7, 0xB4, 0x12, 0x30, 0x6E, 0x22, 0x05, 0xBA, 0x30,
        0x97, 0xFF, 0xCF, 0x06, 0x9E, 0x94,
    ],
    &[0x01, 0x9E, 0xA5, 0x6A, 0x42, 0x1F, 0xF0, 0xEE, 0xA1],
    &[0x41, 0x9A, 0xA7, 0x49, 0xA8, 0x41, 0x6C, 0x99, 0x4C, 0x08, 0x43, 0xFF, 0x47, 0x41],
];

/// MBAFF: jednotky NAL bez SEI, rezy skrátené na hlavičku (prvých 40 bajtov)
const MBAFF: [&[u8]; 6] = [
    &[
        0x67, 0x64, 0x00, 0x15, 0xAC, 0xD9, 0x4D, 0x36, 0x02, 0x20, 0x00, 0x00, 0x03, 0x00, 0x20, 0x00, 0x00,
        0x06, 0x43, 0xE2, 0x85, 0x32, 0xC0,
    ],
    &[0x68, 0xFE, 0xBC, 0xB0],
    &[
        0x65, 0x88, 0x82, 0x0B, 0x04, 0x7F, 0xCA, 0xAC, 0xFD, 0xD0, 0x9B, 0xD9, 0xD0, 0xBF, 0x8D, 0xF7, 0xF3,
        0x83, 0x68, 0xA6, 0x3E, 0x3C, 0x3D, 0x15, 0xD5, 0x0B, 0x55, 0xDD, 0x9C, 0x88, 0xC5, 0xAC, 0x18, 0x12,
        0xD1, 0xF4, 0xF3, 0x21, 0x2E, 0xBD,
    ],
    &[
        0x41, 0x9A, 0x21, 0xD8, 0x8E, 0xFF, 0xD2, 0x1D, 0x31, 0x77, 0xD4, 0x6C, 0x7A, 0x00, 0x1C, 0x8B, 0x20,
        0x6C, 0x98, 0xDC, 0xFE, 0x31, 0x4B, 0x0F, 0x3C, 0xD4, 0x80, 0x17, 0xD2, 0x25, 0xDF, 0xFD, 0x00, 0x61,
        0x9E, 0x6D, 0x6D, 0x2C, 0x83, 0x8B,
    ],
    &[
        0x41, 0x9E, 0x40, 0xDC, 0x23, 0xBF, 0xFB, 0x70, 0x7B, 0xEA, 0xC2, 0x54, 0x24, 0xCA, 0xBB, 0xCB, 0xBE,
        0x91, 0x91, 0xA6, 0xDC, 0xFC, 0x5D, 0x11, 0x26, 0x2E, 0xA8, 0x31, 0x40, 0xCF, 0x9D, 0x7B, 0x34, 0x1C,
        0xB1, 0x3F, 0x3E, 0x60, 0xDE, 0x98,
    ],
    &[
        0x01, 0x9E, 0x61, 0x5C, 0x47, 0x7F, 0xEF, 0x26, 0xFE, 0x44, 0xCC, 0x50, 0xF5, 0x8B, 0xAE, 0xC0, 0x0A,
        0xBB, 0xB1, 0x4A, 0x8D, 0xC0, 0x03, 0xAD, 0x5E, 0xE2, 0xBF, 0x5A, 0x50, 0x76, 0xD8, 0x7F, 0xD8, 0x9A,
        0xAE, 0xB5, 0x3C, 0x0A, 0x0F, 0x90,
    ],
];

/// BASE: jednotky NAL bez SEI, rezy skrátené na hlavičku (prvých 40 bajtov)
const BASE: [&[u8]; 10] = [
    &[
        0x67, 0x42, 0xC0, 0x0A, 0xDB, 0x35, 0xB0, 0x11, 0x00, 0x00, 0x03, 0x00, 0x01, 0x00, 0x00, 0x03, 0x00,
        0x32, 0x0F, 0x12, 0x26, 0xE0,
    ],
    &[0x68, 0xCA, 0x8F, 0x20],
    &[
        0x65, 0x88, 0x84, 0x37, 0xC4, 0x22, 0x2A, 0x60, 0xC0, 0x85, 0xF8, 0x08, 0x56, 0x90, 0x00, 0x3A, 0xD4,
        0x59, 0x64, 0x59, 0x40, 0x00, 0x5A, 0xCC, 0x79, 0x1A, 0x2E, 0x3A, 0x89, 0xDF, 0xE0, 0xE8, 0x41, 0x99,
        0x7B, 0xC1, 0x4B, 0x2C, 0xDF, 0x05,
    ],
    &[0x41, 0x9A, 0x38, 0x23, 0x9E],
    &[0x41, 0x9A, 0x40, 0x47, 0x3C],
    &[0x41, 0x9A, 0x60, 0x57, 0x3C],
    &[
        0x67, 0x42, 0xC0, 0x0A, 0xDB, 0x35, 0xB0, 0x11, 0x00, 0x00, 0x03, 0x00, 0x01, 0x00, 0x00, 0x03, 0x00,
        0x32, 0x0F, 0x12, 0x26, 0xE0,
    ],
    &[0x68, 0xCA, 0x8F, 0x20],
    &[
        0x65, 0x88, 0x82, 0x04, 0x7C, 0x40, 0x04, 0x54, 0x01, 0x81, 0x08, 0x7E, 0x02, 0xEA, 0x20, 0x01, 0xD5,
        0x7F, 0x58, 0x00, 0x72, 0xCC, 0xD1, 0x14, 0x68, 0x35, 0x27, 0x7F, 0x80, 0x43, 0x68, 0x6D, 0x5A, 0x83,
        0xCE, 0x0A, 0x59, 0x66, 0xF1, 0x3D,
    ],
    &[
        0x41, 0x9A, 0x38, 0x10, 0xFE, 0x1A, 0x81, 0x6A, 0x54, 0xBF, 0x81, 0xDD, 0x89, 0x84, 0x00, 0xD1, 0x55,
        0x18, 0xE1, 0x7B, 0x3E, 0xFB, 0xF6, 0xDE, 0x7C, 0x34, 0x20, 0x82, 0x10, 0x04, 0xAF, 0xA2, 0xC9, 0xD1,
        0xF7, 0x7F, 0x88, 0x1F, 0x9A,
    ],
];

/// (typ, frame_num, pic_order_cnt_lsb, SliceQPY, num_ref_idx_active alebo `None` = predvolené z PPS)
type Ocakavane = (TypRezu, u32, u32, i32, Option<[u32; 2]>);

fn rozober(tok: &[&[u8]]) -> (Sady, Vec<HlavickaRezu>) {
    let mut sady = Sady::nove();
    let mut rezy = Vec::new();
    for n in tok {
        let h = HlavickaNal::citaj(n).unwrap();
        let r = rbsp(&n[1..]);
        match h.typ {
            typ::SPS | typ::PPS => sady.pridaj(&h, &r).unwrap(),
            _ if h.je_rez() => rezy.push(HlavickaRezu::citaj(&r, h, &sady).unwrap()),
            _ => {}
        }
    }
    (sady, rezy)
}

fn over(rezy: &[HlavickaRezu], ocakavane: &[Ocakavane]) {
    assert_eq!(rezy.len(), ocakavane.len());
    for (i, (r, o)) in rezy.iter().zip(ocakavane).enumerate() {
        assert_eq!((r.typ, r.frame_num, r.poc_lsb, r.qp), (o.0, o.1, o.2, o.3), "rez {i}");
        if let Some(refs) = o.4 {
            assert_eq!(r.referencii, refs, "rez {i}: num_ref_idx_active");
        }
    }
}

#[test]
fn high_s_b_obrazmi() {
    let (sady, rezy) = rozober(&HIGH);
    let s = sady.sps(0).unwrap();
    assert_eq!((s.profil, s.uroven, s.sirka(), s.vyska()), (100, 10, 48, 32));
    assert_eq!(s.poc, TypPoc::Lsb { log2_max_lsb: 6 });
    assert_eq!((s.log2_max_frame_num, s.max_referencii, s.len_snimky, s.priama_8x8), (4, 4, true, true));
    assert_eq!(s.vui.as_ref().and_then(|v| v.preusporiadanie), Some((2, 4)));
    assert_eq!(s.velkost_dpb(), 4);
    let p = sady.pps(0).unwrap();
    assert!(p.cabac && p.vazena_predikcia && p.transformacia_8x8);
    assert_eq!((p.vazena_bipredikcia, p.qp, p.posun_qp_farby), (2, 26, [0, 0]));
    use TypRezu::{B, I, P};
    over(
        &rezy,
        &[
            (I, 0, 0, 28, Some([0, 0])),
            (P, 1, 6, 29, Some([1, 0])),
            (B, 2, 2, 33, Some([1, 1])),
            (B, 3, 4, 34, Some([2, 1])),
            (P, 3, 12, 32, Some([4, 0])),
            (B, 4, 8, 34, None),
            (B, 5, 10, 34, Some([2, 1])),
            (P, 5, 14, 34, Some([4, 0])),
        ],
    );
    assert_eq!(
        rezy[0].oznacovanie,
        Some(Oznacovanie::Idr { bez_vystupu_predoslych: false, dlhodoby: false })
    );
    assert!(rezy[1].vahy.is_some(), "weightp: P s pred_weight_table");
    assert!(rezy[2].priama_priestorova);
    assert_eq!(rezy[3].oznacovanie, None, "nereferenčný B");
    assert!(matches!(rezy[5].oznacovanie, Some(Oznacovanie::Adaptivne(_))), "referenčný B s MMCO");
}

#[test]
fn mbaff() {
    let (sady, rezy) = rozober(&MBAFF);
    let s = sady.sps(0).unwrap();
    assert!(!s.len_snimky && s.mbaff);
    assert_eq!((s.sirka(), s.vyska(), s.vyska_jednotiek), (48, 64, 2));
    use TypRezu::{B, I, P};
    over(&rezy, &[(I, 0, 1, 30, None), (P, 1, 7, 33, None), (B, 2, 3, 33, None), (B, 3, 5, 33, None)]);
    assert!(rezy.iter().all(|r| !r.pole));
}

#[test]
fn baseline_poc_typ_2() {
    let (sady, rezy) = rozober(&BASE);
    let s = sady.sps(0).unwrap();
    assert_eq!((s.profil, s.sirka(), s.vyska(), s.poc.clone()), (66, 48, 32, TypPoc::Dekodovanie));
    assert!(!sady.pps(0).unwrap().cabac);
    use TypRezu::{I, P};
    over(
        &rezy,
        &[
            (I, 0, 0, 29, None),
            (P, 1, 0, 30, Some([1, 0])),
            (P, 2, 0, 30, None),
            (P, 3, 0, 31, None),
            (I, 0, 0, 30, None),
            (P, 1, 0, 34, Some([1, 0])),
        ],
    );
}

/// Poškodené a skrátené jednotky nikdy nespôsobia pád.
#[test]
fn poskodene_bez_padu() {
    let mut stav: u64 = 0x2640_1234;
    for tok in [&HIGH[..], &MBAFF[..], &BASE[..]] {
        for _ in 0..300 {
            let mut sady = Sady::nove();
            for n in tok {
                let mut n = n.to_vec();
                stav = stav.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let i = (stav >> 33) as usize % n.len();
                n[i] ^= 1 << ((stav >> 20) & 7);
                n.truncate(1 + (stav >> 40) as usize % n.len());
                let Ok(h) = HlavickaNal::citaj(&n) else { continue };
                let r = rbsp(&n[1..]);
                match h.typ {
                    typ::SPS | typ::PPS => {
                        let _ = sady.pridaj(&h, &r);
                    }
                    _ if h.je_rez() => {
                        let _ = HlavickaRezu::citaj(&r, h, &sady);
                    }
                    _ => {}
                }
            }
        }
    }
}

/// POC, zoznamy referencií (aj s úpravou a duplikátmi pri weightp=2), MMCO a poradie výstupu na toku HIGH.
/// Očakávané zoznamy odvodené ručne podľa 8.2.4 z hodnôt FFmpeg `trace_headers` (úpravy, MMCO).
#[test]
fn sprava_obrazov_high() {
    use crate::obrazy::{SpravaObrazov, Udalost};
    use std::collections::HashMap;
    let (sady, rezy) = rozober(&HIGH);
    let sps = sady.sps(0).unwrap();
    let mut m = SpravaObrazov::nova();
    let mut poc_id: HashMap<u32, i32> = HashMap::new();
    let (mut poc, mut zoznamy, mut vystup) = (Vec::new(), Vec::new(), Vec::new());
    let zapis = |u: &[Udalost], poc_id: &HashMap<u32, i32>, vystup: &mut Vec<i32>| {
        for u in u {
            if let Udalost::Vystup(id) = u {
                vystup.push(poc_id[id]);
            }
        }
    };
    for r in &rezy {
        let z = m.zacni_obraz(r, sps).unwrap();
        poc_id.insert(z.id, z.poc_snimky());
        poc.push(z.poc_snimky());
        zapis(&z.udalosti, &poc_id, &mut vystup);
        let l = m.zoznamy(r, sps).unwrap();
        let p =
            |v: &Vec<Option<crate::obrazy::Odkaz>>| v.iter().map(|o| o.map(|o| o.poc)).collect::<Vec<_>>();
        zoznamy.push((p(&l[0]), p(&l[1])));
        let u = m.ukonci_obraz(sps);
        zapis(&u, &poc_id, &mut vystup);
    }
    zapis(&m.vyprazdni(), &poc_id, &mut vystup);
    assert_eq!(poc, [0, 6, 2, 4, 12, 8, 10, 14]);
    let s = |v: &[i32]| v.iter().map(|&p| Some(p)).collect::<Vec<_>>();
    let ocakavane = [
        (vec![], vec![]),
        (s(&[0]), vec![]),
        (s(&[0]), s(&[6])),
        (s(&[2, 0]), s(&[6])),
        (s(&[6, 6, 2, 0]), vec![]),
        (s(&[6, 2, 0]), s(&[12])),
        (s(&[8, 6]), s(&[12])),
        (s(&[12, 12, 8, 6]), vec![]),
    ];
    for (i, (z, o)) in zoznamy.iter().zip(&ocakavane).enumerate() {
        assert_eq!(z, o, "obraz {i} (POC {})", poc[i]);
    }
    assert_eq!(vystup, [0, 2, 4, 6, 8, 10, 12, 14]);
}

/// POC typ 2 (Baseline): 2 · (FrameNumOffset + frame_num), IDR uprostred toku vydá predošlé obrazy.
#[test]
fn sprava_obrazov_baseline() {
    use crate::obrazy::{SpravaObrazov, Udalost};
    let (sady, rezy) = rozober(&BASE);
    let sps = sady.sps(0).unwrap();
    let mut m = SpravaObrazov::nova();
    let mut poc = Vec::new();
    let mut vydane = 0;
    for r in &rezy {
        let z = m.zacni_obraz(r, sps).unwrap();
        poc.push(z.poc_snimky());
        vydane += z.udalosti.iter().filter(|u| matches!(u, Udalost::Vystup(_))).count();
        let l = m.zoznamy(r, sps).unwrap();
        if r.typ == TypRezu::P {
            assert!(l[0].iter().all(Option::is_some), "P: referencie existujú");
        }
        vydane += m.ukonci_obraz(sps).iter().filter(|u| matches!(u, Udalost::Vystup(_))).count();
    }
    vydane += m.vyprazdni().iter().filter(|u| matches!(u, Udalost::Vystup(_))).count();
    assert_eq!(poc, [0, 2, 4, 6, 0, 2]);
    assert_eq!(vydane, 6);
}
