//! **H394** (vlastník 23. 12. 20:04 a 21:40) – Domov: rady Kinovne (server médií S3) „Pokračovať v sledovaní“
//! a „Novo pridané“ ako malé plagáty veľkosti mriežky Kinovne. Skúšky na modeli a nakreslenom obraze (vymyslené
//! tituly, žiadne skutočné názvy ani adresy):
//!
//! - rady s údajmi a bez nich (prázdne sa nezobrazia, v Mozaike panel s nadpisom a výzvou);
//! - plagát má presne rozmer karty Kinovne (domov S3 pri tom istom televízore a písme);
//! - OK na plagáte vráti akciu otvorenia detailu;
//! - zameranie po štarte (a po klávese Domov) sa nemení – nikdy plagát;
//! - rozloženie pri každej veľkosti písma, televízoroch 52–164 cm a v troch jazykoch (texty radov v bezpečnej ploche,
//!   v paneli, bez prekrytia s iným textom, práve jeden rámik zamerania; prvky Mozaiky v paneloch);
//! - posun radu šípkami (zameraný plagát vždy celý, prekreslí sa len rad, skladanie z kusov bod po bode);
//! - plagáty od hostiteľa a nové tituly (chladný systém – len zmena);
//! - tituly z domova Kinovne (ten istý zdroj a poradie ako jej rady; seriál ako jedna dlaždica, novo pridané filmy
//!   aj celé seriály).
//!
//! Mimo x86-64 (ARM, Raspberry Pi) menej kombinácií – chladný systém aj pri skúškach.

#![allow(dead_code)]

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
mod obrazky;
#[path = "../examples/navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_tv::domov::{NADPIS_NOVINIEK, NADPIS_POKRACOVANIA, Usporiadanie, panely};
use orchidea_tv::kreslenie::{self, Vzhlad};
use orchidea_tv::navigacia::Obdlznik;
use orchidea_tv::texty::{self, Jazyk};
use orchidea_tv::{Akcia, Domov, Kluc, PrvokDomova, Udalost};
use orchidea_vzhlad::kreslic::{Kreslic, Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;

const PLNE: bool = cfg!(target_arch = "x86_64");

/// Televízory 52–164 cm (uhlopriečka; EDID šírka × výška v cm) a 50″ bez výšky v EDID.
fn televizory() -> &'static [(u8, u8)] {
    if PLNE { &[(45, 26), (71, 40), (93, 52), (111, 62), (143, 80), (79, 0)] } else { &[(45, 26), (143, 80)] }
}

fn stupnice() -> Vec<(String, StupnicaTv)> {
    let mut v = Vec::new();
    for &(w, h) in televizory() {
        for vp in VelkostPisma::VSETKY {
            v.push((
                format!("{w}×{h} cm {}", vp.text()),
                StupnicaTv::pre(&MeraniaObrazovky::z_edid(w, h, vp)),
            ));
        }
    }
    v
}

fn jazyky() -> Vec<Jazyk> {
    if PLNE { Jazyk::VSETKY.to_vec() } else { vec![Jazyk::Sk] }
}

fn vzhlad(j: Jazyk) -> Vzhlad<'static> {
    Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j }
}

/// Domov s titulmi Kinovne a plagátmi (vymyslené obrázky).
fn domov(st: StupnicaTv) -> Domov {
    let mut d = Domov::so_stupnicou(ukazka::udaje(Jazyk::Sk, true, 1.0), st);
    ukazka::plagaty(&mut d, 1.0);
    d
}

fn zmeraj(kresli: impl FnOnce() -> Kreslic) -> (Kreslic, Vec<Meranie>) {
    merat_kontrast(true);
    let mut k = kresli();
    merat_kontrast(false);
    let m = k.merania.take().expect("meranie zapnuté");
    (k, m)
}

fn prekryva(a: (f32, f32, f32, f32), b: &Obdlznik) -> bool {
    a.0 < b.x + b.w && a.0 + a.2 > b.x && a.1 < b.y + b.h && a.1 + a.3 > b.y
}

fn plagaty_na_domove(d: &Domov) -> Vec<(PrvokDomova, Obdlznik)> {
    d.prvky().iter().filter(|(p, _)| p.je_plagat()).copied().collect()
}

/// Súvislé oblasti bodov presne farby `f` (4-susednosť): (x0, y0, x1, y1).
fn oblasti(p: &orchidea_pismo::Platno, f: u32) -> Vec<(usize, usize, usize, usize)> {
    let (w, h) = (p.sirka, p.vyska);
    let mut videny = vec![false; w * h];
    let mut v = Vec::new();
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
                if j < w * h && (j / w == y || j % w == x) && !videny[j] && p.body[j] == f {
                    videny[j] = true;
                    zasobnik.push(j);
                }
            }
        }
        v.push((x0, y0, x1, y1));
    }
    v
}

// ------------------------------------------------------------------------------------------------- domov Kinovne

/// Vymyslený domov Kinovne (JSON servera, `bloky` = bloky servera): filmy s priebehom, dva rozpozerané diely toho
/// istého seriálu (jeden bez vlastného plagátu), seriál s plagátom.
fn domov_kinovne_json(bloky: &str) -> String {
    let mut polozky = Vec::new();
    for (i, priebeh) in [(1, 0.2), (2, 0.7), (3, 0.0), (4, 0.5), (5, 0.99)] {
        polozky.push(format!(
            r#""f{i}":{{"id":"f{i}","kind":"movie","title":"Film {i}","year":{},"images":{{"poster":"/i/p{i}?s=a"}},
            "user_data":{{"progress":{priebeh}}}}}"#,
            2000 + i
        ));
    }
    polozky.push(
        r#""e1":{"id":"e1","kind":"episode","title":"Prvý diel","series_id":"s1","series_title":"Seriál A",
        "season_number":2,"episode_number":5,"images":{},"user_data":{"progress":0.6}}"#
            .to_string(),
    );
    polozky.push(
        r#""e2":{"id":"e2","kind":"episode","title":"Druhý diel","series_id":"s1","series_title":"Seriál A",
        "season_number":2,"episode_number":6,"images":{"poster":"/i/pe2"},"user_data":{"progress":0.3}}"#
            .to_string(),
    );
    polozky.push(
        r#""s1":{"id":"s1","kind":"series","title":"Seriál A","year":2019,"images":{"poster":"/i/ps1?s=a"}}"#
            .into(),
    );
    format!(r#"{{"version":"1","blocks":[{bloky}],"items":{{{}}}}}"#, polozky.join(","))
}

fn novy(i: usize, kind: &str) -> lyra_s3::SuhrnPolozky {
    let j = format!(
        r#"{{"id":"n{kind}{i}","kind":"{kind}","title":"Nový {i}","year":2026,"images":{{"poster":"/i/n{i}"}}}}"#
    );
    lyra_s3::typy::rozober_detail(j.as_bytes()).expect("súhrn").suhrn
}

/// Domov Kinovne s radmi KLÍČa (ako po obnove zo servera, keď sa bloky servera nespárovali) – bez novo pridaných
/// spolu (domov z karty spred H394).
fn domov_kinovne() -> lyra_s3::Domov {
    let json = domov_kinovne_json(r#"{"id":"x","type":"row","title":"Rad","item_ids":["nie-je"]}"#);
    let mut d = lyra_s3::typy::rozober_domov(json.as_bytes()).expect("domov");
    assert!(!d.ma_karty());
    d.pridaj_rady_klica(
        (1..=8).map(|i| novy(i, "movie")).collect(),
        (1..=3).map(|i| novy(i, "series")).collect(),
    );
    d
}

fn ids(v: &[orchidea_tv::udalosti::TitulDomova]) -> Vec<String> {
    v.iter().map(|t| t.id.clone()).collect()
}

/// Tituly Domova TV z domova Kinovne (vlastník 23. 12. 20:04 a 21:40): Pokračovať – ten istý zdroj a poradie ako rad
/// Kinovne, **seriál jedna dlaždica** (prvý rozpozeraný diel: názov seriálu, „S02E05“, plagát seriálu, OK na diel);
/// Novo pridané – **filmy aj celé seriály** v poradí servera (dátum pridania, seriál podľa najnovšieho dielu), bez
/// opakovania a bez dielov; bez neho rady filmov a seriálov striedavo; bloky servera `core.*`, keď radov KLÍČa niet.
#[test]
fn tituly_z_domova_kinovne() {
    use orchidea_tv::s3::{RAD_POKRACOVAT, tituly_domova_tv, ziadost_plagatu_domova_tv};
    let mut d = domov_kinovne();
    let rad = |d: &lyra_s3::Domov, id: &str| d.bloky.iter().find(|b| b.id == id).unwrap().polozky.clone();
    assert_eq!(rad(&d, RAD_POKRACOVAT), ["f2", "e1", "f4", "e2", "f1"], "rad Kinovne – oba diely");
    let (p, n) = tituly_domova_tv(&d);
    assert_eq!(ids(&p), ["f2", "e1", "f4", "f1"], "poradie radu Kinovne, seriál raz (prvý jeho diel)");
    let serial = &p[1];
    assert_eq!((serial.nazov.as_str(), serial.podnazov.as_deref()), ("Seriál A", Some("S02E05")));
    assert!((serial.priebeh.unwrap() - 0.6).abs() < 1e-6, "priebeh rozpozeraného dielu");
    assert_eq!(p[0].podnazov.as_deref(), Some("2002"));
    // plagát dlaždice seriálu – plagát seriálu (aj keď diel vlastný má), záloha vlastný; film vlastný
    let z = ziadost_plagatu_domova_tv(&d, "e1", 129.4).expect("plagát seriálu");
    assert_eq!((z.odkaz.as_str(), z.sirka), ("/i/ps1?s=a", 130));
    let z = ziadost_plagatu_domova_tv(&d, "e2", 129.0).unwrap();
    assert_eq!((z.odkaz.as_str(), z.zalohy.as_slice()), ("/i/ps1?s=a", &["/i/pe2".to_string()][..]));
    assert_eq!(ziadost_plagatu_domova_tv(&d, "f2", 129.0).unwrap().odkaz, "/i/p2?s=a");
    assert!(ziadost_plagatu_domova_tv(&d, "nie-je", 129.0).is_none());
    // bez novo pridaných spolu – filmy a seriály striedavo (len do obnovy domova)
    assert_eq!(ids(&n)[..4], ["nmovie1", "nseries1", "nmovie2", "nseries2"]);
    assert_eq!(n.len(), 11);
    // novo pridané spolu (poradie servera): filmy aj celé seriály, diel nie, bez opakovania
    let mut v = vec![novy(3, "series"), novy(1, "movie"), novy(9, "movie")];
    v.push(
        lyra_s3::typy::rozober_detail(br#"{"id":"e1","kind":"episode","title":"Prvy diel"}"#).unwrap().suhrn,
    );
    v.push(novy(3, "series"));
    d.nastav_novo_pridane(v);
    let n = tituly_domova_tv(&d).1;
    assert_eq!(ids(&n), ["nseries3", "nmovie1", "nmovie9"]);
    assert_eq!(
        (n[0].nazov.as_str(), n[0].podnazov.as_deref()),
        ("Nový 3", Some("2026")),
        "seriál ako celý seriál"
    );
    // bloky servera spárované (radov KLÍČa niet): core.continue a core.latest_*
    let bloky = r#"{"id":"core.continue","type":"row","title":"P","items":[{"item_id":"e2","progress":0.3},
        {"item_id":"f4"},{"item_id":"e1"},{"item_id":"f1"}]},
        {"id":"core.latest_movies","type":"row","title":"N","items":[{"item_id":"f3"},{"item_id":"f1"}]},
        {"id":"core.latest_series","type":"row","title":"S","items":[{"item_id":"s1"}]}"#;
    let s = lyra_s3::typy::rozober_domov(domov_kinovne_json(bloky).as_bytes()).unwrap();
    let (p, n) = tituly_domova_tv(&s);
    assert_eq!(ids(&p), ["e2", "f4", "f1"], "poradie servera, seriál raz");
    assert_eq!(ids(&n), ["f3", "s1", "f1"]);
    // bez radov: rad servera s rozpozeranými – jeho poradie; inak pravidlo radu KLÍČa
    let s = lyra_s3::typy::rozober_domov(
        domov_kinovne_json(r#"{"id":"r","type":"row","title":"R","item_ids":["f4","f1"]}"#).as_bytes(),
    )
    .unwrap();
    assert_eq!(ids(&tituly_domova_tv(&s).0), ["f4", "f1"]);
    let s = lyra_s3::typy::rozober_domov(
        domov_kinovne_json(r#"{"id":"r","type":"row","title":"R","item_ids":["f3","f1"]}"#).as_bytes(),
    )
    .unwrap();
    assert_eq!(ids(&tituly_domova_tv(&s).0), ["f2", "e1", "f4", "f1"]);
    // prázdny domov (nespárované) – nič
    let (p, n) = tituly_domova_tv(&lyra_s3::Domov::default());
    assert!(p.is_empty() && n.is_empty());
}

/// Plagát na Domove má presne rozmer karty Kinovne – domov S3 pri tom istom televízore a písme (ľavé menu bez názvov),
/// pri každej veľkosti písma a televízore 52–164 cm, v Mozaike aj po radoch.
#[test]
fn plagat_velkosti_kinovne() {
    use orchidea_tv::s3::{DomovS3, PolozkaNavigacie, menu_s3};
    for (meno, st) in stupnice() {
        let mut s3 = DomovS3::novy(domov_kinovne(), st);
        s3.nastav_lavy_okraj(menu_s3(st, PolozkaNavigacie::Domov, false).sirka());
        // karta filmu (na výšku) – prvý rad domova S3 sú rozpozerané filmy a diel (na výšku)
        let karta = s3.karty_na_obrazovke().first().expect("karta").1;
        let d = domov(st);
        let plagaty = plagaty_na_domove(&d);
        assert!(!plagaty.is_empty(), "{meno}: žiadny plagát");
        for (p, o) in plagaty {
            assert!(
                (o.w - karta.w).abs() < 0.01 && (o.h - karta.h).abs() < 0.01,
                "{meno}: {p:?} {}×{} ≠ Kinovna {}×{}",
                o.w,
                o.h,
                karta.w,
                karta.h
            );
        }
        assert_eq!(d.sirka_plagatu(), karta.w, "{meno}: šírka pre žiadosti o plagát");
    }
}

/// Rady s údajmi a bez nich: bez titulov žiadny plagát a v Mozaike panel s nadpisom a výzvou (po radoch nič); len
/// novo pridané – jedna skupina; oba – dve skupiny s nadpismi (v Mozaike v hlavičke panela).
#[test]
fn rady_s_udajmi_a_bez() {
    let nadpis = |j: Jazyk, k: &str| texty::text(j, k).to_string();
    for (meno, st) in stupnice() {
        let j = Jazyk::Sk;
        let texty_obrazu = |d: &Domov| -> Vec<String> {
            let (_, m) = zmeraj(|| kreslenie::domov(d, &vzhlad(j), 1.0));
            m.into_iter().filter(|m| !m.ikona).map(|m| m.co).collect()
        };
        // bez titulov
        let mut u = ukazka::udaje(j, true, 1.0);
        u.pokracovanie.clear();
        u.novinky.clear();
        let d = Domov::so_stupnicou(u.clone(), st);
        assert!(plagaty_na_domove(&d).is_empty() && d.rady_plagatov().is_empty(), "{meno}");
        let t = texty_obrazu(&d);
        let mozaika = d.usporiadanie() == Usporiadanie::Mozaika;
        assert_eq!(t.contains(&nadpis(j, NADPIS_POKRACOVANIA)), mozaika, "{meno}: nadpis prázdneho panela");
        assert!(!t.contains(&nadpis(j, NADPIS_NOVINIEK)), "{meno}");
        if mozaika {
            let vyzva = nadpis(j, "domov.pokracovat_prazdne");
            assert!(t.iter().any(|x| vyzva.starts_with(x.as_str())), "{meno}: výzva prázdneho panela");
        }
        // len novo pridané
        let mut u2 = ukazka::udaje(j, true, 1.0);
        u2.pokracovanie.clear();
        let d = Domov::so_stupnicou(u2, st);
        assert_eq!(d.rady_plagatov().len(), 1, "{meno}");
        assert!(plagaty_na_domove(&d).iter().all(|(p, _)| matches!(p, PrvokDomova::Novinka(_))), "{meno}");
        assert_eq!(d.rady_plagatov()[0].skupiny.len(), 1);
        // oba rady
        let d = domov(st);
        let skupiny: Vec<&str> =
            d.rady_plagatov().iter().flat_map(|r| r.skupiny.iter().map(|s| s.0)).collect();
        assert_eq!(skupiny, [NADPIS_POKRACOVANIA, NADPIS_NOVINIEK], "{meno}");
        assert_eq!(d.rady_plagatov().len(), if mozaika { 1 } else { 2 }, "{meno}");
        // nadpisy na obraze: v Mozaike v hlavičke panela (skupina Novo pridané po vstupe do nej šípkou – dlhší
        // nadpis pri okraji panela skrátený „…“), po radoch nadpis skupiny pri jej rade
        let mut d = d;
        let je_nadpis = |t: &[String], k: &str| {
            t.iter().any(|x| x.chars().count() >= 3 && nadpis(j, k).starts_with(x.trim_end_matches('…')))
        };
        d.zamer(PrvokDomova::Pokracovat(0));
        assert!(je_nadpis(&texty_obrazu(&d), NADPIS_POKRACOVANIA), "{meno}: nadpis Pokračovať");
        if mozaika {
            d.zamer(PrvokDomova::Pokracovat(d.udaje().pokracovanie.len() - 1));
            d.udalost(Udalost::Kluc(Kluc::Vpravo));
            assert_eq!(
                d.zamerany(),
                PrvokDomova::Novinka(0),
                "{meno}: z Pokračovať doprava do Novo pridaných"
            );
        } else {
            d.zamer(PrvokDomova::Novinka(0));
        }
        assert!(je_nadpis(&texty_obrazu(&d), NADPIS_NOVINIEK), "{meno}: nadpis Novo pridané");
    }
}

/// OK na plagáte vráti akciu otvorenia detailu (Pokračovať – rozpozeraný, Novo pridané – nový film) s indexom titulu.
#[test]
fn ok_otvori_detail() {
    for (meno, st) in stupnice() {
        let mut d = domov(st);
        for (p, _) in plagaty_na_domove(&d) {
            d.zamer(p);
            let a = d.udalost(Udalost::Kluc(Kluc::Ok));
            let cakana = match p {
                PrvokDomova::Pokracovat(i) => Akcia::Pokracuj(i),
                PrvokDomova::Novinka(i) => Akcia::OtvorNovinku(i),
                _ => unreachable!(),
            };
            assert_eq!(a, cakana, "{meno}: {p:?}");
        }
    }
}

/// Zameranie po štarte Domova (a po klávese Domov) je to isté ako bez radov Kinovne – nikdy plagát; KLÍČ ho potom dá
/// na dlaždicu servera médií (H236).
#[test]
fn zameranie_po_starte_sa_nemeni() {
    use orchidea_vzhlad::ikony_aplikacii::Aplikacia;
    for (meno, st) in stupnice() {
        let mut bez = ukazka::udaje(Jazyk::Sk, true, 1.0);
        bez.pokracovanie.clear();
        bez.novinky.clear();
        let mut d0 = Domov::so_stupnicou(bez, st);
        let mut d = domov(st);
        assert_eq!(d.zamerany(), d0.zamerany(), "{meno}: zameranie po štarte");
        assert!(!d.zamerany().je_plagat(), "{meno}");
        let s3 = PrvokDomova::Aplikacia(Aplikacia::MedialnyServer);
        d.zamer(s3);
        d0.zamer(s3);
        assert_eq!(d.zamerany(), s3, "{meno}: dlaždica S3 sa dá zamerať");
        // na plagát, rad posunúť, potom Domov – späť na predvolený prvok a rad na začiatok
        d.zamer(PrvokDomova::Pokracovat(0));
        for _ in 0..30 {
            d.udalost(Udalost::Kluc(Kluc::Vpravo));
        }
        d.udalost(Udalost::Kluc(Kluc::Domov));
        d0.udalost(Udalost::Kluc(Kluc::Domov));
        assert_eq!(d.zamerany(), d0.zamerany(), "{meno}: kláves Domov");
        assert!(d.rady_plagatov().iter().all(|r| r.posun == 0), "{meno}: rad na začiatku");
    }
}

/// Rozloženie pri každej veľkosti písma, televízore a jazyku – po štarte, so zameraným plagátom a s radom posunutým
/// na koniec: text v bezpečnej ploche a nie menší ako popis, v Mozaike text v paneli s okrajom 12 bodov a prvky
/// v paneloch, texty sa neprekrývajú a text zasahuje najviac do svojho prvku; pri zameranom plagáte práve jeden
/// rámik zamerania pri ňom a plagát je celý vo viditeľnej šírke radu.
#[test]
fn rozlozenie_pri_kazdej_velkosti_pisma_televizore_a_jazyku() {
    let mut pocet = 0;
    for (meno, st) in stupnice() {
        for j in jazyky() {
            let mut d = domov(st);
            let mozaika = d.usporiadanie() == Usporiadanie::Mozaika;
            let mut stavy: Vec<(String, Domov)> = vec![("štart".into(), d.clone())];
            d.zamer(PrvokDomova::Pokracovat(0));
            stavy.push(("prvý plagát".into(), d.clone()));
            // šípkou doprava na posledný novo pridaný (po radoch v druhom rade od jeho začiatku) – rad posunutý
            if !mozaika {
                d.zamer(PrvokDomova::Novinka(0));
            }
            let posledny = PrvokDomova::Novinka(d.udaje().novinky.len() - 1);
            for _ in 0..40 {
                if d.zamerany() == posledny {
                    break;
                }
                d.udalost(Udalost::Kluc(Kluc::Vpravo));
            }
            assert_eq!(d.zamerany(), posledny, "{meno}: šípkou doprava na posledný titul");
            stavy.push(("rad na konci".into(), d.clone()));
            for (stav, d) in stavy {
                pocet += 1;
                let meno = format!("{meno} {} {stav}", j.kod());
                let (k, merania) = zmeraj(|| kreslenie::domov(&d, &vzhlad(j), 1.0));
                let vsetky: Vec<&Meranie> =
                    merania.iter().filter(|m| !m.ikona && !m.co.trim().is_empty()).collect();
                // texty radov Kinovne: Mozaika panel Pokračovať, po radoch pásy radov plagátov (ostatné časti Domova
                // overujú skúšky `tests/domov.rs`)
                let oblast_radov: Vec<Obdlznik> = match d.rozlozenie_riadkov() {
                    None => vec![panely(&st)[3]],
                    Some(rr) => d
                        .rady_plagatov()
                        .iter()
                        .map(|r| {
                            let (h, dn) = rr.riadky[r.rad];
                            Obdlznik::novy(0.0, h - d.posun(), 1920.0, dn - h)
                        })
                        .collect(),
                };
                let texty: Vec<&Meranie> = vsetky
                    .iter()
                    .copied()
                    .filter(|m| oblast_radov.iter().any(|o| prekryva((m.x, m.y, m.w, m.h), o)))
                    .collect();
                // po radoch je po štarte obrazovka hore – rady plagátov môžu byť pod ňou
                assert!(
                    !texty.is_empty() || !(mozaika || d.zamerany().je_plagat()),
                    "{meno}: žiadny text radov"
                );
                let (ox, oy) =
                    if mozaika { (st.akcia_x(), st.akcia_y()) } else { (st.okraj_x(), st.okraj_y()) };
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
                    let zdroj =
                        Jazyk::VSETKY.iter().any(|jj| m.co == texty::text(*jj, "pocasie.zdroj_kratko"));
                    if !zdroj {
                        assert!(m.velkost + 1e-3 >= st.popis.velkost, "{meno}: „{}“ menší ako popis", m.co);
                    }
                    if mozaika {
                        for p in panely(&st) {
                            if prekryva(r, &p) {
                                assert!(
                                    m.x >= p.x + 12.0
                                        && m.x + m.w <= p.x + p.w - 12.0
                                        && m.y >= p.y + 12.0
                                        && m.y + m.h <= p.y + p.h - 12.0,
                                    "{meno}: „{}“ {r:?} presahuje okraj panela {p:?}",
                                    m.co
                                );
                            }
                        }
                    }
                    let cudzie: Vec<_> =
                        d.prvky().iter().filter(|(_, o)| prekryva(r, o)).map(|(p, _)| *p).collect();
                    assert!(cudzie.len() <= 1, "{meno}: „{}“ {r:?} zasahuje do {cudzie:?}", m.co);
                }
                for a in &texty {
                    for b in vsetky.iter().filter(|b| !std::ptr::eq(**b, *a)) {
                        assert!(
                            !prekryva((a.x, a.y, a.w, a.h), &Obdlznik::novy(b.x, b.y, b.w, b.h)),
                            "{meno}: „{}“ sa prekrýva s „{}“",
                            a.co,
                            b.co
                        );
                    }
                }
                if mozaika {
                    for (p, o) in d.prvky() {
                        let v = |q: &Obdlznik| {
                            o.x >= q.x - 0.5
                                && o.y >= q.y - 0.5
                                && o.x + o.w <= q.x + q.w + 0.5
                                && o.y + o.h <= q.y + q.h + 0.5
                        };
                        assert!(panely(&st).iter().any(v), "{meno}: {p:?} {o:?} mimo panelov");
                    }
                }
                if d.zamerany().je_plagat() {
                    let o = d.prvky().iter().find(|(p, _)| *p == d.zamerany()).unwrap().1;
                    let (r, i) = d.plagat_v_rade(d.zamerany()).unwrap();
                    assert!(d.rady_plagatov()[r].cela(i), "{meno}: zameraný plagát nie je celý");
                    assert!(
                        o.y >= oy - 0.5 && o.y + o.h <= 1080.0 - oy + 0.5,
                        "{meno}: zameraný plagát mimo obrazovky"
                    );
                    let ramiky: Vec<_> = oblasti(&k.p, NOC.zameranie)
                        .into_iter()
                        .filter(|q| q.2 - q.0 >= 40 && q.3 - q.1 >= 40)
                        .collect();
                    assert_eq!(ramiky.len(), 1, "{meno}: rámikov zamerania {}", ramiky.len());
                    let q = ramiky[0];
                    assert!(
                        (q.0 as f32) < o.x + o.w
                            && (q.2 as f32) > o.x
                            && (q.1 as f32) < o.y + o.h
                            && (q.3 as f32) > o.y,
                        "{meno}: rámik {q:?} nie je pri plagáte {o:?}"
                    );
                }
            }
        }
    }
    assert!(pocet >= 24, "málo stavov: {pocet}");
}

/// Posun radu šípkami: doprava až na posledný titul, doľava späť – zameraný plagát je vždy celý, šípka bez ďalšieho
/// plagátu ide na prvok vedľa (alebo nič); zmenené body ležia v oblasti `Akcia::Prekresli` a výrez zložený z kusov
/// (chladný systém) je bod po bode celé kreslenie. Mozaika aj po radoch.
#[test]
fn posun_radu_a_prekreslenie_len_zmeny() {
    let velkosti = if PLNE {
        vec![VelkostPisma::Mensie, VelkostPisma::Bezne, VelkostPisma::Najvacsie]
    } else {
        vec![VelkostPisma::Bezne]
    };
    for vp in velkosti {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        let j = Jazyk::Cs;
        let v = vzhlad(j);
        let mut d = domov(st);
        let mut p = kreslenie::podklad(&d, &v, 1.0);
        let _ = kreslenie::oblast(&d, &v, &mut p, Obdlznik::novy(0.0, 0.0, 1920.0, 1080.0));
        let mut pred = kreslenie::domov(&d, &v, 1.0).p;
        let zaciatok = if d.usporiadanie() == Usporiadanie::Mozaika {
            PrvokDomova::Pokracovat(0)
        } else {
            PrvokDomova::Novinka(0)
        };
        if let Akcia::Prekresli(o) = d.zamer(zaciatok) {
            let _ = kreslenie::oblast(&d, &v, &mut p, o);
            pred = kreslenie::domov(&d, &v, 1.0).p;
        }
        let posledny = PrvokDomova::Novinka(d.udaje().novinky.len() - 1);
        let mut videny_posledny = false;
        let mut kl = Kluc::Vpravo;
        for n in 0..80 {
            // doprava na posledný titul, potom doľava späť na prvý
            if d.zamerany() == posledny {
                kl = Kluc::Vlavo;
            }
            if kl == Kluc::Vlavo && d.zamerany() == zaciatok {
                break;
            }
            let a = d.udalost(Udalost::Kluc(kl));
            let meno = format!("{} krok {n} {kl:?} → {:?}", vp.text(), d.zamerany());
            let po = kreslenie::domov(&d, &v, 1.0).p;
            match a {
                Akcia::Nic => assert!(pred == po, "{meno}: Nic, ale obraz sa zmenil"),
                Akcia::Prekresli(o) => {
                    let (r, vyrez) = kreslenie::oblast(&d, &v, &mut p, o);
                    for (i, (x, y)) in pred.body.iter().zip(&po.body).enumerate() {
                        if x != y {
                            let (bx, by) = ((i % po.sirka) as f32, (i / po.sirka) as f32);
                            assert!(
                                bx >= r.x && bx < r.x + r.w && by >= r.y && by < r.y + r.h,
                                "{meno}: zmenený bod ({bx}, {by}) mimo oblasti {r:?}"
                            );
                        }
                    }
                    let (x0, y0) = (r.x as usize, r.y as usize);
                    for yy in 0..vyrez.vyska {
                        let riadok =
                            &po.body[(y0 + yy) * po.sirka + x0..(y0 + yy) * po.sirka + x0 + vyrez.sirka];
                        assert!(
                            riadok == &vyrez.body[yy * vyrez.sirka..(yy + 1) * vyrez.sirka],
                            "{meno}: výrez iný"
                        );
                    }
                }
                a => panic!("{meno}: {a:?}"),
            }
            if let Some((r, i)) = d.plagat_v_rade(d.zamerany()) {
                assert!(d.rady_plagatov()[r].cela(i), "{meno}: zameraný plagát nie je celý");
            }
            videny_posledny |= d.zamerany() == posledny;
            pred = po;
        }
        assert!(videny_posledny, "{}: šípkou doprava sa nedalo prejsť na posledný titul", vp.text());
        assert_eq!(d.zamerany(), zaciatok, "{}: doľava späť na prvý titul", vp.text());
        assert!(
            d.rady_plagatov().iter().all(|r| r.posun == 0),
            "{}: doľava späť na začiatok radu",
            vp.text()
        );
    }
}

/// Plagáty prichádzajú po jednom na Domov na obrazovke: oblasť `Akcia::Prekresli` zložená z kusov (verzia obsahu
/// ostáva – nový je len kus plagátu) je bod po bode celé kreslenie; aj plagát s nenulovým horným bajtom (vyčistí sa).
#[test]
fn prichod_plagatov_bod_po_bode() {
    use orchidea_tv::s3::Plagat;
    for vp in
        if PLNE { vec![VelkostPisma::Bezne, VelkostPisma::Najvacsie] } else { vec![VelkostPisma::Bezne] }
    {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        let v = vzhlad(Jazyk::Sk);
        let mut d = Domov::so_stupnicou(ukazka::udaje(Jazyk::Sk, true, 1.0), st);
        d.zamer(PrvokDomova::Novinka(0));
        let mut p = kreslenie::podklad(&d, &v, 1.0);
        let (_, mut obraz) = kreslenie::oblast(&d, &v, &mut p, Obdlznik::novy(0.0, 0.0, 1920.0, 1080.0));
        let verzia = d.verzia();
        let w = d.sirka_plagatu().ceil() as usize;
        let ids = d.chybajuce_plagaty();
        assert!(!ids.is_empty());
        for (i, id) in ids.iter().enumerate() {
            let h = w * 3 / 2;
            let horny = if i == 0 { 0xFF00_0000 } else { 0 };
            let body = (0..w * h)
                .map(|b| ((b as u32).wrapping_mul(2_654_435_761) ^ (i as u32 * 77)) & 0xFF_FFFF | horny);
            let Akcia::Prekresli(o) = d.nastav_plagat(id, Plagat { body: body.collect(), w, h }) else {
                continue;
            };
            let (r, vyrez) = kreslenie::oblast(&d, &v, &mut p, o);
            let (x0, y0) = (r.x as usize, r.y as usize);
            for yy in 0..vyrez.vyska {
                obraz.body[(y0 + yy) * 1920 + x0..(y0 + yy) * 1920 + x0 + vyrez.sirka]
                    .copy_from_slice(&vyrez.body[yy * vyrez.sirka..(yy + 1) * vyrez.sirka]);
            }
            let cele = kreslenie::domov(&d, &v, 1.0).p;
            let rozdiel = obraz.body.iter().zip(&cele.body).filter(|(a, b)| a != b).count();
            assert_eq!(rozdiel, 0, "{} plagát {id}: obraz ≠ celé kreslenie", vp.text());
        }
        assert_eq!(d.verzia(), verzia, "plagát nemení verziu obsahu (uložené kusy platia)");
        assert_eq!(d.verzia_plagatov(), ids.len() as u64);
    }
}

/// Plagáty od hostiteľa a nové tituly (chladný systém): chýbajúce plagáty len viditeľné a dva za okrajom, každý raz;
/// plagát neznámeho titulu a obrázok na šírku sa ignorujú; plagát na obrazovke prekreslí len svoju kartu; rovnaké
/// tituly nič, iné celý Domov a plagáty titulov, ktoré už nie sú, preč.
#[test]
fn plagaty_a_nove_tituly() {
    use orchidea_tv::s3::Plagat;
    let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
    let mut d = Domov::so_stupnicou(ukazka::udaje(Jazyk::Sk, true, 1.0), st);
    let chybajuce = d.chybajuce_plagaty();
    let rad = &d.rady_plagatov()[0];
    let viditelne = (0..rad.polozky.len()).filter(|&i| rad.kresli_sa(i)).count();
    assert_eq!(chybajuce.len(), (viditelne + 2).min(rad.polozky.len()), "{chybajuce:?}");
    assert!(d.chybajuce_plagaty().is_empty(), "každý raz");
    let plagat = |w: usize, h: usize| Plagat { body: vec![0x336699; w * h], w, h };
    assert_eq!(d.nastav_plagat("nie-je", plagat(100, 150)), Akcia::Nic);
    assert_eq!(d.nastav_plagat("p1", plagat(300, 150)), Akcia::Nic, "obrázok na šírku nie je plagát");
    let karta = d.prvky().iter().find(|(p, _)| *p == PrvokDomova::Pokracovat(0)).unwrap().1;
    match d.nastav_plagat("p1", plagat(100, 150)) {
        Akcia::Prekresli(o) => {
            assert!(o.x <= karta.x && o.x + o.w >= karta.x + karta.w && o.y <= karta.y, "{o:?} {karta:?}");
            assert!(o.w * o.h < 0.1 * 1920.0 * 1080.0, "len karta: {o:?}");
        }
        a => panic!("{a:?}"),
    }
    assert!(d.plagat("p1").is_some());
    // po zabudnutí žiadostí (zatvorená Kinovna) znova všetky chýbajúce okrem prijatého
    d.zabudni_ziadosti_plagatov();
    assert_eq!(d.chybajuce_plagaty().len(), chybajuce.len() - 1);
    // rovnaké tituly nič, iné – celý Domov; plagát titulu, ktorý už nie je, preč
    let (p, n) = (d.udaje().pokracovanie.clone(), d.udaje().novinky.clone());
    assert_eq!(d.nastav_kinovnu(p.clone(), n.clone()), Akcia::Nic);
    let a = d.nastav_kinovnu(p[1..].to_vec(), n);
    assert_eq!(a, Akcia::Prekresli(Obdlznik::novy(0.0, 0.0, 1920.0, 1080.0)));
    assert!(d.plagat("p1").is_none(), "plagát titulu mimo Domova preč");
    // údaje bez Kinovne (S3 nespárované) – rady preč
    let a = d.nastav_kinovnu(Vec::new(), Vec::new());
    assert!(matches!(a, Akcia::Prekresli(_)) && plagaty_na_domove(&d).is_empty());
}
