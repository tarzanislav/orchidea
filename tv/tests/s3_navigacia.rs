//! Bočný panel servera médií – ovládač (šípky, OK, ▶/Späť, skok na písmeno), myš (kurzor, klik, klik mimo),
//! obraz nad obrazovkou S3 pri každej veľkosti písma, v troch jazykoch a na štyroch TV (texty v bezpečnej ploche
//! a v paneli, popis, prekrytie, kontrast, jeden rámik), prekreslenie len panela. Predstava vlastníka 6. 12.

use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::{
    NavigaciaS3, OdozvaNavigacie, PolozkaNavigacie, PrikazNavigacie, UdalostNavigacie, UdalostZoznamov,
    ZoznamTitulov, ZoznamyS3,
};
use orchidea_tv::texty::Jazyk;
use orchidea_tv::{Kluc, Mys};
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_OKRAJ_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_Y, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY, Tema};

const PLNE: bool = cfg!(target_arch = "x86_64");

fn k(o: &mut NavigaciaS3, kl: Kluc) -> OdozvaNavigacie {
    o.udalost(UdalostNavigacie::Kluc(kl))
}

#[test]
fn ovladac_a_mys() {
    let mut n = NavigaciaS3::nova(StupnicaTv::REFERENCNA, PolozkaNavigacie::Filmy);
    assert_eq!(n.zamerana(), PolozkaNavigacie::Filmy, "zameraná aktívna");
    assert!(k(&mut n, Kluc::Dole).prekresli.is_some());
    assert_eq!(n.zamerana(), PolozkaNavigacie::Serialy);
    assert_eq!(k(&mut n, Kluc::Ok).prikaz, Some(PrikazNavigacie::Otvor(PolozkaNavigacie::Serialy)));
    for _ in 0..10 {
        k(&mut n, Kluc::Dole);
    }
    assert_eq!(n.zamerana(), PolozkaNavigacie::Odhlasit);
    assert_eq!(k(&mut n, Kluc::Dole), OdozvaNavigacie::default());
    k(&mut n, Kluc::Znak('m'));
    assert_eq!(n.zamerana(), PolozkaNavigacie::MojeZoznamy);
    for kl in [Kluc::Vpravo, Kluc::Spat, Kluc::Ponuka] {
        assert_eq!(k(&mut n, kl).prikaz, Some(PrikazNavigacie::Zavriet));
    }
    // myš: kurzor nad Domov, klik, klik mimo panela
    let o = n.polozka(0);
    let (x, y) = (o.x + o.w / 2.0, o.y + o.h / 2.0);
    assert!(n.udalost(UdalostNavigacie::Mys(Mys::Pohyb { x, y })).prekresli.is_some());
    assert_eq!(n.zamerana(), PolozkaNavigacie::Domov);
    assert_eq!(
        n.udalost(UdalostNavigacie::Mys(Mys::Stlacenie { x, y })).prikaz,
        Some(PrikazNavigacie::Otvor(PolozkaNavigacie::Domov))
    );
    assert_eq!(
        n.udalost(UdalostNavigacie::Mys(Mys::Stlacenie { x: 1700.0, y: 500.0 })).prikaz,
        Some(PrikazNavigacie::Zavriet)
    );
    // položky v paneli a v bezpečnej ploche, Odhlásiť dole
    for i in 0..PolozkaNavigacie::VSETKY.len() {
        let o = n.polozka(i);
        assert!(
            o.x + o.w <= n.sirka() + 0.5
                && o.y >= TV_OKRAJ_BEZ_OREZANIA_Y - 0.5
                && o.y + o.h <= 1080.0 - TV_OKRAJ_BEZ_OREZANIA_Y + 0.5
        );
    }
    assert!(n.polozka(6).y > n.polozka(5).y + n.polozka(5).h);
}

fn v_bezpecnej_ploche(x: f32, y: f32, w: f32, h: f32) -> bool {
    x >= TV_OKRAJ_BEZ_OREZANIA_X - 0.5
        && x + w <= 1920.0 - TV_OKRAJ_BEZ_OREZANIA_X + 0.5
        && y >= TV_OKRAJ_BEZ_OREZANIA_Y - 0.5
        && y + h <= 1080.0 - TV_OKRAJ_BEZ_OREZANIA_Y + 0.5
}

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

fn obsah(st: StupnicaTv) -> ZoznamyS3 {
    let mut z = ZoznamyS3::nova(st);
    z.udalost(UdalostZoznamov::Zoznamy(
        (0..12)
            .map(|i| ZoznamTitulov {
                id: format!("{i}"),
                meno: format!("Zoznam {i}"),
                pocet: Some(i),
                ..Default::default()
            })
            .collect(),
    ));
    z
}

/// Panel nad obrazovkou Moje zoznamy – merajú sa len texty panela.
fn zmeraj(st: StupnicaTv, n: &NavigaciaS3, v: &Vzhlad) -> (orchidea_vzhlad::kreslic::Kreslic, Vec<Meranie>) {
    merat_kontrast(true);
    let mut kr = obsah(st).kresli(v, 1.0);
    merat_kontrast(false);
    kr.merania = Some(Vec::new());
    n.kresli_na(&mut kr, v);
    let m = kr.merania.take().unwrap_or_default();
    (kr, m)
}

#[test]
fn obraz_citatelny_pri_kazdej_velkosti_jazyku_a_tv() {
    let rozmery: &[(u8, u8)] = if PLNE { &[(0, 0), (70, 39), (95, 54), (143, 80)] } else { &[(95, 54)] };
    let velkosti = if PLNE { VelkostPisma::VSETKY.to_vec() } else { vec![VelkostPisma::Najvacsie] };
    let mut chyby = Vec::new();
    for &(sw, sh) in rozmery {
        for &vp in &velkosti {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
            let temy: Vec<&Tema> = if PLNE && vp == VelkostPisma::Bezne && sw == 95 {
                TEMY.iter().copied().filter(|t| t.tmava).collect()
            } else {
                vec![&NOC]
            };
            for j in Jazyk::VSETKY {
                for t in &temy {
                    for (aktivna, kroky) in [
                        (PolozkaNavigacie::Domov, 0),
                        (PolozkaNavigacie::MojeZoznamy, 2),
                        (PolozkaNavigacie::Filmy, 6),
                    ] {
                        let meno =
                            format!("{sw}×{sh} {} {} {} {aktivna:?}+{kroky}", vp.text(), j.kod(), t.meno);
                        let v = Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j };
                        let mut n = NavigaciaS3::nova(st, aktivna);
                        for _ in 0..kroky {
                            k(&mut n, Kluc::Dole);
                        }
                        let (kr, m) = zmeraj(st, &n, &v);
                        for x in &m {
                            if let Some(min) = pozadovany_kontrast(t, x, true)
                                && x.najmensi + 1e-6 < min
                            {
                                chyby.push(format!("{meno}: „{}“ {:.2} : 1, treba {min}", x.co, x.najmensi));
                            }
                        }
                        let texty: Vec<&Meranie> =
                            m.iter().filter(|x| !x.ikona && !x.co.trim().is_empty()).collect();
                        assert_eq!(texty.len(), 7, "{meno}: sedem položiek");
                        for x in &texty {
                            assert!(
                                v_bezpecnej_ploche(x.x, x.y, x.w, x.h),
                                "{meno}: „{}“ mimo bezpečnej plochy",
                                x.co
                            );
                            assert!(x.x + x.w <= n.sirka() + 0.5, "{meno}: „{}“ mimo panela", x.co);
                            assert!(
                                x.velkost + 1e-3 >= st.popis.velkost,
                                "{meno}: „{}“ menší ako popis",
                                x.co
                            );
                        }
                        for (i, a) in texty.iter().enumerate() {
                            for b in &texty[i + 1..] {
                                let prekryv =
                                    a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
                                assert!(!prekryv, "{meno}: „{}“ cez „{}“", a.co, b.co);
                            }
                        }
                        if PLNE && t.meno == NOC.meno && j == Jazyk::Sk {
                            assert_eq!(ramiky(&kr.p, t.zameranie), 1, "{meno}: rámikov zamerania");
                        }
                    }
                }
            }
        }
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

#[test]
fn prekreslenie_len_panela() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Cs };
    for st in
        [StupnicaTv::REFERENCNA, StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Najvacsie))]
    {
        let mut n = NavigaciaS3::nova(st, PolozkaNavigacie::Domov);
        let kresli = |n: &NavigaciaS3| {
            let mut kr = obsah(st).kresli(&v, 1.0);
            n.kresli_na(&mut kr, &v);
            kr.p
        };
        let mut pred = kresli(&n);
        for kl in [Kluc::Dole, Kluc::Dole, Kluc::Dole, Kluc::Dole, Kluc::Dole, Kluc::Dole, Kluc::Hore] {
            let a = k(&mut n, kl);
            let po = kresli(&n);
            let ob = a.prekresli.expect("zmena");
            for (i, (x, y)) in pred.body.iter().zip(&po.body).enumerate() {
                if x != y {
                    let (bx, by) = ((i % po.sirka) as f32, (i / po.sirka) as f32);
                    assert!(
                        bx >= ob.x.floor()
                            && bx < (ob.x + ob.w).ceil()
                            && by >= ob.y.floor()
                            && by < (ob.y + ob.h).ceil(),
                        "{kl:?}: bod ({bx}, {by}) mimo {ob:?}"
                    );
                }
            }
            pred = po;
        }
    }
}
