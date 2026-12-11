//! Rozpísané číslo stanice nad obrazom (I4): panel vpravo hore v bezpečnej ploche pri každej veľkosti písma
//! a v troch jazykoch, kontrast nad čiernym aj bielym obrazom, prekreslenie len oblasti, skrytie.

use orchidea_tv::iptv::{CisloStanice, RozpisaneCislo};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Kreslic, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_OKRAJ_X_BEZ_OREZANIA, TV_OKRAJ_Y_BEZ_OREZANIA, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;

fn c(cislo: u32, cislic: u8, meno: Option<&str>) -> RozpisaneCislo {
    RozpisaneCislo { cislo, cislic, meno: meno.map(String::from) }
}

#[test]
fn panel_citatelny_v_bezpecnej_ploche() {
    for vp in VelkostPisma::VSETKY {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        for j in Jazyk::VSETKY {
            for cislo in [
                c(12, 2, Some("Šport Plus")),
                c(99, 2, None),
                c(1234, 4, Some("Stanica s veľmi dlhým menom, ktoré sa do panela nezmestí")),
            ] {
                let mut o = CisloStanice::nove(st);
                let ob = o.nastav(Some(cislo.clone())).expect("oblasť");
                for pod in [0x000000, 0xFFFFFF] {
                    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
                    let pred = Kreslic::novy(1920.0, 1080.0, 1.0, pod);
                    merat_kontrast(true);
                    let mut k = Kreslic::novy(1920.0, 1080.0, 1.0, pod);
                    o.kresli_do(&mut k, &v);
                    merat_kontrast(false);
                    let merania = k.merania.take().unwrap_or_default();
                    assert!(merania.len() >= 2, "{} {}: málo textov", vp.text(), j.kod());
                    for m in &merania {
                        let meno = format!("{} {} „{}“", vp.text(), j.kod(), m.co);
                        assert!(
                            m.x >= TV_OKRAJ_X_BEZ_OREZANIA - 0.5
                                && m.x + m.w <= 1920.0 - TV_OKRAJ_X_BEZ_OREZANIA + 0.5,
                            "{meno} x"
                        );
                        assert!(
                            m.y >= TV_OKRAJ_Y_BEZ_OREZANIA - 0.5
                                && m.y + m.h <= 1080.0 - TV_OKRAJ_Y_BEZ_OREZANIA + 0.5,
                            "{meno} y"
                        );
                        assert!(m.velkost + 1e-3 >= st.popis.velkost, "{meno} malé");
                        if let Some(min) = pozadovany_kontrast(&NOC, m, true) {
                            assert!(m.najmensi + 1e-6 >= min, "{meno}: {:.2} : 1", m.najmensi);
                        }
                    }
                    // zmenené body len v oblasti
                    for (i, (a, b)) in pred.p.body.iter().zip(&k.p.body).enumerate() {
                        if a != b {
                            let (x, y) = ((i % 1920) as f32, (i / 1920) as f32);
                            assert!(
                                x >= ob.x.floor()
                                    && x < (ob.x + ob.w).ceil()
                                    && y >= ob.y.floor()
                                    && y < (ob.y + ob.h).ceil()
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn zmena_a_skrytie() {
    let mut o = CisloStanice::nove(StupnicaTv::REFERENCNA);
    assert!(o.nastav(None).is_none());
    assert!(o.nastav(Some(c(1, 1, Some("Jednotka")))).is_some());
    assert!(o.nastav(Some(c(1, 1, Some("Jednotka")))).is_none());
    assert_eq!(o.cislo().unwrap().text(), "1_");
    assert!(o.nastav(Some(c(12, 2, None))).is_some());
    assert!(o.nastav(None).is_some());
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mut k = Kreslic::novy(1920.0, 1080.0, 1.0, 0x123456);
    o.kresli_do(&mut k, &v);
    assert!(k.p.body.iter().all(|&b| b == 0x123456));
}

/// **H176 d1 (A):** hlásenie o stanici („23 – Nedostupná (server odmietol)“) ukáže číslo bez núl na začiatku a bez
/// podčiarkovníka (`cislic` 0 = hotové číslo); rozpísané číslo ako doteraz.
#[test]
fn h176_hotove_cislo_bez_nul() {
    assert_eq!(c(23, 0, Some("ČT1 – Nedostupná (server odmietol)")).text(), "23");
    assert_eq!(c(356, 0, None).text(), "356");
    assert_eq!(c(23, 2, None).text(), "23_");
    assert_eq!(c(3, 3, None).text(), "003_");
    assert_eq!(c(1234, 4, None).text(), "1234");
}
