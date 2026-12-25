//! **Fronta C, bod 1:** náhľady obrazoviek s riadkom nápovedy (Nastavenia, Kinovňa …) – referenčný televízor,
//! 02 X96 Max Plus (43″, bežné písmo) a najväčšie písmo. Obrázky sa do repozitára neukladajú.
//!
//! `cargo run --release -p orchidea-tv --example navrh_napovedy [priečinok]` (predvolený `/tmp/nahlad_napovedy`).

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
#[allow(dead_code)]
mod obrazky;
#[path = "navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_pismo::Platno;
use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::nastavenia::{
    DruhVystupu, NastaveniaSystemu, RiadokSystemu, UdajeSystemu, UdalostSystemu, VystupZvuku,
};
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;
use std::path::Path;

fn uloz(p: &Platno, priecinok: &Path, meno: &str) {
    let cesta = priecinok.join(meno);
    std::fs::write(&cesta, p.png()).expect("zápis obrázka");
    println!("{}", cesta.display());
}

fn main() {
    let var =
        std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "/tmp/nahlad_napovedy".into()));
    std::fs::create_dir_all(&var).expect("priečinok");
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let system = UdajeSystemu {
        jazyk: Jazyk::Sk,
        vystupy_zvuku: vec![VystupZvuku { druh: DruhVystupu::Hdmi, meno: "Televízor".into() }],
        priestorovy_zvuk: Some(true),
        verzia: "25. 12. 2026 15:50".into(),
        krabicka: "02 X96 Max Plus".into(),
        teplota_c: Some(52.0),
        ..UdajeSystemu::default()
    };
    let st02 = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
    let najvacsie = StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, VelkostPisma::Najvacsie));
    for (st, pripona) in [(StupnicaTv::REFERENCNA, "ref"), (st02, "02"), (najvacsie, "najvacsie")] {
        let mut n = NastaveniaSystemu::nove(st, system.clone());
        uloz(&n.kresli(&v, 1.0).p, &var, &format!("nastavenia_{pripona}.png"));
        while n.zameranie() != Some(RiadokSystemu::Jazyk) {
            n.udalost(UdalostSystemu::Kluc(Kluc::Dole));
        }
        n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
        uloz(&n.kresli(&v, 1.0).p, &var, &format!("nastavenia_vyber_{pripona}.png"));
        n.udalost(UdalostSystemu::Kluc(Kluc::Spat));
        n.udalost(UdalostSystemu::Kluc(Kluc::Koniec));
        n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
        uloz(&n.kresli(&v, 1.0).p, &var, &format!("nastavenia_rozsirene_{pripona}.png"));
        kinovna(&var, st, pripona, &v);
    }
}

/// Kinovňa: knižnica Filmy (zameraná karta v druhom rade) a Hľadať.
fn kinovna(var: &Path, st: StupnicaTv, pripona: &str, v: &Vzhlad) {
    use orchidea_tv::s3::{KniznicaS3, UdalostKniznice, Zalozka};
    let s_obrazkami = |s: &mut KniznicaS3| {
        for z in s.potrebne_obrazky() {
            let i: usize = z.id.trim_start_matches(char::is_alphabetic).parse().unwrap_or(0);
            s.udalost(UdalostKniznice::Obrazok(z.id, ukazka::obrazok_s3(i + 1, 210, 315)));
        }
    };
    let mut s = KniznicaS3::nova(st, Zalozka::Filmy);
    let f = s.potrebna_strana().expect("strana");
    s.udalost(UdalostKniznice::Strana(Box::new(f), Box::new(ukazka::strana_s3("m", 0, 60, Some("k2")))));
    for k in [Kluc::Dole, Kluc::Dole, Kluc::Vpravo, Kluc::Vpravo] {
        s.udalost(UdalostKniznice::Kluc(k));
    }
    s_obrazkami(&mut s);
    uloz(&s.kresli(v, 1.0).p, var, &format!("kinovna_filmy_{pripona}.png"));
}
