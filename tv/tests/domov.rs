//! Domovská obrazovka TV (Domov) z programu obrazovky – skúšky na nakreslenom obraze, v troch jazykoch:
//!
//! - **kontrast** každého textu a ikony voči tomu, čo je naozaj pod nimi (WCAG 2.2; Tŕň 7 : 1), na oboch
//!   pozadiach, v okne prvého spustenia Počasia a v šetriči – na Domove TV len tmavé témy (vlastník 12:43);
//! - **čitateľnosť a bezpečná plocha**: text v bezpečnej ploche (EBU R 95) a nie menší ako popis stupnice pri každej
//!   voľbe „veľkosť písma“ (pri väčšom písme usporiadanie po radoch);
//! - **nič nepresahuje**: text, ktorý zasahuje do panela, je celý vnútri s okrajom 12 bodov; texty sa neprekrývajú
//!   a žiadny text nezasahuje do cudzieho prvku (dlhší preklad nevojde do susednej položky);
//! - **zameranie**: pri zameraní každého prvku je na obrazovke práve jeden rámik a akcentová plocha len v ňom; pri
//!   najväčšom písme sa obrazovka posunie tak, že zameraný prvok je celý v bezpečnej ploche.
//!
//! Mimo x86-64 (ARM, Raspberry Pi) len téma Noc a čeština – chladný systém aj pri skúškach.

#![allow(dead_code)]

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
mod obrazky;
#[path = "../examples/navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_tv::Kluc;
use orchidea_tv::domov::Usporiadanie;
use orchidea_tv::kreslenie::{self, Vzhlad};
use orchidea_tv::navigacia::Obdlznik;
use orchidea_tv::pocasie::OknoPocasia;
use orchidea_tv::texty::Jazyk;
use orchidea_tv::{Domov, PrvokDomova, Udalost};
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Kreslic, Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_OKRAJ_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_Y, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY, Tema};

const PLNE: bool = cfg!(target_arch = "x86_64");

fn temy() -> Vec<&'static Tema> {
    if PLNE { TEMY.iter().copied().filter(|t| t.tmava).collect() } else { vec![&NOC] }
}

fn jazyky() -> Vec<Jazyk> {
    if PLNE { Jazyk::VSETKY.to_vec() } else { vec![Jazyk::Cs] }
}

fn vzhlad(t: &Tema, pozadie: PozadieDomova, jazyk: Jazyk) -> Vzhlad<'_> {
    Vzhlad { tema: t, pozadie, jazyk }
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

#[test]
fn kontrast_na_domove_v_kazdej_tmavej_teme_a_jazyku() {
    let mut chyby = Vec::new();
    let mut pocet = 0;
    for t in temy() {
        for j in jazyky() {
            for p in [PozadieDomova::Farebne, PozadieDomova::Atmosfera] {
                let d = Domov::novy(ukazka::udaje(j, true, 1.0));
                let v = vzhlad(t, p, j);
                let (_, m) = zmeraj(|| kreslenie::domov(&d, &v, 1.0));
                pocet += m.len();
                over_kontrast(&format!("domov {p:?} {} {}", t.meno, j.kod()), t, &m, &mut chyby);
            }
            // väčšie písmo – usporiadanie po radoch
            for vp in [VelkostPisma::Vacsie, VelkostPisma::Najvacsie] {
                let d = Domov::so_stupnicou(ukazka::udaje(j, true, 1.0), stupnica(vp));
                let (_, m) = zmeraj(|| kreslenie::domov(&d, &vzhlad(t, PozadieDomova::Farebne, j), 1.0));
                pocet += m.len();
                over_kontrast(
                    &format!("domov po radoch {} {} {}", vp.text(), t.meno, j.kod()),
                    t,
                    &m,
                    &mut chyby,
                );
            }
            let v = vzhlad(t, PozadieDomova::Farebne, j);
            let bez = Domov::novy(ukazka::udaje(j, false, 1.0));
            let (_, m) = zmeraj(|| {
                kreslenie::prve_spustenie_pocasia(&bez, &v, 1.0, &OknoPocasia::nove(ukazka::kraje(), false))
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

/// **H238 – zdokumentovaná výnimka** (vlastník 12. 12. 11:14: riadok zdroja „Open-Meteo.com“ v paneli Počasie „úplne
/// malý – najmenší rez písma v systéme“; licencia CC BY 4.0 vyžaduje uvedenie): tento jediný riadok smie mať rez roku
/// pod plagátom (`StupnicaTv::rok_karty`) namiesto popisu.
///
/// **H404 – druhá zdokumentovaná výnimka** (vlastník 24. 12. 10:24–10:30: na Domove „zmenšiť ikony na polovicu
/// a texty s názvom“, oba rady plagátov naraz): texty pri plagátoch Kinovne (názov, rok či diel, štítky – v rozsahu
/// plagátu, `Domov::rozsah`) majú rezy mriežky Kinovne (`StupnicaTv::nazov_karty`, `rok_karty`) namiesto popisu.
fn najmensi_rez(co: &str, st: &StupnicaTv, pri_plagate: bool) -> f32 {
    let zdroj = Jazyk::VSETKY.iter().any(|j| co == orchidea_tv::texty::text(*j, "pocasie.zdroj_kratko"));
    // H453 (vlastník 25. 12. 15:07): nadpisy blokov Mozaiky 20 bodov pri referencii – menšie ako popis (24)
    let nadpis_bloku = co.chars().count() >= 3
        && ["domov.aplikacie", orchidea_tv::domov::NADPIS_POKRACOVANIA, orchidea_tv::domov::NADPIS_NOVINIEK]
            .iter()
            .any(|k| {
                Jazyk::VSETKY
                    .iter()
                    .any(|j| orchidea_tv::texty::text(*j, k).starts_with(co.trim_end_matches('…')))
            });
    if zdroj || pri_plagate {
        st.rok_karty().velkost
    } else if nadpis_bloku {
        orchidea_tv::domov::rez_nadpisu_bloku(st).velkost
    } else {
        st.popis.velkost
    }
}

fn prekryva(a: (f32, f32, f32, f32), b: &Obdlznik) -> bool {
    a.0 < b.x + b.w && a.0 + a.2 > b.x && a.1 < b.y + b.h && a.1 + a.3 > b.y
}

#[test]
fn text_je_citatelny_v_bezpecnej_ploche_a_nic_nepresahuje() {
    let velkosti: Vec<VelkostPisma> =
        if PLNE { VelkostPisma::VSETKY.to_vec() } else { vec![VelkostPisma::Bezne] };
    for vp in velkosti {
        let st = stupnica(vp);
        let mozaika = Usporiadanie::pre(&st) == Usporiadanie::Mozaika;
        // po radoch dva stavy: obrazovka hore (zameranie na Počasí) a posunutá (zameranie na Pokračovať – H394:
        // plagát Kinovne, po štarte už nie je zameraný)
        let stavy: &[Option<PrvokDomova>] =
            if mozaika { &[None] } else { &[Some(PrvokDomova::Pocasie), Some(PrvokDomova::Pokracovat(0))] };
        for (j, stav) in jazyky().into_iter().flat_map(|j| stavy.iter().map(move |s| (j, *s))) {
            let mut d = Domov::so_stupnicou(ukazka::udaje(j, true, 1.0), st);
            if let Some(p) = stav {
                d.zamer(p);
            }
            let (_, merania) = zmeraj(|| kreslenie::domov(&d, &vzhlad(&NOC, PozadieDomova::Farebne, j), 1.0));
            let meno = format!("{} {} posun {}", vp.text(), j.kod(), d.posun());
            let texty: Vec<&Meranie> = merania.iter().filter(|m| !m.ikona).collect();
            assert!(texty.len() > if mozaika { 20 } else { 4 }, "{meno}: málo textov ({})", texty.len());
            // H208: v Mozaike texty v paneloch (podložky na ploche akcie, vnútorný okraj nižšie), po radoch v ploche
            // grafiky
            let (ox, oy) = if mozaika { (st.akcia_x(), st.akcia_y()) } else { (st.okraj_x(), st.okraj_y()) };
            for m in &texty {
                let r = (m.x, m.y, m.w, m.h);
                assert!(
                    m.x >= ox - 0.5
                        && m.x + m.w <= 1920.0 - ox + 0.5
                        && m.y >= oy - 0.5
                        && m.y + m.h <= 1080.0 - oy + 0.5,
                    "{meno}: „{}“ mimo bezpečnej plochy {r:?}",
                    m.co
                );
                let pri_plagate = d
                    .prvky()
                    .iter()
                    .enumerate()
                    .any(|(i, (p, _))| p.je_plagat() && prekryva(r, &d.rozsah(i)));
                assert!(
                    m.velkost + 1e-3 >= najmensi_rez(&m.co, &st, pri_plagate),
                    "{meno}: „{}“ menší ako popis",
                    m.co
                );
                for p in d.panely().into_iter().filter(|_| mozaika) {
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

/// Okno prvého spustenia Počasia a šetrič pri každej voľbe „veľkosť písma“ a v každom jazyku: text v bezpečnej
/// ploche, nie menší ako popis, texty okna vnútri okna a bez prekrytia, kontrast; v okne práve jeden rámik
/// zamerania v každom stave (zoznam krajov, obcí, tlačidlá; pri väčšom písme oba kroky).
#[test]
fn okno_pocasia_a_setric_pri_kazdej_velkosti_pisma() {
    let velkosti: Vec<VelkostPisma> =
        if PLNE { VelkostPisma::VSETKY.to_vec() } else { vec![VelkostPisma::Najvacsie] };
    let mut chyby = Vec::new();
    for vp in velkosti {
        let st = stupnica(vp);
        // všetky jazyky pri bežnom a najväčšom písme, inak čeština (chladný systém aj pri skúškach)
        let js = if matches!(vp, VelkostPisma::Bezne | VelkostPisma::Najvacsie) {
            jazyky()
        } else {
            vec![Jazyk::Cs]
        };
        for j in js {
            let bez = Domov::so_stupnicou(ukazka::udaje(j, false, 1.0), st);
            let v = vzhlad(&NOC, PozadieDomova::Farebne, j);
            let dva_kroky = bez.usporiadanie() == Usporiadanie::Riadky;
            let mut okno = OknoPocasia::nove(ukazka::kraje(), dva_kroky);
            // stavy: (krok 1), zoznam krajov, obce (posun v dlhom zozname), tlačidlo Zadať miesto
            let mut stavy = Vec::new();
            if dva_kroky {
                stavy.push(okno.clone());
                okno.kluc(Kluc::Ok);
            }
            stavy.push(okno.clone());
            okno.kluc(Kluc::Ok);
            for _ in 0..6 {
                okno.kluc(Kluc::Dole);
            }
            stavy.push(okno.clone());
            okno.kluc(Kluc::Ok);
            stavy.push(okno.clone());
            for (i, o) in stavy.iter().enumerate() {
                let meno = format!("okno Počasia {} {} stav {i}", vp.text(), j.kod());
                let (k, merania) = zmeraj(|| kreslenie::prve_spustenie_pocasia(&bez, &v, 1.0, o));
                // merajú sa len texty okna (Domov pod tmavou clonou nie je na čítanie)
                let okno_textov: Vec<&Meranie> = merania.iter().filter(|m| !m.ikona).collect();
                let w = st.rozmer(1120.0).min(1920.0 - 2.0 * TV_OKRAJ_BEZ_OREZANIA_X);
                let h = st.rozmer(900.0).min(1080.0 - 2.0 * TV_OKRAJ_BEZ_OREZANIA_Y);
                let (x, y) = ((1920.0 - w) / 2.0, (1080.0 - h) / 2.0);
                let vnutri = |m: &Meranie| m.x >= x && m.x + m.w <= x + w && m.y >= y && m.y + m.h <= y + h;
                assert!(okno_textov.iter().all(|m| vnutri(m)), "{meno}: text mimo okna");
                let v_okne: Vec<&&Meranie> = okno_textov.iter().collect();
                assert!(v_okne.len() >= 4, "{meno}: málo textov v okne ({})", v_okne.len());
                for m in &v_okne {
                    let o = 16.0;
                    assert!(
                        m.x >= x + o && m.x + m.w <= x + w - o && m.y >= y + o && m.y + m.h <= y + h - o,
                        "{meno}: „{}“ pri okraji okna",
                        m.co
                    );
                    assert!(m.velkost + 1e-3 >= st.popis.velkost, "{meno}: „{}“ menší ako popis", m.co);
                }
                for (a, m) in v_okne.iter().enumerate() {
                    for n in &v_okne[a + 1..] {
                        let ob = Obdlznik::novy(n.x, n.y, n.w, n.h);
                        assert!(
                            !prekryva((m.x, m.y, m.w, m.h), &ob),
                            "{meno}: „{}“ sa prekrýva s „{}“",
                            m.co,
                            n.co
                        );
                    }
                }
                let kopie: Vec<Meranie> = v_okne.iter().map(|m| (**m).clone()).collect();
                over_kontrast(&meno, &NOC, &kopie, &mut chyby);
                let ramiky: Vec<_> = oblasti(&k.p, NOC.zameranie)
                    .into_iter()
                    .filter(|o| o.2 - o.0 >= 40 && o.3 - o.1 >= 20)
                    .collect();
                assert_eq!(ramiky.len(), 1, "{meno}: rámikov zamerania {}", ramiky.len());
            }
            // šetrič – text v bezpečnej ploche a nie menší ako popis
            let d = Domov::so_stupnicou(ukazka::udaje(j, true, 1.0), st);
            let (_, merania) = zmeraj(|| kreslenie::setric(&d, &v, 1.0));
            for m in merania.iter().filter(|m| !m.ikona) {
                assert!(
                    m.x >= TV_OKRAJ_BEZ_OREZANIA_X - 8.5
                        && m.x + m.w <= 1920.0 - TV_OKRAJ_BEZ_OREZANIA_X + 8.5
                        && m.y >= TV_OKRAJ_BEZ_OREZANIA_Y - 8.5
                        && m.y + m.h <= 1080.0 - TV_OKRAJ_BEZ_OREZANIA_Y + 8.5,
                    "šetrič {} {}: „{}“ mimo bezpečnej plochy",
                    vp.text(),
                    j.kod(),
                    m.co
                );
                assert!(m.velkost + 1e-3 >= st.popis.velkost, "šetrič: „{}“ menší ako popis", m.co);
            }
        }
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

/// **H164 (kontrola šetriča, bod 5):** šetrič Nočná orchidea pred časom zo siete (SNTP – krabička bez hodín
/// s batériou by ukázala 1. 1. 1970) je bez hodín, dátumu a menín – len tlmený kvet (s posunom proti vypáleniu);
/// s časom ako doteraz (`setric` = `setric_s_casom(…, true)`).
#[test]
fn h164_nocna_orchidea_bez_casu_bez_hodin() {
    for j in jazyky() {
        let d = Domov::so_stupnicou(ukazka::udaje(j, true, 1.0), stupnica(VelkostPisma::Bezne));
        let v = vzhlad(&NOC, PozadieDomova::Farebne, j);
        let (s_casom, m) = zmeraj(|| kreslenie::setric_s_casom(&d, &v, 1.0, true));
        assert!(m.iter().any(|m| !m.ikona), "{j:?}: s časom hodiny a dátum");
        assert_eq!(kreslenie::setric(&d, &v, 1.0).p.body, s_casom.p.body, "{j:?}: setric = s časom");
        let (bez, m) = zmeraj(|| kreslenie::setric_s_casom(&d, &v, 1.0, false));
        assert!(
            m.is_empty(),
            "{j:?}: bez času žiadny text: {:?}",
            m.iter().map(|m| &m.co).collect::<Vec<_>>()
        );
        // ľavá časť (hodiny, dátum, meniny) čierna, kvet vpravo ostáva
        let w = bez.p.sirka;
        assert!(bez.p.body.chunks(w).all(|r| r[..1100].iter().all(|&b| b == 0)), "{j:?}: vľavo nič");
        assert!(s_casom.p.body.chunks(w).any(|r| r[..1100].iter().any(|&b| b != 0)));
        assert!(bez.p.body.chunks(w).any(|r| r[1180..].iter().any(|&b| b != 0)), "{j:?}: kvet");
    }
}

/// **H164 (kontrola šetriča, bod 6):** Nočná orchidea – pri **krajných polohách posunu proti vypáleniu** (±8 bodov,
/// minúty ≡ 0, 2, 6, 8 mod 9) a dlhom dátume ostáva každý text **presne v bezpečnej ploche** (bez tolerancie) pri
/// každej veľkosti písma a v každom jazyku.
#[test]
fn h164_nocna_orchidea_posun_v_bezpecnej_ploche() {
    use orchidea_tv::Udalost;
    use orchidea_tv::udalosti::{Cas, Datum};
    let datumy = [
        Datum { rok: 2026, mesiac: 9, den: 30, den_v_tyzdni: 3 },
        Datum { rok: 2026, mesiac: 11, den: 30, den_v_tyzdni: 1 },
    ];
    let velkosti: Vec<VelkostPisma> =
        if PLNE { VelkostPisma::VSETKY.to_vec() } else { vec![VelkostPisma::Najvacsie] };
    for vp in velkosti {
        for j in jazyky() {
            let v = vzhlad(&NOC, PozadieDomova::Farebne, j);
            for datum in datumy {
                // minúta 0 → posun (−8, −8), 2 → (+8, −8), 6 → (−8, +8), 8 → (+8, +8)
                for minuta in [0u8, 2, 6, 8] {
                    let mut d = Domov::so_stupnicou(ukazka::udaje(j, true, 1.0), stupnica(vp));
                    let _ = d.udalost(Udalost::Minuta(Cas { hodina: 23, minuta }, datum));
                    let (_, merania) = zmeraj(|| kreslenie::setric(&d, &v, 1.0));
                    assert!(merania.iter().any(|m| !m.ikona), "šetrič bez textu");
                    for m in merania.iter().filter(|m| !m.ikona) {
                        assert!(
                            m.x >= TV_OKRAJ_BEZ_OREZANIA_X
                                && m.x + m.w <= 1920.0 - TV_OKRAJ_BEZ_OREZANIA_X
                                && m.y >= TV_OKRAJ_BEZ_OREZANIA_Y
                                && m.y + m.h <= 1080.0 - TV_OKRAJ_BEZ_OREZANIA_Y,
                            "šetrič {} {} {}. {}. min {minuta}: „{}“ mimo bezpečnej plochy ({:.0}, {:.0}, {:.0} × {:.0})",
                            vp.text(),
                            j.kod(),
                            datum.den,
                            datum.mesiac,
                            m.co,
                            m.x,
                            m.y,
                            m.w,
                            m.h
                        );
                    }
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
    let velkosti =
        if PLNE { vec![VelkostPisma::Bezne, VelkostPisma::Najvacsie] } else { vec![VelkostPisma::Bezne] };
    for vp in velkosti {
        let mut d = Domov::so_stupnicou(ukazka::udaje(Jazyk::Cs, true, 1.0), stupnica(vp));
        let prvky: Vec<PrvokDomova> = d.prvky().iter().map(|(p, _)| *p).collect();
        let prvky = if PLNE { prvky } else { prvky.into_iter().take(3).collect() };
        for p in prvky {
            d.zamer(p);
            assert_eq!(d.zamerany(), p);
            // zameraný prvok je celý v bezpečnej ploche (obrazovka sa posunula)
            let o = d.prvky().iter().find(|(q, _)| *q == p).unwrap().1;
            assert!(
                o.y >= TV_OKRAJ_BEZ_OREZANIA_Y && o.y + o.h <= 1080.0 - TV_OKRAJ_BEZ_OREZANIA_Y,
                "{p:?} {o:?} mimo bezpečnej plochy"
            );
            let k = kreslenie::domov(&d, &vzhlad(t, PozadieDomova::Farebne, Jazyk::Cs), 1.0);
            let ramiky: Vec<_> = oblasti(&k.p, t.zameranie)
                .into_iter()
                .filter(|o| o.2 - o.0 >= 40 && o.3 - o.1 >= 40)
                .collect();
            assert_eq!(ramiky.len(), 1, "{} {p:?}: rámikov zamerania {}", vp.text(), ramiky.len());
            let r = ramiky[0];
            assert!(
                (r.0 as f32) < o.x + o.w
                    && (r.2 as f32) > o.x
                    && (r.1 as f32) < o.y + o.h
                    && (r.3 as f32) > o.y,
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
}

/// Prekresľovanie len zmenenej časti (chladný systém): po každom klávese sa zmenia len body v oblasti
/// `Akcia::Prekresli` a `kreslenie::oblast` dá v nej bod po bode ten istý obraz ako celé kreslenie.
#[test]
fn prekreslenie_len_zmenenej_oblasti() {
    use orchidea_tv::udalosti::{Cas, Udalost};
    use orchidea_tv::{Akcia, Kluc};
    let pozadia = if PLNE {
        vec![PozadieDomova::Farebne, PozadieDomova::Atmosfera]
    } else {
        vec![PozadieDomova::Farebne]
    };
    for pozadie in pozadia {
        let mut d = Domov::novy(ukazka::udaje(Jazyk::Cs, true, 1.0));
        let v = vzhlad(&NOC, pozadie, Jazyk::Cs);
        let mut p = kreslenie::podklad(&d, &v, 1.0);
        let mut pred = kreslenie::domov(&d, &v, 1.0).p;
        let datum = d.udaje().datum;
        let mut udalosti: Vec<Udalost> = [
            Kluc::Vpravo,
            Kluc::Hore,
            Kluc::Vpravo,
            Kluc::Dole,
            Kluc::Vpravo,
            Kluc::Dole,
            Kluc::Vlavo,
            Kluc::Domov,
        ]
        .into_iter()
        .map(Udalost::Kluc)
        .collect();
        udalosti.push(Udalost::Minuta(Cas { hodina: 20, minuta: 46 }, datum));
        for (n, e) in udalosti.into_iter().enumerate() {
            let a = d.udalost(e.clone());
            let po = kreslenie::domov(&d, &v, 1.0).p;
            let meno = format!("{pozadie:?} krok {n} {e:?} → {:?}", d.zamerany());
            match a {
                Akcia::Nic => assert!(pred == po, "{meno}: Nic, ale obraz sa zmenil"),
                Akcia::Prekresli(o) => {
                    let (r, vyrez) = kreslenie::oblast(&d, &v, &mut p, o);
                    // zmenené body ležia v skutočne prekreslenej oblasti
                    for (i, (a, b)) in pred.body.iter().zip(&po.body).enumerate() {
                        if a != b {
                            let (x, y) = ((i % po.sirka) as f32, (i / po.sirka) as f32);
                            assert!(
                                x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h,
                                "{meno}: zmenený bod ({x}, {y}) mimo oblasti {r:?}"
                            );
                        }
                    }
                    // výrez = ten istý kus celej obrazovky
                    let (x0, y0) = (r.x as usize, r.y as usize);
                    for yy in 0..vyrez.vyska {
                        let riadok =
                            &po.body[(y0 + yy) * po.sirka + x0..(y0 + yy) * po.sirka + x0 + vyrez.sirka];
                        assert!(
                            riadok == &vyrez.body[yy * vyrez.sirka..(yy + 1) * vyrez.sirka],
                            "{meno}: výrez sa líši v riadku {}",
                            y0 + yy
                        );
                    }
                }
                _ => {}
            }
            pred = po;
        }
    }
}

/// H36: výrez zložený z uložených kusov (vyrovnávacia pamäť dlaždíc) je bod po bode rovnaký ako celé kreslenie –
/// pri Mozaike aj po radoch (posun v rade, zmena radu, posun obrazovky), po minúte, novom počasí, nových údajoch
/// a v okne „Vypnúť?“; pri druhom prechode tou istou cestou sa pri Mozaike nekreslí nič (všetko z pamäte).
#[test]
fn skladanie_z_pamate_bod_po_bode() {
    use orchidea_tv::udalosti::{Cas, Udalost};
    use orchidea_tv::{Akcia, PocasieDomova};
    let velkosti = if PLNE {
        vec![VelkostPisma::Bezne, VelkostPisma::Vacsie, VelkostPisma::Najvacsie]
    } else {
        vec![VelkostPisma::Bezne]
    };
    let cesta = [
        Kluc::Vpravo,
        Kluc::Vpravo,
        Kluc::Vlavo,
        Kluc::Hore,
        Kluc::Vpravo,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::Vpravo,
        Kluc::Hore,
        Kluc::Hore,
        Kluc::Hore,
        Kluc::Hore,
        Kluc::Hore,
    ];
    for vp in velkosti {
        let j = Jazyk::Cs;
        let mut d = Domov::so_stupnicou(ukazka::udaje(j, true, 1.0), stupnica(vp));
        let v = vzhlad(&NOC, PozadieDomova::Farebne, j);
        let mut p = kreslenie::podklad(&d, &v, 1.0);
        let over = |d: &Domov, p: &mut kreslenie::Podklad, o: Obdlznik, meno: &str| {
            let (r, vyrez) = kreslenie::oblast(d, &v, p, o);
            let cely = kreslenie::domov(d, &v, 1.0).p;
            let (x0, y0) = (r.x as usize, r.y as usize);
            for yy in 0..vyrez.vyska {
                let riadok =
                    &cely.body[(y0 + yy) * cely.sirka + x0..(y0 + yy) * cely.sirka + x0 + vyrez.sirka];
                assert!(
                    riadok == &vyrez.body[yy * vyrez.sirka..(yy + 1) * vyrez.sirka],
                    "{vp:?} {meno}: výrez sa líši v riadku {}",
                    y0 + yy
                );
            }
            p.meranie().0
        };
        over(&d, &mut p, Obdlznik::novy(0.0, 0.0, 1920.0, 1080.0), "prvý obraz");
        for prechod in 0..2 {
            // každý prechod od predvoleného prvku
            if let Akcia::Prekresli(o) = d.udalost(Udalost::Kluc(Kluc::Domov)) {
                over(&d, &mut p, o, &format!("prechod {prechod} Domov"));
            }
            for (n, k) in cesta.iter().enumerate() {
                if let Akcia::Prekresli(o) = d.udalost(Udalost::Kluc(*k)) {
                    let nakreslene = over(&d, &mut p, o, &format!("prechod {prechod} krok {n} {k:?}"));
                    if prechod == 1 && d.usporiadanie() == Usporiadanie::Mozaika {
                        assert_eq!(
                            nakreslene, 0,
                            "{vp:?} krok {n} {k:?}: pri druhom prechode všetko z pamäte"
                        );
                    }
                }
            }
        }
        // minúta, nové počasie, nové údaje (iné zdroje)
        let datum = d.udaje().datum;
        if let Akcia::Prekresli(o) = d.udalost(Udalost::Minuta(Cas { hodina: 21, minuta: 7 }, datum)) {
            over(&d, &mut p, o, "minúta");
        }
        let mut u = d.udaje().clone();
        u.pocasie = PocasieDomova::Caka("Brno".into());
        if let Akcia::Prekresli(o) = d.udalost(Udalost::Udaje(Box::new(u.clone()))) {
            over(&d, &mut p, o, "nové počasie");
        }
        for k in [Kluc::Dole, Kluc::Vpravo, Kluc::Hore] {
            if let Akcia::Prekresli(o) = d.udalost(Udalost::Kluc(k)) {
                over(&d, &mut p, o, &format!("po počasí {k:?}"));
            }
        }
        u.zdroje.iter_mut().for_each(|(_, pripojeny)| *pripojeny = true);
        if let Akcia::Prekresli(o) = d.udalost(Udalost::Udaje(Box::new(u))) {
            over(&d, &mut p, o, "nové údaje");
        }
        // okno „Vypnúť?“ – otvoriť, prepnúť, zavrieť, potom zase z pamäte
        d.zamer(PrvokDomova::System(orchidea_vzhlad::ikony_aplikacii::Aplikacia::Vypnut));
        over(&d, &mut p, Obdlznik::novy(0.0, 0.0, 1920.0, 1080.0), "Vypnúť zameraný");
        for (k, meno) in [(Kluc::Ok, "okno"), (Kluc::Vlavo, "okno prepnuté"), (Kluc::Spat, "okno zavreté")]
        {
            if let Akcia::Prekresli(o) = d.udalost(Udalost::Kluc(k)) {
                over(&d, &mut p, o, meno);
            }
        }
        for k in [Kluc::Vlavo, Kluc::Hore] {
            if let Akcia::Prekresli(o) = d.udalost(Udalost::Kluc(k)) {
                over(&d, &mut p, o, &format!("po okne {k:?}"));
            }
        }
        assert!(p.meranie().1 <= orchidea_tv::skladanie::LIMIT_BAJTOV, "pamäť kusov nad limitom");
    }
}

/// Počasie čaká na údaje (miesto zadané, bez siete) a okno „Vypnúť?“ pri každej veľkosti písma a jazyku: text
/// v bezpečnej ploche, nie menší ako popis, kontrast; v okne práve jeden rámik (Zrušiť, potom Vypnúť).
#[test]
fn pocasie_caka_a_okno_vypnutia_pri_kazdej_velkosti_pisma() {
    let velkosti: Vec<VelkostPisma> =
        if PLNE { VelkostPisma::VSETKY.to_vec() } else { vec![VelkostPisma::Najvacsie] };
    let mut chyby = Vec::new();
    for vp in velkosti {
        let st = stupnica(vp);
        for j in jazyky() {
            let v = vzhlad(&NOC, PozadieDomova::Farebne, j);
            let mut u = ukazka::udaje(j, true, 1.0);
            u.pocasie = orchidea_tv::PocasieDomova::Caka("Banská Bystrica".into());
            let mut d = Domov::so_stupnicou(u, st);
            let meno = format!("{} {}", vp.text(), j.kod());
            // počasie čaká: text čakania (s obcou, ak sa zmestí) a žiadne teploty
            if d.usporiadanie() == Usporiadanie::Mozaika || d.posun() == 0.0 {
                d.zamer(PrvokDomova::Pocasie);
                let (_, m) = zmeraj(|| kreslenie::domov(&d, &v, 1.0));
                let caka = orchidea_tv::texty::text(j, "pocasie.caka");
                let t = m.iter().find(|m| m.co.contains(caka));
                match t {
                    None => chyby.push(format!("{meno}: chýba „{caka}“")),
                    Some(t) => {
                        if t.velkost + 1e-3 < st.popis.velkost {
                            chyby.push(format!("{meno}: čakanie menšie ako popis"));
                        }
                        if t.x < TV_OKRAJ_BEZ_OREZANIA_X - 0.5
                            || t.x + t.w > 1920.0 - TV_OKRAJ_BEZ_OREZANIA_X + 0.5
                        {
                            chyby.push(format!("{meno}: čakanie mimo bezpečnej plochy"));
                        }
                    }
                }
                over_kontrast(&meno, &NOC, &m, &mut chyby);
            }
            // okno Vypnúť?
            d.zamer(PrvokDomova::System(orchidea_vzhlad::ikony_aplikacii::Aplikacia::Vypnut));
            d.udalost(orchidea_tv::Udalost::Kluc(Kluc::Ok));
            for kluc in [None, Some(Kluc::Vlavo)] {
                if let Some(kl) = kluc {
                    d.udalost(orchidea_tv::Udalost::Kluc(kl));
                }
                let meno = format!("{meno} okno Vypnúť {}", if kluc.is_none() { "Zrušiť" } else { "Vypnúť" });
                let (k, m) = zmeraj(|| kreslenie::domov(&d, &v, 1.0));
                let ocak: Vec<&str> =
                    ["domov.vypnut_otazka", "domov.vypnut_popis", "domov.vypnut_ano", "domov.vypnut_nie"]
                        .iter()
                        .map(|kl| orchidea_tv::texty::text(j, kl))
                        .collect();
                let okno: Vec<Meranie> = m
                    .into_iter()
                    .filter(|m| !m.ikona && ocak.iter().any(|o| o.contains(m.co.trim())))
                    .collect();
                if okno.len() < 4 {
                    chyby.push(format!("{meno}: málo textov okna ({})", okno.len()));
                }
                for t in &okno {
                    let v_ploche = t.x >= TV_OKRAJ_BEZ_OREZANIA_X - 0.5
                        && t.x + t.w <= 1920.0 - TV_OKRAJ_BEZ_OREZANIA_X + 0.5
                        && t.y >= TV_OKRAJ_BEZ_OREZANIA_Y - 0.5
                        && t.y + t.h <= 1080.0 - TV_OKRAJ_BEZ_OREZANIA_Y + 0.5;
                    if !v_ploche {
                        chyby.push(format!("{meno}: „{}“ mimo bezpečnej plochy", t.co));
                    }
                    if t.velkost + 1e-3 < najmensi_rez(&t.co, &st, false) {
                        chyby.push(format!("{meno}: „{}“ menší ako popis", t.co));
                    }
                }
                over_kontrast(&meno, &NOC, &okno, &mut chyby);
                let ramiky: Vec<_> = oblasti(&k.p, NOC.zameranie)
                    .into_iter()
                    .filter(|o| o.2 - o.0 >= 40 && o.3 - o.1 >= 20)
                    .collect();
                if ramiky.len() != 1 {
                    chyby.push(format!("{meno}: rámikov {}", ramiky.len()));
                }
            }
            d.udalost(orchidea_tv::Udalost::Kluc(Kluc::Spat));
        }
    }
    chyby.sort();
    chyby.dedup();
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

/// Po radoch (väčšie písmo, menší televízor) sa obrazovka posúva len o toľko, aby bol zameraný prvok celý
/// viditeľný, a nikdy za koniec obsahu – pod obsahom neostane prázdne pozadie (vlastník 5. 12. na 05 pri písme
/// Väčšie: „obrazovky bez grafiky, len modré pozadie“). Pre viac veľkostí televízora z EDID a každú veľkosť písma.
#[test]
fn po_radoch_obrazovka_bez_prazdneho_pozadia() {
    let rozmery: &[(u8, u8)] = if PLNE {
        &[(0, 0), (70, 39), (88, 50), (100, 57), (111, 62), (121, 68), (143, 80)]
    } else {
        &[(111, 62)]
    };
    for &(sw, sh) in rozmery {
        for vp in VelkostPisma::VSETKY {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
            if Usporiadanie::pre(&st) != Usporiadanie::Riadky {
                continue;
            }
            let mut d = Domov::so_stupnicou(ukazka::udaje(Jazyk::Sk, true, 1.0), st);
            let koniec = d.rozlozenie_riadkov().unwrap().riadky.last().unwrap().1;
            let meno = format!("{sw}×{sh} cm {}", vp.text());
            let mut kroky = vec![Kluc::Hore; 30];
            kroky.extend([Kluc::Dole; 30]);
            kroky.extend([Kluc::Hore; 30]);
            for (i, k) in kroky.into_iter().enumerate() {
                d.udalost(orchidea_tv::Udalost::Kluc(k));
                let o = d.prvky().iter().find(|(p, _)| *p == d.zamerany()).unwrap().1;
                assert!(
                    o.y >= TV_OKRAJ_BEZ_OREZANIA_Y - 0.5
                        && o.y + o.h <= 1080.0 - TV_OKRAJ_BEZ_OREZANIA_Y + 0.5,
                    "{meno} krok {i}: zameraný {:?} {o:?} nie je celý viditeľný",
                    d.zamerany()
                );
                assert!(
                    d.posun() == 0.0 || koniec - d.posun() >= 1080.0 - TV_OKRAJ_BEZ_OREZANIA_Y - 0.5,
                    "{meno} krok {i}: pod obsahom prázdne pozadie (posun {}, koniec {koniec})",
                    d.posun()
                );
            }
        }
    }
}

/// Mozaika pri mierke stupnice 1,0–1,2 (menší televízor alebo voľba písma, Domov ešte nie po radoch): texty sa
/// neprekrývajú – dátum pod hodinami nezasiahne do menín (vlastník 5. 12. na 05: „dátum prekrýva meno a meniny“).
#[test]
fn mozaika_bez_prekrytia_pri_vacsej_mierke() {
    let rozmery: &[(u8, u8, VelkostPisma)] = if PLNE {
        &[
            (100, 57, VelkostPisma::Bezne),
            (95, 54, VelkostPisma::Bezne),
            (93, 52, VelkostPisma::Bezne),
            (70, 39, VelkostPisma::Mensie),
            (143, 80, VelkostPisma::Vacsie),
        ]
    } else {
        &[(93, 52, VelkostPisma::Bezne)]
    };
    for &(sw, sh, vp) in rozmery {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
        assert_eq!(Usporiadanie::pre(&st), Usporiadanie::Mozaika, "{sw}×{sh}");
        for j in jazyky() {
            let d = Domov::so_stupnicou(ukazka::udaje(j, true, 1.0), st);
            let (_, merania) = zmeraj(|| kreslenie::domov(&d, &vzhlad(&NOC, PozadieDomova::Farebne, j), 1.0));
            let texty: Vec<&Meranie> = merania.iter().filter(|m| !m.ikona).collect();
            for (i, a) in texty.iter().enumerate() {
                for b in &texty[i + 1..] {
                    let ob = Obdlznik::novy(b.x, b.y, b.w, b.h);
                    assert!(
                        !prekryva((a.x, a.y, a.w, a.h), &ob),
                        "{sw}×{sh} cm {} (mierka {:.2}) {}: „{}“ sa prekrýva s „{}“",
                        vp.text(),
                        st.mierka,
                        j.kod(),
                        a.co,
                        b.co
                    );
                }
            }
        }
    }
}

/// PNG pre skúšku (vygenerované tu, nie od vlastníka): `priehladna` = kruh na priehľadnom pozadí, inak plný
/// obrázok s pásmi.
fn skusobna_ikona(strana: usize, priehladna: bool) -> Vec<u8> {
    use orchidea_formaty::obraz::{Model, Obraz, Vzorky};
    let k = if priehladna { 4 } else { 3 };
    let mut v = Vec::with_capacity(strana * strana * k);
    for y in 0..strana {
        for x in 0..strana {
            let (dx, dy) = (x as f32 - strana as f32 / 2.0, y as f32 - strana as f32 / 2.0);
            let vnutri = (dx * dx + dy * dy).sqrt() < strana as f32 * 0.4;
            if priehladna {
                v.extend_from_slice(&[0xF0, 0xB0, 0x20, if vnutri { 255 } else { 0 }]);
            } else {
                v.extend_from_slice(if (y / 8) % 2 == 0 { &[0x20, 0x90, 0xE0] } else { &[0xE0, 0x40, 0x60] });
            }
        }
    }
    let o = Obraz::novy(strana, strana, Model::Rgb, priehladna, Vzorky::U8(v)).unwrap();
    orchidea_formaty::png::zapis(&o, &Default::default()).unwrap()
}

/// Poradie aplikácií: LÝRA → server médií → Živá TV → doplnok vlastníka (S2) → Web na začiatku, ostatné v poradí
/// hostiteľa (H253 – vlastník 12. 12. večer, nahrádza H242 z 11:07; jediné miesto
/// `ikony_aplikacii::PORADIE_DOMOVA`; skôr 9. 12. a 6. 12.).
#[test]
fn poradie_lyra_server_medii_ziva_tv_doplnok_web() {
    use orchidea_vzhlad::ikony_aplikacii::Aplikacia as A;
    let mut u = ukazka::udaje(Jazyk::Sk, false, 1.0);
    u.aplikacie = vec![
        A::ZivaTv,
        A::Doplnok,
        A::Nastavenia,
        A::WebovyPrehliadac,
        A::Lyra,
        A::MedialnyServer,
        A::StavKrabicky,
    ];
    let mut d = Domov::novy(u.clone());
    let cakane = vec![
        A::Lyra,
        A::MedialnyServer,
        A::ZivaTv,
        A::Doplnok,
        A::WebovyPrehliadac,
        A::Nastavenia,
        A::StavKrabicky,
    ];
    assert_eq!(d.udaje().aplikacie, cakane);
    let apl: Vec<A> = d
        .prvky()
        .iter()
        .filter_map(|(p, _)| if let PrvokDomova::Aplikacia(a) = p { Some(*a) } else { None })
        .collect();
    // na Domove najviac 6 aplikácií (potom Všetky a Pridať modul) – Stav krabičky je až v zozname Všetky
    assert_eq!(apl[..6], cakane[..6]);
    // tie isté údaje v inom poradí od hostiteľa = žiadna zmena (chladný systém – minúta neprekresľuje celý Domov)
    assert_eq!(d.udalost(orchidea_tv::Udalost::Udaje(Box::new(u))), orchidea_tv::Akcia::Nic);
}

/// Vlastné meno a ikona dlaždice z karty vlastníka: meno pod ikonou (očistené, skrátené), ikona v dlaždici
/// (priehľadná na podklade, plná cez celú dlaždicu), nečitateľná ikona = naša; texty v bezpečnej ploche a bez
/// prekrytia pri každej veľkosti písma; obe `None` = späť na naše meno.
#[test]
fn vlastna_dlazdica_meno_a_ikona() {
    use orchidea_vzhlad::ikony_aplikacii::Aplikacia as A;
    let v = vzhlad(&NOC, PozadieDomova::Farebne, Jazyk::Sk);
    let mut u = ukazka::udaje(Jazyk::Sk, false, 1.0);
    u.aplikacie = vec![A::Lyra, A::ZivaTv, A::MedialnyServer, A::Doplnok, A::Nastavenia];
    let velkosti = if PLNE { VelkostPisma::VSETKY.to_vec() } else { vec![VelkostPisma::Najvacsie] };
    for vp in velkosti {
        let meno = vp.text();
        let mut d = Domov::so_stupnicou(u.clone(), stupnica(vp));
        let povodny = kreslenie::domov(&d, &v, 1.0).p;
        assert!(matches!(
            d.nastav_dlazdicu(
                A::MedialnyServer,
                Some("  Moje\nkino s veľmi dlhým menom, ktoré sa skráti na dva riadky  "),
                Some(&skusobna_ikona(300, true))
            ),
            orchidea_tv::Akcia::Prekresli(_)
        ));
        d.nastav_dlazdicu(A::Doplnok, Some("Doplnok X"), Some(&skusobna_ikona(97, false)));
        assert!(d.ikona_aplikacie(A::MedialnyServer).is_some() && d.ikona_aplikacie(A::Doplnok).is_some());
        assert!(d.meno_aplikacie(Jazyk::Sk, A::MedialnyServer).starts_with("Moje kino s veľmi"));
        // po radoch (väčšie písmo) je po zapnutí obrazovka posunutá ku Pokračovať – nahor k aplikáciám
        for _ in 0..20 {
            d.udalost(orchidea_tv::Udalost::Kluc(Kluc::Hore));
        }
        for _ in 0..5 {
            if matches!(d.zamerany(), PrvokDomova::Aplikacia(_)) {
                break;
            }
            d.udalost(orchidea_tv::Udalost::Kluc(Kluc::Dole));
        }
        let (mut kr, m) = zmeraj(|| kreslenie::domov(&d, &v, 1.0));
        assert!(kr.p != povodny, "{meno}: vlastná dlaždica nezmenila obraz");
        let texty: Vec<&Meranie> = m.iter().filter(|m| !m.ikona && !m.co.trim().is_empty()).collect();
        assert!(texty.iter().any(|t| t.co.starts_with("Moje")), "{meno}: vlastné meno chýba");
        assert!(texty.iter().any(|t| t.co == "Doplnok X"), "{meno}: meno doplnku chýba");
        // H208: v Mozaike plocha akcie (texty v paneloch), po radoch plocha grafiky
        let st = *d.stupnica();
        let mozaika = d.usporiadanie() == Usporiadanie::Mozaika;
        let (ox, oy) = if mozaika { (st.akcia_x(), st.akcia_y()) } else { (st.okraj_x(), st.okraj_y()) };
        for t in &texty {
            assert!(
                t.x >= ox - 0.5
                    && t.x + t.w <= 1920.0 - ox + 0.5
                    && t.y >= oy - 0.5
                    && t.y + t.h <= 1080.0 - oy + 0.5,
                "{meno}: „{}“ mimo bezpečnej plochy",
                t.co
            );
        }
        for (i, a) in texty.iter().enumerate() {
            for b in &texty[i + 1..] {
                let prekryv = a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
                assert!(
                    !prekryv,
                    "{meno}: „{}“ {:?} cez „{}“ {:?}",
                    a.co,
                    (a.x, a.y, a.w, a.h),
                    b.co,
                    (b.x, b.y, b.w, b.h)
                );
            }
        }
        let mut chyby = Vec::new();
        over_kontrast(meno, &NOC, &m, &mut chyby);
        assert!(chyby.is_empty(), "{}", chyby.join("\n"));
        drop(kr.merania.take());
        // nečitateľná ikona = naša ikona; obe None = naše meno aj ikona
        d.nastav_dlazdicu(A::Doplnok, None, Some(b"nie je to PNG"));
        assert!(d.ikona_aplikacie(A::Doplnok).is_none());
        d.nastav_dlazdicu(A::MedialnyServer, None, None);
        assert_eq!(d.meno_aplikacie(Jazyk::Sk, A::MedialnyServer), "Server médií");
        assert!(d.ikona_aplikacie(A::MedialnyServer).is_none());
    }
}

/// Rad Zdroje na Mozaike (vlastník 6. 12. na 02: rámik zameranej „Domáca sieť“ prekryl ikonu „Stiahnuté“) – **H410:**
/// zdroje sú v podmenu (ikona Zdroje v Aplikáciách): pri zameraní každého pripojeného zdroja sa rámik nedotkne
/// susednej ikony ani jej popisu – vo všetkých jazykoch, pri každej veľkosti písma (Mozaika aj po radoch).
#[test]
fn ramik_zdroja_nezasahuje_do_suseda() {
    use orchidea_tv::domov::podmenu_zdrojov_rozlozenie;
    use orchidea_tv::udalosti::DruhZdroja;
    let rozmery: &[(u8, u8, VelkostPisma)] = if PLNE {
        &[
            (95, 54, VelkostPisma::Bezne),
            (100, 57, VelkostPisma::Bezne),
            (88, 50, VelkostPisma::Bezne),
            (70, 39, VelkostPisma::Mensie),
            (95, 54, VelkostPisma::Najvacsie),
        ]
    } else {
        &[(88, 50, VelkostPisma::Bezne), (95, 54, VelkostPisma::Najvacsie)]
    };
    for &(sw, sh, vp) in rozmery {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
        for j in jazyky() {
            let v = vzhlad(&NOC, PozadieDomova::Farebne, j);
            let mut u = ukazka::udaje(j, false, 1.0);
            u.zdroje = DruhZdroja::VSETKY.iter().map(|d| (*d, true)).collect();
            let mut d = Domov::so_stupnicou(u, st);
            d.zamer(PrvokDomova::Zdroje);
            d.udalost(Udalost::Kluc(Kluc::Ok));
            let (_, polozky) = podmenu_zdrojov_rozlozenie(d.stupnica());
            for i in 0..DruhZdroja::VSETKY.len() {
                assert_eq!(d.podmenu_zdrojov(), Some(i), "{sw}×{sh} {} {}", vp.text(), j.kod());
                let (kr, m) = zmeraj(|| kreslenie::domov(&d, &v, 1.0));
                for (n, o) in polozky.iter().enumerate().filter(|(n, _)| *n != i) {
                    // ikona suseda a jeho popis (meranie textu vpravo od ikony v tom istom riadku)
                    let mut oblasti = vec![(o.x, o.y, o.h, o.h)];
                    oblasti.extend(
                        m.iter()
                            .filter(|t| {
                                !t.ikona
                                    && t.y >= o.y - 4.0
                                    && t.y + t.h <= o.y + o.h + 4.0
                                    && t.x >= o.x + o.h
                            })
                            .map(|t| (t.x, t.y, t.w, t.h)),
                    );
                    for (x, y, w, h) in oblasti {
                        let zasah = (y as usize..(y + h) as usize).any(|py| {
                            (x as usize..(x + w) as usize)
                                .any(|px| kr.p.body[py * kr.p.sirka + px] == NOC.zameranie)
                        });
                        assert!(
                            !zasah,
                            "{sw}×{sh} {} {}: rámik zdroja č. {i} zasahuje do suseda č. {n}",
                            vp.text(),
                            j.kod()
                        );
                    }
                }
                d.udalost(Udalost::Kluc(Kluc::Dole));
            }
        }
    }
}

/// H57 bod 5: podklad okna Počasia zložený z podkladu Domova hostiteľa (uložené kusy) je bod po bode rovnaký ako
/// nakreslený celý znova – s počasím aj bez neho, po pohybe po Domove, pri 720p, 1080p a 4K.
#[test]
fn podklad_pocasia_z_podkladu_domova() {
    use orchidea_tv::udalosti::Udalost;
    let mierky: &[f32] = if PLNE { &[2.0 / 3.0, 1.0, 2.0] } else { &[1.0] };
    let j = Jazyk::Sk;
    let v = vzhlad(&NOC, PozadieDomova::Farebne, j);
    for &m in mierky {
        for s_pocasim in [true, false] {
            let mut d = Domov::so_stupnicou(ukazka::udaje(j, s_pocasim, m), stupnica(VelkostPisma::Bezne));
            let mut p = kreslenie::podklad(&d, &v, m);
            // Domov na obrazovke hostiteľa (kusy v pamäti), pohyb
            let _ = kreslenie::oblast(&d, &v, &mut p, Obdlznik::novy(0.0, 0.0, 1920.0, 1080.0));
            for k in [Kluc::Vpravo, Kluc::Dole] {
                if let orchidea_tv::Akcia::Prekresli(o) = d.udalost(Udalost::Kluc(k)) {
                    let _ = kreslenie::oblast(&d, &v, &mut p, o);
                }
            }
            let zlozeny = kreslenie::podklad_pocasia_z(&mut p, &d, &v);
            let vzor = kreslenie::podklad_pocasia(&d, &v, m);
            assert!(zlozeny.p == vzor.p, "mierka {m}, počasie {s_pocasim}: podklad z kusov iný");
            // Domov po zavretí okna sa ďalej skladá správne (podklad hostiteľa sa nepokazil)
            let (r, vyrez) = kreslenie::oblast(&d, &v, &mut p, Obdlznik::novy(0.0, 0.0, 1920.0, 1080.0));
            let cely = kreslenie::domov(&d, &v, m);
            assert!(kreslenie::vyrez(&cely, r).1 == vyrez, "mierka {m}: Domov po okne iný");
            // okno celé = podklad z kusov + obsah okna
            let okno = OknoPocasia::nove(ukazka::kraje(), false);
            let a =
                kreslenie::pocasie_na_podklade(kreslenie::podklad_pocasia_z(&mut p, &d, &v), &d, &v, &okno);
            assert!(a.p == kreslenie::prve_spustenie_pocasia(&d, &v, m, &okno).p, "mierka {m}: okno iné");
        }
    }
}

/// H161 (vlastník 9. 12. 14:42): podnázov „IPTV“ pod menom dlaždice Živá TV. Pre **každú kombináciu** veľkosti
/// písma, veľkosti televízora z EDID (Mozaika aj po radoch), rozlíšenia 720p, 1080p, 4K a jazyka sa vypíše, kde sa
/// zmestí (`kreslenie::podnazov_dlazdice`). Na nakreslenom obraze: kde sa zmestí, je nakreslený najmenším povoleným
/// rezom (popis stupnice) v tlmenej farbe, v bezpečnej ploche, pri Mozaike v paneli s okrajom 12 bodov, v šírke
/// bunky pod stredom ikony, v rozsahu prvku (prekreslenie), neprekryje iný text ani prvok, nedotkne sa rámika
/// zamerania (zameraná Živá TV aj prvok pod ňou), na obrazovke je práve jeden rámik a kontrast stačí; kde sa
/// nezmestí, nie je nakreslený vôbec (nezmenšuje sa).
#[test]
fn podnazov_iptv_pod_zivou_tv_h161() {
    use orchidea_tv::Udalost;
    use orchidea_vzhlad::ikony_aplikacii::Aplikacia as A;
    let ziva = PrvokDomova::Aplikacia(A::ZivaTv);
    let rozmery: &[(u8, u8)] =
        if PLNE { &[(70, 39), (95, 54), (111, 62), (143, 80), (188, 106)] } else { &[(95, 54)] };
    let rozlisenia: &[(f32, &str)] =
        if PLNE { &[(2.0 / 3.0, "720p"), (1.0, "1080p"), (2.0, "4K")] } else { &[(1.0, "1080p")] };
    // údaje raz pre jazyk a rozlíšenie (náhľady filmov); zoznam aplikácií ako v KLÍČi s aplikáciou hybridu
    let mut udaje = Vec::new();
    for j in Jazyk::VSETKY {
        for &(m, _) in rozlisenia {
            let mut u = ukazka::udaje(j, true, m);
            u.aplikacie =
                vec![A::Lyra, A::MedialnyServer, A::ZivaTv, A::Doplnok, A::StavKrabicky, A::Nastavenia];
            udaje.push(((j, m), u));
        }
    }
    let udaje = |j: Jazyk, m: f32| udaje.iter().find(|(k, _)| *k == (j, m)).unwrap().1.clone();
    let mut tabulka = vec![format!(
        "{:<10} {:>7} {:>6} {:<9} {}",
        "písmo",
        "TV",
        "mierka",
        "usporiad.",
        rozlisenia.iter().map(|(_, r)| format!("{r:<16}")).collect::<String>()
    )];
    let (mut zmestil, mut nezmestil) = (0, 0);
    for vp in VelkostPisma::VSETKY {
        for &(sw, sh) in rozmery {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
            let usp = Usporiadanie::pre(&st);
            let mut riadok = format!(
                "{:<10} {:>4}×{:<3} {:>6.3} {:<9} ",
                vp.text(),
                sw,
                sh,
                st.mierka,
                if usp == Usporiadanie::Mozaika { "Mozaika" } else { "Riadky" }
            );
            for &(m, rozl) in rozlisenia {
                let mut ano = Vec::new();
                for j in Jazyk::VSETKY {
                    let mut d = Domov::so_stupnicou(udaje(j, m), st);
                    d.zamer(ziva);
                    let i = d.prvky().iter().position(|(p, _)| *p == ziva).unwrap();
                    let miera = orchidea_vzhlad::kreslic::Kreslic::novy(1.0, 1.0, m, 0);
                    if kreslenie::podnazov_dlazdice(&miera, &d, j, i).is_some() {
                        ano.push(j.kod());
                        zmestil += 1;
                    } else {
                        nezmestil += 1;
                    }
                    // nakreslený obraz: 1080p pri každej kombinácii (čeština), 720p a 4K pri 50″ (Mozaika aj po radoch)
                    let kreslit = j == Jazyk::Cs && (m == 1.0 || (sw, sh) == (111, 62));
                    if !kreslit || (!PLNE && m != 1.0) {
                        continue;
                    }
                    let meno = format!("{} {sw}×{sh} {rozl} {}", vp.text(), j.kod());
                    over_podnazov(&meno, &d, j, m, i, &st, usp);
                    // prvok pod Živou TV zameraný – podnázov (ak je) sa nedotkne jeho rámika
                    if d.udalost(Udalost::Kluc(Kluc::Dole)) != orchidea_tv::Akcia::Nic {
                        over_podnazov(&format!("{meno} (zameraný prvok pod)"), &d, j, m, i, &st, usp);
                    }
                }
                let bunka = if ano.len() == Jazyk::VSETKY.len() {
                    "áno".to_string()
                } else if ano.is_empty() {
                    "nie".to_string()
                } else {
                    format!("áno ({})", ano.join(","))
                };
                riadok.push_str(&format!("{bunka:<16}"));
            }
            tabulka.push(riadok);
        }
    }
    println!("H161 podnázov „IPTV“ pod Živou TV – kde sa zmestí:\n{}", tabulka.join("\n"));
    assert!(zmestil > 0, "podnázov sa nezmestil nikde");
    println!("zmestil sa v {zmestil}, nezmestil v {nezmestil} kombináciách (× jazyk)");
}

/// Nakreslí Domov `d` v mierke `m` a overí podnázov Živej TV (prvok `i`): nakreslený práve vtedy, keď sa zmestí
/// (pri zameranej Živej TV), a potom pravidlá z [`podnazov_iptv_pod_zivou_tv_h161`].
fn over_podnazov(meno: &str, d: &Domov, j: Jazyk, m: f32, i: usize, st: &StupnicaTv, usp: Usporiadanie) {
    let v = vzhlad(&NOC, PozadieDomova::Farebne, j);
    let (k, merania) = zmeraj(|| kreslenie::domov(d, &v, m));
    let text = orchidea_tv::texty::text(j, "aplikacia.ziva_tv_podnazov");
    let podnazvy: Vec<&Meranie> = merania.iter().filter(|t| !t.ikona && t.co == text).collect();
    let miera = orchidea_vzhlad::kreslic::Kreslic::novy(1.0, 1.0, m, 0);
    let ma_byt = kreslenie::podnazov_dlazdice(&miera, d, j, i);
    let zamerana = d.zamerany() == d.prvky()[i].0;
    if zamerana {
        assert_eq!(
            podnazvy.len(),
            usize::from(ma_byt.is_some()),
            "{meno}: podnázov nakreslený {}×",
            podnazvy.len()
        );
    }
    // práve jeden rámik zamerania
    let ramiky: Vec<_> =
        oblasti(&k.p, NOC.zameranie).into_iter().filter(|o| o.2 - o.0 >= 40 && o.3 - o.1 >= 40).collect();
    assert_eq!(ramiky.len(), 1, "{meno}: rámikov zamerania {}", ramiky.len());
    let Some(t) = podnazvy.first() else { return };
    assert!(podnazvy.len() == 1, "{meno}: podnázov viac ráz");
    let o = d.prvky()[i].1;
    let r = (t.x, t.y, t.w, t.h);
    assert!(
        (t.velkost - st.popis.velkost).abs() < 1e-3,
        "{meno}: podnázov nie je rezom popisu ({})",
        t.velkost
    );
    assert_eq!(t.farba, NOC.text_druhy, "{meno}: podnázov nie je v tlmenej farbe");
    // H208: v Mozaike plocha akcie (podnázov v paneli Aplikácie), po radoch plocha grafiky
    let (ox, oy) = if usp == Usporiadanie::Mozaika {
        (st.akcia_x(), st.akcia_y())
    } else {
        (st.okraj_x(), st.okraj_y())
    };
    assert!(
        t.x >= ox - 0.5
            && t.x + t.w <= 1920.0 - ox + 0.5
            && t.y >= oy - 0.5
            && t.y + t.h <= 1080.0 - oy + 0.5,
        "{meno}: podnázov mimo bezpečnej plochy {r:?}"
    );
    let bunka =
        d.rozlozenie_riadkov().map_or(orchidea_tv::domov::sirka_bunky_popisu(d.stupnica()), |rr| rr.bunka);
    assert!(t.w <= bunka - 8.0 + 0.5, "{meno}: podnázov širší ako bunka");
    assert!(((t.x + t.w / 2.0) - (o.x + o.w / 2.0)).abs() < 1.0, "{meno}: podnázov nie je pod stredom ikony");
    assert!(t.y > o.y + o.h, "{meno}: podnázov nie je pod ikonou");
    if usp == Usporiadanie::Mozaika {
        let p = d.panely()[0];
        assert!(
            t.x >= p.x + 12.0
                && t.x + t.w <= p.x + p.w - 12.0
                && t.y >= p.y + 12.0
                && t.y + t.h <= p.y + p.h - 12.0,
            "{meno}: podnázov {r:?} presahuje okraj panela {p:?}"
        );
    }
    let rozsah = d.rozsah(i);
    assert!(
        t.x >= rozsah.x
            && t.x + t.w <= rozsah.x + rozsah.w
            && t.y >= rozsah.y
            && t.y + t.h <= rozsah.y + rozsah.h,
        "{meno}: podnázov mimo rozsahu prvku {rozsah:?}"
    );
    for u in merania.iter().filter(|u| !u.ikona && !std::ptr::eq(*u, *t) && !u.co.trim().is_empty()) {
        assert!(
            !prekryva(r, &Obdlznik::novy(u.x, u.y, u.w, u.h)),
            "{meno}: podnázov sa prekrýva s „{}“",
            u.co
        );
    }
    for (n, (p, q)) in d.prvky().iter().enumerate() {
        assert!(n == i || !prekryva(r, q), "{meno}: podnázov zasahuje do {p:?}");
    }
    // žiadny bod rámika zamerania v okolí podnázvu (2 body)
    let (x0, y0) = (((t.x - 2.0) * m).floor() as usize, ((t.y - 2.0) * m).floor() as usize);
    let (x1, y1) = (((t.x + t.w + 2.0) * m).ceil() as usize, ((t.y + t.h + 2.0) * m).ceil() as usize);
    let dotyk = (y0..y1.min(k.p.vyska))
        .any(|y| (x0..x1.min(k.p.sirka)).any(|x| k.p.body[y * k.p.sirka + x] == NOC.zameranie));
    assert!(!dotyk, "{meno}: podnázov sa dotýka rámika zamerania");
    let mut chyby = Vec::new();
    over_kontrast(meno, &NOC, &[(*t).clone()], &mut chyby);
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

/// **H170** (vlastník 9. 12. 20:04): vlastná ikona S3/S2 z karty vyplní **celú dlaždicu** – priehľadná ikona sa
/// oreže na svoj obsah (kruh 80 % strany sa dotkne okrajov dlaždice), priehľadné body ostanú priehľadné (bez nášho
/// prechodu – v rohu dlaždice je pozadie Domova); nepriehľadná ikona iného pomeru strán sa oreže zo stredu
/// (nedeformuje sa). Body štvorca 0xTTRRGGBB – TT = priehľadnosť.
#[test]
fn h170_vlastna_ikona_cez_celu_dlazdicu() {
    use orchidea_vzhlad::ikony_aplikacii::Aplikacia as A;
    let mut u = ukazka::udaje(Jazyk::Sk, false, 1.0);
    u.aplikacie = vec![A::Lyra, A::ZivaTv, A::MedialnyServer, A::Doplnok, A::Nastavenia];
    let mut d = Domov::so_stupnicou(u, stupnica(VelkostPisma::Bezne));
    d.nastav_dlazdicu(A::MedialnyServer, Some("S3"), Some(&skusobna_ikona(300, true)));
    let i = d.ikona_aplikacie(A::MedialnyServer).expect("ikona");
    let (w, h) = (i.w, i.h);
    let b = |x: usize, y: usize| i.body[y * w + x];
    let kryte = |x: usize, y: usize| b(x, y) >> 24 < 32;
    // kruh sa dotýka všetkých štyroch okrajov, rohy priehľadné (bez podkladu)
    assert!(
        kryte(1, h / 2) && kryte(w - 2, h / 2) && kryte(w / 2, 1) && kryte(w / 2, h - 2),
        "kruh cez dlaždicu"
    );
    assert_eq!(b(0, 0) >> 24, 255, "roh priehľadný – bez nášho prechodu");
    let stred = b(w / 2, h / 2);
    assert!(stred >> 24 == 0 && ((stred >> 16) & 0xFF).abs_diff(0xF0) <= 2, "farba ikony {stred:08x}");
    // nepriehľadná 2 : 1 (čierne okraje vľavo a vpravo, biely stred) – orez zo stredu, nie natiahnutie
    let siroka = {
        use orchidea_formaty::obraz::{Model, Obraz, Vzorky};
        let (sw, sh) = (400usize, 200usize);
        let mut v = Vec::with_capacity(sw * sh * 3);
        for _ in 0..sh {
            for x in 0..sw {
                v.extend_from_slice(if (100..300).contains(&x) { &[0xFF, 0xFF, 0xFF] } else { &[0, 0, 0] });
            }
        }
        orchidea_formaty::png::zapis(
            &Obraz::novy(sw, sh, Model::Rgb, false, Vzorky::U8(v)).unwrap(),
            &Default::default(),
        )
        .unwrap()
    };
    d.nastav_dlazdicu(A::Doplnok, None, Some(&siroka));
    let i = d.ikona_aplikacie(A::Doplnok).expect("ikona");
    let (w, h) = (i.w, i.h);
    // stred 200 × 200 je celý biely (čierne okraje 100 bodov vľavo a vpravo sú orezané), nepriehľadný
    for (x, y) in [(2, 2), (w - 3, h - 3), (w / 2, h / 2), (2, h - 3)] {
        let bod = i.body[y * w + x];
        assert!(bod >> 24 == 0 && (0..3).all(|c| (bod >> (8 * c)) & 0xFF >= 0xF0), "({x}, {y}) {bod:08x}");
    }
}

/// **H170 (D1 kontroly H179):** priehľadná vlastná ikona cez celú dlaždicu – logo (tmavé, biele, farebné) má vo
/// všetkých témach kontrast aspoň 3 : 1 voči tomu, čo je pod ním v dlaždici (pozadie
/// Domova alebo podložka, keď ho pozadie nedáva – WCAG 2.2, 1.4.11).
#[test]
fn h170_logo_priehladnej_ikony_ma_kontrast() {
    use orchidea_formaty::obraz::{Model, Obraz, Vzorky};
    use orchidea_vzhlad::ikony_aplikacii::{Aplikacia as A, KONTRAST_LOGA};
    use orchidea_vzhlad::kontrast::pomer;
    let logo = |f: u32| {
        let strana = 120usize;
        let mut v = Vec::with_capacity(strana * strana * 4);
        for y in 0..strana {
            for x in 0..strana {
                let (dx, dy) = (x as f32 - 60.0, y as f32 - 60.0);
                let a = if (dx * dx + dy * dy).sqrt() < 48.0 { 255 } else { 0 };
                v.extend_from_slice(&[(f >> 16) as u8, (f >> 8) as u8, f as u8, a]);
            }
        }
        let o = Obraz::novy(strana, strana, Model::Rgb, true, Vzorky::U8(v)).unwrap();
        orchidea_formaty::png::zapis(&o, &Default::default()).unwrap()
    };
    let mut u = ukazka::udaje(Jazyk::Sk, false, 1.0);
    u.aplikacie = vec![A::Lyra, A::MedialnyServer, A::ZivaTv, A::Nastavenia];
    let mut chyby = Vec::new();
    for farba in [0x181C30u32, 0xFFFFFF, 0xF0B020, 0x2060E0] {
        let mut d = Domov::so_stupnicou(u.clone(), stupnica(VelkostPisma::Bezne));
        d.nastav_dlazdicu(A::MedialnyServer, Some("S3"), Some(&logo(farba)));
        let o = d
            .prvky()
            .iter()
            .find(|(p, _)| *p == PrvokDomova::Aplikacia(A::MedialnyServer))
            .map(|(_, o)| *o)
            .expect("dlaždica");
        assert_ne!(d.zamerany(), PrvokDomova::Aplikacia(A::MedialnyServer));
        // (Atmosféra bez obrázka = Farebné)
        for t in TEMY {
            let p = kreslenie::domov(&d, &vzhlad(t, PozadieDomova::Farebne, Jazyk::Sk), 1.0).p;
            let bod = |x: f32, y: f32| p.body[y as usize * p.sirka + x as usize];
            // stred = logo, roh vnútri zaoblenej dlaždice (mimo kruhu loga) = pod logom
            let (stred, roh) = (bod(o.x + o.w / 2.0, o.y + o.h / 2.0), bod(o.x + 0.1 * o.w, o.y + 0.1 * o.h));
            let k = pomer(stred, roh);
            if k + 1e-6 < KONTRAST_LOGA {
                chyby.push(format!("{} logo {farba:06x}: {k:.2} : 1 ({stred:06x} na {roh:06x})", t.meno));
            }
        }
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

/// **H236** (skúška 12. 12. na 02 X96 Max Plus: „ikona S3 je vo všetkých rohoch s takými bielymi pásikmi, asi preto,
/// že ikona pod tým je zaoblená – opraviť, aby nepresvitala biela farba zdola“): ikona **so zaoblenými rohmi**
/// (512 × 512 ako ikona S3; tu vygenerovaná – tmavomodrý podklad, svetlý kruh, priehľadné rohy s bielou pod nulovým
/// krytím, zaoblenie 40 % – väčšie ako zaoblenie našej dlaždice 24 %) je dlaždica: rohy štvorca sú nepriehľadné vo
/// farbe podkladu ikony a na Domove v každej téme je roh dlaždice (vnútri nášho zaoblenia, mimo zaoblenia ikony)
/// farbou ikony – nie podložkou pod logo (svetlou) ani pozadím. Logo kruh ostáva priehľadné (H170). Obrázok návrhu
/// na posúdenie očami: `H236_SNIMKY=/tmp/snimky cargo test -p orchidea-tv --test domov h236`.
#[test]
fn h236_ikona_so_zaoblenymi_rohmi_bez_bielej() {
    use orchidea_formaty::obraz::{Model, Obraz, Vzorky};
    use orchidea_vzhlad::ikony_aplikacii::Aplikacia as A;
    const PODKLAD: [u8; 3] = [0x14, 0x28, 0x50];
    let strana = 512usize;
    let ikona = |polomer: f32| {
        let (s, r) = (strana as f32, polomer * strana as f32);
        let mut v = Vec::with_capacity(strana * strana * 4);
        for y in 0..strana {
            for x in 0..strana {
                let (bx, by) = (x as f32 + 0.5, y as f32 + 0.5);
                // vzdialenosť za zaoblením rohu (vyhladený okraj 1 bod)
                let (dx, dy) = ((r - bx).max(bx - (s - r)).max(0.0), (r - by).max(by - (s - r)).max(0.0));
                let von = (dx * dx + dy * dy).sqrt() - r;
                let a = ((0.5 - von).clamp(0.0, 1.0) * 255.0).round() as u8;
                let logo = ((bx - s / 2.0).powi(2) + (by - s / 2.0).powi(2)).sqrt() < s * 0.25;
                match (a, logo) {
                    (0, _) => v.extend_from_slice(&[255, 255, 255, 0]),
                    (_, true) => v.extend_from_slice(&[0xF0, 0xF0, 0xF0, a]),
                    _ => v.extend_from_slice(&[PODKLAD[0], PODKLAD[1], PODKLAD[2], a]),
                }
            }
        }
        let o = Obraz::novy(strana, strana, Model::Rgb, true, Vzorky::U8(v)).unwrap();
        orchidea_formaty::png::zapis(&o, &Default::default()).unwrap()
    };
    let blizko =
        |b: u32| (0..3).all(|k| ((b >> (16 - 8 * k)) & 0xFF).abs_diff(PODKLAD[k as usize] as u32) <= 24);
    let mut u = ukazka::udaje(Jazyk::Sk, false, 1.0);
    u.aplikacie = vec![A::Lyra, A::MedialnyServer, A::ZivaTv, A::Nastavenia];
    let mut d = Domov::so_stupnicou(u, stupnica(VelkostPisma::Bezne));
    d.nastav_dlazdicu(A::MedialnyServer, Some("S3"), Some(&ikona(0.40)));
    let i = d.ikona_aplikacie(A::MedialnyServer).expect("ikona");
    let (w, h) = (i.w, i.h);
    for (x, y) in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1), (w / 10, 2), (2, h / 10)] {
        let b = i.body[y * w + x];
        assert!(b >> 24 == 0 && blizko(b), "roh ({x}, {y}) {b:08x} – nepriehľadný vo farbe podkladu ikony");
    }
    let o = d
        .prvky()
        .iter()
        .find(|(p, _)| *p == PrvokDomova::Aplikacia(A::MedialnyServer))
        .map(|(_, o)| *o)
        .expect("dlaždica");
    assert_ne!(d.zamerany(), PrvokDomova::Aplikacia(A::MedialnyServer));
    let mut chyby = Vec::new();
    for t in TEMY {
        let p = kreslenie::domov(&d, &vzhlad(t, PozadieDomova::Farebne, Jazyk::Sk), 1.0).p;
        let bod = |x: f32, y: f32| p.body[y as usize * p.sirka + x as usize];
        // uhlopriečka 10,5 % strany: za zaoblením našej dlaždice (7 %), pred zaoblením ikony (11,7 %) – každý roh
        let q = 0.105 * o.w;
        for (x, y) in [
            (o.x + q, o.y + q),
            (o.x + o.w - q, o.y + q),
            (o.x + q, o.y + o.w - q),
            (o.x + o.w - q, o.y + o.w - q),
        ] {
            let b = bod(x, y) & 0xFF_FFFF;
            if !blizko(b) {
                chyby.push(format!("{}: roh ({x:.0}, {y:.0}) {b:06x} – nie farba ikony", t.meno));
            }
        }
        if let Some(dir) = std::env::var_os("H236_SNIMKY") {
            let dir = std::path::PathBuf::from(dir);
            std::fs::create_dir_all(&dir).expect("priečinok");
            std::fs::write(dir.join(format!("h236-dlazdica-{}.png", t.meno.replace(' ', "-"))), p.png())
                .expect("zápis");
        }
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
    // logo (kruh) ostáva logom – rohy priehľadné (H170)
    d.nastav_dlazdicu(A::MedialnyServer, Some("S3"), Some(&skusobna_ikona(300, true)));
    let i = d.ikona_aplikacie(A::MedialnyServer).expect("ikona");
    assert_eq!(i.body[0] >> 24, 255, "kruh – roh priehľadný");
}

/// **H208 (D1 kontroly H211):** Domov pri každom orezaní televízora – zvisle 0 … 108 a vodorovne 0 … 192 bodov
/// (krok 4) a každej veľkosti písma (43″): žiadny text mimo plochy akcie stupnice; v Mozaike je každý prvok vo svojom
/// paneli a panely vo viditeľnom obraze. Nad zvislým orezaním `OREZANIE_MOZAIKY` (32) je Domov po radoch – Mozaika
/// má pevné výšky panelov (od 48 bodov by karty Pokračovať vypadli z panela). Kreslí sa v mierke 1/4 (texty sa
/// merajú v bodoch).
#[test]
fn h208_kazde_orezanie_a_pismo() {
    use orchidea_tv::domov::OREZANIE_MOZAIKY;
    use orchidea_vzhlad::miery::OkrajeTv;
    let v = vzhlad(&NOC, PozadieDomova::Farebne, Jazyk::Sk);
    let vnutri = |o: &Obdlznik, p: &Obdlznik| {
        o.x >= p.x - 0.5 && o.y >= p.y - 0.5 && o.x + o.w <= p.x + p.w + 0.5 && o.y + o.h <= p.y + p.h + 0.5
    };
    let mut chyby = Vec::new();
    let mut kresieb = 0;
    for vp in VelkostPisma::VSETKY {
        for y in (0..=OkrajeTv::NAJVIAC.y).step_by(4) {
            for x in (0..=OkrajeTv::NAJVIAC.x).step_by(4) {
                let okraje = OkrajeTv { x, y };
                let st = stupnica(vp).s_okrajmi(okraje);
                let d = Domov::so_stupnicou(ukazka::udaje(Jazyk::Sk, true, 1.0), st);
                let meno = format!("{} okraje {x}×{y}", vp.text());
                let mozaika = d.usporiadanie() == Usporiadanie::Mozaika;
                if mozaika != (st.mierka <= orchidea_tv::domov::MIERKA_RIADKOV && y <= OREZANIE_MOZAIKY) {
                    chyby.push(format!("{meno}: usporiadanie {:?}", d.usporiadanie()));
                }
                if mozaika {
                    let viditelny =
                        Obdlznik::novy(x as f32, y as f32, 1920.0 - 2.0 * x as f32, 1080.0 - 2.0 * y as f32);
                    let p = d.panely();
                    for q in &p {
                        if !vnutri(q, &viditelny) {
                            chyby.push(format!("{meno}: panel {q:?} mimo obrazu"));
                        }
                    }
                    for (prvok, o) in d.prvky() {
                        if !p.iter().any(|q| vnutri(o, q)) {
                            chyby.push(format!("{meno}: {prvok:?} {o:?} mimo panelov"));
                        }
                    }
                }
                // texty: celá mriežka pri bežnom písme, inak každý druhý krok (rovnaké rozloženie, menej času)
                if vp != VelkostPisma::Bezne && (x % 8 != 0 || y % 8 != 0) {
                    continue;
                }
                kresieb += 1;
                let (_, merania) = zmeraj(|| kreslenie::domov(&d, &v, 0.25));
                let (ax, ay) = (st.akcia_x(), st.akcia_y());
                for m in merania.iter().filter(|m| !m.ikona && !m.co.trim().is_empty()) {
                    if m.x < ax - 0.5
                        || m.x + m.w > 1920.0 - ax + 0.5
                        || m.y < ay - 0.5
                        || m.y + m.h > 1080.0 - ay + 0.5
                    {
                        chyby.push(format!(
                            "{meno}: „{}“ mimo plochy akcie ({}, {}, {} × {})",
                            m.co, m.x, m.y, m.w, m.h
                        ));
                    }
                }
            }
        }
    }
    eprintln!("H208 Domov: {kresieb} kreslení, {} chýb", chyby.len());
    chyby.truncate(40);
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

/// **H247 (kontrola H238):** Počasie ukazuje najbližšie hodiny od terajšej – nová hodina prekreslí aj panel Počasie
/// (raz za hodinu), ďalšia minúta tej istej hodiny len Dnes.
#[test]
fn h247_pocasie_s_novou_hodinou() {
    use orchidea_tv::Udalost;
    use orchidea_tv::udalosti::Cas;
    let mut d = Domov::novy(ukazka::udaje(Jazyk::Sk, true, 1.0));
    let (dt, dnes) = (d.udaje().datum, d.panely()[1]);
    let a = d.udalost(Udalost::Minuta(Cas { hodina: 20, minuta: 46 }, dt));
    assert_eq!(a, orchidea_tv::Akcia::Prekresli(dnes), "tá istá hodina");
    let orchidea_tv::Akcia::Prekresli(o) = d.udalost(Udalost::Minuta(Cas { hodina: 21, minuta: 0 }, dt))
    else {
        panic!("nová hodina")
    };
    assert!(o.h > dnes.h + 100.0 && o.y <= dnes.y, "{o:?}");
}

/// **H440:** prekreslenie po krokoch nových ciest Domova je bod po bode to isté ako celé kreslenie (ako H410) – ▼ z
/// Aplikácií na prvý plagát, ▶ a Info na plagáte (nekreslia – akcia pre hostiteľa), posun po plagátoch, ▲ späť,
/// číslica (akcia pre hostiteľa) – pri Mozaike aj po radoch. Zmenené body ležia v prekreslenej oblasti a výrez je
/// ten istý kus celej obrazovky.
#[test]
fn h440_prekreslenie_novych_ciest_bod_po_bode() {
    use orchidea_tv::Akcia;
    let velkosti =
        if PLNE { vec![VelkostPisma::Bezne, VelkostPisma::Najvacsie] } else { vec![VelkostPisma::Bezne] };
    for vp in velkosti {
        let mut d = Domov::so_stupnicou(ukazka::udaje(Jazyk::Sk, true, 1.0), stupnica(vp));
        let v = vzhlad(&NOC, PozadieDomova::Farebne, Jazyk::Sk);
        let mut p = kreslenie::podklad(&d, &v, 1.0);
        let mut pred = kreslenie::domov(&d, &v, 1.0).p;
        let mut na_plagate = false;
        for (n, k) in [
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Prehraj,
            Kluc::Info,
            Kluc::Vpravo,
            Kluc::Vpravo,
            Kluc::Hore,
            Kluc::Cislica(1),
        ]
        .into_iter()
        .enumerate()
        {
            let a = d.udalost(Udalost::Kluc(k));
            na_plagate |= d.zamerany().je_plagat();
            let po = kreslenie::domov(&d, &v, 1.0).p;
            let meno = format!("{} krok {n} {k:?} → {:?} ({a:?})", vp.text(), d.zamerany());
            match a {
                Akcia::Prekresli(o) => {
                    let (r, vyrez) = kreslenie::oblast(&d, &v, &mut p, o);
                    for (i, (a, b)) in pred.body.iter().zip(&po.body).enumerate() {
                        if a != b {
                            let (x, y) = ((i % po.sirka) as f32, (i / po.sirka) as f32);
                            assert!(
                                x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h,
                                "{meno}: zmenený bod ({x}, {y}) mimo oblasti {r:?}"
                            );
                        }
                    }
                    let (x0, y0) = (r.x as usize, r.y as usize);
                    for yy in 0..vyrez.vyska {
                        let riadok =
                            &po.body[(y0 + yy) * po.sirka + x0..(y0 + yy) * po.sirka + x0 + vyrez.sirka];
                        assert!(
                            riadok == &vyrez.body[yy * vyrez.sirka..(yy + 1) * vyrez.sirka],
                            "{meno}: výrez sa líši v riadku {}",
                            y0 + yy
                        );
                    }
                }
                // akcia pre hostiteľa (pokračovať, detail, stanica) a nič – obraz Domova sa nemení
                _ => assert!(pred == po, "{meno}: bez prekreslenia, ale obraz sa zmenil"),
            }
            pred = po;
        }
        assert!(na_plagate, "{}: ▼ sa na plagát nedostal", vp.text());
    }
}
