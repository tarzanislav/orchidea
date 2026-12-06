//! Skúšky dekodéra na malých tokoch z x264 (48 × 32, Baseline, CAVLC): `skusky/mini_i.264` (2 obrazy I, bez
//! odblokovania), `skusky/mini_p.264` (I + 3 × P, 2 referencie, všetky delenia, bez odblokovania),
//! `skusky/mini_d.264` (I + 3 × P s odblokovaním – mení 5134 z 9216 bajtov výstupu), `skusky/mini_b.264`
//! (Main s CAVLC: I B B P B B P, časová priama predikcia, implicitné váhy B, explicitné váhy P),
//! `skusky/mini_h.264` (High s CAVLC: transformácia 8 × 8, Intra 8 × 8, vlastná matica 8 × 8, rezy B).
//! Odtlačky výstupu overil nezávislý rozhodca (FFmpeg); úplné porovnanie beží v CI (h264.yml).

use crate::Dekoder;
use orchidea_hevc::nal::jednotky_annex_b;

const MINI: &[u8] = include_bytes!("../skusky/mini_i.264");
const MINI_P: &[u8] = include_bytes!("../skusky/mini_p.264");
const MINI_D: &[u8] = include_bytes!("../skusky/mini_d.264");
const MINI_B: &[u8] = include_bytes!("../skusky/mini_b.264");
const MINI_H: &[u8] = include_bytes!("../skusky/mini_h.264");

/// FNV-1a 64.
fn odtlacok(d: &[u8]) -> u64 {
    d.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

fn dekoduj(tok: &[u8]) -> (Vec<u8>, usize, bool) {
    let mut d = Dekoder::novy();
    let (mut out, mut n, mut chyba) = (Vec::new(), 0, false);
    for j in jednotky_annex_b(tok) {
        chyba |= d.nal(j).is_err();
        while let Some(o) = d.obraz() {
            o.zapis_yuv(&mut out);
            n += 1;
        }
    }
    chyba |= d.koniec().is_err();
    while let Some(o) = d.obraz() {
        o.zapis_yuv(&mut out);
        n += 1;
    }
    (out, n, chyba)
}

#[test]
fn mini_bitovo_presne() {
    let (out, n, chyba) = dekoduj(MINI);
    assert!(!chyba);
    assert_eq!((n, out.len()), (2, 2 * 48 * 32 * 3 / 2));
    assert_eq!(odtlacok(&out), 0x8975_223b_8b5d_020d);
}

#[test]
fn mini_p_bitovo_presne() {
    let (out, n, chyba) = dekoduj(MINI_P);
    assert!(!chyba);
    assert_eq!((n, out.len()), (4, 4 * 48 * 32 * 3 / 2));
    assert_eq!(odtlacok(&out), 0xef74_027a_4f7a_b07d);
}

#[test]
fn mini_odblokovanie_bitovo_presne() {
    let (out, n, chyba) = dekoduj(MINI_D);
    assert!(!chyba);
    assert_eq!((n, out.len()), (4, 4 * 48 * 32 * 3 / 2));
    assert_eq!(odtlacok(&out), 0x56de_426d_25cf_d476);
}

#[test]
fn mini_b_bitovo_presne() {
    let (out, n, chyba) = dekoduj(MINI_B);
    assert!(!chyba);
    assert_eq!((n, out.len()), (7, 7 * 48 * 32 * 3 / 2));
    assert_eq!(odtlacok(&out), 0x3de3_1d85_cd85_24b7);
}

#[test]
fn mini_high_bitovo_presne() {
    let (out, n, chyba) = dekoduj(MINI_H);
    assert!(!chyba);
    assert_eq!((n, out.len()), (6, 6 * 48 * 32 * 3 / 2));
    assert_eq!(odtlacok(&out), 0x6149_70b4_88ac_5f32);
}

/// Poškodené toky: dekodér nesmie spadnúť (chyba je v poriadku).
#[test]
fn poskodene_bez_padu() {
    let mut x = 0x2545_f491_4f6c_dd1du64;
    let mut nahoda = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    for k in 0..1000 {
        let mut t = [MINI, MINI_P, MINI_D, MINI_B, MINI_H][k % 5].to_vec();
        for _ in 0..1 + nahoda() % 6 {
            let i = 4 + (nahoda() as usize) % (t.len() - 4);
            t[i] ^= 1 << (nahoda() % 8);
        }
        let _ = dekoduj(&t);
    }
}
