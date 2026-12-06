//! Vlastná dlaždica aplikácie na Domove (rozhodnutie vlastníka 6. 12., A 7455405194): **meno a ikona z karty
//! vlastníka** – KLÍČ ich prečíta a dá Domovu (`Domov::nastav_dlazdicu`); do repozitára, dokumentov ani záznamu
//! nejdú. Bez nich má dlaždica naše meno a našu ikonu.
//!
//! Ikona je PNG (aj JPEG) ľubovoľnej veľkosti: dekóduje ju `formaty` a zmenší Lanczos v lineárnom svetle (rovnako
//! ako plagáty S3). **Priehľadná ikona** leží v strede dlaždice na podklade – zvislom prechode farieb aplikácie
//! (ako pri našej ikone), **nepriehľadná** vyplní celú dlaždicu (orez na štvorec zo stredu). Zaoblenie, tieň
//! a svetlý lem pridá kreslenie dlaždice (`vzhlad::ikony_aplikacii::kresli_obraz`). Štvorec sa pripraví raz pre
//! rozmer dlaždice (2 × body – ostrý aj pri 4K), nie pri každom kreslení (chladný systém).

use orchidea_formaty::nahlad::nahlad_z_dat;
use orchidea_formaty::obraz::{Limity, Model, Obraz, Vzorky};
use orchidea_formaty::zmensenie::zmensi;
use orchidea_pismo::zmiesaj;
use orchidea_vzhlad::ikony_aplikacii::Aplikacia;

/// Najväčšia strana ikony po načítaní (väčšie sa zmenšia hneď – ikona nezaberá pamäť zbytočne).
const NAJVIAC: usize = 512;
/// Priehľadná ikona zaberie takúto časť strany dlaždice.
const PODIEL_IKONY: f32 = 0.72;
/// Najdlhšie meno dlaždice v znakoch (dlhšie sa skráti; popis pod ikonou má aj tak najviac dva riadky).
pub const NAJDLHSIE_MENO: usize = 40;

fn limity() -> Limity {
    Limity { pixelov: 16_000_000, bajtov: 64 << 20, metadat: 1 << 20 }
}

/// Ikona z bajtov PNG alebo JPEG (8 bitov na kanál), zmenšená najviac na `NAJVIAC` bodov; `None` = nedá sa prečítať.
pub(crate) fn nacitaj(data: &[u8]) -> Option<Obraz> {
    let o = nahlad_z_dat(data, NAJVIAC, &limity()).ok()?;
    matches!(o.vzorky, Vzorky::U8(_)).then_some(o)
}

/// Meno od vlastníka: bez riadiacich znakov, zhustené medzery, najviac `NAJDLHSIE_MENO` znakov; prázdne = `None`.
pub(crate) fn ocisti_meno(m: &str) -> Option<String> {
    let m: String = m.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let m = m.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut v: String = m.chars().take(NAJDLHSIE_MENO).collect();
    if m.chars().count() > NAJDLHSIE_MENO {
        v = format!("{}…", v.trim_end());
    }
    (!v.is_empty()).then_some(v)
}

/// Bod obrázka `o` (8 bitov) ako (r, g, b, a).
fn bod(o: &Obraz, v: &[u8], x: usize, y: usize) -> (u8, u8, u8, u8) {
    let k = o.kanaly();
    let p = &v[(y * o.sirka + x) * k..][..k];
    let a = if o.alfa { p[k - 1] } else { 255 };
    let farebnych = if o.alfa { k - 1 } else { k };
    match (o.model, farebnych) {
        (Model::Siva, _) | (_, 1) => (p[0], p[0], p[0], a),
        _ => (p[0], p[1], p[2], a),
    }
}

/// Má ikona priehľadné body?
fn priehladna(o: &Obraz) -> bool {
    let Vzorky::U8(v) = &o.vzorky else { return false };
    o.alfa && (0..o.vyska).any(|y| (0..o.sirka).any(|x| bod(o, v, x, y).3 < 250))
}

/// Štvorec dlaždice `px × px` (0xRRGGBB po riadkoch) z ikony `o` pre aplikáciu `a` (farby podkladu).
pub(crate) fn stvorec(o: &Obraz, a: Aplikacia, px: usize) -> Option<Vec<u32>> {
    let px = px.clamp(8, 2048);
    let (tmava, svetla) = a.farby();
    if priehladna(o) {
        // ikona v strede na podklade: zachovaný pomer strán, dlhšia strana = PODIEL_IKONY × dlaždica
        let s = (px as f32 * PODIEL_IKONY).round().max(1.0);
        let q = s / o.sirka.max(o.vyska) as f32;
        let (w, h) =
            (((o.sirka as f32 * q).round() as usize).max(1), ((o.vyska as f32 * q).round() as usize).max(1));
        let z = zmensi(o, w, h).ok()?;
        let Vzorky::U8(v) = &z.vzorky else { return None };
        let (x0, y0) = ((px - w.min(px)) / 2, (px - h.min(px)) / 2);
        let mut body = Vec::with_capacity(px * px);
        for y in 0..px {
            // zvislý prechod svetlá → tmavá (podklad dlaždice)
            let podklad = zmiesaj(svetla, tmava, (y * 255 / (px - 1).max(1)) as u8);
            for x in 0..px {
                let mut f = podklad;
                if (x0..x0 + w).contains(&x) && (y0..y0 + h).contains(&y) {
                    let (r, g, b, al) = bod(&z, v, x - x0, y - y0);
                    let ikona = ((r as u32) << 16) | ((g as u32) << 8) | b as u32;
                    f = zmiesaj(podklad, ikona, al);
                }
                body.push(f);
            }
        }
        Some(body)
    } else {
        // nepriehľadná ikona vyplní dlaždicu: orez na štvorec zo stredu, potom zmenšenie
        let strana = o.sirka.min(o.vyska);
        let k = o.kanaly();
        let Vzorky::U8(v) = &o.vzorky else { return None };
        let (ox, oy) = ((o.sirka - strana) / 2, (o.vyska - strana) / 2);
        let mut orez = Vec::with_capacity(strana * strana * k);
        for y in oy..oy + strana {
            orez.extend_from_slice(&v[(y * o.sirka + ox) * k..(y * o.sirka + ox + strana) * k]);
        }
        let mut c = o.clone();
        c.sirka = strana;
        c.vyska = strana;
        c.vzorky = Vzorky::U8(orez);
        let z = if strana == px { c } else { zmensi(&c, px, px).ok()? };
        let Vzorky::U8(v) = &z.vzorky else { return None };
        Some(
            (0..px * px)
                .map(|i| {
                    let (r, g, b, _) = bod(&z, v, i % px, i / px);
                    ((r as u32) << 16) | ((g as u32) << 8) | b as u32
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn meno_ocistene_a_skratene() {
        assert_eq!(ocisti_meno("  Moje\n kino \t"), Some("Moje kino".into()));
        assert_eq!(ocisti_meno(" \u{7} "), None);
        let dlhe = "a".repeat(60);
        let m = ocisti_meno(&dlhe).unwrap();
        assert_eq!(m.chars().count(), NAJDLHSIE_MENO + 1);
        assert!(m.ends_with('…'));
    }
}
