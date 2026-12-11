//! **H174, H201:** meranie vzhľadu podľa obdobia na PC (x86 – na X96 asi 5–8× dlhšie [H]): podklad Domova (pozadie
//! s ozdobami rámu a ozdoba Domova – kreslí sa raz pri zmene výzdoby) bežný a s každou výzdobou, šetrič Nočná
//! orchidea v mierke 0,5 (H145) – prvé kreslenie (kvet do pamäte) a ďalšie minúty (kvet z pamäte, častice).
//! `cargo run --release -p orchidea-tv --example meranie_vianoc`

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
#[allow(dead_code)]
mod obrazky;
#[path = "navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_tv::kreslenie::{self, Vzhlad};
use orchidea_tv::texty::Jazyk;
use orchidea_tv::udalosti::Cas;
use orchidea_tv::{Domov, Udalost};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, Tema, Vyzdoba, s_vyzdobou};
use std::time::Instant;

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

fn main() {
    let v = |t: &'static Tema| Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let temy: Vec<&'static Tema> =
        std::iter::once(&NOC).chain(Vyzdoba::S_OZDOBAMI.into_iter().map(|x| s_vyzdobou(&NOC, x))).collect();
    let mut d = Domov::novy(ukazka::udaje(Jazyk::Sk, true, 1.0));
    // zahriatie (pamäť znakov písma, prvé pridelenie pamäte)
    let _ = kreslenie::podklad(&d, &v(&NOC), 1.0);
    // podklad celý (pozadie sa kreslí – témy sa striedajú, pamäť pozadia drží jednu) a s pozadím z pamäte
    let (mut cely, mut z_pamate) = (vec![0.0f64; temy.len()], vec![0.0f64; temy.len()]);
    for _ in 0..5 {
        for (i, t) in temy.iter().enumerate() {
            let z = Instant::now();
            let _ = kreslenie::podklad(&d, &v(t), 1.0);
            cely[i] += ms(z) / 5.0;
            let z = Instant::now();
            let _ = kreslenie::podklad(&d, &v(t), 1.0);
            z_pamate[i] += ms(z) / 5.0;
        }
    }
    for (i, t) in temy.iter().enumerate() {
        println!(
            "{}: podklad Domova celý {:.1} ms (ozdoby {:+.1} ms), s pozadím z pamäte {:.1} ms (priemer 5)",
            t.meno,
            cely[i],
            cely[i] - cely[0],
            z_pamate[i]
        );
    }
    for t in &temy {
        let z = Instant::now();
        let _ = kreslenie::setric(&d, &v(t), 0.5);
        let prvy = ms(z);
        let mut spolu = 0.0;
        for m in 0..10u8 {
            let _ = d.udalost(Udalost::Minuta(Cas { hodina: 21, minuta: m }, d.udaje().datum));
            let z = Instant::now();
            let _ = kreslenie::setric(&d, &v(t), 0.5);
            spolu += ms(z);
        }
        println!(
            "{}: šetrič 960 × 540 prvý {prvy:.1} ms, ďalšie minúty priemer {:.1} ms",
            t.meno,
            spolu / 10.0
        );
    }
}
