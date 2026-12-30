//! **Značka „Máš v Kinovni“** od spárovania po TV program, proti dvom vymysleným serverom na 127.0.0.1 (IPTV
//! a Kinovna): kód na potvrdenie, zoznam titulov raz, značky pri filme a seriáli, vypínače, ďalšie spustenie bez
//! jedinej požiadavky, odhlásenie. Tokeny sa nikdy nevrátia rozhraniu ani nezapíšu do súboru.

#![cfg(not(target_family = "wasm"))]

mod skusobny;

use orchidea_media::json::{self, Json};
use orchidea_stahovac::rad::stahovac_siete;
use orchidea_stahovac::riadenie::{Prostredie, Riadenie};
use orchidea_stahovac::tajne::UloziskoTajnych;
use orchidea_stahovac::ucet::Ucet;
use skusobny::{HESLO, MENO, Odpoved, Poziadavka, Server, T, den, sluzba};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const TOKEN: &str = "pristupovy-token";
const OBNOVA: &str = "obnovovaci-token";

static TAJNE: Mutex<Vec<(PathBuf, String, String)>> = Mutex::new(Vec::new());

fn ulozisko() -> UloziskoTajnych {
    fn zmaz(p: &Path, m: &str) {
        TAJNE.lock().unwrap().retain(|x| (x.0.as_path(), x.1.as_str()) != (p, m));
    }
    UloziskoTajnych {
        uloz: |p, m, h| {
            zmaz(p, m);
            TAJNE.lock().unwrap().push((p.into(), m.into(), h.into()));
            Ok(())
        },
        nacitaj: |p, m| TAJNE.lock().unwrap().iter().find(|x| x.0 == p && x.1 == m).map(|x| x.2.clone()),
        zmaz: |p, m| {
            zmaz(p, m);
            Ok(())
        },
    }
}

fn iptv(p: &Poziadavka, i: usize) -> Odpoved {
    if p.akcia() != Some("get_simple_data_table") {
        return sluzba(p, i);
    }
    let vcera = den(2026, 12, 25);
    let r = |h: i64, min: i64, nazov: &str, opis: &str| {
        let od = vcera + h * 3600;
        format!(
            r#"{{"title":"{nazov}","description":"{opis}","start_timestamp":"{od}","stop_timestamp":"{}","has_archive":1}}"#,
            od + min * 60
        )
    };
    let v = [
        r(17, 110, "Brezový háj", "Romantická komédia, USA (2015). Hrajú: A. Lipka"),
        r(19, 50, "Lipka a Javor IV (12)", "Seriál, Česko (2024)."),
        r(20, 105, "Brezový háj", "Vojnová dráma, USA (1961). Hrajú: B. Dubová"),
    ];
    Odpoved::json(&format!(r#"{{"epg_listings":[{}]}}"#, v.join(",")))
}

fn cakaj(co: &str, mut f: impl FnMut() -> bool) {
    let od = Instant::now();
    while !f() {
        assert!(od.elapsed() < Duration::from_secs(30), "čakanie: {co}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn ok(r: &mut Riadenie, t: &str) -> Json {
    r.spracuj();
    let o = r.most(t);
    assert!(![TOKEN, OBNOVA, HESLO].iter().any(|x| o.contains(x)), "tajný údaj: {o}");
    let j = json::rozober(o.as_bytes()).unwrap();
    assert!(j.kluc("chyba").is_none(), "{t}: {o}");
    j.kluc("ok").cloned().unwrap()
}

fn kinovna(r: &mut Riadenie) -> String {
    ok(r, r#"{"prikaz":"nastavenia"}"#).kluc("kinovna").unwrap().zapis()
}

/// Značky relácií včerajška v poradí vysielania.
fn znacky(r: &mut Riadenie) -> Vec<String> {
    let p = ok(r, r#"{"prikaz":"program","stanice":["x42"],"den":-1}"#);
    let s = &p.kluc("stanice").unwrap().prvky()[0].clone();
    let Some(v) = s.kluc("relacie") else { return Vec::new() };
    v.prvky().iter().map(|x| x.kluc("kinovna").and_then(Json::text).unwrap_or_default()).collect()
}

#[test]
fn od_sparovania_po_znacky() {
    let schvalene = Arc::new(AtomicBool::new(false));
    let s = schvalene.clone();
    let server = Server::spusti(move |p, _| match p.cesta.as_str() {
        "/api/v1/auth/pair/start" => Odpoved::json(r#"{"code":"LIPA-42","expires_in":600,"interval":1}"#),
        "/api/v1/auth/pair/poll" if s.load(Ordering::SeqCst) => Odpoved::json(&format!(
            r#"{{"access_token":"{TOKEN}","refresh_token":"{OBNOVA}","expires_in":3600,"device_id":"d1"}}"#
        )),
        "/api/v1/auth/pair/poll" => Odpoved::json(r#"{"status":"pending"}"#),
        "/api/v1/items" => {
            let v = match p.otazka.get("kind").map(String::as_str) {
                Some("movie") => {
                    r#"{"id":"1","kind":"movie","title":"Brezový háj","year":2015,"available":true},
                    {"id":"2","kind":"movie","title":"Brezový háj II","year":2018,"available":false}"#
                }
                Some("series") => {
                    r#"{"id":"3","kind":"series","title":"Lipka a Javor","year":2019,"available":true}"#
                }
                x => panic!("nečakaný druh {x:?}"),
            };
            Odpoved::json(&format!(r#"{{"items":[{v}],"next_cursor":null}}"#))
        }
        "/api/v1/auth/logout" => Odpoved { stav: 204, ..Odpoved::default() },
        x => panic!("nečakaná požiadavka {x}"),
    });
    let zoznamy = || server.poziadavky().iter().filter(|p| p.cesta == "/api/v1/items").count();

    let xtream = Server::spusti(iptv);
    let app = std::env::temp_dir().join(format!("orchidea-kinovna-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&app);
    std::fs::create_dir_all(&app).unwrap();
    let nastavenia = format!("priecinok={0}\nna_stiahnutie={0}\n", app.join("videa").display());
    std::fs::write(app.join("nastavenia.txt"), nastavenia).unwrap();
    let spusti = || {
        let p = Prostredie {
            priecinok: app.clone(),
            ucet: Some(Ucet::novy(&xtream.adresa(), MENO, HESLO).unwrap()),
            hodiny: || T,
            pasmo_min: 60,
            uloz_ucet: |_, _| Ok(()),
            stahovac: stahovac_siete(),
            vyber_priecinka: false,
            tajne: ulozisko(),
            ucty: skusobny::ulozisko_uctov(),
            verejne: skusobny::bez_stranok(),
            testovaci: false,
        };
        let mut r = Riadenie::nova(p, Arc::new(|| {}));
        r.zapni_pc(None);
        cakaj("stanice", || {
            ok(&mut r, r#"{"prikaz":"stav"}"#).kluc("stanice").and_then(Json::logicka) == Some(true)
        });
        cakaj("program", || znacky(&mut r).len() == 3);
        r
    };

    // bez spárovania žiadna značka a žiadna požiadavka
    let mut r = spusti();
    assert_eq!(znacky(&mut r), ["", "", ""]);
    assert!(server.poziadavky().is_empty());

    // zlá adresa; potom kód a jeho potvrdenie na serveri
    assert!(r.most(r#"{"prikaz":"kinovna_sparuj","adresa":"  "}"#).contains("chyba"));
    ok(&mut r, &format!(r#"{{"prikaz":"kinovna_sparuj","adresa":"{}"}}"#, server.adresa()));
    cakaj("kód", || kinovna(&mut r).contains(r#""kod":"LIPA-42""#));
    assert!(kinovna(&mut r).contains(r#""sparovana":false"#));
    let karta = ok(&mut r, r#"{"prikaz":"kn_stav"}"#).zapis();
    assert!(karta.contains(r#""stav":"caka""#) && karta.contains(r#""plati_min":10"#), "{karta}");
    assert!(r.most(r#"{"prikaz":"kn_zoznam"}"#).contains("Najprv pripoj"));
    schvalene.store(true, Ordering::SeqCst);
    cakaj("zoznam", || kinovna(&mut r).contains(r#""nacitava":false,"filmov":1,"serialov":1"#));
    assert_eq!(znacky(&mut r), ["film", "serial", ""], "film z roku 1961 je iný");
    assert_eq!(zoznamy(), 2, "filmy a seriály po jednej strane");

    // značka je aj vo fronte
    ok(
        &mut r,
        &format!(
            r#"{{"prikaz":"relacia","urob":"klik","stanica":"x42","od":{}}}"#,
            den(2026, 12, 25) + 17 * 3600
        ),
    );
    let front = ok(&mut r, r#"{"prikaz":"stahovanie"}"#).kluc("navrh").unwrap().zapis();
    assert!(front.contains(r#""kinovna":"film""#), "{front}");
    assert!(front.contains(r#""karta":{"rok":"#), "údaje z programu staníc: {front}");

    // vypínače
    ok(&mut r, r#"{"prikaz":"nastav","kluc":"kinovna_serialy","hodnota":"false"}"#);
    assert_eq!(znacky(&mut r), ["film", "", ""]);
    ok(&mut r, r#"{"prikaz":"nastav","kluc":"kinovna_filmy","hodnota":"false"}"#);
    assert_eq!(znacky(&mut r), ["", "", ""]);
    ok(&mut r, r#"{"prikaz":"nastav","kluc":"kinovna_filmy","hodnota":"true"}"#);
    r.pri_zatvoreni();
    drop(r);

    // ďalšie spustenie: značky hneď zo súboru, na server nič
    let pred = server.poziadavky().len();
    let mut r = spusti();
    assert_eq!(znacky(&mut r), ["film", "", ""]);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(server.poziadavky().len(), pred);
    for s in ["nastavenia.txt", "pamat/kinovna-tituly.txt"] {
        let t = std::fs::read_to_string(app.join(s)).unwrap();
        assert!(!t.contains(TOKEN) && !t.contains(OBNOVA) && !t.contains("127.0.0.1"), "{s}");
    }

    // karta je z toho istého zoznamu ako značky; na server sa kvôli nej nejde
    assert!(ok(&mut r, r#"{"prikaz":"kn_zoznam","druh":"serial"}"#).zapis().contains("Lipka a Javor"));
    assert_eq!(server.poziadavky().len(), pred);
    ok(&mut r, r#"{"prikaz":"kinovna_odhlas"}"#);
    cakaj("odhlásenie", || kinovna(&mut r).contains(r#""stav":"nepripojene""#));
    assert_eq!(znacky(&mut r), ["", "", ""]);
    assert!(!app.join("pamat/kinovna-tituly.txt").exists());
    assert!(!TAJNE.lock().unwrap().iter().any(|x| x.0 == app));
    r.pri_zatvoreni();
    let _ = std::fs::remove_dir_all(&app);
}
