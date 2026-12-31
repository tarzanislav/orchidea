//! **Prehrávanie z Kinovny** proti vymyslenému serveru na 127.0.0.1: miesto zo servera, zvuk podľa jazyka, titulky mimo
//! súboru, vypršaná adresa uprostred filmu, HLS so skokom inam, hlásenie miesta a diel pred a po.

#![cfg(not(target_family = "wasm"))]

mod skusobny;

use orchidea_media::json::Json;
use orchidea_media::kontajner::{Kontajner, Posun};
use orchidea_media::stopa::DruhStopy;
use orchidea_stahovac::prehravanie::{Chvila, Dielo, Zdroj};
use skusobny::karta::{CAS, Skuska, text};
use skusobny::kinovna::{self, DLZKA_MS, Udaj};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

const S: i64 = 1_000_000_000;

fn otvor(d: &Dielo, zvuk: Option<usize>) -> Box<dyn Kontajner> {
    let Zdroj::Siet(f) = &d.zdroj else { panic!("má byť zo siete") };
    f(zvuk).unwrap()
}

/// Pakety, kým nepríde taký, ktorý skúška čaká: stopa, čas (ns) a údaje.
fn citaj(k: &mut dyn Kontajner, hladany: impl Fn(usize, i64, &[u8]) -> bool) -> (usize, i64) {
    let od = Instant::now();
    loop {
        assert!(od.elapsed() < Duration::from_secs(20), "paket neprišiel");
        match k.dalsi_paket().unwrap() {
            Some(p) => {
                let z = k.stopy()[p.stopa].zakladna;
                let cas = p.pts.and_then(|t| orchidea_media::cas::na_ns(t, z)).unwrap_or(-1);
                if hladany(p.stopa, cas, &p.data) {
                    return (p.stopa, cas);
                }
            }
            None => {
                assert!(k.caka_na_udaje(), "prúd skončil skôr");
                std::thread::sleep(Duration::from_millis(3));
            }
        }
    }
}

fn zvuky(k: &dyn Kontajner) -> Vec<(String, bool)> {
    let v = k.stopy().iter().filter(|s| s.druh == DruhStopy::Zvuk);
    v.map(|s| (s.jazyk.clone().unwrap_or_default(), s.predvolena)).collect()
}

fn planov(s: &Skuska) -> usize {
    s.k.svet().planov.len()
}

#[test]
fn subor_bez_zmeny() {
    let s = Skuska::nova("priamo", 30, 5, 60);
    s.k.svet().subor = Some(kinovna::film());
    // adresa vyprší uprostred filmu, za 30. sekundou
    s.k.svet().vyprsi_od = Some(12 << 20);
    s.k.svet().udaje.insert("f5".into(), Udaj { miesto_ms: 20_000, ..Default::default() });
    let d = s.h().otvor(r#"{"druh":"kn_film","kluc":"ff5"}"#.into(), &|| true).unwrap();
    assert_eq!((d.nazov.as_str(), d.podnazov.as_deref()), (kinovna::nazov(5).as_str(), Some("1955")));
    assert_eq!((d.od_ms, d.uvod, d.zaver), (20_000, Some((30_000, 90_000)), Some((7_000_000, DLZKA_MS))));
    assert!(d.dalsi.is_none() && d.predosly.is_none());

    // slovenský zvuk, hoci server ponúkol anglický; v súbore sú oba, nový plán netreba (počet je nižšie)
    let mut k = otvor(&d, None);
    assert_eq!(zvuky(&*k), [("en".into(), false), ("sk".into(), true)]);
    assert_eq!(k.trvanie_ns().map(|t| t / S), Some(60));
    let titulky = k.stopy().iter().position(|s| s.druh == DruhStopy::Titulky).unwrap();
    assert_eq!((k.stopy()[titulky].jazyk.as_deref(), titulky), (Some("ces"), 3), "titulky mimo súboru");
    citaj(&mut *k, |i, _, b| i == 2 && b[0] == 0x51);
    assert!(!s.k.pocty(0).contains_key("titulky"), "stiahnu sa, až keď ich človek chce");

    // druhý plán je nová adresa, ktorá príde sama; film sa číta dopredu na pozadí, preto na poradí nezáleží
    k.posun(48 * S, Posun::Presny).unwrap();
    let (_, cas) = citaj(&mut *k, |i, _, _| i == 0);
    assert!((46 * S..=48 * S).contains(&cas), "{cas}");
    assert_eq!(planov(&s), 2);
    d.pozeranie.titulky(titulky);
    // skúška číta rýchlejšie než film hrá, preto na stiahnuté titulky počká
    s.cakaj_server("titulky", |k| k.pocty(0).contains_key("titulky"));
    std::thread::sleep(Duration::from_millis(200));
    let (_, cas) = citaj(&mut *k, |i, _, b| i == titulky && b == "Druhá veta".as_bytes());
    assert_eq!(cas, 50 * S);
    assert_eq!(s.k.pocty(0)["titulky"], 1);

    // iný zvuk: znova sa otvorí s ním
    drop(k);
    let k = otvor(&d, Some(1));
    assert_eq!(zvuky(&*k), [("en".into(), true), ("sk".into(), false)]);
    drop(k);

    // miesto: začiatok hneď, počas hrania zriedka, pauza hneď, koniec pri zavretí
    let hlasenia = |s: &Skuska| -> Vec<(String, u64)> {
        s.k.svet().priebeh.iter().map(|p| (p.1.clone(), p.2 / 1000)).collect()
    };
    s.cakaj_server("začiatok", |k| !k.svet().priebeh.is_empty());
    let hra = |o_s: i64, kde_s: u64, chvila, cakane: usize| {
        CAS.fetch_add(o_s, Ordering::SeqCst);
        d.pozeranie.miesto(kde_s * 1000, Some(DLZKA_MS), chvila);
        s.cakaj_server("hlásenie", |k| k.svet().priebeh.len() >= cakane);
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(s.k.svet().priebeh.len(), cakane);
    };
    hra(50, 70, Chvila::Hra, 1);
    hra(50, 120, Chvila::Hra, 1);
    hra(50, 170, Chvila::Hra, 2);
    hra(20, 190, Chvila::Stoji, 3);
    hra(300, 190, Chvila::Stoji, 3);
    // človek hľadá miesto: posuny hneď po sebe server nevidí, posledné miesto sa dozvie o chvíľu
    hra(30, 500, Chvila::Stoji, 4);
    hra(2, 900, Chvila::Stoji, 4);
    hra(2, 1300, Chvila::Stoji, 4);
    hra(50, 1350, Chvila::Hra, 5);
    drop(d);
    s.cakaj_server("koniec", |k| k.svet().priebeh.len() == 6);
    let v: Vec<(&str, u64)> = [
        ("start", 20),
        ("progress", 170),
        ("pause", 190),
        ("pause", 500),
        ("progress", 1350),
        ("stop", 1350),
    ]
    .into();
    assert_eq!(hlasenia(&s), v.iter().map(|(u, m)| (u.to_string(), *m)).collect::<Vec<_>>());

    // to isté miesto je v knižnici a pri ďalšom pustení
    let o = s.ok(r#"{"prikaz":"kn_zoznam","druh":"film","moje":"rozpozerane"}"#);
    let p = &o.kluc("polozky").unwrap().prvky()[0].clone();
    assert_eq!((text(p, "kluc"), p.kluc("zostava_min").and_then(Json::cele)), ("ff5".into(), Some(98)));
    let d =
        s.h().otvor(r#"{"druh":"kn_film","kluc":"ff5","zvuk":1,"titulky":"ces"}"#.into(), &|| true).unwrap();
    assert_eq!(d.od_ms, 1_350_000);
    let k = otvor(&d, None);
    assert_eq!(zvuky(&*k)[0], ("en".into(), true), "zvuk vybraný v podrobnostiach");
    drop((k, d));
    s.uprac();
}

#[test]
fn hls_a_skok_inam() {
    let s = Skuska::nova("hls", 30, 5, 60);
    s.k.svet().udaje.insert("f6".into(), Udaj { miesto_ms: 600_000, ..Default::default() });
    let d = s.h().otvor(r#"{"druh":"kn_film","kluc":"ff6"}"#.into(), &|| true).unwrap();
    // HLS nesie jeden zvuk, preto si program hneď vypýta slovenský a prvý prúd ukončí
    assert_eq!((d.od_ms, planov(&s)), (600_000, 2));
    let mut k = otvor(&d, None);
    assert_eq!(
        k.trvanie_ns(),
        Some(DLZKA_MS as i64 * 1_000_000),
        "dĺžka celého filmu, nie pripravenej časti"
    );
    assert_eq!(zvuky(&*k), [("eng".into(), false), ("slk".into(), true)], "v ponuke sú aj ostatné");
    // prehrávač sa pred začiatkom presunie na miesto diela; server tam prúd už pripravil
    k.posun(600 * S, Posun::Presny).unwrap();
    let (_, cas) = citaj(&mut *k, |i, _, _| i == 0);
    assert!((600 * S..601 * S).contains(&cas), "čas filmu, nie prúdu: {cas}");

    k.posun(3_000 * S, Posun::Presny).unwrap();
    let (_, cas) = citaj(&mut *k, |i, _, _| i == 0);
    assert!((2_998 * S..=3_001 * S).contains(&cas), "{cas}");
    assert_eq!(planov(&s), 3);
    let od = |n: usize| s.k.svet().planov[n].kluc("start_ms").and_then(Json::cele);
    assert_eq!(od(2), Some(3_000_000));
    // človek skáče dopredu desaťkrát za sebou: server pripraví len miesto, na ktorom ostal
    for n in 1..=10 {
        k.posun((3_000 + n * 60) * S, Posun::Presny).unwrap();
        for _ in 0..5 {
            let _ = k.dalsi_paket().unwrap();
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    let (_, cas) = citaj(&mut *k, |i, _, _| i == 0);
    assert!((3_598 * S..=3_601 * S).contains(&cas), "{cas}");
    assert_eq!((planov(&s), od(3)), (4, Some(3_600_000)));
    drop(k);
    drop(d);
    let ukoncene = || {
        let v = s.k.server.poziadavky();
        let mut v: Vec<String> = v.iter().filter(|p| p.metoda == "DELETE").map(|p| p.cesta.clone()).collect();
        v.sort();
        v
    };
    s.cakaj_server("koniec prúdov", |_| ukoncene().len() == 4);
    assert_eq!(
        ukoncene(),
        ["/api/v1/hls/r1", "/api/v1/hls/r2", "/api/v1/hls/r3", "/api/v1/hls/r4"],
        "server nič nepripravuje nadarmo"
    );
    s.uprac();
}

#[test]
fn diely_za_sebou() {
    let s = Skuska::nova("diely", 5, 6, 60);
    s.k.svet().subor = Some(kinovna::film());
    s.cakaj(r#"{"prikaz":"kn_detail","kluc":"ss4"}"#, |o| text(o, "pokracovat") == "ds4.s4-r1-e1");
    let pusti = |co: &str| s.h().otvor(co.into(), &|| true).unwrap();
    let co = |kluc: &str| format!(r#"{{"druh":"kn_diel","kluc":"{kluc}"}}"#);
    let d = pusti(&co("ds4.s4-r1-e2"));
    assert_eq!(
        (d.nazov.as_str(), d.podnazov.as_deref()),
        (kinovna::nazov(4).as_str(), Some("1. séria, 2. diel · Diel 2"))
    );
    let (pred, po) = (d.predosly.clone().unwrap(), d.dalsi.clone().unwrap());
    assert_eq!((pred.co, po.nazov.as_str()), (co("ds4.s4-r1-e1"), "1. séria, 3. diel · Diel 3"));
    assert_eq!(pusti(&po.co).podnazov.unwrap(), "1. séria, 3. diel · Diel 3");
    // cez koniec série povie ďalší diel server
    let d = pusti(&co("ds4.s4-r1-e8"));
    assert_eq!(d.dalsi.unwrap().co, co("ds4.s4-r2-e1"));
    let d = pusti(&co("ds4.s4-r2-e1"));
    let podnazov = d.podnazov.as_deref();
    assert_eq!(
        (d.nazov, podnazov),
        (kinovna::nazov(4), Some("2. séria, 1. diel · Diel 1")),
        "diel, ktorý program nevidel"
    );

    // človek si medzitým pustil niečo iné, na server sa nečaká
    s.k.svet().odmieta = Some(503);
    let e = s.h().otvor(co("ds4.s4-r1-e3"), &|| false).unwrap_err();
    assert!(!e.text.is_empty());
    s.k.svet().odmieta = None;
    s.k.svet().subor = None;
    let predtym = s.k.server.poziadavky().iter().filter(|p| p.metoda == "DELETE").count();
    assert!(s.h().otvor(co("ds4.s4-r1-e3"), &|| false).is_err());
    s.cakaj_server("koniec prúdu, ktorý nikto neotvoril", |k| {
        k.server.poziadavky().iter().filter(|p| p.metoda == "DELETE").count() > predtym
    });
    let zle = |t: &str| s.h().otvor(t.into(), &|| true).unwrap_err().text;
    assert!(zle(r#"{"druh":"kn_diel","kluc":"ss4"}"#).contains("vyber diel"));
    assert!(zle(r#"{"druh":"kn_film","kluc":"ff999"}"#).contains("nie je"));
    s.uprac();
}
