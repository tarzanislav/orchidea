//! **Fronta C, bod 1:** náhľad riadku nápovedy (`vzhlad::napoveda`) – všetky klávesy ovládača a vzorové riadky vo
//! všetkých témach pri bežnom a najväčšom písme. Obrázok sa do repozitára neukladá.
//!
//! `cargo run --release -p orchidea-vzhlad --example napoveda [súbor.png]` (predvolený `/tmp/napoveda.png`).

use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{Rez, StupnicaTv};
use orchidea_vzhlad::napoveda::{self, FarbaTlacidla, Polozka, Tlacidlo, Zarovnanie};
use orchidea_vzhlad::tema::TEMY;

fn stupnica(m: f32) -> StupnicaTv {
    let r = StupnicaTv::REFERENCNA;
    let p = m / r.mierka;
    let v = |z: Rez| Rez { velkost: z.velkost * p, ..z };
    StupnicaTv { mierka: m, popis: v(r.popis), text: v(r.text), nadpis: v(r.nadpis), titul: v(r.titul), ..r }
}

fn main() {
    let cesta = std::env::args().nth(1).unwrap_or_else(|| "/tmp/napoveda.png".into());
    let vsetky = [
        Polozka::nova(Tlacidlo::Ok, "OK"),
        Polozka::nova(Tlacidlo::Spat, "Späť"),
        Polozka::nova(Tlacidlo::Ponuka, "Ponuka"),
        Polozka::nova(Tlacidlo::Sipky, "šípky"),
        Polozka::nova(Tlacidlo::HoreDole, "▲▼"),
        Polozka::nova(Tlacidlo::VlavoVpravo, "◀▶"),
        Polozka::nova(Tlacidlo::Cislice, "číslice"),
        Polozka::nova(Tlacidlo::Strana, "strana"),
        Polozka::nova(Tlacidlo::Prehrat, "prehrať"),
        Polozka::nova(Tlacidlo::Domov, "Domov"),
        Polozka::nova(Tlacidlo::Info, "info"),
        Polozka::nova(Tlacidlo::Farba(FarbaTlacidla::Cervena), "červená"),
        Polozka::nova(Tlacidlo::Farba(FarbaTlacidla::Zelena), "zelená"),
        Polozka::nova(Tlacidlo::Farba(FarbaTlacidla::Zlta), "žltá"),
        Polozka::nova(Tlacidlo::Farba(FarbaTlacidla::Modra), "modrá"),
    ];
    let vzor = [
        Polozka::nova(Tlacidlo::Ok, "detail"),
        Polozka::nova(Tlacidlo::Prehrat, "prehrať"),
        Polozka::nova(Tlacidlo::Ponuka, "obľúbené"),
        Polozka::nova(Tlacidlo::Cislice, "skok na písmeno"),
        Polozka::nova(Tlacidlo::Spat, "menu"),
    ];
    let w = 1920.0;
    let riadok = 150.0;
    let h = TEMY.len() as f32 * riadok * 2.0 + 40.0;
    let mut k = Kreslic::novy(w, h, 1.0, 0);
    for (i, t) in TEMY.iter().enumerate() {
        let y0 = i as f32 * riadok * 2.0;
        k.obdlznik(0.0, y0, w, riadok * 2.0, 0.0, t.plocha);
        for (j, m) in [1.0_f32, 1.67].iter().enumerate() {
            let st = stupnica(*m * StupnicaTv::REFERENCNA.mierka);
            let dno = y0 + (j as f32 + 1.0) * riadok - 20.0;
            let z = napoveda::zakladna_v_pase(&st, dno);
            let polozky: &[Polozka] = if j == 0 { &vsetky } else { &vzor };
            napoveda::kresli(&mut k, t, &st, 60.0, w - 60.0, z, polozky, Zarovnanie::Vlavo);
        }
    }
    k.uloz_png(std::path::Path::new(&cesta)).expect("zápis obrázka");
    println!("{cesta}");
}
