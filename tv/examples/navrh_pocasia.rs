//! **H383:** náhľady panela Počasie na Domove – 3, 5 a 7 dní v 1920 × 1080 a 1280 × 720, slovensky, česky
//! a anglicky, svetlá téma a usporiadanie po radoch (najväčšie písmo). Obrázky sa do repozitára neukladajú.
//!
//! `cargo run --release -p orchidea-tv --example navrh_pocasia [priečinok]` (predvolený `/tmp/nahlad_pocasia`).

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
#[allow(dead_code)]
mod obrazky;
#[path = "navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_tv::Domov;
use orchidea_tv::kreslenie::{self, Vzhlad};
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{LAN, NOC, Tema};
use std::path::Path;

fn uloz(d: &Domov, tema: &Tema, j: Jazyk, mierka: f32, priecinok: &Path, meno: &str) {
    let v = Vzhlad { tema, pozadie: PozadieDomova::Farebne, jazyk: j };
    let p = kreslenie::domov(d, &v, mierka).p;
    let cesta = priecinok.join(meno);
    std::fs::write(&cesta, p.png()).expect("zápis obrázka");
    println!("{} ({} × {})", cesta.display(), p.sirka, p.vyska);
}

fn main() {
    let var =
        std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "/tmp/nahlad_pocasia".into()));
    std::fs::create_dir_all(&var).expect("priečinok");
    for n in [3u8, 5, 7] {
        for (mierka, r) in [(1.0, "1080"), (2.0 / 3.0, "720")] {
            let mut d = Domov::novy(ukazka::udaje(Jazyk::Sk, true, mierka));
            d.nastav_dni_pocasia(n);
            uloz(&d, &NOC, Jazyk::Sk, mierka, &var, &format!("pocasie_{n}_dni_{r}.png"));
        }
    }
    for (j, m) in [(Jazyk::Cs, "cs"), (Jazyk::En, "en")] {
        let mut d = Domov::novy(ukazka::udaje(j, true, 1.0));
        d.nastav_dni_pocasia(7);
        uloz(&d, &NOC, j, 1.0, &var, &format!("pocasie_7_dni_{m}.png"));
    }
    let mut d = Domov::novy(ukazka::udaje(Jazyk::Sk, true, 1.0));
    d.nastav_dni_pocasia(5);
    uloz(&d, &LAN, Jazyk::Sk, 1.0, &var, "pocasie_5_dni_svetla.png");
    let najvacsie = StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, VelkostPisma::Najvacsie));
    let mut d = Domov::so_stupnicou(ukazka::udaje(Jazyk::Sk, true, 1.0), najvacsie);
    d.nastav_dni_pocasia(7);
    uloz(&d, &NOC, Jazyk::Sk, 1.0, &var, "pocasie_po_radoch.png");
    let bez = Domov::novy(ukazka::udaje(Jazyk::Sk, false, 1.0));
    uloz(&bez, &NOC, Jazyk::Sk, 1.0, &var, "pocasie_bez_udajov.png");
}
