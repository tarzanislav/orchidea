//! **Ukazovateľ hlasitosti** na obrazovke TV (fronta C bod 4; posudok Fable 25. 12.: „ukazovateľ hlasitosti na
//! obrazovke, keď hlasitosť mení krabička“). Pri hlasitosti cez CEC ukáže svoj ukazovateľ televízor; keď ju mení
//! krabička softvérom (bez CEC, televízor krok odmietol – `sklenik::hlasitost`), ukáže ju tento prvok: panel vpravo
//! hore s ikonou reproduktora, pásikom úrovne a číslom; pri stlmení prečiarknutý reproduktor a slovo od volajúceho.
//!
//! Panel je nepriehľadný (kreslí sa aj nad film), na mriežke 4 bodov, v bezpečnej ploche akcie. Hostiteľ ho ukáže
//! pri zmene a po chvíli skryje (prekreslí [`oblast`]). Text („stlmené“) prichádza zvonka – tu je len číslo.

use crate::ikony::Ikona;
use crate::kreslic::{Kreslic, zakladna_v_strede};
use crate::miery::{R_VELKE, StupnicaTv};
use crate::tema::Tema;
use orchidea_pismo::{DOLE, HORE, zmiesaj};

/// Výška plochy obrazovky TV v bodoch návrhu.
const H: f32 = 1080.0;

/// Obdĺžnik ukazovateľa `(x, y, w, h)` na ploche širokej `sirka_plochy` – vpravo hore v ploche akcie.
pub fn oblast(st: &StupnicaTv, sirka_plochy: f32) -> (f32, f32, f32, f32) {
    let r = |b: f32| st.rozmer(b);
    let h = r(88.0).max((HORE - DOLE) * st.text.velkost + r(24.0));
    let w = r(520.0).max(h * 5.0).min(sirka_plochy - 2.0 * st.akcia_x());
    let x = sirka_plochy - st.akcia_x() - w;
    let y = st.akcia_y().min(H - h);
    (x, y, w, h)
}

/// Nakreslí ukazovateľ: `uroven` 0–100 %, `ticho` = stlmené (namiesto čísla `text_ticha`, napr. „stlmené“).
pub fn kresli(
    k: &mut Kreslic,
    t: &Tema,
    st: &StupnicaTv,
    sirka_plochy: f32,
    uroven: u8,
    ticho: bool,
    text_ticha: &str,
) {
    let r = |b: f32| st.rozmer(b);
    let (x, y, w, h) = oblast(st, sirka_plochy);
    let uroven = uroven.min(100);
    k.tien(x, y, w, h, R_VELKE, 24.0, t.tien.max(4));
    k.obdlznik(x, y, w, h, R_VELKE, t.plocha_vyssia);
    k.ram_dnu(x, y, w, h, R_VELKE, 2.0, t.okraj);
    let p = r(24.0);
    let ik = (h - 2.0 * r(16.0)).max(8.0);
    let (ix, iy) = (x + p, y + (h - ik) / 2.0);
    k.ikona(Ikona::Hlasitost, ix, iy, ik, t.text);
    if ticho {
        // prečiarknutý reproduktor
        k.ciara((ix + ik * 0.08, iy + ik * 0.92), (ix + ik * 0.92, iy + ik * 0.08), r(4.0).max(2.0), t.chyba);
    }
    // vpravo číslo (alebo „stlmené“), medzi ikonou a ním pásik úrovne
    let popis = if ticho { text_ticha.to_string() } else { uroven.to_string() };
    let sirka_popisu = if ticho { k.sirka(&popis, st.text) } else { k.sirka_cisel("100", st.text) };
    let zt = zakladna_v_strede(y, h, st.text);
    let px = x + w - p - sirka_popisu;
    if ticho {
        k.text(&popis, px, zt, st.text, t.text);
    } else {
        k.cisla_vpravo(&popis, x + w - p, zt, st.text, t.text);
    }
    let (bx0, bx1) = (ix + ik + r(20.0), px - r(24.0));
    if bx1 - bx0 < r(40.0) {
        return;
    }
    let bh = r(12.0).max(4.0);
    let by = y + (h - bh) / 2.0;
    k.obdlznik(bx0, by, bx1 - bx0, bh, bh / 2.0, zmiesaj(t.plocha_vyssia, t.text, 60));
    let plna = (bx1 - bx0) * f32::from(if ticho { 0 } else { uroven }) / 100.0;
    if plna > 0.5 {
        k.obdlznik(bx0, by, plna.max(bh), bh, bh / 2.0, t.akcent);
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::tema::TEMY;

    #[test]
    fn hlasitost_v_ploche_akcie_a_na_mriezke() {
        for m in [0.55_f32, 0.8, 1.0, 1.67] {
            let st = StupnicaTv { mierka: m, ..StupnicaTv::REFERENCNA };
            for sirka in [1920.0_f32, 2560.0] {
                let (x, y, w, h) = oblast(&st, sirka);
                assert!(x >= st.akcia_x() - 0.01 && x + w <= sirka - st.akcia_x() + 0.01, "{m} {sirka}");
                assert!(y >= st.akcia_y() - 0.01 && y + h <= H, "{m} {sirka}");
                assert!(w > 4.0 * h - 0.01);
            }
        }
    }

    #[test]
    fn hlasitost_kresli_len_vo_svojej_oblasti_a_pasik_podla_urovne() {
        let st = StupnicaTv::REFERENCNA;
        for t in TEMY.iter() {
            let mut svetlych_pri = Vec::new();
            for uroven in [0u8, 50, 100] {
                let mut k = Kreslic::novy(1920.0, 1080.0, 1.0, t.okolie);
                kresli(&mut k, t, &st, 1920.0, uroven, false, "ticho");
                let (x, y, w, h) = oblast(&st, 1920.0);
                let mut akcent = 0;
                for yy in 0..1080usize {
                    for xx in 0..1920usize {
                        let b = k.p.body[yy * 1920 + xx];
                        let (fx, fy) = (xx as f32, yy as f32);
                        let dnu =
                            fx >= x - 40.0 && fx <= x + w + 40.0 && fy >= y - 40.0 && fy <= y + h + 48.0;
                        assert!(dnu || b == t.okolie, "{} {uroven}: bod mimo ({xx}, {yy})", t.meno);
                        if b == t.akcent {
                            akcent += 1;
                        }
                    }
                }
                svetlych_pri.push(akcent);
            }
            assert_eq!(svetlych_pri[0], 0, "{}: 0 % bez pásika", t.meno);
            assert!(svetlych_pri[1] > 0 && svetlych_pri[2] > svetlych_pri[1], "{}: {svetlych_pri:?}", t.meno);
        }
    }
}
