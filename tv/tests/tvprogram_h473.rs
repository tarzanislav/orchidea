//! **H473: TV program podľa Večernice** – rozloženie (polohy prvých prvkov zobrazení a okien podľa
//! `rozlozenie.json` Večernice pri 1280 × 720 a 1920 × 1080 = × 1,5), pohyb šípkami, označovanie (aj dôvod, prečo
//! sa nedá), detail relácie, lišta označených → návrh, myš a kreslenie (deň aj noc). Stanice a relácie sú
//! **vymyslené**.

use orchidea_media::json::{self, Json};
use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::texty::Jazyk;
use orchidea_tv::tvprogram::{
    Ciel, DruhPrvku, ObrazovkaTvProgramu, Ozdoba, PrikazTvProgramu, Rozvrh, StanicaTv, VolbyZobrazenia,
};
use orchidea_tv::udalosti::Mys;
use orchidea_tvprogram::{Druh, Oznacene, Plocha, Relacia, Zobrazenie};
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::prvky_tv::PozadieDomova;

/// 26. 12. 2026 20:54 SEČ (19:54 UTC).
const TERAZ: i64 = 1_798_314_840;
const POSUN: i32 = 3600;

fn st(sirka: f32) -> StupnicaTv {
    let mut s = StupnicaTv::pre(&MeraniaObrazovky::z_edid(0, 0, VelkostPisma::Bezne));
    s.sirka_plochy = sirka;
    s
}

/// 8 vymyslených staníc (posledná bez archívu) a program na 5 dní: každých 30 minút relácia, od 20:00 do 21:30
/// miestneho času film.
fn obrazovka(sirka: f32, z: Zobrazenie) -> ObrazovkaTvProgramu {
    let stanice: Vec<StanicaTv> = (0..8)
        .map(|i| StanicaTv {
            kluc: format!("x{}", 100 + i),
            meno: format!("Vymyslená {}", i + 1),
            archiv_dni: if i == 7 { 0 } else { 3 },
        })
        .collect();
    let mut o = ObrazovkaTvProgramu::nova(
        st(sirka),
        stanice.clone(),
        TERAZ,
        POSUN,
        VolbyZobrazenia::default(),
        z,
        Oznacene::novy(),
    );
    let den0 = 1_798_243_200 - i64::from(POSUN); // 26. 12. 2026 0:00 miestneho času v UTC
    for (i, s) in stanice.iter().enumerate() {
        let mut v = Vec::new();
        let mut t = den0 - 3 * 86_400 + 5 * 3600;
        while t < den0 + 2 * 86_400 {
            let hod = ((t + i64::from(POSUN)).rem_euclid(86_400)) / 3600;
            let (dlzka, druh, nazov) = if hod == 20 {
                (90 * 60, Druh::Film, format!("Vymyslený film {}", i + 1))
            } else {
                (
                    30 * 60,
                    if i % 2 == 0 { Druh::Spravy } else { Druh::Dokument },
                    format!("Relácia {}", t % 1000),
                )
            };
            let mut r = Relacia::nova(format!("{}@{t}", s.kluc), &s.kluc, t, t + dlzka, nazov, druh);
            r.opis = Some("Vymyslený opis relácie na skúšku zalomenia textu v detaile.".into());
            v.push(r);
            t += dlzka;
        }
        o.pridaj_program(&s.kluc, v);
    }
    o
}

fn rozlozenie() -> Json {
    json::rozober(include_str!("vecernica/rozlozenie.json").as_bytes()).unwrap()
}

/// Prvý prvok časti `cast` zobrazenia alebo okna pri rozlíšení.
fn cast(j: &Json, velkost: &str, skupina: &str, meno: &str, c: &str) -> Plocha {
    let x = j.kluc("velkosti").unwrap().kluc(velkost).unwrap().kluc(skupina).unwrap().kluc(meno).unwrap();
    let p =
        x.prvky().into_iter().find(|p| p.kluc("cast").and_then(Json::text).as_deref() == Some(c)).unwrap();
    let n = |k: &str| p.kluc(k).and_then(Json::desatinne).unwrap() as f32;
    Plocha::nova(n("x"), n("y"), n("sirka"), n("vyska"))
}

fn blizko(a: Plocha, b: Plocha, tol: f32, co: &str, polia: &str) {
    for (i, (x, y)) in [(a.x, b.x), (a.y, b.y), (a.w, b.w), (a.h, b.h)].into_iter().enumerate() {
        let pole = ["x", "y", "šírka", "výška"][i];
        if polia.contains(pole.chars().next().unwrap()) {
            assert!((x - y).abs() <= tol, "{co}: {pole} {x} ≠ {y} (tolerancia {tol})");
        }
    }
}

fn prvy(r: &Rozvrh, druh: DruhPrvku) -> Plocha {
    r.prvky.iter().find(|p| p.druh == druh).unwrap_or_else(|| panic!("prvok {druh:?}")).p
}

#[test]
fn rozlozenie_podla_vecernice_1280_a_1920() {
    let j = rozlozenie();
    for (sirka, velkost, tol) in [(1280.0, "1280x720", 0.05), (1920.0, "1920x1080", 2.0)] {
        let k = sirka / 1280.0;
        let ocak = |sk: &str, m: &str, c: &str| cast(&j, velkost, sk, m, c);
        // Teraz: karta zobrazenia, plagát, práve beží a ďalšia relácia na karte stanice
        let o = obrazovka(sirka, Zobrazenie::Teraz);
        let r = o.rozvrh();
        blizko(prvy(&r, DruhPrvku::Karta), ocak("zobrazenia", "teraz", "ponuka"), tol, "ponuka", "xyv");
        blizko(prvy(&r, DruhPrvku::Plagat), ocak("zobrazenia", "teraz", "plagat"), tol, "plagát", "xyv");
        blizko(
            prvy(&r, DruhPrvku::KartaBezi),
            ocak("zobrazenia", "teraz", "kartaBezi"),
            tol,
            "práve beží",
            "xyšv",
        );
        blizko(
            prvy(&r, DruhPrvku::KartaDalej),
            ocak("zobrazenia", "teraz", "kartaDalej"),
            tol,
            "ďalej",
            "xyšv",
        );
        let druha = r.prvky.iter().filter(|p| p.druh == DruhPrvku::KartaBezi).nth(1).unwrap().p;
        assert!((druha.x - (32.0 + 414.7) * k).abs() < 0.1, "krok kariet {}", druha.x);
        // Prehľad: deň, skok, hodiny, časová os a prvé políčko
        let o = obrazovka(sirka, Zobrazenie::Prehlad);
        let r = o.rozvrh();
        blizko(prvy(&r, DruhPrvku::Den), ocak("zobrazenia", "sosovka", "dni"), tol, "deň", "xyšv");
        let skok = r.prvky.iter().find(|p| matches!(p.ciel, Ciel::Skok(0))).unwrap().p;
        blizko(skok, ocak("zobrazenia", "sosovka", "skoky"), tol, "skok", "xyšv");
        let hod = r.prvky.iter().find(|p| matches!(p.ciel, Ciel::Hodiny(2))).unwrap().p;
        blizko(hod, ocak("zobrazenia", "sosovka", "hodiny"), tol * 3.0, "hodiny", "xyšv");
        let os =
            r.ozdoby.iter().find_map(|x| if let Ozdoba::Os(p, ..) = x { Some(*p) } else { None }).unwrap();
        blizko(os, ocak("zobrazenia", "sosovka", "casovaOs"), tol, "časová os", "xyšv");
        let pol = prvy(&r, DruhPrvku::Policko);
        blizko(pol, ocak("zobrazenia", "sosovka", "policko"), tol, "políčko", "xyv");
        // čiara teraz: 20:54 pri okne od 20:00 na tri hodiny
        let teraz_x = os.x + 54.0 / 180.0 * os.w;
        blizko(
            Plocha::nova(teraz_x, 0.0, 0.0, 0.0),
            Plocha::nova(ocak("zobrazenia", "sosovka", "ciaraTeraz").x, 0.0, 0.0, 0.0),
            tol + 0.1,
            "čiara teraz",
            "x",
        );
        // Stĺpce: hlavička stĺpca a prvá položka
        let o = obrazovka(sirka, Zobrazenie::Stlpce);
        let r = o.rozvrh();
        let hl = r
            .ozdoby
            .iter()
            .find_map(|x| if let Ozdoba::Stanica(p, _, true) = x { Some(*p) } else { None })
            .unwrap();
        blizko(hl, ocak("zobrazenia", "stlpce", "stanica"), tol, "stanica stĺpca", "xyšv");
        blizko(prvy(&r, DruhPrvku::Polozka), ocak("zobrazenia", "stlpce", "polozka"), tol, "položka", "xyš");
        let casti = r.prvky.iter().find(|p| matches!(p.ciel, Ciel::CastDna(0))).unwrap().p;
        blizko(casti, ocak("zobrazenia", "stlpce", "casti"), tol, "časť dňa", "xyv");
        // Zoznam: úsek a riadky v dvoch stĺpcoch
        let o = obrazovka(sirka, Zobrazenie::Zoznam);
        let r = o.rozvrh();
        let usek =
            r.ozdoby.iter().find_map(|x| if let Ozdoba::Nadpis(p, _) = x { Some(*p) } else { None }).unwrap();
        blizko(usek, ocak("zobrazenia", "zoznam", "usek"), tol, "úsek", "xyšv");
        blizko(prvy(&r, DruhPrvku::Riadok), ocak("zobrazenia", "zoznam", "riadok"), tol, "riadok", "xyšv");
        let druhy = r.prvky.iter().filter(|p| p.druh == DruhPrvku::Riadok).nth(1).unwrap().p;
        assert!((druhy.x - (32.0 + 628.0) * k).abs() < 0.1);
        // okná: detail a lišta označených
        let mut o = obrazovka(sirka, Zobrazenie::Teraz);
        blizko(o.okno_detailu(), ocak("okna", "detail", "okno"), tol, "detail", "xyšv");
        o.kluc(Kluc::Znak('o'));
        assert_eq!(o.oznacene().len(), 1);
        blizko(o.lista().unwrap(), ocak("okna", "oznacene", "lista"), tol * 2.0, "lišta", "xyšv");
    }
}

#[test]
fn pohyb_oznacovanie_detail_a_navrh() {
    let mut o = obrazovka(1920.0, Zobrazenie::Teraz);
    // po otvorení: relácia, ktorá beží na prvej stanici (film 20:00–21:30)
    let r0 = o.zamerana_relacia().unwrap().clone();
    assert_eq!((r0.stanica.as_str(), r0.nazov.as_str()), ("x100", "Vymyslený film 1"));
    o.kluc(Kluc::Vpravo);
    assert_eq!(o.zamerana_relacia().unwrap().stanica, "x101", "šípka vpravo – karta vedľa");
    o.kluc(Kluc::Dole);
    let r = o.zamerana_relacia().unwrap();
    assert_eq!((r.stanica.as_str(), r.od), ("x101", r0.do_), "pod práve beží ďalšia relácia");
    // Prehľad (2): ◀ ▶ po reláciách tej istej stanice, ▼ susedná stanica v tom istom čase
    o.kluc(Kluc::Znak('2'));
    assert_eq!(o.zobrazenie(), Zobrazenie::Prehlad);
    let a = o.zamerana_relacia().unwrap().clone();
    o.kluc(Kluc::Vpravo);
    let b = o.zamerana_relacia().unwrap().clone();
    assert_eq!((b.stanica.as_str(), b.od), (a.stanica.as_str(), a.do_));
    o.kluc(Kluc::Dole);
    let c = o.zamerana_relacia().unwrap().clone();
    assert_ne!(c.stanica, b.stanica);
    assert!(c.od < b.do_ && c.do_ > b.od, "beží v tom istom čase");
    // ďaleko vpravo sa posunie čas (relácia mimo okna)
    for _ in 0..12 {
        o.kluc(Kluc::Vpravo);
    }
    let d = o.zamerana_relacia().unwrap().clone();
    let r = o.rozvrh();
    assert!(
        r.prvky.iter().any(|p| p.ciel == Ciel::Relacia { stanica: d.stanica.clone(), od: d.od }),
        "zameraná je v okne"
    );

    // budúcu reláciu stanice s archívom označí (stiahne sa po odvysielaní), O znova odznačí
    assert!(d.od > TERAZ);
    assert_eq!(o.kluc(Kluc::Znak('O')).prikaz, Some(PrikazTvProgramu::Oznacene));
    assert!(o.oznacene().je_oznacena(&d.stanica, d.od));
    o.kluc(Kluc::Znak('o'));
    assert!(o.oznacene().is_empty());

    // včera (deň −1) v Zozname: skončená relácia v archíve – označiť cez detail
    o.kluc(Kluc::Znak('5'));
    let den = o.rozvrh().prvky.iter().find(|p| p.ciel == Ciel::Den(-1)).unwrap().ciel.clone();
    while o.zameranie() != &den {
        let pred = o.zameranie().clone();
        o.kluc(Kluc::Hore);
        if o.zameranie() == &pred || matches!(o.zameranie(), Ciel::Karta(_)) {
            break;
        }
    }
    // priamo cez myš: klik na deň včera
    let p = o.rozvrh().prvky.iter().find(|p| p.ciel == Ciel::Den(-1)).unwrap().p;
    o.mys(Mys::Stlacenie { x: p.x + 5.0, y: p.y + 5.0 });
    assert_eq!(o.den(), -1);
    let r = o.rozvrh();
    let prva = r.prvky.iter().find(|p| p.druh == DruhPrvku::Riadok).unwrap();
    let q = o.na_obrazovke(prva);
    o.mys(Mys::Stlacenie { x: q.x + 10.0, y: q.y + 10.0 });
    let (st, od) = o.detail().map(|(s, od)| (s.to_string(), od)).expect("klik otvorí detail");
    assert!(od < TERAZ);
    o.kluc(Kluc::Ok); // tlačidlo Označiť na stiahnutie
    assert!(o.oznacene().je_oznacena(&st, od));
    o.kluc(Kluc::Spat);
    assert!(o.detail().is_none());

    // stanica bez archívu: dôvod, nič sa neoznačí
    o.kluc(Kluc::Znak('1'));
    o.kluc(Kluc::Vpravo);
    for _ in 0..12 {
        if o.zamerana_relacia().is_some_and(|r| r.stanica == "x107") {
            break;
        }
        o.kluc(Kluc::Dole);
    }
    assert_eq!(o.zamerana_relacia().map(|r| r.stanica.as_str()), Some("x107"));
    assert_eq!(o.kluc(Kluc::Znak('o')).prikaz, None);
    assert!(o.hlasenie().is_some_and(|h| h.contains("nemá archív")), "{:?}", o.hlasenie());
    assert_eq!(o.oznacene().len(), 1);

    // lišta označených: šípka dole, keď nič iné nie je → OK = návrh
    for _ in 0..20 {
        o.kluc(Kluc::Dole);
    }
    assert_eq!(o.zameranie(), &Ciel::Lista);
    assert_eq!(o.kluc(Kluc::Ok).prikaz, Some(PrikazTvProgramu::Navrh));
    o.kluc(Kluc::Hore);
    assert!(matches!(o.zameranie(), Ciel::Relacia { .. }));
    // Späť: na kartu zobrazenia, druhé Späť hostiteľovi
    o.kluc(Kluc::Spat);
    assert!(matches!(o.zameranie(), Ciel::Karta(Zobrazenie::Teraz)));
    assert_eq!(o.kluc(Kluc::Spat).prikaz, Some(PrikazTvProgramu::Zavriet));
}

#[test]
fn kreslenie_den_noc_a_vsetky_zobrazenia() {
    let tema = orchidea_vzhlad::tema::TEMY[0];
    let v = Vzhlad { tema, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mut obrazy = Vec::new();
    for z in Zobrazenie::VSETKY {
        let mut o = obrazovka(1920.0, z);
        let k = o.kresli(&v, 2.0 / 3.0);
        assert_eq!((k.p.sirka, k.p.vyska), (1280, 720));
        obrazy.push(k.p.body.clone());
        if z == Zobrazenie::Prehlad {
            let mut n = o.volby().clone();
            n.noc = true;
            o.nastav_volby(n);
            let noc = o.kresli(&v, 2.0 / 3.0).p.body;
            assert_ne!(noc, obrazy.last().cloned().unwrap(), "noc má iné farby");
            o.kluc(Kluc::Ok);
            assert!(o.detail().is_some());
            let detail = o.kresli(&v, 2.0 / 3.0).p.body;
            assert_ne!(detail, noc);
        }
    }
    for (i, a) in obrazy.iter().enumerate() {
        assert!(a.iter().any(|&b| b != a[0]), "obraz {i} nie je prázdny");
        for b in &obrazy[i + 1..] {
            assert_ne!(a, b, "zobrazenia sa líšia");
        }
    }
}
