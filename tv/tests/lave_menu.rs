//! Ľavé menu našich aplikácií a stĺpec kategórií – model aj nakreslený obraz: pohyb, OK, prepínač ikony / názvy,
//! ▶ / ◀ medzi časťami, skok na písmeno, Home / End, myš; každá položka v bezpečnej ploche; text v bezpečnej
//! ploche, nie menší ako popis, bez prekrytia, kontrast; práve jeden rámik zamerania.

#![allow(dead_code)]

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
mod obrazky;
#[path = "../examples/navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::lave_menu::{PrikazMenu, UdalostMenu};
use orchidea_tv::stlpec_kategorii::{PrikazStlpca, StlpecKategorii, UdalostStlpca};
use orchidea_tv::texty::Jazyk;
use orchidea_tv::{Kluc, Mys};
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Kreslic, Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, OkrajeTv, StupnicaTv, TV_AKCIA_X_BEZ_OREZANIA, TV_AKCIA_Y_BEZ_OREZANIA, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova};
use orchidea_vzhlad::tema::{NOC, TEMY, Tema};

const PLNE: bool = cfg!(target_arch = "x86_64");

fn stupnica(v: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, v))
}

/// H116: vodorovne bezpečná plocha akcie (3,5 % – menu pri ľavom okraji), zvislo 5 %.
fn v_bezpecnej_ploche(x: f32, y: f32, w: f32, h: f32) -> bool {
    x >= TV_AKCIA_X_BEZ_OREZANIA - 0.5
        && x + w <= 1920.0 - TV_AKCIA_X_BEZ_OREZANIA + 0.5
        && y >= TV_AKCIA_Y_BEZ_OREZANIA - 0.5
        && y + h <= 1080.0 - TV_AKCIA_Y_BEZ_OREZANIA + 0.5
}

fn stlpec(st: StupnicaTv, x: f32) -> StlpecKategorii {
    StlpecKategorii::novy(
        st,
        x,
        StlpecKategorii::odporucana_sirka(&st),
        "Kategórie",
        ukazka::kategorie_iptv(),
    )
}

/// H116: kategórie dvakrát (riadky stĺpca sú o 1/3 nižšie – 13 kategórií sa zmestí celých, posun treba dlhší zoznam).
fn kategorie_dlhe() -> Vec<orchidea_tv::stlpec_kategorii::Kategoria> {
    let mut v = ukazka::kategorie_iptv();
    v.extend(ukazka::kategorie_iptv().into_iter().map(|mut k| {
        k.nazov = format!("{} 2", k.nazov);
        k
    }));
    v
}

#[test]
fn menu_pohyb_ok_prepinac_a_mys() {
    let st = StupnicaTv::REFERENCNA;
    let mut m = ukazka::menu_iptv(st, false);
    assert_eq!(m.udalost(UdalostMenu::Kluc(Kluc::Dole)).prikaz, None, "nezamerané menu kláves nechá");
    assert!(m.zameraj(true).is_some());
    assert_eq!(m.zamerana(), Some(3), "zameraná aktívna časť (Živá TV)");
    m.udalost(UdalostMenu::Kluc(Kluc::Dole));
    assert_eq!(m.udalost(UdalostMenu::Kluc(Kluc::Ok)).prikaz, Some(PrikazMenu::Otvor(4)));
    assert_eq!(m.aktivna(), 4);
    // skok na písmeno, Home / End
    m.udalost(UdalostMenu::Kluc(Kluc::Znak('h')));
    assert_eq!(m.zamerana(), Some(0), "Hľadať");
    m.udalost(UdalostMenu::Kluc(Kluc::Znak('h')));
    assert_eq!(m.zamerana(), Some(2), "História");
    m.udalost(UdalostMenu::Kluc(Kluc::Koniec));
    assert_eq!(m.zamerana(), None, "posledný je prepínač");
    assert_eq!(m.udalost(UdalostMenu::Kluc(Kluc::Dole)).prikaz, None);
    // prepínač: názvy – menu je širšie, obsah sa posunie
    let pred = m.sirka();
    let o = m.udalost(UdalostMenu::Kluc(Kluc::Ok));
    assert_eq!(o.prikaz, Some(PrikazMenu::Rozbalene(true)));
    assert!(m.rozbalene() && m.sirka() > pred + 100.0, "{} → {}", pred, m.sirka());
    assert_eq!(o.prekresli.map(|p| p.w), Some(1920.0), "celá obrazovka");
    m.udalost(UdalostMenu::Kluc(Kluc::Zaciatok));
    assert_eq!(m.zamerana(), Some(0));
    assert_eq!(m.udalost(UdalostMenu::Kluc(Kluc::Vpravo)).prikaz, Some(PrikazMenu::DoObsahu));
    assert!(!m.v_menu());
    // myš zameria a otvorí aj nezamerané menu
    let o = m.polozka(5);
    let (cx, cy) = (o.x + o.w / 2.0, o.y + o.h / 2.0);
    assert!(m.udalost(UdalostMenu::Mys(Mys::Pohyb { x: cx, y: cy })).prekresli.is_some());
    assert!(m.v_menu() && m.zamerana() == Some(5));
    assert_eq!(
        m.udalost(UdalostMenu::Mys(Mys::Stlacenie { x: cx, y: cy })).prikaz,
        Some(PrikazMenu::Otvor(5))
    );
    assert_eq!(m.udalost(UdalostMenu::Kluc(Kluc::Spat)).prikaz, Some(PrikazMenu::Spat));
}

#[test]
fn menu_polozky_v_bezpecnej_ploche_bez_prekrytia() {
    for vp in VelkostPisma::VSETKY {
        for rozbalene in [false, true] {
            let m = ukazka::menu_iptv(stupnica(vp), rozbalene);
            let o: Vec<_> = (0..m.pocet()).map(|i| m.polozka(i)).collect();
            for (i, a) in o.iter().enumerate() {
                assert!(
                    v_bezpecnej_ploche(a.x, a.y, a.w, a.h),
                    "{} {rozbalene}: položka {i} {a:?}",
                    vp.text()
                );
                for b in &o[i + 1..] {
                    assert!(
                        a.y + a.h <= b.y + 0.01 || b.y + b.h <= a.y + 0.01,
                        "{} {rozbalene}: prekryv",
                        vp.text()
                    );
                }
                assert!(a.x + a.w < m.sirka(), "obsah začína za menu");
            }
        }
    }
}

#[test]
fn stlpec_pohyb_vyber_posun_a_mys() {
    let st = StupnicaTv::REFERENCNA;
    let mut s = StlpecKategorii::novy(
        st,
        300.0,
        StlpecKategorii::odporucana_sirka(&st),
        "Kategórie",
        kategorie_dlhe(),
    );
    assert!(s.viditelnych() < kategorie_dlhe().len(), "zoznam dlhší ako stĺpec");
    assert!(s.zameraj(true).is_some());
    assert_eq!(s.zamerana(), Some(0));
    s.udalost(UdalostStlpca::Kluc(Kluc::Dole));
    assert_eq!(s.udalost(UdalostStlpca::Kluc(Kluc::Ok)).prikaz, Some(PrikazStlpca::Vyber(1)));
    assert_eq!(s.vybrana(), 1);
    // skok na písmeno: „s“ – Slovenské, Športové (Š = S), Správy
    s.udalost(UdalostStlpca::Kluc(Kluc::Znak('s')));
    assert_eq!(s.zamerana(), Some(2));
    s.udalost(UdalostStlpca::Kluc(Kluc::Znak('s')));
    assert_eq!(s.zamerana(), Some(4));
    // End: posledná kategória viditeľná
    s.udalost(UdalostStlpca::Kluc(Kluc::Koniec));
    let n = kategorie_dlhe().len();
    assert_eq!(s.zamerana(), Some(n - 1));
    let o = s.riadok(n - 1);
    assert!(v_bezpecnej_ploche(o.x, o.y, o.w, o.h), "{o:?}");
    s.udalost(UdalostStlpca::Kluc(Kluc::Zaciatok));
    assert_eq!(s.zamerana(), Some(0));
    // koliesko posúva, zameranie ostane viditeľné
    s.udalost(UdalostStlpca::Mys(Mys::Koliesko { riadky: 3 }));
    let z = s.zamerana().unwrap();
    let o = s.riadok(z);
    assert!(z > 0 && v_bezpecnej_ploche(o.x, o.y, o.w, o.h));
    // ◀ do menu, ▶ do obsahu
    assert_eq!(s.udalost(UdalostStlpca::Kluc(Kluc::Vlavo)).prikaz, Some(PrikazStlpca::DoMenu));
    assert!(!s.v_stlpci());
    let o = s.riadok(z + 1);
    let a = s.udalost(UdalostStlpca::Mys(Mys::Stlacenie { x: o.x + 20.0, y: o.y + o.h / 2.0 }));
    assert_eq!(a.prikaz, Some(PrikazStlpca::Vyber(z + 1)));
    assert_eq!(s.udalost(UdalostStlpca::Kluc(Kluc::Vpravo)).prikaz, Some(PrikazStlpca::DoObsahu));
}

/// Súvislé oblasti bodov presne farby `f` väčšie ako 40 × 40 (rámiky zamerania).
fn ramiky(p: &orchidea_pismo::Platno, f: u32) -> usize {
    let (w, h) = (p.sirka, p.vyska);
    let mut videny = vec![false; w * h];
    let mut pocet = 0;
    for start in 0..w * h {
        if videny[start] || p.body[start] != f {
            continue;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        let mut z = vec![start];
        videny[start] = true;
        while let Some(i) = z.pop() {
            let (x, y) = (i % w, i / w);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            for j in [i.wrapping_sub(1), i + 1, i.wrapping_sub(w), i + w] {
                if j < w * h && (j / w == y || j % w == x) && !videny[j] && p.body[j] == f {
                    videny[j] = true;
                    z.push(j);
                }
            }
        }
        if x1 - x0 >= 40 && y1 - y0 >= 40 {
            pocet += 1;
        }
    }
    pocet
}

#[test]
fn obraz_citatelny_pri_kazdej_velkosti_a_jazyku() {
    let velkosti = if PLNE { VelkostPisma::VSETKY.to_vec() } else { vec![VelkostPisma::Najvacsie] };
    let mut chyby = Vec::new();
    for vp in velkosti {
        let st = stupnica(vp);
        let jazyky = if matches!(vp, VelkostPisma::Bezne | VelkostPisma::Najvacsie) {
            Jazyk::VSETKY.to_vec()
        } else {
            vec![Jazyk::Cs]
        };
        let temy: Vec<&Tema> = if PLNE && vp == VelkostPisma::Bezne {
            TEMY.iter().copied().filter(|t| t.tmava).collect()
        } else {
            vec![&NOC]
        };
        for j in jazyky {
            for t in &temy {
                // stavy: ikony so zameraným menu (bublina), názvy so zameraným stĺpcom
                for (rozbalene, menu_zamerane) in [(false, true), (true, false), (true, true)] {
                    let meno = format!(
                        "{} {} {} rozbalené {rozbalene} menu {menu_zamerane}",
                        vp.text(),
                        j.kod(),
                        t.meno
                    );
                    let mut m = ukazka::menu_iptv(st, rozbalene);
                    let mut s = stlpec(st, m.sirka());
                    if menu_zamerane {
                        m.zameraj(true);
                        m.udalost(UdalostMenu::Kluc(Kluc::Dole));
                    } else {
                        s.zameraj(true);
                        s.udalost(UdalostStlpca::Kluc(Kluc::Dole));
                    }
                    let v = Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j };
                    let mut k = Kreslic::novy(1920.0, 1080.0, 1.0, t.okolie);
                    prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None, OkrajeTv::ZIADNE);
                    merat_kontrast(true);
                    let mut k2 = Kreslic::novy(1920.0, 1080.0, 1.0, t.okolie);
                    k2.p.body.copy_from_slice(&k.p.body);
                    k2.merania = Some(Vec::new());
                    // stĺpec pod menu; bublina menu smie prekryť stĺpec (je nad ním) – merajú sa zvlášť
                    s.kresli_na(&mut k2, &v);
                    let merania_stlpca: Vec<Meranie> = k2.merania.replace(Vec::new()).unwrap_or_default();
                    m.kresli_na(&mut k2, &v);
                    merat_kontrast(false);
                    let merania_menu: Vec<Meranie> = k2.merania.take().unwrap_or_default();
                    assert_eq!(ramiky(&k2.p, t.zameranie), 1, "{meno}: rámikov zamerania");
                    for merania in [&merania_stlpca, &merania_menu] {
                        for m in merania.iter() {
                            if let Some(min) = pozadovany_kontrast(t, m, true)
                                && m.najmensi + 1e-6 < min
                            {
                                chyby.push(format!("{meno}: „{}“ {:.2} : 1, treba {min}", m.co, m.najmensi));
                            }
                        }
                        let texty: Vec<&Meranie> =
                            merania.iter().filter(|m| !m.ikona && !m.co.trim().is_empty()).collect();
                        for m in &texty {
                            assert!(v_bezpecnej_ploche(m.x, m.y, m.w, m.h), "{meno}: „{}“ mimo", m.co);
                            // H116: stĺpec kategórií o 1/3 menší (počty rezom názvu karty)
                            assert!(
                                m.velkost + 1e-3 >= st.nazov_karty().velkost,
                                "{meno}: „{}“ menší ako názov karty",
                                m.co
                            );
                        }
                        for (i, a) in texty.iter().enumerate() {
                            for b in &texty[i + 1..] {
                                let prekryv =
                                    a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
                                assert!(!prekryv, "{meno}: „{}“ cez „{}“", a.co, b.co);
                            }
                        }
                    }
                    if rozbalene {
                        assert!(
                            merania_menu.iter().any(|m| m.co == orchidea_tv::texty::text(j, "menu.ziva_tv"))
                        );
                    } else {
                        // len ikony: jediný text menu je bublina zameranej položky
                        let t: Vec<_> =
                            merania_menu.iter().filter(|m| !m.ikona && !m.co.trim().is_empty()).collect();
                        assert_eq!(t.len(), 1, "{meno}: bublina");
                    }
                }
            }
        }
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

/// Žiadosť A 7. 12. (H53): statické podložky a položky zvlášť – spolu bod po bode ako `kresli_na`; kľúč podložiek
/// sa pri pohybe v menu nemení; oblasť pri názvoch bez bubliny (užšia).
#[test]
fn podlozky_a_polozky_zvlast_a_uzsia_oblast() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    for vp in VelkostPisma::VSETKY {
        let st = stupnica(vp);
        for rozbalene in [false, true] {
            let mut m = ukazka::menu_iptv(st, rozbalene);
            m.zameraj(true);
            let kluc = m.kluc_podloziek();
            m.udalost(UdalostMenu::Kluc(Kluc::Dole));
            assert_eq!(m.kluc_podloziek(), kluc, "pohyb v menu podložky nemení");
            for mierka in [2.0 / 3.0, 1.0] {
                let mut a = Kreslic::novy(1920.0, 1080.0, mierka, NOC.okolie);
                prvky_tv::pozadie_domova(&mut a, &NOC, PozadieDomova::Farebne, None, OkrajeTv::ZIADNE);
                let mut b = Kreslic::novy(1920.0, 1080.0, mierka, NOC.okolie);
                prvky_tv::pozadie_domova(&mut b, &NOC, PozadieDomova::Farebne, None, OkrajeTv::ZIADNE);
                m.kresli_na(&mut a, &v);
                m.kresli_podlozky(&mut b, &v);
                m.kresli_polozky(&mut b, &v);
                assert!(a.p.body == b.p.body, "{} názvy {rozbalene}: zvlášť = spolu", vp.text());
            }
            let o = m.oblast();
            if rozbalene && !m.nad_obsahom() {
                assert!(o.w <= m.sirka() + 40.0 + 1e-3, "{}: pri názvoch len menu s tieňom", vp.text());
            }
            assert!(o.w >= m.sirka(), "{}: oblasť pokryje menu", vp.text());
        }
    }
}

/// Pás `oblast()` po pohybe v menu = celé kreslenie (to, čo sa mení, je v páse).
#[test]
fn pas_menu_pokryje_zmenu_pri_pohybe() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    for vp in [VelkostPisma::Bezne, VelkostPisma::Najvacsie] {
        for rozbalene in [false, true] {
            let mut m = ukazka::menu_iptv(stupnica(vp), rozbalene);
            m.zameraj(true);
            let kresli = |m: &orchidea_tv::lave_menu::LaveMenu<u8>| {
                let mut k = Kreslic::novy(1920.0, 1080.0, 1.0, NOC.okolie);
                prvky_tv::pozadie_domova(&mut k, &NOC, PozadieDomova::Farebne, None, OkrajeTv::ZIADNE);
                m.kresli_na(&mut k, &v);
                k.p
            };
            let pred = kresli(&m);
            m.udalost(UdalostMenu::Kluc(Kluc::Dole));
            let po = kresli(&m);
            let o = m.oblast();
            for y in 0..1080usize {
                for x in 0..1920usize {
                    let i = y * 1920 + x;
                    if pred.body[i] != po.body[i] {
                        assert!(
                            (x as f32) < o.x + o.w && (y as f32) < o.y + o.h,
                            "{} názvy {rozbalene}: zmena ({x}, {y}) mimo pásu {o:?}",
                            vp.text()
                        );
                    }
                }
            }
        }
    }
}

/// Menu bez OK (vlastník 7. 12.): po pohybe v zameranom menu chce pokoj 300 ms (raz po každom pohybe); Pokoj
/// vráti náhľad časti a zameranie ostane v menu; dolná skupina (Zdroje) a prepínač len cez OK; bez zamerania nič.
#[test]
fn menu_bez_ok_nahlad_po_pokoji() {
    use orchidea_tv::iptv::{CastIptv, menu_iptv};
    use orchidea_tv::lave_menu::POKOJ_MENU_MS;
    let mut m = menu_iptv(stupnica(VelkostPisma::Bezne), CastIptv::ZivaTv, true);
    assert_eq!(m.potrebny_pokoj(), None, "menu nie je zamerané");
    m.zameraj(true);
    assert_eq!(m.potrebny_pokoj(), None, "zameraná je aktívna časť");
    m.udalost(UdalostMenu::Kluc(Kluc::Dole));
    assert_eq!(m.zamerana(), Some(CastIptv::Filmy));
    assert_eq!(m.potrebny_pokoj(), Some(POKOJ_MENU_MS));
    let o = m.udalost(UdalostMenu::Pokoj);
    assert_eq!(o.prikaz, Some(PrikazMenu::Nahlad(CastIptv::Filmy)));
    assert!(o.prekresli.is_some() && m.v_menu(), "zameranie ostáva v menu");
    assert_eq!(m.potrebny_pokoj(), None, "raz po pohybe");
    assert_eq!(m.udalost(UdalostMenu::Pokoj).prikaz, None);
    m.udalost(UdalostMenu::Kluc(Kluc::Dole));
    assert_eq!(m.potrebny_pokoj(), Some(POKOJ_MENU_MS), "po ďalšom pohybe znova");
    // dolná skupina (Zdroje) a prepínač len cez OK
    while m.zamerana() != Some(CastIptv::Zdroje) {
        m.udalost(UdalostMenu::Kluc(Kluc::Dole));
    }
    assert_eq!(m.potrebny_pokoj(), None);
    m.udalost(UdalostMenu::Kluc(Kluc::Dole));
    assert_eq!(m.zamerana(), None, "prepínač");
    assert_eq!(m.potrebny_pokoj(), None);
    m.zameraj(false);
    assert_eq!(m.udalost(UdalostMenu::Pokoj).prikaz, None);
}
