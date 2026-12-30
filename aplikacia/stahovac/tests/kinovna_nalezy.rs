//! **Skúšky nálezov nezávislej kontroly motora Kinovne** proti vymyslenému serveru na 127.0.0.1: pokazený, preťažený
//! alebo zlý server a netrpezlivý človek. Každá na kóde spred opravy padala.

#![cfg(not(target_family = "wasm"))]

mod skusobny;

use skusobny::karta::{self, Skuska, text};
use std::time::{Duration, Instant};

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
