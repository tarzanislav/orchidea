//! H36: meranie kreslenia Domova pri posune zamerania (x86 – na X96 asi 5–8× dlhšie [H]).
//! `cargo run --release -p orchidea-tv --example meranie_domova`

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
#[allow(dead_code)]
mod obrazky;
#[path = "navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_tv::kreslenie::{self, Vzhlad};
use orchidea_tv::texty::Jazyk;
use orchidea_tv::{Akcia, Domov, Kluc, Udalost};
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;
use std::time::Instant;

fn main() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    for vp in [VelkostPisma::Bezne, VelkostPisma::Vacsie, VelkostPisma::Najvacsie] {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        let mut d = Domov::so_stupnicou(ukazka::udaje(Jazyk::Sk, true, 1.0), st);
        println!("== {vp:?} ({:?}, mierka {:.2})", d.usporiadanie(), st.mierka);
        let t = Instant::now();
        let mut p = kreslenie::podklad(&d, &v, 1.0);
        println!("podklad {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
        let t = Instant::now();
        let _ = kreslenie::oblast(
            &d,
            &v,
            &mut p,
            orchidea_tv::navigacia::Obdlznik::novy(0.0, 0.0, 1920.0, 1080.0),
        );
        println!(
            "prvý celý výrez (kusy do pamäte) {:.1} ms, pamäť {:.1} MB",
            t.elapsed().as_secs_f64() * 1e3,
            p.meranie().1 as f64 / 1048576.0
        );
        let t = Instant::now();
        let _ = kreslenie::domov(&d, &v, 1.0);
        println!("celý Domov {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
        let klucy = [
            Kluc::Vpravo,
            Kluc::Vpravo,
            Kluc::Vlavo,
            Kluc::Hore,
            Kluc::Vpravo,
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Dole,
            Kluc::Vpravo,
            Kluc::Hore,
            Kluc::Hore,
            Kluc::Hore,
            Kluc::Hore,
        ];
        for k in klucy.iter().chain(klucy.iter()).copied() {
            let pred = (d.zamerany(), d.posun());
            let a = d.udalost(Udalost::Kluc(k));
            let Akcia::Prekresli(o) = a else { continue };
            let t = Instant::now();
            let (r, vyrez) = kreslenie::oblast(&d, &v, &mut p, o);
            let ms = t.elapsed().as_secs_f64() * 1e3;
            let (n, bajty) = p.meranie();
            let cely = kreslenie::domov(&d, &v, 1.0).p;
            let (x0, y0) = (r.x as usize, r.y as usize);
            let rovnake = (0..vyrez.vyska).all(|y| {
                cely.body[(y0 + y) * cely.sirka + x0..(y0 + y) * cely.sirka + x0 + vyrez.sirka]
                    == vyrez.body[y * vyrez.sirka..(y + 1) * vyrez.sirka]
            });
            println!(
                "{k:?} {:?} → {:?} posun {}→{}: oblasť {:.0}×{:.0}, {ms:.1} ms (kusov {n}, pamäť {:.1} MB){}",
                pred.0,
                d.zamerany(),
                pred.1,
                d.posun(),
                r.w,
                r.h,
                bajty as f64 / 1048576.0,
                if rovnake { "" } else { " ROZDIEL!" }
            );
        }
    }
}
