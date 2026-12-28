//! **Skúška skutočných verejných stránok staníc** (nie program pre používateľa): každú stránku stiahne raz tým istým
//! kódom ako ORCHIDEA a uloží ju do daného priečinka, kde ju prečíta `pc/rozhranie/nastroje/skuska-stranok.mjs`.
//! Do repozitára sa z toho neukladá nič.
//!
//! `cargo run -p orchidea-stahovac --example verejne_stranky -- <priečinok> <id čitateľov>…`

use orchidea_stahovac::verejny_program::{Rozsah, VerejnyProgram, zo_siete};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn main() {
    let mut a = std::env::args().skip(1);
    let priecinok = std::path::PathBuf::from(a.next().unwrap_or_else(|| "stranky-skuska".into()));
    let v: Vec<Rozsah> = a.map(|id| Rozsah { id, vpred: 0, vcera: false }).collect();
    let mut stiahni = zo_siete();
    let naposledy = Arc::new(Mutex::new(Instant::now()));
    let n = naposledy.clone();
    let p = VerejnyProgram::spusti(
        &priecinok,
        60,
        Box::new(move |adresa| {
            let r = stiahni(adresa);
            let server = adresa.split('/').nth(2).unwrap_or_default();
            match &r {
                Ok((kod, t)) => println!("{server}: {kod}, {} kB", t.len() / 1024),
                Err(e) => println!("{server}: {e}"),
            }
            if let Ok(mut n) = n.lock() {
                *n = Instant::now();
            }
            r
        }),
        Arc::new(|| {}),
    );
    p.nastav_rozsahy(v);
    p.zapni(true);
    while naposledy.lock().is_ok_and(|n| n.elapsed() < Duration::from_secs(40)) {
        std::thread::sleep(Duration::from_secs(1));
    }
    println!("stiahnutých stránok: {}", p.cakaju().len());
}
