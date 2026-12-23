//! **H383:** náhľad všetkých 29 ikon počasia nakreslených kódom (`vzhlad::ikony_pocasia`) – na tmavomodrej karte
//! Domova a vo svetlej téme. Obrázok sa do repozitára neukladá.
//!
//! `cargo run --release -p orchidea-vzhlad --example ikony_pocasia [súbor.png]` (predvolený `/tmp/ikony_pocasia.png`).

use orchidea_vzhlad::ikony_pocasia::{IkonaPocasia, farby_ikon, kresli};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::tema::{LAN, NOC};

fn main() {
    let cesta = std::env::args().nth(1).unwrap_or_else(|| "/tmp/ikony_pocasia.png".into());
    let (s, krok, stlpcov) = (120.0, 150.0, 10);
    let riadkov = IkonaPocasia::VSETKY.len().div_ceil(stlpcov);
    let w = stlpcov as f32 * krok + 40.0;
    let h_casti = riadkov as f32 * krok + 40.0;
    let mut k = Kreslic::novy(w, 2.0 * h_casti, 1.0, 0x0B1424);
    k.obdlznik_s_prechodom(0.0, 0.0, w, h_casti, 0.0, 0x1B2E4A, 0x0A1322);
    k.obdlznik(0.0, h_casti, w, h_casti, 0.0, 0xF3F5F9);
    for (cast, tema) in [(0, &NOC), (1, &LAN)] {
        let f = farby_ikon(tema);
        for (n, i) in IkonaPocasia::VSETKY.iter().enumerate() {
            let x = 20.0 + (n % stlpcov) as f32 * krok + (krok - s) / 2.0;
            let y = cast as f32 * h_casti + 20.0 + (n / stlpcov) as f32 * krok + (krok - s) / 2.0;
            kresli(&mut k, *i, x, y, s, &f);
        }
    }
    k.uloz_png(std::path::Path::new(&cesta)).expect("zápis obrázka");
    println!("{cesta}");
}
