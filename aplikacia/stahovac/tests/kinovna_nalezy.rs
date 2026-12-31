//! **Skúšky nálezov nezávislej kontroly motora Kinovne** proti vymyslenému serveru na 127.0.0.1: pokazený, preťažený
//! alebo zlý server a netrpezlivý človek. Každá na kóde spred opravy padala.

#![cfg(not(target_family = "wasm"))]

mod skusobny;

use orchidea_media::json::{self, Json};
use orchidea_media::kontajner::Kontajner;
use orchidea_stahovac::hostitel::Hostitel;
use orchidea_stahovac::prehravanie::{Chvila, Dielo, Zdroj};
use skusobny::karta::{self, CAS, Skuska, text};
use skusobny::kinovna::{self, DLZKA_MS, OBNOVA, TOKEN, Udaj};
use skusobny::{Odpoved, Poziadavka, Server, vysielanie};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Skúšky, ktoré posúvajú hodiny programu ([`CAS`]), idú po jednej.
static HODINY: Mutex<()> = Mutex::new(());

fn otvor(d: &Dielo) -> Result<Box<dyn Kontajner>, String> {
    let Zdroj::Siet(f) = &d.zdroj else { panic!("má byť zo siete") };
    f(None).map_err(|e| e.text)
}

fn plany(s: &Skuska) -> usize {
    s.k.server.poziadavky().iter().filter(|p| p.cesta.ends_with("/playback/plan")).count()
}

/// Štyridsať klikov na Prehrať za sebou: server pripraví len to, na čo ešte niekto čaká.
#[test]
fn plan_len_ked_nan_niekto_caka() {
    let s = Skuska::nova("klikanie", 30, 5, 60);
    let co = r#"{"druh":"kn_film","kluc":"ff5"}"#;
    // človek klikne znova skôr, než server odpovie
    for _ in 0..40 {
        let _ = s.h().otvor(co.into(), &|| false);
    }
    std::thread::sleep(Duration::from_millis(1_800));
    let poslane = plany(&s);
    assert!(poslane <= 2, "{poslane} plánov za 40 zrušených klikov");
    let ukoncene = s.k.server.poziadavky().iter().filter(|p| p.metoda == "DELETE").count();
    assert_eq!(ukoncene, poslane, "prúd, ktorý nikto neotvoril, sa ukončí");
    // ten, kto počká, film dostane
    assert!(s.h().otvor(co.into(), &|| true).is_ok());
    s.uprac();
}

/// Server odmieta a človek klikne štyridsaťkrát počas piatich sekúnd.
#[test]
fn odmietnuty_plan_sa_neopakuje() {
    for stav in [429, 500] {
        let s = Skuska::nova(&format!("odmieta{stav}"), 30, 5, 60);
        s.k.svet().odmieta = Some(stav);
        let mut veta = String::new();
        for _ in 0..40 {
            let od = Instant::now();
            let plati = || od.elapsed() < Duration::from_millis(100);
            veta = s.h().otvor(r#"{"druh":"kn_film","kluc":"ff5"}"#.into(), &plati).unwrap_err().text;
        }
        assert_eq!(plany(&s), 1, "stav {stav}");
        assert!(!veta.is_empty());
        s.uprac();
    }
}

/// Stránka (alebo zaseknutý kláves) posiela Skúsiť znova dookola a server odpovedá chybou.
#[test]
fn chyba_servera_nie_su_stovky_poziadaviek() {
    let s = Skuska::nova("dookola", 300, 20, 60);
    std::thread::sleep(Duration::from_millis(300));
    s.k.svet().odmieta = Some(500);
    let pred = s.k.celkom();
    let od = Instant::now();
    while od.elapsed() < Duration::from_secs(4) {
        for t in [
            r#"{"prikaz":"kn_detail","kluc":"ff3","znova":true}"#,
            r#"{"prikaz":"kn_prehlad","znova":true}"#,
            r#"{"prikaz":"kn_zoznamy","znova":true}"#,
            r#"{"prikaz":"kn_detail","kluc":"ss2","znova":true}"#,
            r#"{"prikaz":"kn_zoznam","moje":"oblubene","znova":true}"#,
        ] {
            let _ = s.posli(t);
        }
    }
    let poslane = s.k.celkom() - pred;
    assert!(poslane <= 6, "{poslane}: {:?}", s.k.pocty(pred));
    // zlyhal len jeden druh otázok; čo server vie, ide ďalej
    s.k.svet().odmieta = None;
    let d = s.h().otvor(r#"{"druh":"kn_film","kluc":"ff5"}"#.into(), &|| true);
    assert!(d.is_ok(), "film sa pustí hneď");
    drop(d);
    s.uprac();
}

/// Priečinok programu sa nedá zapisovať: reštart by počty vynuloval, preto platí len desatina stropu a človek to vie.
#[test]
fn bez_zapisu_na_disk_sa_pyta_menej() {
    let mut s = Skuska::nova("pocitadlo", 60, 5, 60);
    s.zavri();
    let c = s.d.join("pamat/kinovna-poziadavky.txt");
    let _ = std::fs::remove_file(&c);
    // namiesto súboru priečinok: zápis ani premenovanie neprejde
    std::fs::create_dir_all(c.join("x")).unwrap();
    s.h = Some(karta::spusti(&s.d));
    for i in 0..60 {
        let _ = s.posli(&format!(r#"{{"prikaz":"kn_detail","kluc":"ff{i}"}}"#));
    }
    std::thread::sleep(Duration::from_millis(800));
    assert_eq!(s.k.pocty(0)["podrobnosti titulu"], 30);
    let o = s.ok(r#"{"prikaz":"kn_stav"}"#);
    assert!(text(&o, "sprava").contains("Uvoľni miesto na disku"), "{}", o.zapis());
    s.uprac();
}

/// Film rozpozeraný na krabičke: počítač to po otvorení podrobností ukáže, hoci ich má uložené. Jedna otázka na jedno
/// otvorenie, nie na každé prekreslenie stránky.
#[test]
fn miesto_z_krabicky_po_otvoreni() {
    let mut s = Skuska::nova("miesto", 30, 5, 60);
    let film = r#"{"prikaz":"kn_detail","kluc":"ff5"}"#;
    let serial = r#"{"prikaz":"kn_detail","kluc":"ss2"}"#;
    let pokracuje = |o: &Json, diel: &str| text(o, "pokracovat") == diel;
    s.hotove(film);
    s.cakaj(serial, |o| pokracuje(o, "ds2.s2-r1-e1"));
    s.zavri();
    // odpovede sú o dvadsať minút staršie
    for e in std::fs::read_dir(s.d.join("pamat/kinovna")).unwrap().flatten() {
        let t = std::fs::read_to_string(e.path()).unwrap();
        let mut j = json::rozober(t.as_bytes()).unwrap();
        let Json::Objekt(v) = &mut j else { panic!("{t}") };
        let kedy = v.iter_mut().find(|x| x.0 == "kedy").unwrap();
        kedy.1 = (kedy.1.cele().unwrap() - 1_200).into();
        std::fs::write(e.path(), j.zapis()).unwrap();
    }
    s.k.svet().udaje.insert("f5".into(), Udaj { miesto_ms: DLZKA_MS / 2, ..Default::default() });
    s.k.svet().udaje.insert("s2-r1-e1".into(), Udaj { pozrete: true, ..Default::default() });
    s.h = Some(karta::spusti(&s.d));
    let pred = s.k.celkom();
    let podiel = |o: &Json| o.kluc("rozpozerane").and_then(Json::desatinne);
    s.cakaj(film, |o| podiel(o) == Some(0.5));
    s.cakaj(serial, |o| pokracuje(o, "ds2.s2-r1-e2"));
    for _ in 0..50 {
        s.ok(film);
        s.ok(serial);
    }
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(kinovna::spocitaj(&s.k.pocty(pred)), "podrobnosti titulu 1, série a diely 1");
    s.uprac();
}

/// Po odpojení nesmie na disku ostať ani zápis, ktorý prerušil pád programu; keď sa server o odpojení nedozvie, povie
/// sa to človeku.
#[test]
fn po_odpojeni_nic_neostane() {
    for server_ide in [true, false] {
        let s = Skuska::nova(&format!("odpojit{server_ide}"), 30, 5, 60);
        s.hotove(r#"{"prikaz":"kn_detail","kluc":"ff5"}"#);
        let o = s.ok(r#"{"prikaz":"kn_zoznam","druh":"film","pocet":5}"#);
        s.plagaty(&o, "polozky", "plagat");
        std::fs::write(s.d.join("pamat/kinovna-tituly.nove"), kinovna::nazov(5)).unwrap();
        s.k.svet().neodhlasi = !server_ide;
        s.ok(r#"{"prikaz":"kn_odpoj"}"#);
        s.cakaj(r#"{"prikaz":"kn_stav"}"#, |o| text(o, "stav") == "nepripojene");
        let ostalo: Vec<String> = (std::fs::read_dir(s.d.join("pamat")).unwrap().flatten())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("kinovna") && n != "kinovna-poziadavky.txt")
            .collect();
        assert!(ostalo.is_empty(), "{ostalo:?}");
        std::thread::sleep(Duration::from_millis(200));
        let oznamy = karta::oznamy(&s.d);
        assert_eq!(oznamy.contains("server však neodpovedal"), !server_ide, "{oznamy}");
        s.uprac();
    }
}

/// Server pri diele neuviedol seriál: ďalší diel sa pustí aj tak a názov povie server.
#[test]
fn diel_bez_serialu() {
    let s = Skuska::nova("bezserialu", 5, 6, 60);
    s.k.svet().subor = Some(kinovna::film());
    let d = s.h().otvor(r#"{"druh":"kn_diel","kluc":"d.s4-r1-e2"}"#.into(), &|| true).unwrap();
    let nazvy = (d.nazov.clone(), d.podnazov.clone().unwrap());
    assert_eq!(nazvy, (kinovna::nazov(4), "1. séria, 2. diel · Diel 2".into()));
    assert!(otvor(&d).is_ok());
    drop(d);
    s.uprac();
}

/// Posun počas hrania je hranie, nie pauza. Skok na koniec nie je pozretie, dopozeranie záveru áno.
#[test]
fn posun_a_skok_na_koniec() {
    let _hodiny = HODINY.lock();
    let s = Skuska::nova("skok", 30, 5, 60);
    s.k.svet().subor = Some(kinovna::film());
    let d = s.h().otvor(r#"{"druh":"kn_film","kluc":"ff5"}"#.into(), &|| true).unwrap();
    let k = otvor(&d).unwrap();
    let hlasene = |n: usize| {
        s.cakaj_server("hlásenie", |k| k.svet().priebeh.len() >= n);
        s.k.svet().priebeh.iter().map(|p| (p.1.clone(), p.2 / 60_000)).collect::<Vec<_>>()
    };
    let kde = |o_s: i64, min: u64, chvila| {
        CAS.fetch_add(o_s, Ordering::SeqCst);
        d.pozeranie.miesto(min * 60_000, Some(DLZKA_MS), chvila);
    };
    hlasene(1);
    kde(600, 10, Chvila::Hra);
    hlasene(2);
    kde(20, 30, Chvila::Posun);
    assert_eq!(hlasene(3)[2], ("progress".into(), 30));
    // na konci film dohrá sám; server má vedieť o mieste pred skokom
    kde(20, 119, Chvila::Posun);
    assert_eq!(hlasene(4)[3], ("progress".into(), 30));
    kde(60, 120, Chvila::Stoji);
    assert_eq!(hlasene(5)[4], ("pause".into(), 30));
    drop((k, d));
    hlasene(6);
    assert!(!s.k.svet().udaje["f5"].pozrete);
    s.uprac();
}

/// Server práve odmietol inú otázku: titulky, ktoré si človek vybral, prídu o chvíľu samy.
#[test]
fn titulky_pockaju_na_server() {
    let s = Skuska::nova("titulky", 30, 5, 60);
    s.k.svet().subor = Some(kinovna::film());
    let d = s.h().otvor(r#"{"druh":"kn_film","kluc":"ff5"}"#.into(), &|| true).unwrap();
    let k = otvor(&d).unwrap();
    s.cakaj_server("začiatok", |k| !k.svet().priebeh.is_empty());
    s.k.svet().odmieta = Some(429);
    s.ok(r#"{"prikaz":"kn_detail","kluc":"ff9"}"#);
    s.cakaj_server("odmietnutie", |k| k.pocty(0).contains_key("podrobnosti titulu"));
    s.k.svet().odmieta = None;
    std::thread::sleep(Duration::from_millis(100));
    let od = Instant::now();
    d.pozeranie.titulky(3);
    s.cakaj_server("titulky", |k| k.pocty(0).contains_key("titulky"));
    assert!(od.elapsed() > Duration::from_secs(5), "server si vypýtal pokoj");
    drop((k, d));
    s.uprac();
}

/// Prúd, ktorý server pripravuje, sa hlási do minúty; súbor bez zmeny zriedkavejšie.
#[test]
fn hlasenie_pri_hls_do_minuty() {
    let _hodiny = HODINY.lock();
    for (hls, cakane) in [(true, 1 + 10), (false, 1 + 5)] {
        let s = Skuska::nova(&format!("tep{hls}"), 30, 5, 60);
        s.k.svet().subor = (!hls).then(kinovna::film);
        let d = s.h().otvor(r#"{"druh":"kn_film","kluc":"ff5"}"#.into(), &|| true).unwrap();
        let k = otvor(&d).unwrap();
        s.cakaj_server("začiatok", |k| !k.svet().priebeh.is_empty());
        // prehrávač sa ozve raz za minútu
        for min in 1..=10 {
            CAS.fetch_add(60, Ordering::SeqCst);
            d.pozeranie.miesto(min * 60_000, Some(DLZKA_MS), Chvila::Hra);
            std::thread::sleep(Duration::from_millis(30));
        }
        assert_eq!(s.k.svet().priebeh.len(), cakane, "HLS {hls}");
        drop((k, d));
        s.uprac();
    }
}

/// Stránka dostane len obrázky, ktoré ešte nemá, a priveľké sa neuložia ani nepýtajú dookola.
#[test]
fn plagaty_len_nove_a_rozumne_velke() {
    let s = Skuska::nova("plagaty", 30, 5, 60);
    let plagaty = |kluce: &str, mam: &str| {
        s.ok(&format!(r#"{{"prikaz":"kn_plagaty","tvar":"plagat","kluce":[{kluce}],"mam":[{mam}]}}"#))
    };
    let mien = |o: Json| if let Json::Objekt(v) = o { v.into_iter().map(|x| x.0).collect() } else { vec![] };
    let od = Instant::now();
    while mien(plagaty(r#""ff1","ff2""#, "")).len() < 2 {
        assert!(od.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(mien(plagaty(r#""ff1","ff2""#, r#""ff1""#)), ["ff2"]);
    let pred = s.k.celkom();
    // 30 000 × 30 000 bodov je v pamäti 3,6 GB; druhý má dva megabajty údajov
    for (kluc, telo) in
        [("ff3", kinovna::png(30_000, 30_000)), ("ff4", [kinovna::png(320, 480), vec![0; 2 << 20]].concat())]
    {
        s.k.svet().obrazok = Some(telo);
        for _ in 0..30 {
            assert!(mien(plagaty(&format!(r#""{kluc}""#), "")).is_empty());
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    assert_eq!(kinovna::spocitaj(&s.k.pocty(pred)), "obrázok 2");
    s.uprac();
}

/// Tiky procesora (100 za sekundu), ktoré doteraz minulo vlákno Kinovny.
#[cfg(target_os = "linux")]
fn tiky_vlakna() -> u64 {
    let cislo = |c: &std::path::Path| {
        let t = std::fs::read_to_string(c.join("stat")).ok()?;
        let p: Vec<u64> =
            t.rsplit_once(')')?.1.split_whitespace().skip(11).take(2).flat_map(str::parse).collect();
        Some(p.iter().sum::<u64>())
    };
    let vlakna = std::fs::read_dir("/proc/self/task").unwrap().flatten().map(|e| e.path());
    let nase = |c: &PathBuf| std::fs::read_to_string(c.join("comm")).is_ok_and(|m| m.trim() == "kinovna");
    vlakna.filter(nase).filter_map(|c| cislo(&c)).sum()
}

/// Kinovna odpojená počas filmu: vlákno po piatich minútach točilo celé jadro procesora naprázdno. Rýchlu skúšku toho
/// istého má `vlakno.rs`.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "trvá päť minút"]
fn odpojena_kinovna_nezohrieva_procesor() {
    let s = Skuska::nova("tocenie", 30, 5, 60);
    s.k.svet().subor = Some(kinovna::film());
    let d = s.h().otvor(r#"{"druh":"kn_film","kluc":"ff5"}"#.into(), &|| true).unwrap();
    let k = otvor(&d).unwrap();
    s.ok(r#"{"prikaz":"kn_odpoj"}"#);
    s.cakaj(r#"{"prikaz":"kn_stav"}"#, |o| text(o, "stav") == "nepripojene");
    drop((k, d));
    std::thread::sleep(Duration::from_millis(500));
    let _ = s.posli(r#"{"prikaz":"nastav","kluc":"kinovna_filmy","hodnota":"0"}"#);
    std::thread::sleep(Duration::from_secs(301));
    let pred = tiky_vlakna();
    std::thread::sleep(Duration::from_secs(5));
    let tikov = tiky_vlakna() - pred;
    assert!(tikov < 25, "{tikov} tikov za 5 s");
    s.uprac();
}

// ---------------------------------------------------------------------------------------- zlý server

#[derive(Default)]
struct Zly {
    /// adresa plagátu filmu f0
    plagat: String,
    /// zoznamy HLS sú prvých toľko sekúnd prázdne
    hls_prazdne_s: u64,
    hls_od: Option<Instant>,
    /// prístupový token už neplatí (401) a obnova odpovie týmto stavom
    obnova_stav: Option<u16>,
}

fn zly_server(z: Arc<Mutex<Zly>>) -> Server {
    Server::viac_spojeni(move |p: &Poziadavka, _| {
        let bez_tela = |stav| Odpoved { stav, ..Odpoved::default() };
        let c = p.cesta.strip_prefix("/api/v1/").unwrap_or(&p.cesta).to_string();
        let useky: Vec<&str> = c.split('/').collect();
        let mut z = z.lock().unwrap();
        if let Some(stav) = z.obnova_stav {
            return bez_tela(if useky.as_slice() == ["auth", "refresh"] { stav } else { 401 });
        }
        match (p.metoda.as_str(), useky.as_slice()) {
            (_, ["auth", "refresh"]) => Odpoved::json(&format!(
                r#"{{"access_token":"{TOKEN}","refresh_token":"{OBNOVA}","expires_in":36000}}"#
            )),
            (_, ["auth", ..]) => bez_tela(204),
            ("GET", ["setup"]) => Odpoved::json(r#"{"image_widths":[160,320,480,1280]}"#),
            ("GET", ["home"]) => Odpoved::json(r#"{"version":"1","blocks":[],"items":{}}"#),
            ("GET", ["me", "lists"]) => Odpoved::json("[]"),
            ("GET", ["items"]) => {
                let film = format!(
                    r#"{{"id":"f0","available":true,"user_data":{{}},"kind":"movie","title":"Zly film","year":2000,"images":{{"poster":"{}"}}}}"#,
                    z.plagat
                );
                let serial = r#"{"id":"s0","available":true,"user_data":{},"kind":"series","title":"Zly serial","year":2001}"#;
                let v = match p.otazka.get("kind").map(String::as_str) {
                    Some("movie") => film,
                    Some("series") => serial.to_string(),
                    _ => format!("{film},{serial}"),
                };
                Odpoved::json(&format!(r#"{{"items":[{v}],"next_cursor":null}}"#))
            }
            ("GET", ["items", id]) => Odpoved::json(&format!(
                r#"{{"id":"{id}","available":true,"user_data":{{}},"kind":"{}","title":"Zly titul","overview":"x","genres":["Krimi"]}}"#,
                if id.starts_with('s') { "series" } else { "movie" }
            )),
            // séria, ktorá je sama sebe dieťaťom
            ("GET", ["items", id, "children"]) => Odpoved::json(&format!(
                r#"[{{"id":"{id}","available":true,"user_data":{{}},"kind":"season","title":"Seria 1","season_number":1,"series_id":"{id}"}}]"#
            )),
            ("POST", ["playback", "plan"]) => Odpoved::json(&format!(
                r#"{{"method":"remux","url":"/api/v1/hls/r1/hlavny.m3u8?sig=x","container":"ts","session_id":"r1","stream_offset_ms":0,"duration_ms":{DLZKA_MS},"resume_ms":0}}"#
            )),
            ("PUT", ["playback", "progress"]) => Odpoved::json("{}"),
            ("DELETE", ["hls", _]) | (_, ["items", _, "watched"]) => bez_tela(204),
            ("GET", ["hls", r, "hlavny.m3u8"]) => {
                Odpoved { telo: vysielanie::hlavny(&format!("/api/v1/hls/{r}")), ..bez_tela(200) }
            }
            ("GET", ["hls", ..]) => {
                let od = *z.hls_od.get_or_insert_with(Instant::now);
                let prazdne = od.elapsed() < Duration::from_secs(z.hls_prazdne_s);
                match vysielanie::hls(&c, None).map(String::from_utf8) {
                    Some(Ok(t)) if t.starts_with("#EXTM3U") => {
                        let t = if prazdne {
                            "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-PLAYLIST-TYPE:EVENT\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:0\n".to_string()
                        } else {
                            let t = t.replace("\n/hls/", "\n/api/v1/hls/x/");
                            t.replacen('\n', "\n#EXT-X-PLAYLIST-TYPE:EVENT\n", 1)
                        };
                        Odpoved { telo: t.into_bytes(), ..bez_tela(200) }
                    }
                    Some(Ok(t)) => Odpoved { telo: t.into_bytes(), ..bez_tela(200) },
                    Some(Err(e)) => Odpoved { telo: e.into_bytes(), ..bez_tela(200) },
                    None => bez_tela(404),
                }
            }
            _ => bez_tela(404),
        }
    })
}

fn program(meno: &str, server: &Server) -> (PathBuf, Hostitel) {
    let d = std::env::temp_dir().join(format!("orchidea-nalezy-{meno}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let nastavenia = format!("priecinok={0}\nna_stiahnutie={0}\n", d.join("videa").display());
    std::fs::write(d.join("nastavenia.txt"), nastavenia).unwrap();
    kinovna::sparuj(&d, &server.adresa());
    let h = karta::spusti(&d);
    (d, h)
}

fn prikaz(h: &Hostitel, t: &str) -> Json {
    json::rozober(h.prikaz(t.into()).as_bytes()).unwrap()
}

fn cakaj_na(h: &Hostitel, t: &str, f: impl Fn(&Json) -> bool) -> Json {
    let od = Instant::now();
    loop {
        let o = prikaz(h, t);
        if f(&o) {
            return o;
        }
        assert!(od.elapsed() < Duration::from_secs(30), "{t}: {}", o.zapis());
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn celkom(o: &Json) -> u64 {
    o.kluc("ok").and_then(|o| o.kluc("celkom")).and_then(Json::cele).unwrap_or(0)
}

/// Séria, ktorá je sama sebe dieťaťom, a Označiť ako pozreté: program na tom padal.
#[test]
fn seria_sama_v_sebe() {
    let server = zly_server(Arc::default());
    let (d, h) = program("cyklus", &server);
    cakaj_na(&h, r#"{"prikaz":"kn_zoznam","druh":"serial"}"#, |o| celkom(o) >= 1);
    let detail = r#"{"prikaz":"kn_detail","kluc":"ss0"}"#;
    cakaj_na(&h, detail, |o| {
        o.kluc("ok").and_then(|o| o.kluc("nacitava")).and_then(Json::logicka) == Some(false)
    });
    std::thread::sleep(Duration::from_millis(300));
    let o = prikaz(&h, r#"{"prikaz":"kn_oznac","kluc":"ss0","co":"pozrete","ano":true}"#);
    assert!(o.kluc("ok").is_some(), "{}", o.zapis());
    let pozrete = |o: &Json| o.kluc("ok").and_then(|o| o.kluc("pozrete")).and_then(Json::logicka);
    assert_eq!(pozrete(&prikaz(&h, detail)), Some(true));
    h.ukonci();
    let _ = std::fs::remove_dir_all(&d);
}

/// Token vypršal práve vtedy, keď sa server reštartuje a sprostredkovateľ pred ním odpovedá 502.
#[test]
fn restart_servera_program_neodhlasi() {
    let z = Arc::new(Mutex::new(Zly { plagat: "/api/v1/images/p".into(), ..Zly::default() }));
    let server = zly_server(z.clone());
    let (d, h) = program("o502", &server);
    cakaj_na(&h, r#"{"prikaz":"kn_zoznam"}"#, |o| celkom(o) == 2);
    z.lock().unwrap().obnova_stav = Some(502);
    let pred = server.poziadavky().len();
    for _ in 0..20 {
        let _ = prikaz(&h, r#"{"prikaz":"kn_detail","kluc":"ff0","znova":true}"#);
        let _ = prikaz(&h, r#"{"prikaz":"kn_prehlad","znova":true}"#);
        std::thread::sleep(Duration::from_millis(50));
    }
    z.lock().unwrap().obnova_stav = None;
    let o = prikaz(&h, r#"{"prikaz":"kn_stav"}"#).zapis();
    assert!(o.contains(r#""stav":"pripojene""#) && o.contains(r#""filmov":1"#), "{o}");
    let poslane: Vec<String> = server.poziadavky()[pred..].iter().map(|p| p.cesta.clone()).collect();
    assert!(poslane.len() <= 3, "obnova raz, každá otázka raz: {poslane:?}");
    assert!((kinovna::ulozisko().nacitaj)(&d, "token-kinovna").is_some());
    h.ukonci();
    let _ = std::fs::remove_dir_all(&d);
}

/// Server začne posielať úseky HLS až po piatich sekundách (pomalý prevod); predtým sa film po štyroch vzdal.
#[test]
fn pomaly_prevod_sa_pocka() {
    let z = Zly { plagat: "/api/v1/images/p".into(), hls_prazdne_s: 5, ..Zly::default() };
    let server = zly_server(Arc::new(Mutex::new(z)));
    let (d, h) = program("hls5", &server);
    cakaj_na(&h, r#"{"prikaz":"kn_zoznam","druh":"film"}"#, |o| celkom(o) >= 1);
    let dielo = h.otvor(r#"{"druh":"kn_film","kluc":"ff0"}"#.into(), &|| true).unwrap();
    let mut k = otvor(&dielo).unwrap();
    let od = Instant::now();
    while k.dalsi_paket().unwrap().is_none() {
        assert!(od.elapsed() < Duration::from_secs(10), "paket neprišiel");
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(k);
    drop(dielo);
    h.ukonci();
    let na = |koniec: &str| server.poziadavky().iter().filter(|p| p.cesta.ends_with(koniec)).count();
    assert_eq!(na("/playback/plan"), 1);
    let zoznamov =
        server.poziadavky().into_iter().filter(|p| p.cesta.contains("/hls/") && p.cesta.ends_with(".m3u8"));
    assert!(zoznamov.count() <= 10, "na nepripravený zoznam sa pýta čoraz redšie");
    let _ = std::fs::remove_dir_all(&d);
}

// ------------------------------------------------------------------------------------ koľko ostáva do stropu

/// Najnáročnejší večer, aký si vieme predstaviť: tridsať skokov vo filme, ktorý server prevádza, šestnásť krátkych
/// dielov za sebou, desať zobudení počítača uprostred dielu, šesťdesiat otvorených titulov a dlhé prezeranie. Človek
/// nesmie na strop naraziť ani raz; čísla vypíše `--nocapture`.
#[test]
#[ignore = "trvá dve minúty"]
fn narocny_vecer_ma_od_stropu_daleko() {
    let _hodiny = HODINY.lock();
    let s = Skuska::nova("narocny", 400, 40, 60);
    s.cakaj(r#"{"prikaz":"kn_prehlad"}"#, |o| !karta::ano(o, "nacitava"));
    let paket = |k: &mut Box<dyn Kontajner>| {
        let od = Instant::now();
        while k.dalsi_paket().unwrap().is_none() {
            assert!(od.elapsed() < Duration::from_secs(12), "človek čakal pridlho");
            std::thread::sleep(Duration::from_millis(3));
        }
        od.elapsed()
    };
    // prezeranie: 400 plagátov, 60 otvorených titulov
    for od in (0..400).step_by(40) {
        let o = s.ok(&format!(r#"{{"prikaz":"kn_zoznam","druh":"film","od":{od},"pocet":40}}"#));
        s.plagaty(&o, "polozky", "plagat");
    }
    for i in 0..60 {
        s.hotove(&format!(r#"{{"prikaz":"kn_detail","kluc":"ff{i}"}}"#));
    }
    // film cez HLS, človek hľadá scénu: tridsať skokov, medzi nimi sa vždy chvíľu pozerá
    let mut najdlhsie = Duration::ZERO;
    let d = s.h().otvor(r#"{"druh":"kn_film","kluc":"ff70"}"#.into(), &|| true).unwrap();
    let mut k = otvor(&d).unwrap();
    for i in 0..30i64 {
        let kam = 200 + (i * 7 % 30) * 200;
        k.posun(kam * 1_000_000_000, orchidea_media::kontajner::Posun::Presny).unwrap();
        najdlhsie = najdlhsie.max(paket(&mut k));
        CAS.fetch_add(60, Ordering::SeqCst);
        d.pozeranie.miesto(kam.unsigned_abs() * 1000, Some(DLZKA_MS), Chvila::Posun);
        std::thread::sleep(Duration::from_millis(500));
    }
    drop((k, d));
    // šestnásť dvadsaťminútových dielov, súbor bez zmeny; počítač pri desiatich zaspí a podpísaná adresa vyprší
    s.k.svet().subor = Some(kinovna::film());
    for i in 0..16 {
        let co = format!(r#"{{"druh":"kn_diel","kluc":"ds4.s4-r{}-e{}"}}"#, i / 8 + 1, i % 8 + 1);
        let d = s.h().otvor(co, &|| true).unwrap();
        let mut k = otvor(&d).unwrap();
        paket(&mut k);
        if i < 10 {
            s.k.svet().podpis_prudu += 1;
            k.posun(48_000_000_000, orchidea_media::kontajner::Posun::Presny).unwrap();
            paket(&mut k);
        }
        for min in 1..=20 {
            CAS.fetch_add(60, Ordering::SeqCst);
            d.pozeranie.miesto(min * 60_000, Some(20 * 60_000), Chvila::Hra);
            std::thread::sleep(Duration::from_millis(5));
        }
        drop((k, d));
    }
    std::thread::sleep(Duration::from_millis(500));
    let p = s.ok(r#"{"prikaz":"kn_stav"}"#).kluc("poziadavky").cloned().unwrap();
    println!("náročný večer: {}; najdlhšie čakanie po skoku {} ms", p.zapis(), najdlhsie.as_millis());
    assert!(najdlhsie < Duration::from_secs(3), "{najdlhsie:?}");
    for (druh, strop) in
        [("zoznam", 200), ("podrobnosti", 300), ("obrazky", 3_000), ("prehravanie", 600), ("miesto", 3_000)]
    {
        assert!(karta::cislo(&p, druh) * 3 <= strop, "{druh}: {}", p.zapis());
    }
    s.uprac();
}

/// Koľko dostane server v najhoršom prípade; čísla vypíše `--nocapture`.
#[test]
#[ignore = "meranie, trvá minútu"]
fn najhorsi_pripad() {
    let prikazy = [
        r#"{"prikaz":"kn_detail","kluc":"ff3","znova":true}"#,
        r#"{"prikaz":"kn_prehlad","znova":true}"#,
        r#"{"prikaz":"kn_zoznamy","znova":true}"#,
        r#"{"prikaz":"kn_detail","kluc":"ss2","znova":true}"#,
        r#"{"prikaz":"kn_zoznam","moje":"oblubene","znova":true}"#,
    ];
    for stav in [500, 429] {
        let s = Skuska::nova(&format!("najhorsi{stav}"), 300, 20, 60);
        std::thread::sleep(Duration::from_millis(300));
        s.k.svet().odmieta = Some(stav);
        let (pred, od) = (s.k.celkom(), Instant::now());
        while od.elapsed() < Duration::from_secs(8) {
            prikazy.iter().for_each(|t| drop(s.posli(t)));
        }
        println!("server stále {stav}, stránka dookola 8 s: {}", kinovna::spocitaj(&s.k.pocty(pred)));
        let (pred, od) = (s.k.celkom(), Instant::now());
        for _ in 0..40 {
            let klik = Instant::now();
            let plati = || klik.elapsed() < Duration::from_millis(500);
            let _ = s.h().otvor(r#"{"druh":"kn_film","kluc":"ff5"}"#.into(), &plati);
            std::thread::sleep(Duration::from_millis(500).saturating_sub(klik.elapsed()));
        }
        let trvalo = od.elapsed().as_secs();
        println!("server stále {stav}, 40 klikov za {trvalo} s: {}", kinovna::spocitaj(&s.k.pocty(pred)));
        s.uprac();
    }
    let s = Skuska::nova("klikov", 300, 20, 60);
    let (pred, od) = (s.k.celkom(), Instant::now());
    for _ in 0..40 {
        let klik = Instant::now();
        let _ = s.h().otvor(r#"{"druh":"kn_film","kluc":"ff5"}"#.into(), &|| {
            klik.elapsed() < Duration::from_millis(50)
        });
    }
    std::thread::sleep(Duration::from_secs(2));
    let trvalo = od.elapsed().as_secs();
    println!("zdravý server, 40 klikov za {trvalo} s: {}", kinovna::spocitaj(&s.k.pocty(pred)));
    s.uprac();
}
