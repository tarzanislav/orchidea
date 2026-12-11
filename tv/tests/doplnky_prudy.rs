//! Zoznam prúdov doplnkov – nepodporované sa preskočia, postupné doplnenie, stavy; obraz pri každej veľkosti
//! písma a v troch jazykoch (bezpečná plocha, popis, prekrytie, kontrast, rámik), posuvník, prekreslenie len zmien.

use orchidea_tv::Kluc;
use orchidea_tv::doplnky::{
    DovodPrudu, OdozvaPrudov, PrikazPrudov, PrudZoznamu, UdalostPrudov, ZoznamPrudov,
};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_OKRAJ_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_Y, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::{PozadieDomova, SIRKA_POSUVNIKA};
use orchidea_vzhlad::tema::{NOC, TEMY, Tema};

const PLNE: bool = cfg!(target_arch = "x86_64");

fn stupnica(v: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, v))
}

fn prud(
    nazov: Option<&str>,
    popis: Option<&str>,
    doplnok: &str,
    tit: usize,
    nep: Option<DovodPrudu>,
) -> PrudZoznamu {
    PrudZoznamu {
        nazov: nazov.map(Into::into),
        popis: popis.map(Into::into),
        doplnok: doplnok.into(),
        titulkov: tit,
        nepodporovany: nep,
    }
}

fn prvy_doplnok() -> Vec<PrudZoznamu> {
    vec![
        prud(Some("4K"), Some("Torrent 2160p\nveľký súbor"), "Verejné filmy", 0, Some(DovodPrudu::Torrent)),
        prud(Some("1080p"), Some("HTTP · 2,1 GB"), "Verejné filmy", 3, None),
        prud(None, None, "Verejné filmy", 0, Some(DovodPrudu::YouTube)),
        prud(
            Some("720p s veľmi dlhým popisom kvality, ktorý sa do riadku nezmestí"),
            Some("Popis prúdu, ktorý je tiež veľmi dlhý a skráti sa na konci riadku, aby nič nepresahovalo"),
            "Domáci server s dlhým menom doplnku",
            1,
            None,
        ),
    ]
}

fn druhy_doplnok() -> Vec<PrudZoznamu> {
    (0..6)
        .map(|i| {
            prud(
                Some(&format!("Zdroj {i}")),
                None,
                "Archív",
                0,
                if i % 2 == 0 { Some(DovodPrudu::Archiv) } else { None },
            )
        })
        .collect()
}

fn k(o: &mut ZoznamPrudov, kl: Kluc) -> OdozvaPrudov {
    o.udalost(UdalostPrudov::Kluc(kl))
}

#[test]
fn preskakuje_nepodporovane() {
    let mut o = ZoznamPrudov::novy(StupnicaTv::REFERENCNA, "Hory nad mestom");
    assert_eq!(o.zamerany(), None);
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, None);
    o.udalost(UdalostPrudov::Dalsie(prvy_doplnok()));
    assert_eq!(o.zamerany(), Some(1), "torrent preskočený");
    assert!(!o.prudy()[0].popis.as_ref().unwrap().contains('\n'), "riadiace znaky preč");
    k(&mut o, Kluc::Dole);
    assert_eq!(o.zamerany(), Some(3), "YouTube preskočený");
    k(&mut o, Kluc::Hore);
    assert_eq!(o.zamerany(), Some(1));
    assert!(k(&mut o, Kluc::Hore).prekresli.is_none(), "nad ním nič prehrateľné");
    o.udalost(UdalostPrudov::Dalsie(druhy_doplnok()));
    for _ in 0..5 {
        k(&mut o, Kluc::Dole);
    }
    assert_eq!(o.zamerany(), Some(9), "posledný prehrateľný");
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazPrudov::Prehraj(9)));
    assert_eq!(k(&mut o, Kluc::Spat).prikaz, Some(PrikazPrudov::Zavriet));
    // len nepodporované
    let mut o = ZoznamPrudov::novy(StupnicaTv::REFERENCNA, "Film");
    o.udalost(UdalostPrudov::Dalsie(vec![prud(Some("4K"), None, "X", 0, Some(DovodPrudu::Torrent))]));
    o.udalost(UdalostPrudov::Hotovo);
    assert_eq!(o.zamerany(), None);
    assert_eq!(k(&mut o, Kluc::Spat).prikaz, Some(PrikazPrudov::Zavriet));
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

/// Posuvník vpravo (náznak, že zoznam pokračuje – vlastník 5. 12.) len pri zozname dlhšom ako obrazovka.
#[test]
fn posuvnik_len_pri_dlhom_zozname() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    for vp in VelkostPisma::VSETKY {
        let st = stupnica(vp);
        let posuvnik = |n: usize| {
            let mut o = ZoznamPrudov::novy(st, "Film");
            o.udalost(UdalostPrudov::Dalsie(
                (0..n).map(|i| prud(Some(&format!("Prúd {i}")), None, "Doplnok", 0, None)).collect(),
            ));
            o.udalost(UdalostPrudov::Hotovo);
            let kr = o.kresli(&v, 1.0);
            let x = (1920.0 - TV_OKRAJ_BEZ_OREZANIA_X - st.rozmer(SIRKA_POSUVNIKA) / 2.0) as usize;
            (0..kr.p.vyska).any(|y| kr.p.body[y * kr.p.sirka + x] == NOC.text_druhy)
        };
        assert!(!posuvnik(2), "{}: krátky zoznam bez posuvníka", vp.text());
        assert!(posuvnik(30), "{}: dlhý zoznam s posuvníkom", vp.text());
    }
}

fn stavy(st: StupnicaTv) -> Vec<(&'static str, ZoznamPrudov, usize)> {
    let nadpis = "Prístav · S1 · D3 · Búrka nad prístavom a dlhý názov dielu, ktorý sa skráti";
    let hladam = ZoznamPrudov::novy(st, nadpis);
    let mut prvy = hladam.clone();
    prvy.udalost(UdalostPrudov::Dalsie(prvy_doplnok()));
    let mut vsetky = prvy.clone();
    vsetky.udalost(UdalostPrudov::Dalsie(druhy_doplnok()));
    vsetky.udalost(UdalostPrudov::Hotovo);
    for _ in 0..6 {
        k(&mut vsetky, Kluc::Dole);
    }
    let mut ziadne = hladam.clone();
    ziadne.udalost(UdalostPrudov::Hotovo);
    let mut neprehratelne = hladam.clone();
    neprehratelne.udalost(UdalostPrudov::Dalsie(vec![
        prud(Some("4K"), Some("magnet"), "X", 0, Some(DovodPrudu::Torrent)),
        prud(None, None, "Y", 0, Some(DovodPrudu::OtvoritInde)),
    ]));
    neprehratelne.udalost(UdalostPrudov::Hotovo);
    vec![
        ("hľadám", hladam, 0),
        ("prvý doplnok", prvy, 1),
        ("všetky – posun", vsetky, 1),
        ("žiadne", ziadne, 0),
        ("neprehrateľné", neprehratelne, 0),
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
                    for (n, o, ramikov) in &stavy {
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
                            assert!(
                                m.velkost + 1e-3 >= st.popis.velkost,
                                "{meno}: „{}“ menší ako popis",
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
                            assert_eq!(ramiky(&kr.p, t.zameranie), *ramikov, "{meno}: rámikov zamerania");
                        }
                    }
                }
            }
        }
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

#[test]
fn prekreslenie_len_zmien() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Cs };
    for st in [StupnicaTv::REFERENCNA, stupnica(VelkostPisma::Najvacsie)] {
        let mut o = ZoznamPrudov::novy(st, "Film");
        let mut udalosti: Vec<UdalostPrudov> = vec![
            UdalostPrudov::Dalsie(prvy_doplnok()),
            UdalostPrudov::Dalsie(druhy_doplnok()),
            UdalostPrudov::Hotovo,
        ];
        udalosti.extend([Kluc::Dole, Kluc::Dole, Kluc::Dole, Kluc::Hore, Kluc::Ok].map(UdalostPrudov::Kluc));
        let udalosti = if PLNE { udalosti } else { udalosti[..3].to_vec() };
        let mut pred = o.kresli(&v, 1.0).p;
        for (n, u) in udalosti.into_iter().enumerate() {
            let a = o.udalost(u.clone());
            let po = o.kresli(&v, 1.0).p;
            match a.prekresli {
                None => assert!(pred == po, "krok {n} {u:?}: bez prekreslenia, ale obraz sa zmenil"),
                Some(ob) => {
                    for (i, (x, y)) in pred.body.iter().zip(&po.body).enumerate() {
                        if x != y {
                            let (bx, by) = ((i % po.sirka) as f32, (i / po.sirka) as f32);
                            assert!(
                                bx >= ob.x.floor()
                                    && bx < (ob.x + ob.w).ceil()
                                    && by >= ob.y.floor()
                                    && by < (ob.y + ob.h).ceil(),
                                "krok {n} {u:?}: zmenený bod ({bx}, {by}) mimo oblasti {ob:?}"
                            );
                        }
                    }
                }
            }
            pred = po;
        }
    }
}
