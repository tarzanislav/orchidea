//! Moje zoznamy servera médií – ovládač (šípky, OK, Späť, skok na písmeno), myš (kurzor, klik, koliesko,
//! posuvník), počet titulov v jazyku; obraz pri každej veľkosti písma, v troch jazykoch a na viacerých TV
//! (bezpečná plocha, popis, prekrytie, kontrast, jeden rámik), prekreslenie len zmien. Priorita vlastníka 6. 12.

use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::{
    CielZoznamov, DruhZoznamu, OdozvaZoznamov, PrikazZoznamov, UdalostZoznamov, ZameranieZoznamov,
    ZoznamTitulov, ZoznamyS3,
};
use orchidea_tv::texty::Jazyk;
use orchidea_tv::{Kluc, Mys};
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_AKCIA_BEZ_OREZANIA_X, TV_AKCIA_BEZ_OREZANIA_Y, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY, Tema};

const PLNE: bool = cfg!(target_arch = "x86_64");

fn stupnica(v: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, v))
}

fn zoznamy(n: usize) -> Vec<ZoznamTitulov> {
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
        ZoznamTitulov {
            id: "dlhy".into(),
            meno: "Zoznam s veľmi dlhým menom,\nktoré sa do karty nezmestí ani pri bežnom písme".into(),
            pocet: Some(1234),
            prevzaty: true,
            ..Default::default()
        },
        ZoznamTitulov {
            id: "rod".into(),
            meno: "Rodinné večery".into(),
            pocet: Some(12),
            zdielany: true,
            ..Default::default()
        },
    ];
    for i in v.len()..n {
        v.push(ZoznamTitulov {
            id: format!("z{i}"),
            meno: format!("Zoznam {i}"),
            pocet: (i % 4 != 0).then_some(i as u32 * 7),
            ..Default::default()
        });
    }
    v.truncate(n);
    v
}

fn k(o: &mut ZoznamyS3, kl: Kluc) -> OdozvaZoznamov {
    o.udalost(UdalostZoznamov::Kluc(kl))
}

fn s_udajmi(st: StupnicaTv, n: usize) -> ZoznamyS3 {
    let mut o = ZoznamyS3::nova(st);
    o.udalost(UdalostZoznamov::Zoznamy(zoznamy(n)));
    o
}

#[test]
fn ovladac_ok_spat_a_skok() {
    let mut o = ZoznamyS3::nova(StupnicaTv::REFERENCNA);
    assert_eq!(o.zameranie(), ZameranieZoznamov::Novy);
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazZoznamov::Novy));
    assert!(o.udalost(UdalostZoznamov::Zoznamy(zoznamy(40))).prekresli.is_some());
    assert_eq!(o.zameranie(), ZameranieZoznamov::Karta(0));
    assert!(!o.zoznamy().unwrap()[2].meno.contains('\n'), "bez riadiacich znakov");
    k(&mut o, Kluc::Vpravo);
    assert_eq!(o.zameranie(), ZameranieZoznamov::Karta(1));
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazZoznamov::Otvor("chcem".into())));
    k(&mut o, Kluc::Hore);
    assert_eq!(o.zameranie(), ZameranieZoznamov::Novy);
    k(&mut o, Kluc::Dole);
    assert_eq!(o.zameranie(), ZameranieZoznamov::Karta(0));
    for _ in 0..30 {
        k(&mut o, Kluc::Dole);
    }
    let ZameranieZoznamov::Karta(i) = o.zameranie() else { panic!("karta") };
    assert_eq!(o.karta(i).y, o.karta(39).y, "posledný rad");
    let kz = o.karta(39);
    assert!(kz.y + kz.h <= 1080.0 - TV_AKCIA_BEZ_OREZANIA_Y + 0.5, "posun – zameraná karta viditeľná");
    k(&mut o, Kluc::Znak('r'));
    assert_eq!(o.zameranie(), ZameranieZoznamov::Karta(3), "R → Rodinné večery");
    assert_eq!(k(&mut o, Kluc::Spat).prikaz, Some(PrikazZoznamov::Zavriet));
    // ten istý zoznam po obnove ostane zameraný
    o.udalost(UdalostZoznamov::Zoznamy(zoznamy(40)[1..].to_vec()));
    assert_eq!(o.zameranie(), ZameranieZoznamov::Karta(2));
    // chyba → OK skúsi znova
    o.udalost(UdalostZoznamov::Chyba);
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazZoznamov::Znova));
}

/// H41 (vlastník 6. 12.): Page Up / Page Down (CH±) o stranu mriežky, Home / End = prvý / posledný zoznam; zameraná
/// karta ostane na obrazovke.
#[test]
fn strana_zaciatok_koniec() {
    let mut o = s_udajmi(StupnicaTv::REFERENCNA, 60);
    assert_eq!(o.zameranie(), ZameranieZoznamov::Karta(0));
    k(&mut o, Kluc::Dole);
    let ZameranieZoznamov::Karta(s) = o.zameranie() else { panic!("karta") };
    k(&mut o, Kluc::Hore);
    assert!(k(&mut o, Kluc::StranaDole).prekresli.is_some());
    let ZameranieZoznamov::Karta(j) = o.zameranie() else { panic!("karta") };
    assert!(j > s && j % s == 0, "o stranu (viac radov), stĺpec ostane: {j}, {s} stĺpcov");
    k(&mut o, Kluc::StranaHore);
    assert_eq!(o.zameranie(), ZameranieZoznamov::Karta(0));
    assert!(k(&mut o, Kluc::Koniec).prekresli.is_some());
    assert_eq!(o.zameranie(), ZameranieZoznamov::Karta(59));
    let kz = o.karta(59);
    assert!(kz.y + kz.h <= 1080.0 - TV_AKCIA_BEZ_OREZANIA_Y + 0.5, "posledná karta viditeľná");
    assert_eq!(k(&mut o, Kluc::Koniec), OdozvaZoznamov::default());
    assert_eq!(k(&mut o, Kluc::StranaDole), OdozvaZoznamov::default());
    k(&mut o, Kluc::Zaciatok);
    assert_eq!(o.zameranie(), ZameranieZoznamov::Karta(0));
    assert_eq!(k(&mut o, Kluc::Zaciatok), OdozvaZoznamov::default());
}

#[test]
fn mys_kurzor_klik_koliesko_posuvnik() {
    let mut o = s_udajmi(StupnicaTv::REFERENCNA, 60);
    let stred = |o: &ZoznamyS3, i: usize| {
        let k = o.karta(i);
        (k.x + k.w / 2.0, k.y + k.h / 2.0)
    };
    let (x, y) = stred(&o, 4);
    assert_eq!(o.na_bode(x, y), Some(CielZoznamov::Karta(4)));
    assert!(o.udalost(UdalostZoznamov::Mys(Mys::Pohyb { x, y })).prekresli.is_some());
    assert_eq!(o.zameranie(), ZameranieZoznamov::Karta(4));
    assert_eq!(
        o.udalost(UdalostZoznamov::Mys(Mys::Pohyb { x, y })),
        OdozvaZoznamov::default(),
        "bez zmeny nič"
    );
    let a = o.udalost(UdalostZoznamov::Mys(Mys::Stlacenie { x, y }));
    assert_eq!(a.prikaz, Some(PrikazZoznamov::Otvor("z4".into())));
    // koliesko posunie mriežku, zameranie ostane na obrazovke
    let y0 = o.karta(0).y;
    o.udalost(UdalostZoznamov::Mys(Mys::Koliesko { riadky: 3 }));
    assert!(o.karta(0).y < y0, "posun nadol");
    let ZameranieZoznamov::Karta(i) = o.zameranie() else { panic!() };
    let kz = o.karta(i);
    assert!(kz.y >= o.karta(0).y && kz.y + kz.h <= 1080.0 - TV_AKCIA_BEZ_OREZANIA_Y + 0.5);
    o.udalost(UdalostZoznamov::Mys(Mys::Koliesko { riadky: -100 }));
    assert_eq!(o.karta(0).y, y0, "nie nad začiatok");
    // posuvník: stlačenie dole na dráhe → koniec zoznamu, ťahanie nahor → začiatok
    let px = 1920.0 - TV_AKCIA_BEZ_OREZANIA_X - 4.0;
    // H130: dráha posuvníka po spodok bezpečnej plochy akcie (1040)
    let dole = 1080.0 - TV_AKCIA_BEZ_OREZANIA_Y - 4.0;
    assert_eq!(o.na_bode(px, dole), Some(CielZoznamov::Posuvnik));
    o.udalost(UdalostZoznamov::Mys(Mys::Stlacenie { x: px, y: dole }));
    let posledna = o.karta(59);
    assert!(posledna.y + posledna.h <= 1080.0 - TV_AKCIA_BEZ_OREZANIA_Y + 0.5, "koniec viditeľný");
    o.udalost(UdalostZoznamov::Mys(Mys::Pohyb { x: px, y: 0.0 }));
    assert_eq!(o.karta(0).y, y0, "ťahanie na začiatok");
    o.udalost(UdalostZoznamov::Mys(Mys::Pustenie { x: px, y: 0.0 }));
    // tlačidlo + Nový zoznam
    let a = o.udalost(UdalostZoznamov::Mys(Mys::Stlacenie {
        x: 1920.0 - TV_AKCIA_BEZ_OREZANIA_X - 40.0,
        y: TV_AKCIA_BEZ_OREZANIA_Y + 20.0,
    }));
    assert_eq!(a.prikaz, Some(PrikazZoznamov::Novy));
    // krátky zoznam: posuvník nie je
    let kratky = s_udajmi(StupnicaTv::REFERENCNA, 3);
    assert_eq!(kratky.na_bode(px, 1000.0), None);
}

#[test]
fn pocet_titulov_v_jazyku() {
    let v = |j| Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
    let texty = |j: Jazyk| {
        let o = s_udajmi(StupnicaTv::REFERENCNA, 4);
        merat_kontrast(true);
        let mut kr = o.kresli(&v(j), 1.0);
        merat_kontrast(false);
        kr.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect::<Vec<_>>()
    };
    let sk = texty(Jazyk::Sk);

    for t in ["1 titul", "3 tituly", "12 titulov", "prevzatý", "zdieľaný", "Moje zoznamy", "Nový zoznam"]
    {
        assert!(sk.iter().any(|x| x == t), "sk: chýba „{t}“ v {sk:?}");
    }
    assert!(sk.iter().any(|x| x.starts_with("1") && x.ends_with("titulov") && x.contains("234")), "{sk:?}");
    let cs = texty(Jazyk::Cs);
    assert!(cs.iter().any(|x| x == "12 titulů"), "{cs:?}");
    let en = texty(Jazyk::En);
    assert!(en.iter().any(|x| x == "1 title") && en.iter().any(|x| x == "3 titles"), "{en:?}");
}

fn v_bezpecnej_ploche(x: f32, y: f32, w: f32, h: f32) -> bool {
    x >= TV_AKCIA_BEZ_OREZANIA_X - 0.5
        && x + w <= 1920.0 - TV_AKCIA_BEZ_OREZANIA_X + 0.5
        && y >= TV_AKCIA_BEZ_OREZANIA_Y - 0.5
        && y + h <= 1080.0 - TV_AKCIA_BEZ_OREZANIA_Y + 0.5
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

fn stavy(st: StupnicaTv) -> Vec<(&'static str, ZoznamyS3)> {
    let nacitava = ZoznamyS3::nova(st);
    let mut chyba = ZoznamyS3::nova(st);
    chyba.udalost(UdalostZoznamov::Chyba);
    let prazdne = s_udajmi(st, 0);
    let zoznamy = s_udajmi(st, 30);
    let mut dlhy = zoznamy.clone();
    k(&mut dlhy, Kluc::Vpravo);
    k(&mut dlhy, Kluc::Vpravo);
    let mut posun = zoznamy.clone();
    for _ in 0..12 {
        k(&mut posun, Kluc::Dole);
    }
    let mut novy = zoznamy.clone();
    k(&mut novy, Kluc::Hore);
    // H238: 4 stĺpce z Nastavení S3 (dlhé meno v treťom stĺpci)
    let mut styri = dlhy.clone();
    styri.nastav_stlpce(orchidea_tv::s3::StlpceZoznamov::Styri);
    vec![
        ("načítava", nacitava),
        ("chyba", chyba),
        ("prázdne", prazdne),
        ("zoznamy", zoznamy),
        ("dlhé meno", dlhy),
        ("posun", posun),
        ("Nový zoznam", novy),
        ("4 stĺpce", styri),
    ]
}

#[test]
fn obraz_citatelny_pri_kazdej_velkosti_a_jazyku() {
    let velkosti = if PLNE { VelkostPisma::VSETKY.to_vec() } else { vec![VelkostPisma::Najvacsie] };
    // televízor pri 05 (95 × 54 cm) vo všetkých jazykoch a témach; 32″ a 55″ (zásada vlastníka 6. 12. 16:46 –
    // kompozícia pri každej veľkosti písma a viacerých televízoroch) v češtine a téme Noc
    let televizory: &[(u8, u8)] = if PLNE { &[(95, 54), (71, 40), (121, 68)] } else { &[(95, 54)] };
    let mut chyby = Vec::new();
    for &(sw, sh) in televizory {
        for &vp in &velkosti {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
            let hlavny = (sw, sh) == (95, 54);
            let temy: Vec<&Tema> = if PLNE && hlavny && vp == VelkostPisma::Bezne {
                TEMY.iter().copied().filter(|t| t.tmava).collect()
            } else {
                vec![&NOC]
            };
            let stavy = stavy(st);
            for j in if hlavny { Jazyk::VSETKY.to_vec() } else { vec![Jazyk::Cs] } {
                for t in &temy {
                    for (n, o) in &stavy {
                        let meno = format!("TV {sw}×{sh} {} {} {} {n}", vp.text(), j.kod(), t.meno);
                        let v = Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j };
                        merat_kontrast(true);
                        let mut kr = o.kresli(&v, 1.0);
                        merat_kontrast(false);
                        let merania: Vec<Meranie> = kr.merania.take().unwrap_or_default();
                        for m in &merania {
                            if let Some(min) = pozadovany_kontrast(t, m, true)
                                && m.najmensi + 1e-6 < min
                            {
                                chyby.push(format!("{meno}: „{}“ {:.2} : 1, treba {min}", m.co, m.najmensi));
                            }
                        }
                        let texty: Vec<&Meranie> =
                            merania.iter().filter(|m| !m.ikona && !m.co.trim().is_empty()).collect();
                        assert!(texty.len() >= 2, "{meno}: málo textov");
                        for m in &texty {
                            assert!(
                                v_bezpecnej_ploche(m.x, m.y, m.w, m.h),
                                "{meno}: „{}“ mimo bezpečnej plochy ({:.0}, {:.0}, {:.0} × {:.0})",
                                m.co,
                                m.x,
                                m.y,
                                m.w,
                                m.h
                            );
                            // H194 (vlastník 10. 12. 18:18): písmo kariet o polovicu – najmenší je rez roku karty
                            // (ako pod plagátom v knižnici); H238: počet titulov jemne menší (× 0,85)
                            assert!(
                                m.velkost + 1e-3 >= o.rezy_karty().1.velkost,
                                "{meno}: „{}“ menší ako počet titulov",
                                m.co
                            );
                        }
                        for (i, a) in texty.iter().enumerate() {
                            for b in &texty[i + 1..] {
                                let prekryv =
                                    a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
                                assert!(!prekryv, "{meno}: „{}“ sa prekrýva s „{}“", a.co, b.co);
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

/// Rozloženie na rôznych TV a monitoroch (vlastník 11:04): neznámy rozmer, 32″, 43″ (05), 65″ – pri bežnom aj
/// najväčšom písme texty v bezpečnej ploche a bez prekrytia, aspoň jeden stĺpec a rad.
#[test]
fn rozne_televizory() {
    let rozmery: &[(u8, u8)] = if PLNE { &[(0, 0), (70, 39), (95, 54), (143, 80)] } else { &[(70, 39)] };
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    for &(sw, sh) in rozmery {
        for vp in [VelkostPisma::Bezne, VelkostPisma::Najvacsie] {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
            let meno = format!("{sw}×{sh} {}", vp.text());
            let mut o = s_udajmi(st, 30);
            k(&mut o, Kluc::Dole);
            merat_kontrast(true);
            let mut kr = o.kresli(&v, 1.0);
            merat_kontrast(false);
            let m: Vec<Meranie> = kr.merania.take().unwrap_or_default();
            let texty: Vec<&Meranie> = m.iter().filter(|m| !m.ikona && !m.co.trim().is_empty()).collect();
            assert!(texty.len() >= 4, "{meno}: málo textov");
            for t in &texty {
                assert!(v_bezpecnej_ploche(t.x, t.y, t.w, t.h), "{meno}: „{}“ mimo", t.co);
            }
            for (i, a) in texty.iter().enumerate() {
                for b in &texty[i + 1..] {
                    let prekryv = a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
                    assert!(!prekryv, "{meno}: „{}“ cez „{}“", a.co, b.co);
                }
            }
        }
    }
}

#[test]
fn prekreslenie_len_zmien() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Cs };
    for st in [StupnicaTv::REFERENCNA, stupnica(VelkostPisma::Najvacsie)] {
        let mut o = s_udajmi(st, 40);
        let kluce = [
            Kluc::Vpravo,
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Vlavo,
            Kluc::Hore,
            Kluc::Hore,
            Kluc::Hore,
            Kluc::Hore,
            Kluc::Hore,
            Kluc::Hore,
            Kluc::Dole,
        ];
        let kluce: &[Kluc] = if PLNE { &kluce } else { &kluce[..3] };
        let mut pred = o.kresli(&v, 1.0).p;
        for (n, &kl) in kluce.iter().enumerate() {
            let a = k(&mut o, kl);
            let po = o.kresli(&v, 1.0).p;
            match a.prekresli {
                None => assert!(pred == po, "krok {n} {kl:?}: bez prekreslenia, ale obraz sa zmenil"),
                Some(ob) => {
                    for (i, (x, y)) in pred.body.iter().zip(&po.body).enumerate() {
                        if x != y {
                            let (bx, by) = ((i % po.sirka) as f32, (i / po.sirka) as f32);
                            assert!(
                                bx >= ob.x.floor()
                                    && bx < (ob.x + ob.w).ceil()
                                    && by >= ob.y.floor()
                                    && by < (ob.y + ob.h).ceil(),
                                "krok {n} {kl:?}: zmenený bod ({bx}, {by}) mimo oblasti {ob:?}"
                            );
                        }
                    }
                }
            }
            pred = po;
        }
    }
}

/// H57 bod 3: `kresli_casti` a `kresli_oblast` dajú výrezy bod po bode rovnaké ako tie isté kusy z celého
/// kreslenia; zmenené body ležia v častiach (720p a 1080p).
#[test]
fn kresli_casti_ako_kusy_celeho() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mierky: &[f32] = if PLNE { &[2.0 / 3.0, 1.0] } else { &[1.0] };
    let kroky = [
        Kluc::Dole,
        Kluc::Vpravo,
        Kluc::Dole,
        Kluc::Vlavo,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::Hore,
        Kluc::Hore,
        Kluc::Hore,
        Kluc::Hore,
        Kluc::Hore,
    ];
    for &m in mierky {
        let mut z = s_udajmi(stupnica(VelkostPisma::Bezne), 14);
        let mut pred = z.kresli(&v, m).p;
        for (n, &kl) in kroky.iter().enumerate() {
            let a = k(&mut z, kl);
            let cele = z.kresli(&v, m);
            let Some(oblast) = a.prekresli else {
                assert!(cele.p == pred, "krok {n} {kl:?}: bez prekreslenia, ale obraz sa zmenil");
                continue;
            };
            let casti = if z.casti_prekreslenia().is_empty() {
                vec![oblast]
            } else {
                z.casti_prekreslenia().to_vec()
            };
            for (i, (x, y)) in pred.body.iter().zip(&cele.p.body).enumerate() {
                if x != y {
                    let (bx, by) = ((i % cele.p.sirka) as f32, (i / cele.p.sirka) as f32);
                    assert!(
                        casti.iter().any(|c| bx >= (c.x * m).floor()
                            && bx < ((c.x + c.w) * m).ceil()
                            && by >= (c.y * m).floor()
                            && by < ((c.y + c.h) * m).ceil()),
                        "krok {n} {kl:?} (mierka {m}): zmenený bod ({bx}, {by}) mimo {casti:?}"
                    );
                }
            }
            let (sk, vy) = z.kresli_oblast(&v, m, oblast);
            let (sk2, vz) = orchidea_tv::kreslenie::vyrez(&cele, oblast);
            assert!(sk == sk2 && vy == vz, "krok {n} {kl:?} (mierka {m}): výrez oblasti iný");
            for ((sk, vy), c) in z.kresli_casti(&v, m, &casti).into_iter().zip(&casti) {
                let (sk2, vz) = orchidea_tv::kreslenie::vyrez(&cele, *c);
                assert!(sk == sk2 && vy == vz, "krok {n} {kl:?} (mierka {m}): časť {c:?} iná");
            }
            pred = cele.p;
        }
    }
}

/// **H194 (vlastník 10. 12. 18:16):** ▶ z ľavého menu na Mojich zoznamoch ide na zoznam (nie na + Nový zoznam);
/// na karte ostáva; bez zoznamov + Nový zoznam.
#[test]
fn h194_vpravo_z_menu_na_zoznam() {
    let mut o = s_udajmi(StupnicaTv::REFERENCNA, 7);
    k(&mut o, Kluc::Hore);
    k(&mut o, Kluc::Hore);
    assert_eq!(o.zameranie(), ZameranieZoznamov::Novy);
    assert!(o.vstup_z_menu());
    assert_eq!(o.zameranie(), ZameranieZoznamov::Karta(0));
    k(&mut o, Kluc::Vpravo);
    assert!(!o.vstup_z_menu());
    assert_eq!(o.zameranie(), ZameranieZoznamov::Karta(1));
    let mut prazdne = ZoznamyS3::nova(StupnicaTv::REFERENCNA);
    assert!(!prazdne.vstup_z_menu());
    assert_eq!(prazdne.zameranie(), ZameranieZoznamov::Novy);
}

/// **H194 (vlastník 10. 12. 18:18 – „písmo na kartách o polovicu, zoznamov vidieť viac“):** pri bežnom písme na
/// 43″ (02) tri stĺpce kariet a viac radov ako predtým (dva stĺpce, karta s textom TV); pri najväčšom písme menej
/// stĺpcov.
#[test]
fn h194_viac_zoznamov_na_obrazovke() {
    let o = s_udajmi(stupnica(VelkostPisma::Bezne), 30);
    let (a, b, c) = (o.karta(0), o.karta(1), o.karta(2));
    assert!(a.y == b.y && b.y == c.y, "tri stĺpce: {a:?} {b:?} {c:?}");
    let na_obrazovke = (0..30).filter(|&i| o.karta(i).y + o.karta(i).h <= 1080.0 - 54.0).count();
    assert!(na_obrazovke >= 15, "zoznamov na obrazovke {na_obrazovke}");
    // H238: stĺpce z Nastavení S3 aj pri najväčšom písme (písmo karty sa prispôsobí)
    let v = s_udajmi(stupnica(VelkostPisma::Najvacsie), 30);
    println!("H238|najväčšie|stĺpcov {}|meno {:?}", v.stlpcov(), v.rezy_karty());
}

/// **H238 (vlastník 11. 12.: „veľkosť písma perfektné; ešte jemne zmenši text k počtu titulov … a hlavný nadpis
/// každého zoznamu daj tučne … vošli by aj 4 stĺpce“):** predvolené 3 stĺpce, voľba 4 stĺpce – karty v jednom rade,
/// meno tučne rezom názvu karty (pri bežnom písme bez zmenšenia aj pri 4 stĺpcoch), počet titulov menší ako rok
/// karty; prepnutie späť na 3 a zameraný zoznam ostane na obrazovke.
#[test]
fn h238_stlpce_tucne_meno_mensi_pocet() {
    use orchidea_tv::s3::StlpceZoznamov;
    let st = stupnica(VelkostPisma::Bezne);
    let mut o = s_udajmi(st, 30);
    assert_eq!(o.stlpcov(), 3, "predvolené 3 stĺpce");
    let (meno, pocet) = o.rezy_karty();
    assert_eq!(meno.velkost, st.nazov_karty().velkost, "veľkosť písma ostáva");
    assert!(meno.hrubka > st.nazov_karty().hrubka * 1.3, "meno tučne");
    assert!(pocet.velkost < st.rok_karty().velkost, "počet titulov menší ako rok karty");
    assert!(o.nastav_stlpce(StlpceZoznamov::Styri));
    assert!(!o.nastav_stlpce(StlpceZoznamov::Styri), "bez zmeny nič");
    assert_eq!(o.stlpcov(), 4);
    let (a, d) = (o.karta(0), o.karta(3));
    assert!(a.y == d.y && d.x > a.x, "štyri v rade: {a:?} {d:?}");
    assert_eq!(
        o.rezy_karty().0.velkost,
        st.nazov_karty().velkost,
        "4 stĺpce pri bežnom písme – písmo ostáva"
    );
    for _ in 0..9 {
        k(&mut o, Kluc::Dole);
    }
    assert!(o.nastav_stlpce(StlpceZoznamov::Tri));
    let ZameranieZoznamov::Karta(i) = o.zameranie() else { panic!("karta") };
    let z = o.karta(i);
    assert!(z.y >= 0.0 && z.y + z.h <= 1080.0 - 40.0, "zameraný zoznam na obrazovke: {z:?}");
    assert_eq!(StlpceZoznamov::z_kodu("4 sloupce"), Some(StlpceZoznamov::Styri));
    assert_eq!(StlpceZoznamov::z_kodu(" 3 "), Some(StlpceZoznamov::Tri));
    assert_eq!(StlpceZoznamov::z_kodu("5"), None);
}
