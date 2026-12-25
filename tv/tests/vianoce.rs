//! **H174 – vianočný vzhľad** na nakreslených obrazovkách TV:
//!
//! - **kontrast** každého textu a ikony vo vianočných tmavých témach (Domov Mozaika aj po radoch, šetrič,
//!   Nastavenia) v dňoch s pozdravom (24. 12., 26. 12. s najdlhšími meninami, 1. 1., 6. 1.) v troch jazykoch;
//! - **práve jeden rámik** (zlatý) pri zameraní prvkov Domova a v Nastaveniach;
//! - **ozdoby mimo obsahu**: vianočný Domov sa od bežného líši len v snehovom ráme (mimo plochy akcie), vo
//!   vetvičke (mimo rozsahu každého prvku a textu), v znaku a riadku menín panela Dnes a v rámiku zamerania;
//! - **pamäť**: kvet šetriča z pamäte = kreslený znova, prepnutie témy prekreslí celý Domov;
//! - **šetrič**: tá istá minúta = ten istý obraz, ďalšia minúta = sneh inde, text na čiernej;
//! - **Nastavenia**: riadok v skupine Obraz a príkaz; všetky nastavenia 02 ostanú na jednej obrazovke.

#![allow(dead_code)]

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
mod obrazky;
#[path = "../examples/navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_tv::domov::Usporiadanie;
use orchidea_tv::kreslenie::{self, Vzhlad};
use orchidea_tv::nastavenia::{
    NastaveniaSystemu, OknoSystemu, PrikazSystemu, RiadokSystemu, UdajeSystemu, UdalostSystemu,
};
use orchidea_tv::navigacia::Obdlznik;
use orchidea_tv::texty::Jazyk;
use orchidea_tv::udalosti::{Cas, Datum, Meniny, UdajeDomova};
use orchidea_tv::vianoce;
use orchidea_tv::vzhlad_obdobia::VolbaVzhladu;
use orchidea_tv::{Domov, Kluc, PrvokDomova, Udalost};
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Kreslic, Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::ozdoby::PasyRamu;
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, NOC_VIANOCE, POLNOC_VIANOCE, SUMRAK_VIANOCE, TRN_VIANOCE, Tema};

const PLNE: bool = cfg!(target_arch = "x86_64");

fn temy() -> Vec<&'static Tema> {
    if PLNE { vec![&NOC_VIANOCE, &SUMRAK_VIANOCE, &TRN_VIANOCE, &POLNOC_VIANOCE] } else { vec![&NOC_VIANOCE] }
}

fn jazyky() -> Vec<Jazyk> {
    if PLNE { Jazyk::VSETKY.to_vec() } else { vec![Jazyk::Cs] }
}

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
    for m in merania {
        if let Some(min) = pozadovany_kontrast(t, m, true)
            && m.najmensi + 1e-6 < min
        {
            chyby.push(format!("{meno}: „{}“ {:.2} : 1, treba {min}", m.co, m.najmensi));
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

/// Dni s pozdravom a meninami ako z kalendára (26. 12. – najdlhší riadok: Štefan · CZ Štěpán).
fn dni(j: Jazyk) -> Vec<(Datum, Vec<Meniny>)> {
    let m =
        |k: &str, v: &[&str]| Meniny { krajina: k.into(), mena: v.iter().map(|s| s.to_string()).collect() };
    let (prva, druha) = if j == Jazyk::Sk { ("SK", "CZ") } else { ("CZ", "SK") };
    let stefan = if j == Jazyk::Sk {
        vec![m("SK", &["Štefan"]), m("CZ", &["Štěpán"])]
    } else {
        vec![m("CZ", &["Štěpán"]), m("SK", &["Štefan"])]
    };
    vec![
        (datum(2026, 12, 24), vec![m(prva, &["Adam", "Eva"]), m(druha, &["Adam", "Eva"])]),
        (datum(2026, 12, 26), stefan),
        (datum(2027, 1, 1), Vec::new()),
        (datum(2027, 1, 6), vec![m("CZ", &["Baltazar", "Kašpar", "Melichar"]), m("SK", &["Antónia"])]),
    ]
}

fn udaje_dna(j: Jazyk, d: Datum, meniny: Vec<Meniny>) -> UdajeDomova {
    UdajeDomova { datum: d, meniny, ..ukazka::udaje(j, true, 1.0) }
}

#[test]
fn kontrast_vianocneho_prostredia() {
    let mut chyby = Vec::new();
    let mut pocet = 0;
    let mut pozdravov = 0;
    for t in temy() {
        for j in jazyky() {
            let v = vzhlad(t, j);
            let dni = if PLNE { dni(j) } else { dni(j).into_iter().take(1).collect() };
            for (den, meniny) in dni {
                let pozdrav = orchidea_tv::texty::text(j, vianoce::pozdrav(den).unwrap());
                for vp in [VelkostPisma::Bezne, VelkostPisma::Najvacsie] {
                    let d = Domov::so_stupnicou(udaje_dna(j, den, meniny.clone()), stupnica(vp));
                    let (_, m) = zmeraj(|| kreslenie::domov(&d, &v, 1.0));
                    pocet += m.len();
                    pozdravov += m.iter().filter(|m| m.co == pozdrav).count();
                    over_kontrast(
                        &format!("Domov {} {} {} {}.{}.", vp.text(), t.meno, j.kod(), den.den, den.mesiac),
                        t,
                        &m,
                        &mut chyby,
                    );
                }
                // d6 kontroly H183: po radoch posunutý Domov (zameraný posledný prvok) – rezané rady hore a dole
                // ležia na snehovom ráme a záveji
                let mut d =
                    Domov::so_stupnicou(udaje_dna(j, den, meniny.clone()), stupnica(VelkostPisma::Najvacsie));
                let posledny = d.prvky().last().unwrap().0;
                d.zamer(posledny);
                assert!(d.posun() > 0.0, "Domov sa posunul");
                let (_, m) = zmeraj(|| kreslenie::domov(&d, &v, 1.0));
                pocet += m.len();
                over_kontrast(&format!("Domov posunutý {} {}", t.meno, j.kod()), t, &m, &mut chyby);
                let d = Domov::novy(udaje_dna(j, den, meniny.clone()));
                let (_, m) = zmeraj(|| kreslenie::setric(&d, &v, 1.0));
                pocet += m.len();
                pozdravov += m.iter().filter(|m| m.co == pozdrav).count();
                over_kontrast(
                    &format!("šetrič {} {} {}.{}.", t.meno, j.kod(), den.den, den.mesiac),
                    t,
                    &m,
                    &mut chyby,
                );
            }
            let n = NastaveniaSystemu::nove(
                StupnicaTv::REFERENCNA,
                UdajeSystemu { jazyk: j, ..Default::default() },
            );
            let (_, m) = zmeraj(|| n.kresli(&v, 1.0));
            pocet += m.len();
            over_kontrast(&format!("Nastavenia {} {}", t.meno, j.kod()), t, &m, &mut chyby);
        }
    }
    assert!(pocet > 100, "málo meraní: {pocet}");
    assert!(pozdravov > 0, "pozdrav sa nenakreslil");
    assert!(chyby.is_empty(), "{} z {pocet} meraní nesplní kontrast:\n{}", chyby.len(), chyby.join("\n"));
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

fn ramiky(p: &orchidea_pismo::Platno, f: u32) -> usize {
    oblasti(p, f).into_iter().filter(|o| o.2 - o.0 >= 40 && o.3 - o.1 >= 40).count()
}

#[test]
fn pri_zamerani_je_prave_jeden_zlaty_ramik() {
    let t = &NOC_VIANOCE;
    let velkosti =
        if PLNE { vec![VelkostPisma::Bezne, VelkostPisma::Najvacsie] } else { vec![VelkostPisma::Bezne] };
    for vp in velkosti {
        let mut d = Domov::so_stupnicou(udaje_dna(Jazyk::Sk, datum(2026, 12, 24), Vec::new()), stupnica(vp));
        let prvky: Vec<PrvokDomova> = d.prvky().iter().map(|(p, _)| *p).collect();
        let prvky = if PLNE { prvky } else { prvky.into_iter().take(3).collect() };
        for p in prvky {
            d.zamer(p);
            let k = kreslenie::domov(&d, &vzhlad(t, Jazyk::Sk), 1.0);
            assert_eq!(ramiky(&k.p, t.zameranie), 1, "{} {p:?}", vp.text());
        }
    }
    // Nastavenia: zameraný riadok má zlatý rámik
    let n = NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, UdajeSystemu::default());
    assert_eq!(ramiky(&n.kresli(&vzhlad(t, Jazyk::Sk), 1.0).p, t.zameranie), 1, "Nastavenia");
}

fn prekryva(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
    a.0 < b.0 + b.2 && a.0 + a.2 > b.0 && a.1 < b.1 + b.3 && a.1 + a.3 > b.1
}

/// Vianočný Domov (Mozaika) sa od bežného líši len v snehovom ráme, vo vetvičke, v paneli Dnes (znak) a pri
/// zameranom prvku (rámik); vetvička je mimo rozsahu každého prvku (aj zväčšenia a rámika pri zameraní) s odstupom
/// 4 bodov a mimo každého textu.
#[test]
fn ozdoby_su_mimo_obsahu() {
    let velkosti =
        if PLNE { vec![VelkostPisma::Mensie, VelkostPisma::Bezne] } else { vec![VelkostPisma::Bezne] };
    for vp in velkosti {
        for j in jazyky() {
            let d = Domov::so_stupnicou(ukazka::udaje(j, true, 1.0), stupnica(vp));
            assert_eq!(d.usporiadanie(), Usporiadanie::Mozaika);
            let (bezny, _) = zmeraj(|| kreslenie::domov(&d, &vzhlad(&NOC, j), 1.0));
            let (vianocny, merania) = zmeraj(|| kreslenie::domov(&d, &vzhlad(&NOC_VIANOCE, j), 1.0));
            let pasy = PasyRamu::pre(1920.0, 1080.0, d.stupnica().okraje);
            let dnes = d.panely()[1];
            let i_zam = d.prvky().iter().position(|(p, _)| *p == d.zamerany()).unwrap();
            let zam = d.rozsah(i_zam);
            let w = bezny.p.sirka;
            let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
            for (i, (a, b)) in bezny.p.body.iter().zip(&vianocny.p.body).enumerate() {
                if a == b {
                    continue;
                }
                let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                let v_rame = x <= pasy.vlavo + 4.0
                    || x >= pasy.vpravo - 4.0
                    || y <= pasy.hore + 4.0
                    || y >= pasy.dole - 4.0;
                let v = |o: Obdlznik| x >= o.x && x <= o.x + o.w && y >= o.y && y <= o.y + o.h;
                if v_rame || v(dnes) || v(zam) {
                    continue;
                }
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            }
            let meno = format!("{} {}", vp.text(), j.kod());
            assert!(x1 > x0, "{meno}: vetvička nie je");
            let vetvicka = (x0 - 0.5, y0 - 0.5, x1 - x0 + 1.0, y1 - y0 + 1.0);
            let ap = d.panely()[0];
            let roh = orchidea_tv::domov::roh_ozdoby(d.stupnica());
            assert!(
                vetvicka.0 >= ap.x + ap.w - 400.0
                    && vetvicka.0 + vetvicka.2 <= ap.x + ap.w + 14.0
                    && vetvicka.1 >= roh.1 - 40.0
                    && vetvicka.1 + vetvicka.3 <= roh.1 + 58.0,
                "{meno}: vetvička {vetvicka:?}"
            );
            for i in 0..d.prvky().len() {
                let r = d.rozsah(i);
                let r = (r.x - 4.0, r.y - 4.0, r.w + 8.0, r.h + 8.0);
                assert!(
                    !prekryva(vetvicka, r),
                    "{meno}: vetvička {vetvicka:?} zasahuje do {:?}",
                    d.prvky()[i].0
                );
            }
            for m in merania.iter() {
                assert!(!prekryva(vetvicka, (m.x, m.y, m.w, m.h)), "{meno}: vetvička na texte „{}“", m.co);
            }
            assert!(!prekryva(vetvicka, (dnes.x, dnes.y, dnes.w, dnes.h)), "{meno}: vetvička v paneli Dnes");
        }
    }
}

/// Po radoch (väčšie písmo) vetvička nie je – rozdiel len v ráme, zameranom prvku a riadku menín (dátum bez pozdravu).
#[test]
fn po_radoch_len_ram() {
    let d = Domov::so_stupnicou(ukazka::udaje(Jazyk::Sk, true, 1.0), stupnica(VelkostPisma::Najvacsie));
    assert_eq!(d.usporiadanie(), Usporiadanie::Riadky);
    let a = kreslenie::domov(&d, &vzhlad(&NOC, Jazyk::Sk), 1.0);
    let b = kreslenie::domov(&d, &vzhlad(&NOC_VIANOCE, Jazyk::Sk), 1.0);
    let pasy = PasyRamu::pre(1920.0, 1080.0, d.stupnica().okraje);
    let i_zam = d.prvky().iter().position(|(p, _)| *p == d.zamerany()).unwrap();
    let zam = d.rozsah(i_zam);
    let w = a.p.sirka;
    for (i, (x, y)) in a.p.body.iter().zip(&b.p.body).enumerate() {
        if x != y {
            let (px, py) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
            let v_rame = px <= pasy.vlavo + 4.0
                || px >= pasy.vpravo - 4.0
                || py <= pasy.hore + 4.0
                || py >= pasy.dole - 4.0;
            let pri_zamerani = px >= zam.x && px <= zam.x + zam.w && py >= zam.y && py <= zam.y + zam.h;
            assert!(v_rame || pri_zamerani, "rozdiel v ({px}, {py})");
        }
    }
}

/// Prepnutie témy (o polnoci, voľba v Nastaveniach) nakreslí podklad znova a vráti celú obrazovku.
#[test]
fn prepnutie_temy_prekresli_cely_domov() {
    let d = Domov::novy(ukazka::udaje(Jazyk::Sk, true, 1.0));
    let mut p = kreslenie::podklad(&d, &vzhlad(&NOC, Jazyk::Sk), 0.5);
    let (o, _) =
        kreslenie::oblast(&d, &vzhlad(&NOC, Jazyk::Sk), &mut p, Obdlznik::novy(100.0, 100.0, 50.0, 50.0));
    assert!(o.w < 100.0, "bez zmeny témy len oblasť");
    let (o, obraz) = kreslenie::oblast(
        &d,
        &vzhlad(&NOC_VIANOCE, Jazyk::Sk),
        &mut p,
        Obdlznik::novy(100.0, 100.0, 50.0, 50.0),
    );
    assert_eq!((o.w, o.h), (1920.0, 1080.0), "po zmene témy celá obrazovka");
    let cela = kreslenie::domov(&d, &vzhlad(&NOC_VIANOCE, Jazyk::Sk), 0.5);
    assert!(obraz.body == cela.p.body, "výrez = celé kreslenie vianočného Domova");
}

/// Šetrič: kvet z pamäte je bod po bode kvet kreslený znova (aj po inej téme); vianočný sneh sa hýbe s minútou,
/// tá istá minúta dá ten istý obraz; bežný šetrič snehu nemá.
#[test]
fn setric_so_snehom() {
    let mut d = Domov::novy(udaje_dna(Jazyk::Sk, datum(2026, 12, 24), Vec::new()));
    let noc = vzhlad(&NOC, Jazyk::Sk);
    let vian = vzhlad(&NOC_VIANOCE, Jazyk::Sk);
    let a = kreslenie::setric(&d, &noc, 0.5);
    let _ = kreslenie::setric(&d, &vian, 0.5);
    let b = kreslenie::setric(&d, &noc, 0.5);
    assert!(a.p.body == b.p.body, "kvet z pamäte");
    // kvet ako kreslený znova (pôvodný postup bez pamäte)
    let mut kv = Kreslic::novy(640.0, 640.0, 0.5, 0);
    orchidea_vzhlad::znak::kresli(&mut kv, orchidea_vzhlad::znak::Znak::Orchidea, &NOC, 0.0, 0.0, 640.0);
    let (dx, dy) = kreslenie::posun_setrica(d.udaje().cas);
    let (ox, oy) = (((1180.0 + dx) * 0.5) as usize, ((240.0 + dy) * 0.5) as usize);
    for r in 0..kv.p.vyska {
        for c in 0..kv.p.sirka {
            let (py, px) = (oy + r, ox + c);
            if py < a.p.vyska && px < a.p.sirka {
                let ocak = orchidea_pismo::zmiesaj(0, kv.p.body[r * kv.p.sirka + c], 56);
                assert_eq!(a.p.body[py * a.p.sirka + px], ocak, "kvet ({px}, {py})");
            }
        }
    }
    // sneh: rovnaká minúta = rovnaký obraz, ďalšia minúta = iný; bežný šetrič vľavo hore čierny
    let s1 = kreslenie::setric(&d, &vian, 0.5);
    assert!(s1.p.body == kreslenie::setric(&d, &vian, 0.5).p.body);
    assert!(s1.p.body != a.p.body, "vianočný šetrič má sneh");
    let _ = d.udalost(Udalost::Minuta(Cas { hodina: 20, minuta: 46 }, d.udaje().datum));
    let s2 = kreslenie::setric(&d, &vian, 0.5);
    let (w, sw) = (s1.p.sirka, 1100 / 2);
    let lavo = |k: &Kreslic| -> Vec<u32> { k.p.body.chunks(w).flat_map(|r| r[..sw].to_vec()).collect() };
    assert!(lavo(&s1) != lavo(&s2), "sneh sa o minútu posunul");
    // bez času zo siete: sneh áno, text nie
    let (bez, m) = zmeraj(|| kreslenie::setric_s_casom(&d, &vian, 0.5, false));
    assert!(m.is_empty(), "bez času žiadny text");
    assert!(bez.p.body.chunks(w).any(|r| r[..sw].iter().any(|&b| b != 0)), "sneh bez času");
}

/// Pozdrav len vo vianočnej téme v deň pozdravu; meniny ostanú (26. 12. Štefan).
#[test]
fn pozdrav_v_riadku_menin() {
    for j in jazyky() {
        for (den, meniny) in dni(j) {
            let d = Domov::novy(udaje_dna(j, den, meniny.clone()));
            let pozdrav = orchidea_tv::texty::text(j, vianoce::pozdrav(den).unwrap());
            let (_, m) = zmeraj(|| kreslenie::domov(&d, &vzhlad(&NOC_VIANOCE, j), 1.0));
            assert!(m.iter().any(|m| m.co == pozdrav), "{} {}.{}.: pozdrav", j.kod(), den.den, den.mesiac);
            if !meniny.is_empty() {
                // H410: za pozdravom v tom istom riadku, alebo (pozdrav a všetky meniny sa do riadku nezmestia)
                // v riadku pod ním s návestím
                let navestie = orchidea_tv::texty::text_s(j, "domov.meniny", &[("mena", "")]);
                let navestie = navestie.trim_end();
                assert!(
                    m.iter().any(|m| m.co.starts_with(" · ") || m.co.starts_with(navestie)),
                    "{} {}.{}.: meniny za pozdravom",
                    j.kod(),
                    den.den,
                    den.mesiac
                );
            }
            let (_, m) = zmeraj(|| kreslenie::domov(&d, &vzhlad(&NOC, j), 1.0));
            assert!(!m.iter().any(|m| m.co == pozdrav), "{}: bežná téma bez pozdravu", j.kod());
            // po radoch (najväčšie písmo, hlavička na obrazovke): pozdrav aj tam, celý riadok v bezpečnej ploche
            let mut d =
                Domov::so_stupnicou(udaje_dna(j, den, meniny.clone()), stupnica(VelkostPisma::Najvacsie));
            d.zamer(PrvokDomova::Pocasie);
            let (_, m) = zmeraj(|| kreslenie::domov(&d, &vzhlad(&NOC_VIANOCE, j), 1.0));
            let p = m.iter().find(|m| m.co == pozdrav);
            assert!(p.is_some(), "{} {}.{}.: pozdrav po radoch", j.kod(), den.den, den.mesiac);
            for m in m.iter().filter(|m| !m.ikona) {
                assert!(
                    m.x >= orchidea_vzhlad::miery::TV_OKRAJ_BEZ_OREZANIA_X - 0.5
                        && m.x + m.w <= 1920.0 - orchidea_vzhlad::miery::TV_OKRAJ_BEZ_OREZANIA_X + 0.5,
                    "{}: „{}“ mimo bezpečnej plochy",
                    j.kod(),
                    m.co
                );
            }
        }
    }
}

/// H201: riadok Vzhľad v skupine Obraz – výber Automaticky (predvolené), ročné obdobia, sviatky a Bežný; voľba
/// Vianoce (bývalé „Vždy“) dá príkaz; meno riadka aj krátka hodnota sa zmestia celé v každom jazyku.
#[test]
fn nastavenia_vzhlad_vianocny() {
    let mut n = NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, UdajeSystemu::default());
    assert!(n.riadky().contains(&RiadokSystemu::VzhladObdobia));
    for _ in 0..40 {
        if n.zameranie() == Some(RiadokSystemu::VzhladObdobia) {
            break;
        }
        n.udalost(UdalostSystemu::Kluc(Kluc::Dole));
    }
    assert_eq!(n.zameranie(), Some(RiadokSystemu::VzhladObdobia));
    n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
    assert_eq!(n.okno(), OknoSystemu::Vyber(RiadokSystemu::VzhladObdobia, 0), "predvolene Automaticky");
    let vianoce = VolbaVzhladu::VSETKY.iter().position(|v| *v == VolbaVzhladu::Vianoce).unwrap();
    for _ in 0..vianoce {
        n.udalost(UdalostSystemu::Kluc(Kluc::Dole));
    }
    let o = n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
    assert_eq!(o.prikaz, Some(PrikazSystemu::VzhladObdobia(VolbaVzhladu::Vianoce)));
    assert_eq!(n.udaje().vzhlad_obdobia, VolbaVzhladu::Vianoce);
    for j in Jazyk::VSETKY {
        for v in VolbaVzhladu::VSETKY {
            assert_ne!(orchidea_tv::texty::text(j, v.kluc_textu()), "?");
            assert_ne!(orchidea_tv::texty::text(j, v.kluc_kratko()), "?");
        }
        // meno riadka aj hodnota sa zmestia celé (bez „…“) – predvolene krátko „Automaticky“
        let n =
            NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, UdajeSystemu { jazyk: j, ..Default::default() });
        let (_, m) = zmeraj(|| n.kresli(&vzhlad(&NOC_VIANOCE, j), 1.0));
        let nazov = orchidea_tv::texty::text(j, "nastavenia.vzhlad");
        let hodnota = orchidea_tv::texty::text(j, "nastavenia.vzhlad.automaticky_kratko");
        assert!(m.iter().any(|m| m.co == nazov), "{}: „{nazov}“ celé", j.kod());
        assert!(m.iter().any(|m| m.co == hodnota), "{}: „{hodnota}“", j.kod());
    }
}
