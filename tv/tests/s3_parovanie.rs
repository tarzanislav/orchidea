//! Obrazovka párovania so serverom S3 – skúšky na nakreslenom obraze: pri každej veľkosti písma, v každom jazyku
//! a stave je všetok text v paneli a v bezpečnej ploche, nie menší ako popis, nič sa neprekrýva a kontrast
//! vyhovuje (WCAG 2.2; Tŕň 7 : 1) – na TV len tmavé témy.

use lyra_s3::typy::Parovanie;
use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::parovanie::rozlozenie;
use orchidea_tv::s3::{ObrazovkaParovania, UdalostParovania};
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_OKRAJ_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_Y, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY, Tema};

const PLNE: bool = cfg!(target_arch = "x86_64");

fn stavy(st: StupnicaTv) -> Vec<(String, ObrazovkaParovania)> {
    let mut v = Vec::new();
    let (o, _) = ObrazovkaParovania::nova(st);
    v.push(("žiadam kód".into(), o.clone()));
    for (kod, plati) in [("ABCD-1234", Some(600)), ("482915", Some(50)), ("K7Q2 M9XP W4TZ", None)] {
        let mut o2 = o.clone();
        o2.udalost(UdalostParovania::Kod(Parovanie { kod: kod.into(), plati_s: plati, interval_s: 5 }, 0));
        v.push((format!("kód {kod}"), o2));
    }
    let mut o3 = o.clone();
    o3.udalost(UdalostParovania::Chyba);
    v.push(("chyba".into(), o3));
    let mut o4 = o;
    o4.udalost(UdalostParovania::Kluc(Kluc::Hore));
    v.push(("po klávese".into(), o4));
    // H166 (kontrola H163): hláška o karte – tie isté požiadavky na čitateľnosť
    v.push(("karta".into(), ObrazovkaParovania::karta(st)));
    v
}

#[test]
fn parovanie_citatelne_v_kazdom_stave_jazyku_a_velkosti() {
    let temy: Vec<&Tema> = if PLNE { TEMY.iter().copied().filter(|t| t.tmava).collect() } else { vec![&NOC] };
    let velkosti = if PLNE { VelkostPisma::VSETKY.to_vec() } else { vec![VelkostPisma::Najvacsie] };
    let mut chyby = Vec::new();
    let mut pocet = 0;
    for vp in velkosti {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        let pn = rozlozenie(&st).panel;
        assert!(
            pn.x >= TV_OKRAJ_BEZ_OREZANIA_X
                && pn.y >= TV_OKRAJ_BEZ_OREZANIA_Y
                && pn.x + pn.w <= 1920.0 - TV_OKRAJ_BEZ_OREZANIA_X,
            "{pn:?}"
        );
        // všetky jazyky pri bežnom a najväčšom písme, témy len pri bežnom (chladný systém aj pri skúškach)
        let jazyky = if matches!(vp, VelkostPisma::Bezne | VelkostPisma::Najvacsie) {
            Jazyk::VSETKY.to_vec()
        } else {
            vec![Jazyk::Cs]
        };
        let temy_tu: Vec<&Tema> = if vp == VelkostPisma::Bezne { temy.clone() } else { vec![&NOC] };
        for j in jazyky {
            for t in &temy_tu {
                // rozloženie a presah stačí overiť v téme Noc, kontrast vo všetkých tmavých
                for (meno_stavu, o) in stavy(st) {
                    let meno = format!("{} {} {} {meno_stavu}", vp.text(), j.kod(), t.meno);
                    merat_kontrast(true);
                    let mut k = o.kresli(&Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j }, 1.0);
                    merat_kontrast(false);
                    let merania: Vec<Meranie> = k.merania.take().unwrap_or_default();
                    pocet += merania.len();
                    for m in &merania {
                        if let Some(min) = pozadovany_kontrast(t, m, true)
                            && m.najmensi + 1e-6 < min
                        {
                            chyby.push(format!("{meno}: „{}“ {:.2} : 1, treba {min}", m.co, m.najmensi));
                        }
                    }
                    if t.meno != NOC.meno {
                        continue;
                    }
                    let texty: Vec<&Meranie> =
                        merania.iter().filter(|m| !m.ikona && !m.co.trim().is_empty()).collect();
                    assert!(texty.len() >= 3, "{meno}: málo textov");
                    for m in &texty {
                        let o = 16.0;
                        assert!(
                            m.x >= pn.x + o
                                && m.x + m.w <= pn.x + pn.w - o
                                && m.y >= pn.y + o
                                && m.y + m.h <= pn.y + pn.h - o,
                            "{meno}: „{}“ {:?} mimo panela {pn:?}",
                            m.co,
                            (m.x, m.y, m.w, m.h)
                        );
                        // kód (veľké znaky v dlaždiciach) je väčší; ostatné aspoň popis
                        assert!(m.velkost + 1e-3 >= st.popis.velkost, "{meno}: „{}“ menší ako popis", m.co);
                    }
                    for (i, a) in texty.iter().enumerate() {
                        for b in &texty[i + 1..] {
                            let prekryv =
                                a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
                            assert!(!prekryv, "{meno}: „{}“ sa prekrýva s „{}“", a.co, b.co);
                        }
                    }
                }
            }
        }
    }
    assert!(pocet > 50, "málo meraní: {pocet}");
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}
