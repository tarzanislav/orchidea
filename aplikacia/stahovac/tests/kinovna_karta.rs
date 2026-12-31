//! **Karta Kinovny** cez most programu proti vymyslenému serveru na 127.0.0.1: knižnica, hľadanie a filtre bez servera,
//! podrobnosti až po otvorení, série, označenia, zoznamy, obrázky a odmietnutie servera. Koľko požiadaviek server
//! dostane za typický večer, počíta `typicky_vecer`.

#![cfg(not(target_family = "wasm"))]

mod skusobny;

use orchidea_media::json::Json;
use orchidea_stahovac::prehravanie::{Chvila, Dielo, Zdroj};
use skusobny::karta::{CAS, Skuska, ano, cislo, kluce, spusti, text};
use skusobny::kinovna::{self, DLZKA_MS};
use std::collections::BTreeMap;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// Dvojhodinový film od miesta, kde sa skončilo, do konca: prehrávač sa ozve raz za 50 sekúnd.
fn dopozeraj(d: &Dielo) {
    let Zdroj::Siet(otvor) = &d.zdroj else { panic!("má byť zo siete") };
    let mut k = otvor(None).unwrap();
    assert!(k.dalsi_paket().unwrap().is_some());
    drop(k);
    let mut kde = d.od_ms;
    while kde + 50_000 < DLZKA_MS {
        kde += 50_000;
        CAS.fetch_add(50, Ordering::SeqCst);
        d.pozeranie.miesto(kde, Some(DLZKA_MS), Chvila::Hra);
        // hlásenie stihne odísť, inak by ho nahradilo novšie
        std::thread::sleep(Duration::from_millis(10));
    }
    d.pozeranie.miesto(DLZKA_MS, Some(DLZKA_MS), Chvila::Stoji);
    d.pozeranie.prerus();
}

/// Spustenie, prezeranie, hľadanie, tri otvorené tituly, dva filmy, zavretie a nové spustenie; knižnica má 16 000
/// titulov a načítala sa včera.
#[test]
fn typicky_vecer() {
    let mut s = Skuska::nova("vecer", 14_000, 2_000, 26 * 3600);
    let prve = s.k.pocty(0);
    assert_eq!(kinovna::spocitaj(&prve), "strana zoznamu 80", "celý zoznam raz po 200 titulov");
    let zaciatok = s.k.celkom();
    {
        let mut v = s.k.svet();
        v.subor = Some(kinovna::film());
        v.udaje.insert("s4-r2-e3".into(), kinovna::Udaj { miesto_ms: 1_000_000, ..Default::default() });
        v.udaje.insert("s4-r1-e1".into(), kinovna::Udaj { pozrete: true, ..Default::default() });
        v.udaje.insert("f7".into(), kinovna::Udaj { miesto_ms: 3_600_000, ..Default::default() });
        v.prehlad = vec!["s4-r2-e3".into(), "f7".into(), "s9-r1-e1".into()];
    }

    // spustenie: raz za deň novo pridané
    s.cakaj_server("novo pridané", |k| k.pocty(zaciatok).contains_key("strana zoznamu"));
    let o = s.cakaj(r#"{"prikaz":"kn_prehlad"}"#, |o| !kluce(o, "pokracovat").is_empty());
    assert_eq!(kluce(&o, "pokracovat"), ["ds4.s4-r2-e3", "ff7"]);
    assert_eq!(kluce(&o, "dalsie"), ["ds9.s9-r1-e1"]);
    assert_eq!((kluce(&o, "filmy").len(), kluce(&o, "serialy").len()), (20, 20));
    s.plagaty(&o, "pokracovat", "siroky");
    s.plagaty(&o, "filmy", "plagat");
    s.plagaty(&o, "serialy", "plagat");
    let po_prehlade = s.k.pocty(zaciatok);

    // prezeranie: filmy, šesť strán, na obrazovke je naraz 30 plagátov
    let kategorie = s.ok(r#"{"prikaz":"kn_kategorie","druh":"film"}"#);
    assert_eq!(cislo(&kategorie, "vsetky"), 14_000);
    for od in (0..360).step_by(30) {
        let o = s
            .ok(&format!(r#"{{"prikaz":"kn_zoznam","druh":"film","radenie":"nazov","od":{od},"pocet":30}}"#));
        s.plagaty(&o, "polozky", "plagat");
    }
    // hľadanie po písmenách, filtre, radenia, náhodný výber: všetko z pamäte
    let predtym = s.k.pocty(zaciatok);
    for n in 1..="posledný maják".chars().count() {
        let h: String = "posledný maják".chars().take(n).collect();
        s.ok(&format!(r#"{{"prikaz":"kn_zoznam","druh":"","hladat":"{h}","od":0,"pocet":60}}"#));
    }
    for t in [
        r#"{"prikaz":"kn_zoznam","druh":"film","kvalita":["4K"],"od_roku":1990,"radenie":"hodnotenie"}"#,
        r#"{"prikaz":"kn_zoznam","druh":"serial","radenie":"rok-","nevidene":true}"#,
        r#"{"prikaz":"kn_nahodne","druh":"film","pocet":5}"#,
        r#"{"prikaz":"kn_kategorie","druh":"serial"}"#,
    ] {
        assert!(!kluce_alebo_nic(&s.ok(t)).is_empty() || t.contains("kategorie"), "{t}");
    }
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(s.k.pocty(zaciatok), predtym, "na hľadanie a filtre sa server nepýta");

    // tri otvorené tituly, jeden z nich dvakrát
    for t in ["ff20", "ff7", "ss4", "ff20"] {
        let o = s.hotove(&format!(r#"{{"prikaz":"kn_detail","kluc":"{t}"}}"#));
        assert_eq!(text(&o, "opis"), "Vymyslený dej.");
        s.cakaj(&format!(r#"{{"prikaz":"kn_pozadie","kluc":"{t}"}}"#), |o| !ano(o, "nacitava"));
    }
    s.cakaj(r#"{"prikaz":"kn_detail","kluc":"ss4"}"#, |o| {
        text(o, "pokracovat") == "ds4.s4-r2-e3"
            && o.kluc("serie").unwrap().prvky().iter().any(|s| ano(s, "nacitane"))
    });
    let po_podrobnostiach = s.k.pocty(zaciatok);

    // dva filmy do konca, druhý od polovice, kde skončila krabička
    for (t, od_ms) in [("ff20", 0), ("ff7", 3_600_000)] {
        let d = s.h().otvor(format!(r#"{{"druh":"kn_film","kluc":"{t}"}}"#), &|| true).unwrap();
        assert_eq!(d.od_ms, od_ms, "miesto dáva server");
        dopozeraj(&d);
        drop(d);
        s.cakaj_server("koniec filmu", |k| k.svet().udaje.get(&t[1..]).is_some_and(|u| u.pozrete));
    }
    s.cakaj(r#"{"prikaz":"kn_zoznam","druh":"film","moje":"pozrete"}"#, |o| cislo(o, "celkom") == 2);
    s.zavri();
    let vecer = s.k.pocty(zaciatok);

    // nové spustenie v ten istý večer: prehľad raz, ostatné z disku
    let pred_druhym = s.k.celkom();
    s.h = Some(spusti(&s.d));
    let o = s.cakaj(r#"{"prikaz":"kn_prehlad"}"#, |o| kluce(o, "pokracovat") == ["ds4.s4-r2-e3"]);
    s.plagaty(&o, "filmy", "plagat");
    s.hotove(r#"{"prikaz":"kn_detail","kluc":"ff20"}"#);
    s.cakaj(r#"{"prikaz":"kn_zoznam","druh":"film","moje":"pozrete"}"#, |o| cislo(o, "celkom") == 2);
    std::thread::sleep(Duration::from_millis(200));
    let druhe = s.k.pocty(pred_druhym);

    println!("celý zoznam 16 000 titulov (raz za život programu): {}", kinovna::spocitaj(&prve));
    println!("po Prehľade: {}", kinovna::spocitaj(&po_prehlade));
    println!("po prezeraní, hľadaní a podrobnostiach: {}", kinovna::spocitaj(&po_podrobnostiach));
    println!("celý večer: {}", kinovna::spocitaj(&vecer));
    println!("nové spustenie: {}", kinovna::spocitaj(&druhe));

    let n = |v: &BTreeMap<&'static str, usize>, k: &str| v.get(k).copied().unwrap_or(0);
    assert_eq!(n(&vecer, "strana zoznamu"), 1, "raz za deň");
    assert_eq!((n(&vecer, "podrobnosti titulu"), n(&vecer, "série a diely")), (3, 2));
    assert!(n(&vecer, "prehľad") <= 2 && n(&vecer, "nastavenie servera") == 1);
    assert_eq!(n(&vecer, "plán prehrávania"), 2);
    assert!((30..=80).contains(&n(&vecer, "miesto vo filme")), "{vecer:?}");
    assert_eq!(n(&vecer, "zoznamy diváka") + n(&vecer, "označenie") + n(&vecer, "titulky"), 0);
    assert_eq!(kinovna::spocitaj(&druhe), "prehľad 1");
    assert!(s.k.svet().najviac_obrazkov <= 2, "najviac dve spojenia na obrázky");
    // čo program o dni vie sám, sedí s tým, čo videl server
    let p = s.ok(r#"{"prikaz":"kn_stav"}"#);
    let p = p.kluc("poziadavky").unwrap();
    assert_eq!((cislo(p, "zoznam"), cislo(p, "podrobnosti")), (1, 5));
    s.uprac();
}

fn kluce_alebo_nic(o: &Json) -> Vec<String> {
    o.kluc("polozky").map(|_| kluce(o, "polozky")).unwrap_or_default()
}

#[test]
fn kniznica_podrobnosti_a_oznacenia() {
    let mut s = Skuska::nova("most", 60, 10, 60);
    let od = s.k.celkom();
    let o = s.ok(r#"{"prikaz":"kn_stav"}"#);
    assert_eq!((text(&o, "stav"), cislo(&o, "filmov"), cislo(&o, "serialov")), ("pripojene".into(), 60, 10));
    assert!(ano(&s.ok(r#"{"prikaz":"stav"}"#), "kinovna"));

    let o = s.ok(r#"{"prikaz":"kn_kategorie","druh":"film"}"#);
    let m = o.kluc("moznosti").unwrap();
    assert_eq!(m.kluc("zanre").unwrap().zapis(), "null", "žánre server v zozname neposiela");
    assert_eq!(
        m.kluc("kvalita").unwrap().zapis(),
        r#"[{"id":"1080p","pocet":40},{"id":"4K","pocet":20},{"id":"HDR","pocet":20}]"#
    );
    assert_eq!(m.kluc("roky").unwrap().zapis(), "[1950,2009]");
    let najdi = |v: &str| kluce(&s.ok(&format!(r#"{{"prikaz":"kn_zoznam",{v}}}"#)), "polozky");
    assert_eq!(najdi(r#""hladat":"ORIGINAL 12""#), ["ff12"], "hľadá aj v pôvodnom názve");
    assert_eq!(najdi(r#""hladat":"tichy majak""#).len(), 2, "film aj seriál, bez diakritiky");
    assert_eq!(najdi(r#""druh":"film","od_roku":2008"#), ["ff58", "ff59"]);
    assert_eq!(najdi(r#""druh":"film","kvalita":["4K"],"do_roku":1953"#), ["ff0", "ff3"]);
    let o = s.ok(r#"{"prikaz":"kn_zoznam","druh":"film","radenie":"nazov","od":0,"pocet":5}"#);
    assert_eq!((kluce(&o, "polozky").len(), cislo(&o, "celkom")), (5, 60));
    assert!(o.kluc("pismena").unwrap().zapis().starts_with(r#"[["B",0]"#));
    let nahodne = |n: u32| {
        let mut v = najdi_nahodne(&s, n);
        v.sort();
        v.dedup();
        v.len()
    };
    assert_eq!((nahodne(20), nahodne(500), nahodne(0)), (20, 20, 1));
    assert!(text(&s.posli(r#"{"prikaz":"kn_zoznam","zvuk":["slk"]}"#), "chyba").contains("zvuku"));
    assert_eq!(s.k.celkom(), od, "doteraz sa server nepýtal");

    // film
    let o = s.ok(r#"{"prikaz":"kn_detail","kluc":"ff12"}"#);
    assert!(ano(&o, "nacitava") && text(o.kluc("titul").unwrap(), "kluc") == "ff12", "hneď aspoň zo zoznamu");
    let o = s.hotove(r#"{"prikaz":"kn_detail","kluc":"ff12"}"#);
    assert_eq!((text(&o, "rezia"), cislo(&o, "dlzka_s")), ("Jana Vymyslená".into(), 7200));
    assert_eq!(o.kluc("obsadenie").unwrap().zapis(), r#"[{"meno":"Adam Skúšobný","postava":"Strážca"}]"#);
    let v = o.kluc("verzie").unwrap().prvky()[0].zapis();
    for x in [
        r#""id":"v1","nazov":"4K","kvalita":"3840 × 2160 · HEVC · HDR10, Dolby Vision""#,
        r#""bajtov":9000000000"#,
        r#"{"id":2,"jazyk":"slk","meno":"Slovenčina","podrobnosti":"5.1 · AC-3","prevod":false}"#,
        r#"{"jazyk":"ces","meno":"Čeština","podrobnosti":"SRT"}"#,
    ] {
        assert!(v.contains(x), "{x}: {v}");
    }

    // seriál: séria, ktorou sa pokračuje, je hneď, iná až po vybratí
    let hotovy_serial = |o: &Json| text(o, "pokracovat") == "ds4.s4-r1-e1";
    let o = s.cakaj(r#"{"prikaz":"kn_detail","kluc":"ss4"}"#, hotovy_serial);
    let serie = |o: &Json| -> Vec<(String, bool, u64)> {
        let v = o.kluc("serie").unwrap().prvky();
        v.iter().map(|s| (text(s, "kluc"), ano(s, "nacitane"), cislo(s, "nepozretych"))).collect()
    };
    let r = |n: u32, ano, x| (format!("rs4.s4-r{n}"), ano, x);
    assert_eq!(serie(&o), [r(1, true, 8), r(2, false, 8), r(3, false, 8)]);
    let o = s.hotove(r#"{"prikaz":"kn_seria","kluc":"rs4.s4-r2"}"#);
    let diel = o.kluc("serie").unwrap().prvky()[0].kluc("diely").unwrap().prvky()[2].clone();
    assert_eq!(
        (text(&diel, "kluc"), text(&diel, "nazov"), cislo(&diel, "cislo")),
        ("ds4.s4-r2-e3".into(), "Diel 3".into(), 3)
    );
    assert_eq!(s.k.pocty(od), BTreeMap::from([("podrobnosti titulu", 2), ("série a diely", 3)]));

    // celá prvá séria je pozretá: hneď v podrobnostiach aj na serveri, pokračuje sa druhou
    s.ok(r#"{"prikaz":"kn_oznac","kluc":"rs4.s4-r1","co":"pozrete","ano":true}"#);
    let o = s.ok(r#"{"prikaz":"kn_detail","kluc":"ss4"}"#);
    assert_eq!((serie(&o)[0].2, text(&o, "pokracovat")), (0, "ds4.s4-r2-e1".into()));
    s.cakaj_server("pozretá séria", |k| k.svet().udaje.get("s4-r1-e8").is_some_and(|u| u.pozrete));

    // obľúbené; čo server odmietne, sa vráti
    s.ok(r#"{"prikaz":"kn_oznac","kluc":"ff12","co":"oblubene","ano":true}"#);
    s.cakaj_server("obľúbené", |k| k.svet().udaje.get("f12").is_some_and(|u| u.oblubene));
    s.k.svet().udaje.entry("f13".into()).or_default().oblubene = true;
    let o = s.cakaj(r#"{"prikaz":"kn_zoznam","moje":"oblubene"}"#, |o| cislo(o, "celkom") == 2);
    assert_eq!(kluce(&o, "polozky"), ["ff12", "ff13"], "aj čo sa označilo na inom zariadení");
    s.k.svet().odmieta = Some(500);
    s.ok(r#"{"prikaz":"kn_oznac","kluc":"ff12","co":"oblubene","ano":false}"#);
    s.cakaj(r#"{"prikaz":"kn_zoznam","moje":"oblubene"}"#, |o| cislo(o, "celkom") == 2);

    // neúspech podrobností: chyba, a server sa znova pýta, až keď to človek chce
    let t = r#"{"prikaz":"kn_detail","kluc":"ff30"}"#;
    let od = Instant::now();
    while s.posli(t).kluc("chyba").is_none() {
        assert!(od.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(10));
    }
    let pred = s.k.celkom();
    for _ in 0..5 {
        assert!(text(&s.posli(t), "chyba").contains("Kinovny"));
    }
    s.k.svet().odmieta = None;
    std::thread::sleep(Duration::from_millis(100));
    // Skúsiť znova hneď po chybe servera na server nejde, inak by ho klikanie dorazilo
    assert!(s.posli(r#"{"prikaz":"kn_detail","kluc":"ff30","znova":true}"#).kluc("chyba").is_some());
    assert_eq!(s.k.celkom(), pred);
    s.zavri();
    s.h = Some(spusti(&s.d));
    s.hotove(t);
    s.uprac();
}

fn najdi_nahodne(s: &Skuska, n: u32) -> Vec<String> {
    kluce(&s.ok(&format!(r#"{{"prikaz":"kn_nahodne","druh":"film","pocet":{n}}}"#)), "polozky")
}

#[test]
fn vlastne_zoznamy() {
    let s = Skuska::nova("zoznamy", 20, 5, 60);
    let zoznamy = |o: &Json| -> Vec<(String, u64)> {
        let v = o.kluc("zoznamy").unwrap().prvky();
        v.iter().map(|z| (text(z, "nazov"), cislo(z, "pocet"))).collect()
    };
    let t = r#"{"prikaz":"kn_zoznamy"}"#;
    assert_eq!(zoznamy(&s.hotove(t)), [("Obľúbené".into(), 0), ("Chcem vidieť".into(), 0)]);
    assert!(s.posli(r#"{"prikaz":"kn_zoznam_uprav","urob":"novy","nazov":" "}"#).kluc("chyba").is_some());
    s.ok(r#"{"prikaz":"kn_zoznam_uprav","urob":"novy","nazov":"Na chatu"}"#);
    s.cakaj(t, |o| zoznamy(o).len() == 3);
    let uprav = |urob: &str, kluc: &str| {
        s.ok(&format!(r#"{{"prikaz":"kn_zoznam_uprav","urob":"{urob}","id":"z1","kluc":"{kluc}"}}"#));
    };
    uprav("pridaj", "ff3");
    uprav("pridaj", "ds2.s2-r1-e2");
    s.cakaj(t, |o| zoznamy(o)[2] == ("Na chatu".into(), 2));
    let o = s.hotove(r#"{"prikaz":"kn_zoznam","zoznam":"z1"}"#);
    let diel = &o.kluc("polozky").unwrap().prvky()[1].clone();
    assert_eq!(kluce(&o, "polozky"), ["ff3", "ds2.s2-r1-e2"]);
    assert_eq!(
        (text(diel, "druh"), text(diel, "serial"), text(diel, "podnazov")),
        ("diel".into(), "ss2".into(), "1. séria, 2. diel · Diel 2".into())
    );
    uprav("odober", "ff3");
    s.cakaj(r#"{"prikaz":"kn_zoznam","zoznam":"z1"}"#, |o| cislo(o, "celkom") == 1);
    // zmeny sa zapíšu aj tu, zoznam sa kvôli nim znova nepýta
    let zoznamov =
        s.k.server.poziadavky().iter().filter(|p| p.metoda == "GET" && p.cesta.contains("list")).count();
    assert_eq!(zoznamov, 2);
    s.ok(r#"{"prikaz":"kn_zoznam_uprav","urob":"zmaz","id":"z1"}"#);
    s.cakaj(t, |o| zoznamy(o).len() == 2);
    s.uprac();
}

/// Po odmietnutí sa minútu na server nejde, film však počká najviac desať sekúnd; platí to aj po reštarte programu.
#[test]
fn po_odmietnuti_ticho() {
    let mut s = Skuska::nova("ticho", 20, 5, 60);
    s.k.svet().subor = Some(kinovna::film());
    s.k.svet().odmieta = Some(429);
    s.ok(r#"{"prikaz":"kn_detail","kluc":"ff1"}"#);
    s.cakaj_server("odmietnutie", |k| k.pocty(0).contains_key("podrobnosti titulu"));
    s.k.svet().odmieta = None;
    std::thread::sleep(Duration::from_millis(100));
    let pred = s.k.celkom();
    for _ in 0..2 {
        for t in [
            r#"{"prikaz":"kn_detail","kluc":"ff2","znova":true}"#,
            r#"{"prikaz":"kn_detail","kluc":"ss1","znova":true}"#,
            r#"{"prikaz":"kn_prehlad","znova":true}"#,
            r#"{"prikaz":"kn_zoznamy","znova":true}"#,
            r#"{"prikaz":"kn_plagaty","kluce":["ff1","ff2","ff3"]}"#,
        ] {
            s.posli(t);
        }
        std::thread::sleep(Duration::from_millis(300));
        assert!(text(&s.posli(r#"{"prikaz":"kn_detail","kluc":"ff2"}"#), "chyba").contains("nestíha"));
        assert_eq!(s.k.celkom(), pred, "{:?}", s.k.pocty(pred));
        s.zavri();
        s.h = Some(spusti(&s.d));
    }
    let d = s.h().otvor(r#"{"druh":"kn_film","kluc":"ff2"}"#.into(), &|| true).unwrap();
    assert_eq!(d.nazov, kinovna::nazov(2));
    drop(d);
    let p = s.ok(r#"{"prikaz":"kn_stav"}"#);
    assert_eq!(cislo(p.kluc("poziadavky").unwrap(), "odmietnute"), 1);
    s.uprac();
}

/// So 16 000 titulmi musí byť odpoveď na každé písmeno hneď.
#[test]
fn velka_kniznica_je_svizna() {
    let mut s = Skuska::nova("svizna", 14_000, 2_000, 60);
    s.zavri();
    let velkost = std::fs::metadata(s.d.join("pamat/kinovna-tituly.txt")).unwrap().len();
    let od = Instant::now();
    s.h = Some(spusti(&s.d));
    s.cakaj(r#"{"prikaz":"kn_stav"}"#, |o| cislo(o, "filmov") == 14_000);
    s.ok(r#"{"prikaz":"kn_zoznam","druh":"film"}"#);
    println!(
        "od spustenia po prvý zoznam {} ms, uložený zoznam {} kB",
        od.elapsed().as_millis(),
        velkost / 1000
    );
    let mut najdlhsie = 0;
    for t in [
        r#"{"prikaz":"kn_zoznam","hladat":"m"}"#,
        r#"{"prikaz":"kn_zoznam","hladat":"majak"}"#,
        r#"{"prikaz":"kn_zoznam","druh":"film","radenie":"nazov"}"#,
        r#"{"prikaz":"kn_zoznam","druh":"film","radenie":"hodnotenie-","kvalita":["4K"]}"#,
        r#"{"prikaz":"kn_zoznam","moje":"rozpozerane"}"#,
        r#"{"prikaz":"kn_kategorie","druh":"film"}"#,
        r#"{"prikaz":"kn_nahodne","pocet":20}"#,
    ] {
        let od = Instant::now();
        s.ok(t);
        let ms = od.elapsed().as_millis();
        println!("{ms} ms  {t}");
        najdlhsie = najdlhsie.max(ms);
    }
    assert!(najdlhsie < 500, "{najdlhsie} ms");
    s.uprac();
}
