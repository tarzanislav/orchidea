//! Vlastná dlaždica aplikácie na Domove (rozhodnutie vlastníka 6. 12., A 7455405194): **meno a ikona z karty
//! vlastníka** – KLÍČ ich prečíta a dá Domovu (`Domov::nastav_dlazdicu`); do repozitára, dokumentov ani záznamu
//! nejdú. Bez nich má dlaždica naše meno a našu ikonu.
//!
//! Ikona je PNG (aj JPEG) ľubovoľnej veľkosti: dekóduje ju `formaty` a zmenší Lanczos v lineárnom svetle (rovnako
//! ako plagáty S3). **H170** (vlastník 9. 12. 20:04 – „ikona S3/S2 cez celú plochu dlaždice“): ikona **vyplní celú
//! dlaždicu** – nepriehľadná orezom na štvorec zo stredu (pomer strán ostáva, okraje sa orežú), priehľadná sa
//! najprv oreže na svoj obsah (bez priehľadného okraja) a jej dlhšia strana vyplní dlaždicu; priehľadné body ostanú
//! priehľadné (bez nášho prechodu – ukáže sa pozadie Domova); keď logo na pozadí nemá kontrast 3 : 1, dostane
//! podložku dlaždice (D1 kontroly H179, `vzhlad::ikony_aplikacii::podlozka_pod_logo`). Zaoblenie pridá kreslenie dlaždice
//! (`vzhlad::ikony_aplikacii::kresli_obraz`), tieň už nie. Štvorec sa pripraví raz pre rozmer dlaždice
//! (2 × body – ostrý aj pri 4K), nie pri každom kreslení (chladný systém).

use orchidea_formaty::nahlad::nahlad_z_dat;
use orchidea_formaty::obraz::{Limity, Model, Obraz, Vzorky};
use orchidea_formaty::zmensenie::zmensi;

/// Najväčšia strana ikony po načítaní (väčšie sa zmenšia hneď – ikona nezaberá pamäť zbytočne).
const NAJVIAC: usize = 512;
/// H170: bod s krytím pod touto hranicou je pri orezaní priehľadného okraja ikony „prázdny“.
const KRYTIE_OBSAHU: u8 = 16;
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

/// Štvorec dlaždice `px × px` (po riadkoch, 0xTTRRGGBB – TT = priehľadnosť, 0 = nepriehľadný) z ikony `o`.
/// H170: cez celú dlaždicu – nepriehľadná ikona orezom na štvorec zo stredu, priehľadná orezom na obsah a dlhšou
/// stranou na dlaždicu (kratšia v strede, okolo priehľadné).
pub(crate) fn stvorec(o: &Obraz, px: usize) -> Option<Vec<u32>> {
    let px = px.clamp(8, 2048);
    let Vzorky::U8(v) = &o.vzorky else { return None };
    // štvorec v obrázku (x0, y0, strana) – môže presahovať obrázok (mimo je priehľadné)
    let (x0, y0, strana) = if priehladna(o) {
        let (mut l, mut h, mut p, mut d) = (o.sirka, o.vyska, 0, 0);
        for y in 0..o.vyska {
            for x in 0..o.sirka {
                if bod(o, v, x, y).3 >= KRYTIE_OBSAHU {
                    (l, h, p, d) = (l.min(x), h.min(y), p.max(x + 1), d.max(y + 1));
                }
            }
        }
        if p <= l || d <= h {
            return None;
        }
        let strana = (p - l).max(d - h);
        let x0 = l as isize - ((strana - (p - l)) / 2) as isize;
        let y0 = h as isize - ((strana - (d - h)) / 2) as isize;
        (x0, y0, strana)
    } else {
        let strana = o.sirka.min(o.vyska);
        (((o.sirka - strana) / 2) as isize, ((o.vyska - strana) / 2) as isize, strana)
    };
    // výrez štvorca s krytím (RGBA), mimo obrázka priehľadné
    let mut orez = Vec::with_capacity(strana * strana * 4);
    for y in 0..strana as isize {
        for x in 0..strana as isize {
            let (sx, sy) = (x + x0, y + y0);
            if sx < 0 || sy < 0 || sx as usize >= o.sirka || sy as usize >= o.vyska {
                orez.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                let (r, g, b, a) = bod(o, v, sx as usize, sy as usize);
                orez.extend_from_slice(&[r, g, b, a]);
            }
        }
    }
    let c = Obraz::novy(strana, strana, Model::Rgb, true, Vzorky::U8(orez)).ok()?;
    let z = if strana == px { c } else { zmensi(&c, px, px).ok()? };
    let Vzorky::U8(v) = &z.vzorky else { return None };
    Some(
        (0..px * px)
            .map(|i| {
                let (r, g, b, a) = bod(&z, v, i % px, i / px);
                ((255 - a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | b as u32
            })
            .collect(),
    )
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
