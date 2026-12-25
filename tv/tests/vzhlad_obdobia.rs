//! **H201 – vzhľad podľa ročného obdobia a sviatku** na nakreslených obrazovkách TV (každá výzdoba – zima, Vianoce,
//! jar, leto, jeseň, Valentín, MDŽ, Veľká noc):
//!
//! - **kontrast** každého textu a ikony (Domov Mozaika aj po radoch, šetrič, Nastavenia) v tmavých aj svetlých
//!   témach, bežné aj najväčšie písmo, v deň s pozdravom sviatku;
//! - **práve jeden rámik** zamerania (farba výzdoby) na Domove a v Nastaveniach;
//! - **ozdoby mimo obsahu**: Domov s výzdobou sa od bežného líši len v ráme (mimo plochy akcie), v ozdobe Domova
//!   (mimo rozsahu každého prvku a textu), v paneli Dnes a pri zameranom prvku; po radoch len v ráme;
//! - **zmena o polnoci**: iná výzdoba = nový podklad a celá obrazovka; šetrič: tá istá minúta = ten istý obraz,
//!   ďalšia minúta = častice inde, text na čiernej;
//! - **prechody 1990–2200**: každá zmena výzdoby je v deň hranice kalendára.

#![allow(dead_code)]

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
mod obrazky;
#[path = "../examples/navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_lokalizacia::kalendar::{self, Den, UdalostSlnka};
use orchidea_tv::domov::Usporiadanie;
use orchidea_tv::kreslenie::{self, Vzhlad};
use orchidea_tv::nastavenia::{NastaveniaSystemu, UdajeSystemu};
use orchidea_tv::navigacia::Obdlznik;
use orchidea_tv::texty::Jazyk;
use orchidea_tv::udalosti::{Cas, Datum, Meniny, UdajeDomova};
use orchidea_tv::vzhlad_obdobia::{VolbaVzhladu, vyzdoba, vyzdoba_dna};
use orchidea_tv::{Domov, PrvokDomova, Udalost};
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Kreslic, Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::ozdoby::PasyRamu;
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{LAN, NOC, POLNOC, TEMY, Tema, Vyzdoba, s_vyzdobou};

const PLNE: bool = cfg!(target_arch = "x86_64");

fn vzhlad(t: &Tema, j: Jazyk) -> Vzhlad<'_> {
    Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j }
}

fn stupnica(v: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, v))
}

fn zmeraj(kresli: impl FnOnce() -> Kreslic) -> (Kreslic, Vec<Meranie>) {
    merat_kontrast(true);
    let mut k = kresli();
    merat_kontrast(false);
    let m = k.merania.take().expect("meranie zapnuté");
    (k, m)
}

fn over_kontrast(meno: &str, t: &Tema, merania: &[Meranie], chyby: &mut Vec<String>) {
    over_kontrast_proti(meno, t, merania, None, chyby);
}

/// Kontrast meraní; so `zaklad` (merania tej istej obrazovky v bežnej téme) len zhoršenie oproti nej – svetlé
/// témy Ľan a Hmla TV nepoužíva (KLÍČ kreslí Noc) a niektoré texty Nastavení a šetriča v nich nesplnia 4,5 : 1
/// už bez výzdoby; výzdoba ich nesmie zhoršiť.
fn over_kontrast_proti(
    meno: &str,
    t: &Tema,
    merania: &[Meranie],
    zaklad: Option<&[Meranie]>,
    chyby: &mut Vec<String>,
) {
    for m in merania {
        if let Some(min) = pozadovany_kontrast(t, m, true)
            && m.najmensi + 1e-6 < min
        {
            let aj_bez = zaklad.is_some_and(|z| {
                z.iter().any(|b| b.co == m.co && (b.x - m.x).abs() < 1.0 && b.najmensi <= m.najmensi + 0.02)
            });
            if !aj_bez {
                chyby.push(format!("{meno}: „{}“ {:.2} : 1, treba {min}", m.co, m.najmensi));
            }
        }
    }
}

fn datum(rok: u16, mesiac: u8, den: u8) -> Datum {
    Datum {
        rok,
        mesiac,
        den,
        den_v_tyzdni: orchidea_lokalizacia::datum::den_v_tyzdni(rok as i32, mesiac, den),
    }
}

/// Typický deň výzdoby (s pozdravom sviatku, kde je) a dlhé meniny.
fn den(v: Vyzdoba) -> (Datum, Vec<Meniny>) {
    let m =
        |k: &str, v: &[&str]| Meniny { krajina: k.into(), mena: v.iter().map(|s| s.to_string()).collect() };
    match v {
        Vyzdoba::Vianoce => (datum(2026, 12, 24), vec![m("SK", &["Adam", "Eva"]), m("CZ", &["Adam", "Eva"])]),
        Vyzdoba::Zima => (datum(2027, 1, 20), vec![m("SK", &["Dalibor"]), m("CZ", &["Doubravka"])]),
        Vyzdoba::Valentin => (datum(2027, 2, 14), vec![m("SK", &["Valentín"]), m("CZ", &["Valentýn"])]),
        Vyzdoba::Mdz => (datum(2027, 3, 8), vec![m("SK", &["Alan"]), m("CZ", &["Gabriela"])]),
        Vyzdoba::VelkaNoc => (datum(2027, 3, 29), vec![m("SK", &["Miroslav"]), m("CZ", &["Taťána"])]),
        Vyzdoba::Jar => (datum(2027, 4, 15), vec![m("SK", &["Fedor"]), m("CZ", &["Vlasta"])]),
        Vyzdoba::Leto => (datum(2027, 7, 15), vec![m("SK", &["Henrich"]), m("CZ", &["Jindřich"])]),
        Vyzdoba::Jesen | Vyzdoba::Ziadna => {
            (datum(2027, 10, 15), vec![m("SK", &["Terézia"]), m("CZ", &["Tereza"])])
        }
    }
}

fn udaje(j: Jazyk, v: Vyzdoba) -> UdajeDomova {
    let (d, meniny) = den(v);
    UdajeDomova { datum: d, meniny, ..ukazka::udaje(j, true, 1.0) }
}

fn temy() -> Vec<&'static Tema> {
    if PLNE { TEMY.to_vec() } else { vec![&NOC] }
}

fn jazyky(t: &Tema) -> Vec<Jazyk> {
    if PLNE && t.meno == NOC.meno { Jazyk::VSETKY.to_vec() } else { vec![Jazyk::Sk] }
}

#[test]
fn kontrast_kazdej_vyzdoby() {
    let mut chyby = Vec::new();
    let mut pocet = 0;
    let mut pozdravov = 0;
    for v in Vyzdoba::S_OZDOBAMI {
        for zaklad in temy() {
            let t = s_vyzdobou(zaklad, v);
            for j in jazyky(t) {
                let vz = vzhlad(t, j);
                let u = udaje(j, v);
                let pozdrav = orchidea_tv::vianoce::pozdrav(u.datum).map(|k| orchidea_tv::texty::text(j, k));
                let velkosti = if PLNE {
                    vec![VelkostPisma::Bezne, VelkostPisma::Najvacsie]
                } else {
                    vec![VelkostPisma::Bezne]
                };
                for vp in velkosti {
                    let mut d = Domov::so_stupnicou(u.clone(), stupnica(vp));
                    // H394: stav ako do H394 – zameraná prvá karta Pokračovať (predvolené zameranie je odvtedy prvý
                    // prvok); po radoch pri posune 0 majú svetlé témy Ľan a Hmla popisy aplikácií pod 3 : 1 (TV
                    // ich na Domove nepoužíva – nález pre vlákno C v správe H394)
                    d.zamer(PrvokDomova::Pokracovat(0));
                    let (_, m) = zmeraj(|| kreslenie::domov(&d, &vz, 1.0));
                    pocet += m.len();
                    pozdravov += m.iter().filter(|m| Some(m.co.as_str()) == pozdrav).count();
                    over_kontrast(&format!("Domov {} {} {}", vp.text(), t.meno, j.kod()), t, &m, &mut chyby);
                }
                // po radoch posunutý Domov – rezané rady ležia na ráme
                let mut d = Domov::so_stupnicou(u.clone(), stupnica(VelkostPisma::Najvacsie));
                let posledny = d.prvky().last().unwrap().0;
                d.zamer(posledny);
                let (_, m) = zmeraj(|| kreslenie::domov(&d, &vz, 1.0));
                pocet += m.len();
                over_kontrast(&format!("Domov posunutý {} {}", t.meno, j.kod()), t, &m, &mut chyby);
                // svetlé témy (TV ich nepoužíva): šetrič a Nastavenia nie horšie ako bez výzdoby
                let bez = |kresli: &dyn Fn(&Vzhlad) -> Kreslic| {
                    (!zaklad.tmava).then(|| zmeraj(|| kresli(&vzhlad(zaklad, j))).1)
                };
                let d = Domov::novy(u.clone());
                let (_, m) = zmeraj(|| kreslenie::setric(&d, &vz, 1.0));
                let z = bez(&|v| kreslenie::setric(&d, v, 1.0));
                pocet += m.len();
                over_kontrast_proti(
                    &format!("šetrič {} {}", t.meno, j.kod()),
                    t,
                    &m,
                    z.as_deref(),
                    &mut chyby,
                );
                let n = NastaveniaSystemu::nove(
                    StupnicaTv::REFERENCNA,
                    UdajeSystemu { jazyk: j, ..Default::default() },
                );
                let (_, m) = zmeraj(|| n.kresli(&vz, 1.0));
                let z = bez(&|v| n.kresli(v, 1.0));
                pocet += m.len();
                over_kontrast_proti(
                    &format!("Nastavenia {} {}", t.meno, j.kod()),
                    t,
                    &m,
                    z.as_deref(),
                    &mut chyby,
                );
            }
        }
    }
    assert!(pocet > 500, "málo meraní: {pocet}");
    assert!(pozdravov > 0, "pozdrav sa nenakreslil");
    assert!(chyby.is_empty(), "{} z {pocet} meraní nesplní kontrast:\n{}", chyby.len(), chyby.join("\n"));
}

/// Súvislé oblasti bodov presne farby `f` (4-susednosť) aspoň 40 × 40 bodov – rámiky.
fn ramiky(p: &orchidea_pismo::Platno, f: u32) -> usize {
    let (w, h) = (p.sirka, p.vyska);
    let mut videny = vec![false; w * h];
    let mut n_ramikov = 0;
    for start in 0..w * h {
        if videny[start] || p.body[start] != f {
            continue;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        let mut zasobnik = vec![start];
        videny[start] = true;
        while let Some(i) = zasobnik.pop() {
            let (x, y) = (i % w, i / w);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            for j in [i.wrapping_sub(1), i + 1, i.wrapping_sub(w), i + w] {
                let susedny = j < w * h && (j / w == y || j % w == x);
                if susedny && !videny[j] && p.body[j] == f {
                    videny[j] = true;
                    zasobnik.push(j);
                }
            }
        }
        if x1 - x0 >= 40 && y1 - y0 >= 40 {
            n_ramikov += 1;
        }
    }
    n_ramikov
}

#[test]
fn pri_zamerani_je_prave_jeden_ramik_vyzdoby() {
    for v in Vyzdoba::S_OZDOBAMI {
        for zaklad in if PLNE { vec![&NOC, &LAN, &POLNOC] } else { vec![&NOC] } {
            let t = s_vyzdobou(zaklad, v);
            let mut d = Domov::novy(udaje(Jazyk::Sk, v));
            let prvky: Vec<PrvokDomova> = d.prvky().iter().map(|(p, _)| *p).collect();
            let prvky = if PLNE { prvky } else { prvky.into_iter().take(2).collect() };
            for p in prvky {
                d.zamer(p);
                let k = kreslenie::domov(&d, &vzhlad(t, Jazyk::Sk), 1.0);
                assert_eq!(ramiky(&k.p, t.zameranie), 1, "{} {p:?}", t.meno);
            }
            let n = NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, UdajeSystemu::default());
            assert_eq!(
                ramiky(&n.kresli(&vzhlad(t, Jazyk::Sk), 1.0).p, t.zameranie),
                1,
                "Nastavenia {}",
                t.meno
            );
        }
    }
}

fn prekryva(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
    a.0 < b.0 + b.2 && a.0 + a.2 > b.0 && a.1 < b.1 + b.3 && a.1 + a.3 > b.1
}

/// Domov (Mozaika) s výzdobou sa od bežného líši len v ráme, v ozdobe Domova, v paneli Dnes (pozdrav) a pri
/// zameranom prvku (rámik); ozdoba je v rozsahu vianočnej vetvičky a mimo rozsahu každého prvku (s odstupom
/// 4 bodov), mimo každého textu a mimo panela Dnes.
#[test]
fn ozdoby_kazdej_vyzdoby_su_mimo_obsahu() {
    let velkosti =
        if PLNE { vec![VelkostPisma::Mensie, VelkostPisma::Bezne] } else { vec![VelkostPisma::Bezne] };
    for v in Vyzdoba::S_OZDOBAMI {
        for zaklad in if PLNE { vec![&NOC, &LAN, &POLNOC] } else { vec![&NOC] } {
            let t = s_vyzdobou(zaklad, v);
            for &vp in &velkosti {
                let j = Jazyk::Sk;
                let d = Domov::so_stupnicou(udaje(j, v), stupnica(vp));
                assert_eq!(d.usporiadanie(), Usporiadanie::Mozaika);
                let (bezny, _) = zmeraj(|| kreslenie::domov(&d, &vzhlad(zaklad, j), 1.0));
                let (ozdobeny, merania) = zmeraj(|| kreslenie::domov(&d, &vzhlad(t, j), 1.0));
                let pasy = PasyRamu::pre(1920.0, 1080.0, d.stupnica().okraje);
                let dnes = d.panely()[1];
                let i_zam = d.prvky().iter().position(|(p, _)| *p == d.zamerany()).unwrap();
                let zam = d.rozsah(i_zam);
                let w = bezny.p.sirka;
                let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                let mut v_rame = 0;
                for (i, (a, b)) in bezny.p.body.iter().zip(&ozdobeny.p.body).enumerate() {
                    if a == b {
                        continue;
                    }
                    let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                    let ram = x <= pasy.vlavo + 4.0
                        || x >= pasy.vpravo - 4.0
                        || y <= pasy.hore + 4.0
                        || y >= pasy.dole - 4.0;
                    let v_obd = |o: Obdlznik| x >= o.x && x <= o.x + o.w && y >= o.y && y <= o.y + o.h;
                    if ram {
                        v_rame += 1;
                        continue;
                    }
                    if v_obd(dnes) || v_obd(zam) {
                        continue;
                    }
                    (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
                }
                let meno = format!("{} {}", t.meno, vp.text());
                assert!(v_rame > 2000, "{meno}: rám má len {v_rame} bodov");
                assert!(x1 > x0, "{meno}: ozdoba Domova nie je");
                let ozdoba = (x0 - 0.5, y0 - 0.5, x1 - x0 + 1.0, y1 - y0 + 1.0);
                let ap = d.panely()[0];
                let roh = orchidea_tv::domov::roh_ozdoby(d.stupnica());
                assert!(
                    ozdoba.0 >= ap.x + ap.w - 400.0
                        && ozdoba.0 + ozdoba.2 <= ap.x + ap.w + 14.0
                        && ozdoba.1 >= roh.1 - 40.0
                        && ozdoba.1 + ozdoba.3 <= roh.1 + 58.0,
                    "{meno}: ozdoba {ozdoba:?}"
                );
                for i in 0..d.prvky().len() {
                    let r = d.rozsah(i);
                    let r = (r.x - 4.0, r.y - 4.0, r.w + 8.0, r.h + 8.0);
                    assert!(
                        !prekryva(ozdoba, r),
                        "{meno}: ozdoba {ozdoba:?} zasahuje do {:?}",
                        d.prvky()[i].0
                    );
                }
                for m in merania.iter() {
                    assert!(!prekryva(ozdoba, (m.x, m.y, m.w, m.h)), "{meno}: ozdoba na texte „{}“", m.co);
                }
                assert!(!prekryva(ozdoba, (dnes.x, dnes.y, dnes.w, dnes.h)), "{meno}: ozdoba v paneli Dnes");
            }
        }
    }
}

/// Po radoch (najväčšie písmo) ozdoba Domova nie je – rozdiel len v ráme, pri zameranom prvku a v riadku menín
/// (pozdrav – deň bez pozdravu).
#[test]
fn po_radoch_len_ram() {
    let d = Domov::so_stupnicou(ukazka::udaje(Jazyk::Sk, true, 1.0), stupnica(VelkostPisma::Najvacsie));
    assert_eq!(d.usporiadanie(), Usporiadanie::Riadky);
    let a = kreslenie::domov(&d, &vzhlad(&NOC, Jazyk::Sk), 1.0);
    let pasy = PasyRamu::pre(1920.0, 1080.0, d.stupnica().okraje);
    let i_zam = d.prvky().iter().position(|(p, _)| *p == d.zamerany()).unwrap();
    let zam = d.rozsah(i_zam);
    for v in Vyzdoba::S_OZDOBAMI {
        let b = kreslenie::domov(&d, &vzhlad(s_vyzdobou(&NOC, v), Jazyk::Sk), 1.0);
        let w = a.p.sirka;
        for (i, (x, y)) in a.p.body.iter().zip(&b.p.body).enumerate() {
            if x != y {
                let (px, py) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                let v_rame = px <= pasy.vlavo + 4.0
                    || px >= pasy.vpravo - 4.0
                    || py <= pasy.hore + 4.0
                    || py >= pasy.dole - 4.0;
                let pri_zamerani = px >= zam.x && px <= zam.x + zam.w && py >= zam.y && py <= zam.y + zam.h;
                assert!(v_rame || pri_zamerani, "{v:?}: rozdiel v ({px}, {py})");
            }
        }
    }
}

/// Zmena výzdoby (o polnoci, voľba v Nastaveniach) nakreslí podklad znova a vráti celú obrazovku; výrez = celé
/// kreslenie novej výzdoby.
#[test]
fn zmena_vyzdoby_prekresli_cely_domov() {
    let d = Domov::novy(ukazka::udaje(Jazyk::Sk, true, 1.0));
    let mut p = kreslenie::podklad(&d, &vzhlad(s_vyzdobou(&NOC, Vyzdoba::Zima), Jazyk::Sk), 0.5);
    for v in [Vyzdoba::Jar, Vyzdoba::VelkaNoc, Vyzdoba::Leto, Vyzdoba::Jesen, Vyzdoba::Vianoce] {
        let t = s_vyzdobou(&NOC, v);
        let (o, obraz) =
            kreslenie::oblast(&d, &vzhlad(t, Jazyk::Sk), &mut p, Obdlznik::novy(100.0, 100.0, 50.0, 50.0));
        assert_eq!((o.w, o.h), (1920.0, 1080.0), "{v:?}: po zmene celá obrazovka");
        let cela = kreslenie::domov(&d, &vzhlad(t, Jazyk::Sk), 0.5);
        assert!(obraz.body == cela.p.body, "{v:?}: výrez = celé kreslenie");
        let (o, _) =
            kreslenie::oblast(&d, &vzhlad(t, Jazyk::Sk), &mut p, Obdlznik::novy(100.0, 100.0, 50.0, 50.0));
        assert!(o.w < 100.0, "{v:?}: bez zmeny len oblasť");
    }
}

/// Šetrič s časticami: tá istá minúta = ten istý obraz, ďalšia minúta = častice inde, bežný šetrič vľavo čierny;
/// bez času zo siete častice áno, text nie.
#[test]
fn setric_s_casticami() {
    for v in Vyzdoba::S_OZDOBAMI {
        let mut d = Domov::novy(udaje(Jazyk::Sk, v));
        let t = s_vyzdobou(&NOC, v);
        let bezny = kreslenie::setric(&d, &vzhlad(&NOC, Jazyk::Sk), 0.5);
        let s1 = kreslenie::setric(&d, &vzhlad(t, Jazyk::Sk), 0.5);
        assert!(s1.p.body == kreslenie::setric(&d, &vzhlad(t, Jazyk::Sk), 0.5).p.body, "{v:?}");
        assert!(s1.p.body != bezny.p.body, "{v:?}: šetrič má častice");
        let dalsia = Cas { hodina: d.udaje().cas.hodina, minuta: (d.udaje().cas.minuta + 1) % 60 };
        let _ = d.udalost(Udalost::Minuta(dalsia, d.udaje().datum));
        let s2 = kreslenie::setric(&d, &vzhlad(t, Jazyk::Sk), 0.5);
        let (w, sw) = (s1.p.sirka, 1100 / 2);
        let lavo = |k: &Kreslic| -> Vec<u32> { k.p.body.chunks(w).flat_map(|r| r[..sw].to_vec()).collect() };
        assert!(lavo(&s1) != lavo(&s2), "{v:?}: častice sa o minútu posunuli");
        let (bez, m) = zmeraj(|| kreslenie::setric_s_casom(&d, &vzhlad(t, Jazyk::Sk), 0.5, false));
        assert!(m.is_empty(), "{v:?}: bez času žiadny text");
        assert!(bez.p.body.chunks(w).any(|r| r[..sw].iter().any(|&b| b != 0)), "{v:?}: častice bez času");
    }
}

/// Pozdrav sviatku len v jeho výzdobe (Valentín, MDŽ, Veľká noc).
#[test]
fn pozdrav_sviatku_len_v_jeho_vyzdobe() {
    for (v, kl) in [
        (Vyzdoba::Valentin, "sviatok.valentin"),
        (Vyzdoba::Mdz, "sviatok.mdz"),
        (Vyzdoba::VelkaNoc, "sviatok.velka_noc"),
    ] {
        for j in Jazyk::VSETKY {
            let d = Domov::novy(udaje(j, v));
            let pozdrav = orchidea_tv::texty::text(j, kl);
            let (_, m) = zmeraj(|| kreslenie::domov(&d, &vzhlad(s_vyzdobou(&NOC, v), j), 1.0));
            assert!(m.iter().any(|m| m.co == pozdrav), "{v:?} {}: pozdrav", j.kod());
            // H410: za pozdravom, alebo v riadku pod ním s návestím (pozdrav a všetky meniny sa nezmestia)
            let navestie = orchidea_tv::texty::text_s(j, "domov.meniny", &[("mena", "")]);
            let navestie = navestie.trim_end();
            assert!(
                m.iter().any(|m| m.co.starts_with(" · ") || m.co.starts_with(navestie)),
                "{v:?} {}: meniny za pozdravom",
                j.kod()
            );
            let (_, m) = zmeraj(|| kreslenie::domov(&d, &vzhlad(s_vyzdobou(&NOC, Vyzdoba::Zima), j), 1.0));
            assert!(!m.iter().any(|m| m.co == pozdrav), "{v:?} {}: v inej výzdobe bez pozdravu", j.kod());
        }
    }
}

/// **Prechody 1990–2200:** automatická výzdoba sa mení len v deň hranice kalendára (1. adventná nedeľa, 8. 1.,
/// 11. 2., 17. 2., 6. 3., 10. 3., Kvetná nedeľa, deň po Veľkonočnom pondelku, rovnodennosti a slnovrat, 1. 12.)
/// a každý rok prejde všetkými výzdobami.
#[test]
fn prechody_vyzdoby_1990_2200() {
    let mut d = Den::novy(1990, 1, 1);
    let mut pred = vyzdoba_dna(d);
    let mut zmien = 0;
    while d <= Den::novy(2200, 12, 31) {
        let v = vyzdoba_dna(d);
        if v != pred {
            zmien += 1;
            let r = d.rok;
            let vn = kalendar::velka_noc(r);
            let hranice = [
                kalendar::prva_adventna_nedela(r),
                Den::novy(r, 1, 8),
                Den::novy(r, 2, 11),
                Den::novy(r, 2, 17),
                Den::novy(r, 3, 6),
                Den::novy(r, 3, 10),
                vn.posun(-7),
                vn.posun(2),
                kalendar::den_slnka(r, UdalostSlnka::JarnaRovnodennost),
                kalendar::den_slnka(r, UdalostSlnka::LetnySlnovrat),
                kalendar::den_slnka(r, UdalostSlnka::JesennaRovnodennost),
                Den::novy(r, 12, 1),
            ];
            assert!(hranice.contains(&d), "{d}: {pred:?} → {v:?} mimo hranice");
            // Vianoce vždy prídu po jeseni (advent 27. 11. – 3. 12.) a odídu do zimy
            if v == Vyzdoba::Vianoce {
                assert!(matches!(pred, Vyzdoba::Jesen | Vyzdoba::Zima), "{d}: {pred:?} → Vianoce");
            }
            if pred == Vyzdoba::Vianoce {
                assert_eq!((v, d.mesiac, d.den), (Vyzdoba::Zima, 1, 8), "{d}");
            }
        }
        pred = v;
        d = d.posun(1);
    }
    // za rok aspoň 10 zmien (Vianoce→zima, Valentín 2×, MDŽ 2×, jar, Veľká noc 2×, leto, jeseň, …)
    assert!(zmien >= 211 * 10, "zmien {zmien}");
    // voľba Bežný aj neznámy čas = bez ozdôb
    assert_eq!(vyzdoba(VolbaVzhladu::Bezny, Some(datum(2026, 12, 24))), Vyzdoba::Ziadna);
    assert_eq!(vyzdoba(VolbaVzhladu::Automaticky, None), Vyzdoba::Ziadna);
}
