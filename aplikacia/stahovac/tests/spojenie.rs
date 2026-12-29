//! Program sa spustí skôr, než server odpovedá: povie to, skúša to sám ďalej a potom všetko načíta bez kliknutia.

#![cfg(not(target_family = "wasm"))]

mod skusobny;

use orchidea_media::json::{self, Json};
use orchidea_stahovac::Ucet;
use orchidea_stahovac::hostitel::Hostitel;
use orchidea_stahovac::rad::stahovac_siete;
use orchidea_stahovac::riadenie::Prostredie;
use orchidea_stahovac::tajne::UloziskoTajnych;
use skusobny::{HESLO, MENO, Odpoved, Server, T, sluzba};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn ano(o: &Json, k: &str) -> bool {
    matches!(o.kluc(k), Some(Json::Bool(true)))
}

#[test]
fn pripoji_sa_samo() {
    let d = std::env::temp_dir().join(format!("orchidea-spojenie-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let ide = Arc::new(AtomicBool::new(false));
    let je = ide.clone();
    let server = Server::spusti(move |p, n| match je.load(Ordering::SeqCst) {
        true => sluzba(p, n),
        false => Odpoved { stav: 503, ..Odpoved::default() },
    });
    let oznamy: Arc<Mutex<Vec<String>>> = Arc::default();
    let o = oznamy.clone();
    let p = Prostredie {
        priecinok: d.clone(),
        ucet: Some(Ucet::novy(&server.adresa(), MENO, HESLO).unwrap()),
        hodiny: || T,
        pasmo_min: 60,
        uloz_ucet: |_, _| Ok(()),
        stahovac: stahovac_siete(),
        vyber_priecinka: false,
        tajne: UloziskoTajnych { uloz: |_, _, _| Ok(()), nacitaj: |_, _| None, zmaz: |_, _| Ok(()) },
        ucty: skusobny::ulozisko_uctov(),
        verejne: skusobny::bez_stranok(),
        testovaci: false,
    };
    let h = Hostitel::spusti(p, skusobny::bez_prepnutia(), None, move |u| o.lock().unwrap().push(u), |_| {})
        .unwrap();
    let ok = |t: &str| {
        let o = json::rozober(h.prikaz(t.into()).as_bytes()).unwrap();
        o.kluc("ok").cloned().unwrap_or(o)
    };
    let cakaj = |t: &str, f: &dyn Fn(&Json) -> bool| {
        let od = Instant::now();
        while !f(&ok(t)) {
            assert!(od.elapsed() < Duration::from_secs(20), "{t}: {}", ok(t).zapis());
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let stav = r#"{"prikaz":"stav"}"#;
    let filmy = r#"{"prikaz":"vod_kategorie","druh":"film"}"#;
    cakaj(stav, &|o| ano(o, "bez_spojenia") && !ano(o, "stanice") && !ano(o, "prihlasit"));
    let pred = server.poziadavky().len();
    std::thread::sleep(Duration::from_millis(500));
    assert!(server.poziadavky().len() <= pred + 2, "medzi pokusmi má server pokoj");

    ide.store(true, Ordering::SeqCst);
    cakaj(stav, &|o| ano(o, "stanice") && !ano(o, "bez_spojenia"));
    cakaj(filmy, &|o| o.kluc("chyba").is_none() && !ano(o, "nacitava"));
    cakaj(stav, &|_| oznamy.lock().unwrap().iter().any(|o| o.contains("Server už odpovedá.")));
    let zle = oznamy.lock().unwrap().iter().filter(|o| o.contains("503")).count();
    assert_eq!(zle, 1, "výpadok sa ohlási raz");
    h.ukonci();
    let _ = std::fs::remove_dir_all(&d);
}
