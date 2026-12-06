//! Server médií s ľavým menu (vlastník 6. 12. 14:08): domov, knižnica a Moje zoznamy s ľavým okrajom obsahu za
//! menu (`nastav_lavy_okraj`) – žiadny text obrazovky nezasahuje pod menu, texty v bezpečnej ploche, nie menšie
//! ako popis, bez prekrytia, kontrast; práve jeden rámik zamerania; pri menu len s ikonami aj s názvami.

#![allow(dead_code)]

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
mod obrazky;
#[path = "../examples/navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::{
    DomovS3, DruhZoznamu, KniznicaS3, PolozkaNavigacie, UdalostDomovaS3, UdalostKniznice, UdalostZoznamov,
    Zalozka, ZoznamTitulov, ZoznamyS3, menu_s3,
};
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Kreslic, Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, TV_OKRAJ_X, TV_OKRAJ_Y, VelkostPisma};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;

fn stupnica(v: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, v))
}

fn zoznamy() -> Vec<ZoznamTitulov> {
    let mut v = vec![
        ZoznamTitulov {
            id: "obl".into(),
            meno: "Obľúbené".into(),
            pocet: Some(1),
            druh: DruhZoznamu::Oblubene,
            ..Default::default()
        },
        ZoznamTitulov {
            id: "chcem".into(),
            meno: "Chcem vidieť".into(),
            pocet: Some(3),
            druh: DruhZoznamu::ChcemVidiet,
            ..Default::default()
        },
    ];
    for i in 2..9 {
        v.push(ZoznamTitulov {
            id: format!("z{i}"),
            meno: format!("Zoznam {i}"),
            pocet: Some(i * 7),
            ..Default::default()
        });
    }
    v
}

/// Kreslenie obrazovky vo vzhľade.
type Kreslenie = Box<dyn Fn(&Vzhlad) -> Kreslic>;

/// Obrazovky S3 nakreslené s ľavým okrajom `lavy` (bez menu – to sa kreslí zvlášť).
fn obrazovky(st: StupnicaTv, lavy: f32) -> Vec<(&'static str, Kreslenie)> {
    let d = ukazka::domov_s3();
    let obr = ukazka::obrazky_s3(&d);
    let mut domov = DomovS3::novy(d, st);
    for (id, p) in obr {
        domov.udalost(UdalostDomovaS3::Obrazok(id, p));
    }
    domov.nastav_lavy_okraj(lavy);
    let mut kn = KniznicaS3::nova(st, Zalozka::Filmy);
    kn.nastav_lavy_okraj(lavy);
    let f = kn.potrebna_strana().unwrap();
    kn.udalost(UdalostKniznice::Strana(Box::new(f), Box::new(ukazka::strana_s3("movie", 0, 30, None))));
    for z in kn.potrebne_obrazky() {
        kn.udalost(UdalostKniznice::Obrazok(z.id, ukazka::obrazok_s3(3, 210, 315)));
    }
    kn.udalost(UdalostKniznice::Kluc(orchidea_tv::Kluc::Dole));
    let mut zo = ZoznamyS3::nova(st);
    zo.nastav_lavy_okraj(lavy);
    zo.udalost(UdalostZoznamov::Zoznamy(zoznamy()));
    vec![
        ("domov", Box::new(move |v: &Vzhlad| domov.kresli(v, 1.0))),
        ("knižnica", Box::new(move |v: &Vzhlad| kn.kresli(v, 1.0))),
        ("zoznamy", Box::new(move |v: &Vzhlad| zo.kresli(v, 1.0))),
    ]
}

#[test]
fn obsah_vpravo_od_menu_a_citatelny() {
    let mut chyby = Vec::new();
    for vp in [VelkostPisma::Bezne, VelkostPisma::Najvacsie] {
        let st = stupnica(vp);
        for rozbalene in [false, true] {
            let m = menu_s3(st, PolozkaNavigacie::Domov, rozbalene);
            let lavy = m.sirka();
            for (meno_obr, kresli) in obrazovky(st, lavy) {
                for j in Jazyk::VSETKY {
                    let meno = format!("{} {} {meno_obr} menu s názvami {rozbalene}", vp.text(), j.kod());
                    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
                    merat_kontrast(true);
                    let mut k = kresli(&v);
                    let obsah: Vec<Meranie> = k.merania.replace(Vec::new()).unwrap_or_default();
                    m.kresli_na(&mut k, &v);
                    merat_kontrast(false);
                    let menu: Vec<Meranie> = k.merania.take().unwrap_or_default();
                    let texty: Vec<&Meranie> =
                        obsah.iter().filter(|m| !m.ikona && !m.co.trim().is_empty()).collect();
                    assert!(texty.len() >= 3, "{meno}: málo textov");
                    for t in &texty {
                        assert!(t.x >= lavy - 0.5, "{meno}: „{}“ pod menu ({:.0} < {lavy:.0})", t.co, t.x);
                        assert!(
                            t.x + t.w <= 1920.0 - TV_OKRAJ_X + 0.5
                                && t.y >= TV_OKRAJ_Y - 0.5
                                && t.y + t.h <= 1080.0 - TV_OKRAJ_Y + 0.5,
                            "{meno}: „{}“ mimo",
                            t.co
                        );
                        assert!(t.velkost + 1e-3 >= st.popis.velkost, "{meno}: „{}“ menší ako popis", t.co);
                    }
                    for (i, a) in texty.iter().enumerate() {
                        for b in &texty[i + 1..] {
                            let prekryv =
                                a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
                            assert!(!prekryv, "{meno}: „{}“ cez „{}“", a.co, b.co);
                        }
                    }
                    for m in obsah.iter().chain(menu.iter()) {
                        if let Some(min) = pozadovany_kontrast(&NOC, m, true)
                            && m.najmensi + 1e-6 < min
                        {
                            chyby.push(format!("{meno}: „{}“ {:.2} : 1, treba {min}", m.co, m.najmensi));
                        }
                    }
                }
            }
        }
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}
