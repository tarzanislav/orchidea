//! Detail filmu a seriálu IPTV – Prehrať, sezóny a diely, plagát raz; obraz pri každej veľkosti písma a v troch
//! jazykoch (bezpečná plocha, popis, prekrytie, kontrast, jeden rámik), prekreslenie len zmien.

use orchidea_tv::Kluc;
use orchidea_tv::iptv::{
    DetailVod, DielVod, OdozvaDetailuVod, PrikazDetailuVod, UdajeDetailuVod, UdalostDetailuVod,
    ZonaDetailuVod,
};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::Plagat;
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_OKRAJ_X_BEZ_OREZANIA, TV_OKRAJ_Y_BEZ_OREZANIA, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY, Tema};

const PLNE: bool = cfg!(target_arch = "x86_64");

fn stupnica(v: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, v))
}

fn film() -> UdajeDetailuVod {
    UdajeDetailuVod {
        nazov: "Hory nad mestom a dlhý podtitul, ktorý sa do jedného riadku nadpisu nezmestí ani náhodou".into(),
        rok: Some(2019),
        trvanie_min: Some(112),
        zaner: Some("Dráma, Rodinný".into()),
        hodnotenie: Some(7.8),
        popis: Some("Malé mesto pod horami sa pripravuje na prvý sneh. Keď sa do domu na kraji lesa vráti stará rodina, všetko sa začne meniť – a nikto nevie, či k lepšiemu. Príbeh o návratoch, odpúšťaní a o tom, ako ďaleko je domov. Pokračovanie dlhého popisu, ktoré sa určite nezmestí.".into()),
        reziser: Some("Jana Nováková".into()),
        herci: Some("Peter Malý, Eva Veľká, Ján Stredný, Mária Dlhá, Juraj Krátky, Zuzana Široká".into()),
        plagat: true,
        sezony: Vec::new(),
        diely: Vec::new(),
    }
}

fn serial() -> UdajeDetailuVod {
    let mut d = Vec::new();
    for s in [1u32, 2, 3, 0] {
        for c in 1..=if s == 2 { 12 } else { 4 } {
            d.push(DielVod {
                id: format!("{s}-{c}"),
                sezona: s,
                cislo: Some(c),
                meno: if c == 2 {
                    "Diel s veľmi dlhým názvom, ktorý sa do riadku nezmestí ani pri bežnom písme".into()
                } else {
                    format!("Diel {c}")
                },
                trvanie_min: (c != 3).then_some(45 + c),
            });
        }
    }
    UdajeDetailuVod {
        nazov: "Prístav".into(),
        sezony: vec![1, 2, 3, 0],
        diely: d,
        trvanie_min: None,
        ..film()
    }
}

fn k(o: &mut DetailVod, kl: Kluc) -> OdozvaDetailuVod {
    o.udalost(UdalostDetailuVod::Kluc(kl))
}

#[test]
fn film_a_serial() {
    let mut f = DetailVod::novy(StupnicaTv::REFERENCNA, film());
    assert!(!f.je_serial());
    // šírka plagátu pre hostiteľa (pýta ho v nej × mierka)
    assert!(f.sirka_plagatu().is_some_and(|w| w > 100 && w < 600), "{:?}", f.sirka_plagatu());
    assert_eq!(f.zameranie().0, ZonaDetailuVod::Prehrat);
    assert!(f.potrebny_plagat());
    assert!(!f.potrebny_plagat(), "raz");
    assert_eq!(k(&mut f, Kluc::Ok).prikaz, Some(PrikazDetailuVod::Prehraj));
    assert_eq!(k(&mut f, Kluc::Spat).prikaz, Some(PrikazDetailuVod::Zavriet));
    let mut s = DetailVod::novy(StupnicaTv::REFERENCNA, serial());
    assert_eq!(s.zameranie(), (ZonaDetailuVod::Diely, Some(1), Some("1-1")));
    k(&mut s, Kluc::Dole);
    assert_eq!(k(&mut s, Kluc::Ok).prikaz, Some(PrikazDetailuVod::PrehrajDiel("1-2".into())));
    k(&mut s, Kluc::Hore);
    k(&mut s, Kluc::Hore);
    assert_eq!(s.zameranie().0, ZonaDetailuVod::Sezony);
    k(&mut s, Kluc::Vpravo);
    assert_eq!(s.zameranie().1, Some(2));
    k(&mut s, Kluc::Dole);
    for _ in 0..20 {
        k(&mut s, Kluc::Dole);
    }
    assert_eq!(s.zameranie().2, Some("2-12"), "posun dielov");
    // špeciály na konci
    for _ in 0..20 {
        k(&mut s, Kluc::Hore);
    }
    for _ in 0..5 {
        k(&mut s, Kluc::Vpravo);
    }
    assert_eq!(s.zameranie().1, Some(0));
}

/// H41 (vlastník 6. 12.): v dieloch Home / End = prvý / posledný diel sezóny, Page Up / Page Down (CH±) o stranu.
#[test]
fn diely_zaciatok_koniec_strana() {
    let mut s = DetailVod::novy(StupnicaTv::REFERENCNA, serial());
    k(&mut s, Kluc::Hore);
    k(&mut s, Kluc::Vpravo);
    k(&mut s, Kluc::Dole);
    assert_eq!(s.zameranie(), (ZonaDetailuVod::Diely, Some(2), Some("2-1")));
    assert!(k(&mut s, Kluc::Koniec).prekresli.is_some());
    assert_eq!(s.zameranie().2, Some("2-12"));
    assert_eq!(k(&mut s, Kluc::Koniec), OdozvaDetailuVod::default());
    k(&mut s, Kluc::Zaciatok);
    assert_eq!(s.zameranie().2, Some("2-1"));
    k(&mut s, Kluc::StranaDole);
    let z = s.zameranie().2.unwrap();
    assert!(z != "2-1" && z != "2-2", "o stranu: {z}");
    k(&mut s, Kluc::StranaHore);
    assert_eq!(s.zameranie().2, Some("2-1"));
    assert_eq!(k(&mut s, Kluc::StranaHore), OdozvaDetailuVod::default(), "na začiatku nič (nie do sezón)");
}

fn v_bezpecnej_ploche(x: f32, y: f32, w: f32, h: f32) -> bool {
    x >= TV_OKRAJ_X_BEZ_OREZANIA - 0.5
        && x + w <= 1920.0 - TV_OKRAJ_X_BEZ_OREZANIA + 0.5
        && y >= TV_OKRAJ_Y_BEZ_OREZANIA - 0.5
        && y + h <= 1080.0 - TV_OKRAJ_Y_BEZ_OREZANIA + 0.5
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

fn stavy(st: StupnicaTv) -> Vec<(&'static str, DetailVod)> {
    let mut f = DetailVod::novy(st, film());
    if f.potrebny_plagat() {
        let (w, h) = (60usize, 90usize);
        f.udalost(UdalostDetailuVod::Plagat(Plagat {
            body: (0..w * h).map(|p| if p % 7 < 3 { 0x3D7BD9 } else { 0x202124 }).collect(),
            w,
            h,
        }));
    }
    let s = DetailVod::novy(st, serial());
    let mut sezony = s.clone();
    k(&mut sezony, Kluc::Hore);
    k(&mut sezony, Kluc::Vpravo);
    let mut dlhy = s.clone();
    k(&mut dlhy, Kluc::Dole);
    let mut prazdny = DetailVod::novy(
        st,
        UdajeDetailuVod { popis: None, reziser: None, herci: None, zaner: None, ..serial() },
    );
    k(&mut prazdny, Kluc::Hore);
    vec![("film", f), ("seriál", s), ("sezóny", sezony), ("dlhý diel", dlhy), ("bez popisu", prazdny)]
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

#[test]
fn prekreslenie_len_zmien() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Cs };
    for st in [StupnicaTv::REFERENCNA, stupnica(VelkostPisma::Najvacsie)] {
        let mut o = DetailVod::novy(st, serial());
        let kluce = [
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Hore,
            Kluc::Hore,
            Kluc::Hore,
            Kluc::Hore,
            Kluc::Hore,
            Kluc::Vpravo,
            Kluc::Vpravo,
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
