//! Teplota farby (vyváženie bielej) – podklad pre posuvník Teplota v Pohľade (plán V2).
//!
//! **Biely bod denného svetla** pri náhradnej farebnej teplote T (correlated colour temperature, CCT) podľa krivky
//! denného svetla CIE (CIE 15, „CIE daylight locus“; vzorce Judda, MacAdama a Wyszeckiho 1964, verejne citované
//! napr. vo Wyszecki & Stiles, *Color Science*, 2. vyd., kap. 3.3.4):
//!
//! - 4000 K ≤ T ≤ 7000 K: x = −4,6070·10⁹/T³ + 2,9678·10⁶/T² + 0,09911·10³/T + 0,244063
//! - 7000 K < T ≤ 25 000 K: x = −2,0064·10⁹/T³ + 1,9018·10⁶/T² + 0,24748·10³/T + 0,237040
//! - y = −3,000 x² + 2,870 x − 0,275
//!
//! T sa berie, ako je (bez prepočtu konštanty c₂ – normované svetlá D50, D65, D75 zodpovedajú 5003, 6504
//! a 7504 K).
//!
//! **Vyváženie bielej:** obraz nasnímaný pri svetle s bielym bodom `zdroj` sa v lineárnom RGB danej sady základných
//! farieb prevedie tak, aby sa táto biela stala bielym bodom priestoru – chromatická adaptácia (Bradford) v XYZ:
//! `RGB ← XYZ · A(zdroj → biely priestoru) · XYZ ← RGB`. Teplejší zdroj (nižšie T) dá chladnejší obraz a naopak.

use crate::matica::{self, M3};
use crate::primarne::{Adaptacia, Primarne, Xy, adaptacia, xy_na_xyz};

/// Najnižšia a najvyššia teplota, pre ktorú platí krivka denného svetla CIE.
pub const ROZSAH_DENNEHO_SVETLA: (f64, f64) = (4000.0, 25_000.0);

/// Biely bod denného svetla (x, y) pri teplote `t` v kelvinoch; mimo 4000–25 000 K `None`.
pub fn denne_svetlo(t: f64) -> Option<Xy> {
    if !(ROZSAH_DENNEHO_SVETLA.0..=ROZSAH_DENNEHO_SVETLA.1).contains(&t) {
        return None;
    }
    let (t2, t3) = (t * t, t * t * t);
    let x = if t <= 7000.0 {
        -4.6070e9 / t3 + 2.9678e6 / t2 + 0.09911e3 / t + 0.244063
    } else {
        -2.0064e9 / t3 + 1.9018e6 / t2 + 0.24748e3 / t + 0.237040
    };
    Some((x, -3.000 * x * x + 2.870 * x - 0.275))
}

/// Matica vyváženia bielej v lineárnom RGB priestoru `p`: biela `zdroj` (biely bod svetla pri snímaní) → biely bod
/// priestoru (Bradford). Pri `zdroj` = biely bod priestoru jednotková matica.
pub fn vyvazenie_bielej(p: &Primarne, zdroj: Xy) -> M3 {
    let a = adaptacia(xy_na_xyz(zdroj), xy_na_xyz(p.biely), Adaptacia::Bradford);
    matica::nasob(&p.z_xyz(), &matica::nasob(&a, &p.na_xyz()))
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::primarne::{D50, D65, SRGB};

    #[test]
    fn normovane_denne_svetla() {
        // tabuľkové chromatickosti normovaných svetiel CIE (D50, D65, D75) na 4 desatinné miesta
        for (t, (x, y)) in [(5003.0, D50), (6504.0, D65), (7504.0, (0.2990, 0.3149))] {
            let (dx, dy) = denne_svetlo(t).unwrap();
            assert!((dx - x).abs() < 1.5e-4 && (dy - y).abs() < 1.5e-4, "{t} K: ({dx:.5}, {dy:.5})");
        }
        assert_eq!(denne_svetlo(3999.0), None);
        assert_eq!(denne_svetlo(25_001.0), None);
        // spojitosť na hranici 7000 K
        let (a, b) = (denne_svetlo(7000.0).unwrap(), denne_svetlo(7000.0 + 1e-6).unwrap());
        assert!((a.0 - b.0).abs() < 1e-4);
    }

    #[test]
    fn vyvazenie_bielej_sedi() {
        // biela priestoru → jednotková matica
        let m = vyvazenie_bielej(&SRGB, D65);
        for (i, r) in m.iter().enumerate() {
            for (j, v) in r.iter().enumerate() {
                assert!((v - if i == j { 1.0 } else { 0.0 }).abs() < 1e-12);
            }
        }
        // biela svetla pri snímaní sa stane bielou priestoru (R = G = B)
        let zdroj = denne_svetlo(4500.0).unwrap();
        let w = matica::aplikuj(&SRGB.z_xyz(), xy_na_xyz(zdroj));
        let v = matica::aplikuj(&vyvazenie_bielej(&SRGB, zdroj), w);
        assert!((v[0] - v[1]).abs() < 1e-9 && (v[1] - v[2]).abs() < 1e-9, "{v:?}");
        // teplé svetlo (4500 K): obraz sa vyvážením ochladí – modrá zložka sivej rastie voči červenej
        let s = matica::aplikuj(&vyvazenie_bielej(&SRGB, zdroj), [0.5, 0.5, 0.5]);
        assert!(s[2] > s[0], "{s:?}");
    }
}
