//! Ukážka plochy Lupeňa – panel ako v Pohľade v stave „pod myšou“ s bublinou a so zameraným posuvníkom.
//! `cargo run --release -p orchidea-lupen --example ukazka -- priecinok` zapíše `lupen_panel_<téma>_<mierka>.png`.

use orchidea_lupen::{Klaves, Modifikatory, Obdlznik, Plocha, Pozadie, Prvok, Vstup};
use orchidea_vzhlad::Ikona;
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::tema::TEMY;

fn main() {
    let ciel = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    for t in TEMY {
        for mierka in [1.0f32, 2.0] {
            let mut p: Plocha<u8> =
                Plocha::nova(Obdlznik::novy(0.0, 0.0, 320.0, 400.0), Pozadie::PlochaVyssia, mierka);
            let pismo = orchidea_pismo::Pismo::stonka();
            let mut s = p.stlpec(&pismo, 20.0, 20.0, 280.0);
            s.prvok(0, Prvok::Nadpis("Svetlo".into()));
            s.riadok(vec![
                (1, Prvok::ikona(Ikona::Orezat, "Orezať", Some("X"))),
                (2, Prvok::ikona(Ikona::OtocVpravo, "Otočiť vpravo", Some("R"))),
            ]);
            s.prvok(3, Prvok::posuvnik("Jas", 12.0, -100.0, 100.0, 1.0));
            s.prvok(4, Prvok::posuvnik("Kontrast", -8.0, -100.0, 100.0, 1.0));
            s.prvok(5, Prvok::prepinac("Mriežka", true));
            s.prvok(6, Prvok::pole_cisla("Šírka", "4000", "bodov"));
            s.riadok(vec![(7, Prvok::stitok("kvet", true)), (8, Prvok::stitok("strom", false))]);
            s.prvok(9, Prvok::tlacidlo("Uložiť", true));
            let r = p.obdlznik(2).unwrap();
            p.spracuj(Vstup::Pohyb { x: r.x + 10.0, y: r.y + 10.0 });
            p.zamer(Some(3));
            p.spracuj(Vstup::Klaves { klaves: Klaves::Vpravo, mod_: Modifikatory::default() });
            let h = p.hranice();
            let mut k = Kreslic::novy(h.w, h.h, mierka, 0);
            p.kresli(&mut k, t);
            let cesta =
                std::path::Path::new(&ciel).join(format!("lupen_panel_{}_{}.png", t.meno, mierka as u32));
            k.uloz_png(&cesta).expect("zápis PNG");
        }
    }
}
