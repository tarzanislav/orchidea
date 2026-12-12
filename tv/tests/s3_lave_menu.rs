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
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_AKCIA_BEZ_OREZANIA_X, TV_AKCIA_BEZ_OREZANIA_Y, VelkostPisma,
};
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
    obrazovky_s(st, lavy, true)
}

/// Obrazovky S3 s ľavým okrajom; `aktivny = false` – zameranie je v ľavom menu.
fn obrazovky_s(st: StupnicaTv, lavy: f32, aktivny: bool) -> Vec<(&'static str, Kreslenie)> {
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
    domov.nastav_aktivny(aktivny);
    kn.nastav_aktivny(aktivny);
    zo.nastav_aktivny(aktivny);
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
                        // H116: vodorovne bezpečná plocha akcie; najmenší rez = rok pod plagátom
                        assert!(
                            t.x + t.w <= 1920.0 - TV_AKCIA_BEZ_OREZANIA_X + 0.5
                                && t.y >= TV_AKCIA_BEZ_OREZANIA_Y - 0.5
                                && t.y + t.h <= 1080.0 - TV_AKCIA_BEZ_OREZANIA_Y + 0.5,
                            "{meno}: „{}“ mimo",
                            t.co
                        );
                        // H238: Moje zoznamy – počet titulov jemne menší ako rok karty (vlastník 11. 12.)
                        let najmensi = if meno_obr == "zoznamy" {
                            orchidea_tv::s3::zoznamy::najmensie_pismo(&st)
                        } else {
                            st.rok_karty().velkost
                        };
                        assert!(t.velkost + 1e-3 >= najmensi, "{meno}: „{}“ menší ako rok karty", t.co);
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

/// Počet súvislých oblastí farby rámika zamerania aspoň `min` bodov (rámiky zamerania na obraze).
fn ramiky(p: &orchidea_pismo::Platno, f: u32, min: usize) -> usize {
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
        if x1 - x0 >= min && y1 - y0 >= min {
            pocet += 1;
        }
    }
    pocet
}

/// Žiadosť A 7. 12. (H53): pri zameranom menu je na obrazovke len jedno zameranie – v menu; obsah bez rámika.
#[test]
fn jedno_zameranie_pri_zameranom_menu() {
    let st = stupnica(VelkostPisma::Bezne);
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    for rozbalene in [false, true] {
        let mut m = menu_s3(st, PolozkaNavigacie::Domov, rozbalene);
        m.zameraj(true);
        for (meno, kresli) in obrazovky_s(st, m.sirka(), false) {
            let mut k = kresli(&v);
            assert_eq!(ramiky(&k.p, NOC.zameranie, 40), 0, "{meno}: obsah bez zamerania");
            m.kresli_na(&mut k, &v);
            assert_eq!(ramiky(&k.p, NOC.zameranie, 40), 1, "{meno} (názvy {rozbalene}): len rámik v menu");
        }
        for (meno, kresli) in obrazovky_s(st, m.sirka(), true) {
            assert_eq!(ramiky(&kresli(&v).p, NOC.zameranie, 40), 1, "{meno}: zameranie v obsahu");
        }
    }
}

/// **H121 (vlastník 8. 12. 21:01):** v ľavom menu S3 samostatný orámovaný blok **Náhodný výber** medzi blokom
/// Domov · Filmy · Seriály · Moje zoznamy a blokom Hľadať, pod ním podpoložka **Filtre** omnoho menším písmom; obe sú
/// akcie (OK, aktívna časť ostáva, bez náhľadu po pokoji). Pri každej veľkosti písma × 3 jazyky a menu s názvami
/// aj len s ikonami: položky v bezpečnej ploche, neprekrývajú sa, text podpoložky menší ako text položiek.
#[test]
fn nahodny_vyber_v_menu_h121() {
    use PolozkaNavigacie as P;
    use orchidea_tv::Kluc;
    use orchidea_tv::lave_menu::{PrikazMenu, UdalostMenu};
    use orchidea_tv::s3::POLOZKY_MENU;
    assert_eq!(
        POLOZKY_MENU,
        [
            P::Domov,
            P::Filmy,
            P::Serialy,
            P::MojeZoznamy,
            P::Oblubene,
            P::NahodnyVyber,
            P::FiltreNahodneho,
            P::Hladat,
            P::Nastavenia,
            P::Odhlasit
        ]
    );
    for vp in VelkostPisma::VSETKY {
        let st = stupnica(vp);
        for rozbalene in [true, false] {
            let mut m = menu_s3(st, P::Filmy, rozbalene);
            let co = format!("{} názvy {rozbalene}", vp.text());
            let o: Vec<_> = (0..m.pocet()).map(|i| m.polozka(i)).collect();
            for (i, a) in o.iter().enumerate() {
                assert!(
                    a.y >= TV_AKCIA_BEZ_OREZANIA_Y - 0.5
                        && a.y + a.h <= 1080.0 - TV_AKCIA_BEZ_OREZANIA_Y + 0.5,
                    "{co}: položka {i}"
                );
                assert!(a.x >= TV_AKCIA_BEZ_OREZANIA_X - 0.5, "{co}: položka {i} vľavo");
                if let Some(b) = o.get(i + 1) {
                    assert!(a.y + a.h <= b.y + 0.5, "{co}: položka {i} cez {}", i + 1);
                }
            }
            // bloky: medzera pred Náhodným výberom a za Filtrami väčšia ako v bloku; podpoložka nižšia
            let medzera = |i: usize| o[i + 1].y - (o[i].y + o[i].h);
            // H172: Obľúbené (4) v prvom bloku pod Mojimi zoznamami
            assert!(medzera(3) < medzera(4), "{co}: Obľúbené v bloku so zoznamami");
            assert!(medzera(4) > medzera(0) + 1.0 && medzera(6) > medzera(0) + 1.0, "{co}: samostatný blok");
            assert!(medzera(5) < medzera(4), "{co}: Filtre v bloku Náhodného výberu");
            assert!(o[6].h < o[5].h, "{co}: podpoložka nižšia");
            // akcie: OK nemení aktívnu časť, náhľad po pokoji nie je
            m.zameraj(true);
            for _ in 0..3 {
                m.udalost(UdalostMenu::Kluc(Kluc::Dole));
            }
            // H172 (bod 4): Obľúbené pod Mojimi zoznamami – časť s náhľadom
            assert_eq!(m.zamerana(), Some(P::Oblubene));
            assert!(m.potrebny_pokoj().is_some(), "{co}: Obľúbené – náhľad");
            m.udalost(UdalostMenu::Kluc(Kluc::Dole));
            assert_eq!(m.zamerana(), Some(P::NahodnyVyber));
            // H172 (bod 3a): Náhodný výber je časť – náhľad po pokoji (obrazovka Náhodný výber), OK = Otvor
            // (hostiteľ: ďalšie návrhy, zameranie ostáva v menu)
            assert!(m.potrebny_pokoj().is_some(), "{co}: Náhodný výber – náhľad");
            assert_eq!(m.udalost(UdalostMenu::Pokoj).prikaz, Some(PrikazMenu::Nahlad(P::NahodnyVyber)));
            assert_eq!(
                m.udalost(UdalostMenu::Kluc(Kluc::Ok)).prikaz,
                Some(PrikazMenu::Otvor(P::NahodnyVyber))
            );
            assert_eq!(m.aktivna(), P::NahodnyVyber, "{co}: aktívna časť po náhľade");
            // Filtre ostávajú akcia: len OK, aktívna časť sa nemení
            m.udalost(UdalostMenu::Kluc(Kluc::Dole));
            assert_eq!(m.zamerana(), Some(P::FiltreNahodneho));
            assert_eq!(m.potrebny_pokoj(), None);
            assert_eq!(
                m.udalost(UdalostMenu::Kluc(Kluc::Ok)).prikaz,
                Some(PrikazMenu::Otvor(P::FiltreNahodneho))
            );
            assert_eq!(m.aktivna(), P::NahodnyVyber, "{co}: aktívna časť ostáva");
            m.udalost(UdalostMenu::Kluc(Kluc::Dole));
            assert_eq!(m.zamerana(), Some(P::Hladat));
            assert!(m.potrebny_pokoj().is_some(), "{co}: Hľadať – náhľad ako doteraz");
            // texty: Filtre menším písmom, všetko v páse menu a bez prekrytia (každý jazyk); menu s názvami
            // zamerané (pri málo miesta sú názvy len vtedy), len ikony nezamerané (bez bubliny)
            m.zameraj(rozbalene);
            for j in Jazyk::VSETKY {
                let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
                merat_kontrast(true);
                let mut k = Kreslic::novy(1920.0, 1080.0, 1.0, NOC.okolie);
                m.kresli_na(&mut k, &v);
                merat_kontrast(false);
                let t: Vec<Meranie> = k
                    .merania
                    .take()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|x| !x.ikona && !x.co.trim().is_empty())
                    .collect();
                if !rozbalene {
                    assert!(t.is_empty(), "{co}: len ikony");
                    continue;
                }
                let filtre = orchidea_tv::texty::text(j, "s3.kniznica.filtre");
                let nahodny = orchidea_tv::texty::text(j, "s3.kniznica.nahodne");
                let f = t.iter().find(|x| x.co == filtre).unwrap_or_else(|| panic!("{co} {j:?}: Filtre"));
                let n =
                    t.iter().find(|x| x.co == nahodny).unwrap_or_else(|| panic!("{co} {j:?}: Náhodný výber"));
                // pri referencii 18 / 28; pri menšom písme drží podpoložku spodná hranica rezu kategórie (18);
                // H170: menu S3 o 1/3 menšie (kategória) – podpoložka najviac 0,8 položky, ak ju nedrží spodná
                // hranica písma (rok pod plagátom; najväčšie písmo 26 / 32)
                assert!(
                    f.velkost < n.velkost
                        && f.velkost <= (n.velkost * 0.8).max(st.rok_karty().velkost) + 1e-3,
                    "{co} {j:?}: omnoho menšie písmo {} / {}",
                    f.velkost,
                    n.velkost
                );
                assert!(f.velkost + 1e-3 >= st.rok_karty().velkost, "{co} {j:?}: nie menšie ako rok karty");
                assert!((f.x - n.x).abs() < 0.5, "{co} {j:?}: Filtre zarovnané s textom Náhodného výberu");
                for x in &t {
                    assert!(x.x + x.w <= m.sirka_s_nazvami() + 0.5, "{co} {j:?}: „{}“ v páse menu", x.co);
                }
                for (i, a) in t.iter().enumerate() {
                    for b in &t[i + 1..] {
                        let d = 0.5;
                        assert!(
                            !(a.x + d < b.x + b.w
                                && a.x + a.w > b.x + d
                                && a.y + d < b.y + b.h
                                && a.y + a.h > b.y + d),
                            "{co} {j:?}: „{}“ cez „{}“",
                            a.co,
                            b.co
                        );
                    }
                }
            }
        }
    }
}
