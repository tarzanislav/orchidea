//! Domovská obrazovka TV (Domov) z programu obrazovky – skúšky na nakreslenom obraze, v troch jazykoch:
//!
//! - **kontrast** každého textu a ikony voči tomu, čo je naozaj pod nimi (WCAG 2.2; Tŕň 7 : 1), na oboch
//!   pozadiach, v okne prvého spustenia Počasia a v šetriči – na Domove TV len tmavé témy (vlastník 12:43);
//! - **čitateľnosť a bezpečná plocha**: text v bezpečnej ploche (EBU R 95) a nie menší ako popis stupnice pri menšom
//!   a bežnom písme;
//! - **nič nepresahuje**: text, ktorý zasahuje do panela, je celý vnútri s okrajom 12 bodov; texty sa neprekrývajú
//!   a žiadny text nezasahuje do cudzieho prvku (dlhší preklad nevojde do susednej položky);
//! - **zameranie**: pri zameraní každého prvku je na obrazovke práve jeden rámik a akcentová plocha len v ňom.
//!
//! Mimo x86-64 (ARM, Raspberry Pi) len téma Noc a čeština – chladný systém aj pri skúškach.

#![allow(dead_code)]

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
mod obrazky;
#[path = "../examples/navrh/ukazka.rs"]
mod ukazka;

use orchidea_tv::domov::panely;
use orchidea_tv::kreslenie::{self, Vzhlad};
use orchidea_tv::navigacia::Obdlznik;
use orchidea_tv::texty::Jazyk;
use orchidea_tv::{Domov, PrvokDomova};
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Kreslic, Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, TV_OKRAJ_X, TV_OKRAJ_Y, VelkostPisma};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY, Tema};

const PLNE: bool = cfg!(target_arch = "x86_64");

fn temy() -> Vec<&'static Tema> {
    if PLNE { TEMY.iter().copied().filter(|t| t.tmava).collect() } else { vec![&NOC] }
}

fn jazyky() -> Vec<Jazyk> {
    if PLNE { Jazyk::VSETKY.to_vec() } else { vec![Jazyk::Cestina] }
}

fn vzhlad(t: &Tema, st: StupnicaTv, pozadie: PozadieDomova, jazyk: Jazyk) -> Vzhlad<'_> {
    Vzhlad { tema: t, stupnica: st, pozadie, jazyk }
}

fn zmeraj(kresli: impl FnOnce() -> Kreslic) -> (Kreslic, Vec<Meranie>) {
    merat_kontrast(true);
    let mut k = kresli();
    merat_kontrast(false);
    let m = k.merania.take().expect("meranie zapnuté");
    (k, m)
}

fn over_kontrast(meno: &str, t: &Tema, merania: &[Meranie], chyby: &mut Vec<String>) {
    for m in merania {
        if let Some(min) = pozadovany_kontrast(t, m, true)
            && m.najmensi + 1e-6 < min
        {
            chyby.push(format!("{meno}: „{}“ {:.2} : 1, treba {min}", m.co, m.najmensi));
        }
    }
}

#[test]
fn kontrast_na_domove_v_kazdej_tmavej_teme_a_jazyku() {
    let mut chyby = Vec::new();
    let mut pocet = 0;
    for t in temy() {
        for j in jazyky() {
            for p in [PozadieDomova::Farebne, PozadieDomova::Atmosfera] {
                let d = Domov::novy(ukazka::udaje(j, true, 1.0));
                let v = vzhlad(t, StupnicaTv::REFERENCNA, p, j);
                let (_, m) = zmeraj(|| kreslenie::domov(&d, &v, 1.0));
                pocet += m.len();
                over_kontrast(&format!("domov {p:?} {} {}", t.meno, j.kod()), t, &m, &mut chyby);
            }
            let v = vzhlad(t, StupnicaTv::REFERENCNA, PozadieDomova::Farebne, j);
            let bez = Domov::novy(ukazka::udaje(j, false, 1.0));
            let (_, m) = zmeraj(|| {
                kreslenie::prve_spustenie_pocasia(&bez, &v, 1.0, &ukazka::KRAJE, &ukazka::OBCE, 0, 0)
            });
            pocet += m.len();
            over_kontrast(&format!("prvé spustenie Počasia {} {}", t.meno, j.kod()), t, &m, &mut chyby);
            let (_, m) = zmeraj(|| kreslenie::setric(&bez, &v, 1.0));
            pocet += m.len();
            over_kontrast(&format!("šetrič {} {}", t.meno, j.kod()), t, &m, &mut chyby);
        }
    }
    assert!(pocet > 100, "málo meraní: {pocet}");
    assert!(chyby.is_empty(), "{} z {pocet} meraní nesplní kontrast:\n{}", chyby.len(), chyby.join("\n"));
}

fn prekryva(a: (f32, f32, f32, f32), b: &Obdlznik) -> bool {
    a.0 < b.x + b.w && a.0 + a.2 > b.x && a.1 < b.y + b.h && a.1 + a.3 > b.y
}

#[test]
fn text_je_citatelny_v_bezpecnej_ploche_a_nic_nepresahuje() {
    let velkosti: Vec<VelkostPisma> =
        if PLNE { VelkostPisma::VSETKY.to_vec() } else { vec![VelkostPisma::Bezne] };
    for vp in velkosti {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, vp));
        if st.mierka > 1.2 {
            // väčšie písmo – usporiadanie po radoch (ďalšia úloha), Mozaika sa nekreslí
            continue;
        }
        for j in jazyky() {
            let d = Domov::novy(ukazka::udaje(j, true, 1.0));
            let (_, merania) =
                zmeraj(|| kreslenie::domov(&d, &vzhlad(&NOC, st, PozadieDomova::Farebne, j), 1.0));
            let meno = format!("{} {}", vp.text(), j.kod());
            let texty: Vec<&Meranie> = merania.iter().filter(|m| !m.ikona).collect();
            assert!(texty.len() > 20, "{meno}: málo textov");
            for m in &texty {
                let r = (m.x, m.y, m.w, m.h);
                assert!(
                    m.x >= TV_OKRAJ_X - 0.5
                        && m.x + m.w <= 1920.0 - TV_OKRAJ_X + 0.5
                        && m.y >= TV_OKRAJ_Y - 0.5
                        && m.y + m.h <= 1080.0 - TV_OKRAJ_Y + 0.5,
                    "{meno}: „{}“ mimo bezpečnej plochy {r:?}",
                    m.co
                );
                assert!(m.velkost + 1e-3 >= st.popis.velkost, "{meno}: „{}“ menší ako popis", m.co);
                for p in panely() {
                    if prekryva(r, &p) {
                        let o = 12.0;
                        assert!(
                            m.x >= p.x + o
                                && m.x + m.w <= p.x + p.w - o
                                && m.y >= p.y + o
                                && m.y + m.h <= p.y + p.h - o,
                            "{meno}: „{}“ {r:?} presahuje okraj panela {p:?}",
                            m.co
                        );
                    }
                }
                // text zasahuje najviac do jedného prvku (svojho) – dlhší preklad nevojde do susedného
                let cudzie: Vec<_> =
                    d.prvky().iter().filter(|(_, o)| prekryva(r, o)).map(|(p, _)| *p).collect();
                assert!(cudzie.len() <= 1, "{meno}: „{}“ {r:?} zasahuje do {cudzie:?}", m.co);
            }
            for (i, a) in texty.iter().enumerate() {
                for b in &texty[i + 1..] {
                    let ob = Obdlznik::novy(b.x, b.y, b.w, b.h);
                    assert!(
                        !prekryva((a.x, a.y, a.w, a.h), &ob),
                        "{meno}: „{}“ sa prekrýva s „{}“",
                        a.co,
                        b.co
                    );
                }
            }
        }
    }
}

/// Súvislé oblasti bodov presne farby `f` (4-susednosť): (x0, y0, x1, y1, počet).
fn oblasti(p: &orchidea_pismo::Platno, f: u32) -> Vec<(usize, usize, usize, usize, usize)> {
    let (w, h) = (p.sirka, p.vyska);
    let mut videny = vec![false; w * h];
    let mut v = Vec::new();
    for start in 0..w * h {
        if videny[start] || p.body[start] != f {
            continue;
        }
        let (mut x0, mut y0, mut x1, mut y1, mut n) = (w, h, 0, 0, 0);
        let mut zasobnik = vec![start];
        videny[start] = true;
        while let Some(i) = zasobnik.pop() {
            let (x, y) = (i % w, i / w);
            (x0, y0, x1, y1, n) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y), n + 1);
            for j in [i.wrapping_sub(1), i + 1, i.wrapping_sub(w), i + w] {
                let susedny = j < w * h && (j / w == y || j % w == x);
                if susedny && !videny[j] && p.body[j] == f {
                    videny[j] = true;
                    zasobnik.push(j);
                }
            }
        }
        v.push((x0, y0, x1, y1, n));
    }
    v
}

#[test]
fn pri_zamerani_kazdeho_prvku_je_prave_jeden_ramik() {
    let t = &NOC;
    let mut d = Domov::novy(ukazka::udaje(Jazyk::Cestina, true, 1.0));
    let prvky: Vec<PrvokDomova> = d.prvky().iter().map(|(p, _)| *p).collect();
    let prvky = if PLNE { prvky } else { prvky.into_iter().take(3).collect() };
    for p in prvky {
        d.zamer(p);
        assert_eq!(d.zamerany(), p);
        let k = kreslenie::domov(
            &d,
            &vzhlad(t, StupnicaTv::REFERENCNA, PozadieDomova::Farebne, Jazyk::Cestina),
            1.0,
        );
        let ramiky: Vec<_> =
            oblasti(&k.p, t.zameranie).into_iter().filter(|o| o.2 - o.0 >= 40 && o.3 - o.1 >= 40).collect();
        assert_eq!(ramiky.len(), 1, "{p:?}: rámikov zamerania {}", ramiky.len());
        let r = ramiky[0];
        // rámik je okolo zameraného prvku
        let o = d.prvky().iter().find(|(q, _)| *q == p).unwrap().1;
        assert!(
            (r.0 as f32) < o.x + o.w && (r.2 as f32) > o.x && (r.1 as f32) < o.y + o.h && (r.3 as f32) > o.y,
            "{p:?}: rámik {r:?} nie je pri prvku {o:?}"
        );
        for a in oblasti(&k.p, t.akcent)
            .into_iter()
            .filter(|a| a.3 - a.1 + 1 >= 56 && a.4 * 2 >= (a.2 - a.0 + 1) * (a.3 - a.1 + 1))
        {
            assert!(
                a.0 > r.0 && a.1 > r.1 && a.2 < r.2 && a.3 < r.3,
                "{p:?}: akcent {a:?} mimo rámika {r:?}"
            );
        }
    }
}
