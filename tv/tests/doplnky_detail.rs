//! Detail titulu doplnku – Prehrať (→ prúdy), série a diely (bez série v Špeciáloch alebo Dieloch), údaje textom od
//! doplnku, plagát raz; obraz pri každej veľkosti písma a v troch jazykoch (bezpečná plocha, popis, prekrytie,
//! kontrast, jeden rámik). Žiadosť A 7454126555.

use orchidea_tv::Kluc;
use orchidea_tv::doplnky::{
    DetailDoplnku, DielDoplnku, OdozvaDetailuDoplnku, PrikazDetailuDoplnku, UdajeDetailuDoplnku,
    UdalostDetailuDoplnku,
};
use orchidea_tv::iptv::ZonaDetailuVod;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::Plagat;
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

fn film() -> UdajeDetailuDoplnku {
    UdajeDetailuDoplnku {
        nazov: "Hory nad mestom\na dlhý podtitul, ktorý sa do jedného riadku nadpisu nezmestí ani náhodou".into(),
        roky: Some("2019".into()),
        dlzka: Some("112 min".into()),
        zanre: vec!["Dráma".into(), "Rodinný".into(), " ".into()],
        hodnotenie: Some("7.8".into()),
        popis: Some("Malé mesto pod horami sa pripravuje na prvý sneh. Keď sa do domu na kraji lesa vráti stará rodina, všetko sa začne meniť – a nikto nevie, či k lepšiemu. Príbeh o návratoch, odpúšťaní a o tom, ako ďaleko je domov.".into()),
        reziseri: vec!["Jana Nováková".into()],
        obsadenie: vec!["Peter Malý".into(), "Eva Veľká".into(), "Ján Stredný".into(), "Mária Dlhá".into()],
        plagat: true,
        diely: Vec::new(),
    }
}

fn diel(id: &str, seria: Option<u32>, epizoda: Option<u32>, nazov: &str) -> DielDoplnku {
    DielDoplnku { id: id.into(), seria, epizoda, nazov: nazov.into() }
}

fn serial() -> UdajeDetailuDoplnku {
    let mut d = Vec::new();
    // doplnok dáva diely v ľubovoľnom poradí, aj bez čísla série
    for s in [2u32, 1] {
        for c in (1..=if s == 2 { 12 } else { 4 }).rev() {
            let nazov = if c == 2 {
                "Diel s veľmi dlhým názvom, ktorý sa do riadku nezmestí ani pri bežnom písme".to_string()
            } else {
                format!("Diel {c}")
            };
            d.push(diel(&format!("tt1:{s}:{c}"), Some(s), Some(c), &nazov));
        }
    }
    d.push(diel("tt1:x", None, None, "Zo zákulisia"));
    UdajeDetailuDoplnku {
        nazov: "Prístav".into(),
        roky: Some("2008–2013".into()),
        dlzka: None,
        hodnotenie: Some("veľmi dobré".into()),
        diely: d,
        ..film()
    }
}

fn k(o: &mut DetailDoplnku, kl: Kluc) -> OdozvaDetailuDoplnku {
    o.udalost(UdalostDetailuDoplnku::Kluc(kl))
}

#[test]
fn film_serial_a_diely_bez_serie() {
    let mut f = DetailDoplnku::novy(StupnicaTv::REFERENCNA, film());
    assert!(!f.je_serial());
    assert_eq!(f.zameranie().0, ZonaDetailuVod::Prehrat);
    assert!(f.potrebny_plagat());
    assert!(!f.potrebny_plagat(), "raz");
    assert_eq!(k(&mut f, Kluc::Ok).prikaz, Some(PrikazDetailuDoplnku::Prudy));
    assert_eq!(k(&mut f, Kluc::Spat).prikaz, Some(PrikazDetailuDoplnku::Zavriet));
    // série vzostupne, diely podľa čísla, diely bez série na konci
    let mut s = DetailDoplnku::novy(StupnicaTv::REFERENCNA, serial());
    assert!(s.je_serial());
    assert_eq!(s.zameranie(), (ZonaDetailuVod::Diely, Some(1), Some("tt1:1:1")));
    k(&mut s, Kluc::Dole);
    assert_eq!(k(&mut s, Kluc::Ok).prikaz, Some(PrikazDetailuDoplnku::PrudyDielu("tt1:1:2".into())));
    k(&mut s, Kluc::Hore);
    k(&mut s, Kluc::Hore);
    assert_eq!(s.zameranie().0, ZonaDetailuVod::Sezony);
    k(&mut s, Kluc::Vpravo);
    assert_eq!(s.zameranie().1, Some(2));
    k(&mut s, Kluc::Vpravo);
    assert_eq!(s.zameranie().1, Some(0), "bez série na konci");
    k(&mut s, Kluc::Dole);
    assert_eq!(k(&mut s, Kluc::Ok).prikaz, Some(PrikazDetailuDoplnku::PrudyDielu("tt1:x".into())));
    // žiadny diel nemá sériu – jedna záložka „Diely“
    let mut b = DetailDoplnku::novy(
        StupnicaTv::REFERENCNA,
        UdajeDetailuDoplnku {
            diely: vec![diel("v2", None, Some(2), "Druhé video"), diel("v1", None, Some(1), "Prvé video")],
            ..film()
        },
    );
    assert_eq!(b.zameranie(), (ZonaDetailuVod::Diely, Some(0), Some("v1")));
    assert_eq!(k(&mut b, Kluc::Ok).prikaz, Some(PrikazDetailuDoplnku::PrudyDielu("v1".into())));
}

/// Posuvník pri dieloch, ktoré sa nezmestia (náznak pokračovania – vlastník 5. 12.); krátka séria bez neho.
#[test]
fn posuvnik_dielov() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    for vp in VelkostPisma::VSETKY {
        let st = stupnica(vp);
        let posuvnik = |n: u32| {
            let diely = (1..=n).map(|e| diel(&format!("{e}"), Some(1), Some(e), "Diel")).collect();
            let o = DetailDoplnku::novy(st, UdajeDetailuDoplnku { diely, ..film() });
            let kr = o.kresli(&v, 1.0);
            let x = (1920.0 - TV_OKRAJ_BEZ_OREZANIA_X - st.rozmer(SIRKA_POSUVNIKA) / 2.0) as usize;
            (kr.p.vyska / 2..kr.p.vyska).any(|y| kr.p.body[y * kr.p.sirka + x] == NOC.text_druhy)
        };
        assert!(!posuvnik(1), "{}: jeden diel bez posuvníka", vp.text());
        assert!(posuvnik(40), "{}: 40 dielov s posuvníkom", vp.text());
    }
}

/// Údaje od doplnku: roky a dĺžka textom, žánre a mená spojené, hodnotenie číslom podľa jazyka, záložka „Diely“.
#[test]
fn udaje_textom_od_doplnku() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let texty = |o: &DetailDoplnku| {
        merat_kontrast(true);
        let mut kr = o.kresli(&v, 1.0);
        merat_kontrast(false);
        kr.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect::<Vec<_>>()
    };
    let f = texty(&DetailDoplnku::novy(StupnicaTv::REFERENCNA, film()));
    assert!(f.iter().any(|t| t == "2019 · 112 min · Dráma, Rodinný · 7,8/10"), "{f:?}");
    assert!(f.iter().any(|t| t.starts_with("Réžia: Jana Nováková")), "{f:?}");
    assert!(f.iter().all(|t| !t.contains('\n')), "bez riadiacich znakov: {f:?}");
    let s = texty(&DetailDoplnku::novy(StupnicaTv::REFERENCNA, serial()));
    assert!(s.iter().any(|t| t == "2008–2013 · Dráma, Rodinný · veľmi dobré"), "{s:?}");
    assert!(s.iter().any(|t| t == "Špeciály"), "{s:?}");
    let b = texty(&DetailDoplnku::novy(
        StupnicaTv::REFERENCNA,
        UdajeDetailuDoplnku { diely: vec![diel("v1", None, None, "Video")], ..film() },
    ));
    assert!(b.iter().any(|t| t == "Diely"), "{b:?}");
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

fn stavy(st: StupnicaTv) -> Vec<(&'static str, DetailDoplnku)> {
    let mut f = DetailDoplnku::novy(st, film());
    if f.potrebny_plagat() {
        let (w, h) = (60usize, 90usize);
        f.udalost(UdalostDetailuDoplnku::Plagat(Plagat {
            body: (0..w * h).map(|p| if p % 7 < 3 { 0x3D7BD9 } else { 0x202124 }).collect(),
            w,
            h,
        }));
    }
    let s = DetailDoplnku::novy(st, serial());
    let mut serie = s.clone();
    k(&mut serie, Kluc::Hore);
    k(&mut serie, Kluc::Vpravo);
    let mut specialy = serie.clone();
    k(&mut specialy, Kluc::Vpravo);
    let mut dlhy = s.clone();
    k(&mut dlhy, Kluc::Dole);
    let bez = DetailDoplnku::novy(
        st,
        UdajeDetailuDoplnku {
            popis: None,
            reziseri: Vec::new(),
            obsadenie: Vec::new(),
            diely: vec![diel("v1", None, None, "Video bez série")],
            ..film()
        },
    );
    vec![
        ("film", f),
        ("seriál", s),
        ("série", serie),
        ("špeciály", specialy),
        ("dlhý diel", dlhy),
        ("bez série", bez),
    ]
}

#[test]
fn obraz_citatelny_pri_kazdej_velkosti_a_jazyku() {
    let velkosti = if PLNE { VelkostPisma::VSETKY.to_vec() } else { vec![VelkostPisma::Najvacsie] };
    let mut chyby = Vec::new();
    for vp in velkosti {
        let st = stupnica(vp);
        let temy: Vec<&Tema> = if PLNE && vp == VelkostPisma::Bezne {
            TEMY.iter().copied().filter(|t| t.tmava).collect()
        } else {
            vec![&NOC]
        };
        let stavy = stavy(st);
        for j in Jazyk::VSETKY {
            for t in &temy {
                for (n, o) in &stavy {
                    let meno = format!("{} {} {} {n}", vp.text(), j.kod(), t.meno);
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
                    assert!(texty.len() >= 3, "{meno}: málo textov");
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
                        assert!(m.velkost + 1e-3 >= st.popis.velkost, "{meno}: „{}“ menší ako popis", m.co);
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
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}
