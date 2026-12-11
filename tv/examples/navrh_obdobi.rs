//! **H201 – obrázky návrhu vzhľadu podľa ročného obdobia a sviatku** z programu obrazovky (ten istý kód, ktorý pobeží
//! na krabičke): pre každú výzdobu Domov (Mozaika) v téme Noc (zima a leto 1920 × 1080, ostatné 960 × 540) a Ľan
//! (svetlá, polovičná mierka), šetrič Nočná orchidea s časticami a Nastavenia → Obraz → Vzhľad (zameraný riadok
//! a otvorený výber).
//!
//! `cargo run --release -p orchidea-tv --example navrh_obdobi [priečinok]` (predvolený `vzhlad/navrh/varianty`).

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
#[allow(dead_code)]
mod obrazky;
#[path = "navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_pismo::Platno;
use orchidea_tv::kreslenie::{self, Vzhlad};
use orchidea_tv::nastavenia::{NastaveniaSystemu, RiadokSystemu, UdajeSystemu, UdalostSystemu};
use orchidea_tv::texty::Jazyk;
use orchidea_tv::udalosti::{Datum, Meniny, UdajeDomova};
use orchidea_tv::{Domov, Kluc};
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{LAN, NOC, Tema, Vyzdoba, s_vyzdobou};
use std::path::Path;

fn uloz(p: &Platno, priecinok: &Path, meno: &str) {
    let cesta = priecinok.join(meno);
    std::fs::write(&cesta, p.png()).expect("zápis obrázka");
    println!("{} ({} × {})", cesta.display(), p.sirka, p.vyska);
}

fn datum(rok: u16, mesiac: u8, den: u8) -> Datum {
    Datum {
        rok,
        mesiac,
        den,
        den_v_tyzdni: orchidea_lokalizacia::datum::den_v_tyzdni(rok as i32, mesiac, den),
    }
}

/// Typický deň výzdoby (s pozdravom, kde je) a meniny v ten deň.
fn den(v: Vyzdoba) -> (Datum, &'static [(&'static str, &'static [&'static str])]) {
    match v {
        Vyzdoba::Zima => (datum(2027, 1, 20), &[("SK", &["Dalibor"]), ("CZ", &["Doubravka"])]),
        Vyzdoba::Vianoce => (datum(2026, 12, 24), &[("SK", &["Adam", "Eva"]), ("CZ", &["Adam", "Eva"])]),
        Vyzdoba::Jar => (datum(2027, 4, 15), &[("SK", &["Fedor"]), ("CZ", &["Vlasta"])]),
        Vyzdoba::Leto => (datum(2027, 7, 15), &[("SK", &["Henrich"]), ("CZ", &["Jindřich"])]),
        Vyzdoba::Jesen => (datum(2027, 10, 15), &[("SK", &["Terézia"]), ("CZ", &["Tereza"])]),
        Vyzdoba::Valentin => (datum(2027, 2, 14), &[("SK", &["Valentín"]), ("CZ", &["Valentýn"])]),
        Vyzdoba::Mdz => (datum(2027, 3, 8), &[("SK", &["Alan"]), ("CZ", &["Gabriela"])]),
        Vyzdoba::VelkaNoc => (datum(2027, 3, 28), &[("SK", &["Soňa"]), ("CZ", &["Taťána"])]),
        Vyzdoba::Ziadna => (datum(2027, 5, 5), &[]),
    }
}

fn udaje(j: Jazyk, v: Vyzdoba) -> UdajeDomova {
    let (d, m) = den(v);
    let meniny = m
        .iter()
        .map(|(k, mena)| Meniny {
            krajina: k.to_string(),
            mena: mena.iter().map(|s| s.to_string()).collect(),
        })
        .collect();
    UdajeDomova { datum: d, meniny, ..ukazka::udaje(j, true, 1.0) }
}

fn main() {
    let var =
        std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "vzhlad/navrh/varianty".into()));
    std::fs::create_dir_all(&var).expect("priečinok");
    let vz = |t: &'static Tema, j| Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j };
    let sk = Jazyk::Sk;
    for v in Vyzdoba::S_OZDOBAMI {
        let d = Domov::novy(udaje(sk, v));
        let kod = v.kod();
        // kontrola H203 d11: plná veľkosť 1920 × 1080 len pre zimu a leto, ostatné 960 × 540
        let mierka = if matches!(v, Vyzdoba::Zima | Vyzdoba::Leto) { 1.0 } else { 0.5 };
        uloz(
            &kreslenie::domov(&d, &vz(s_vyzdobou(&NOC, v), sk), mierka).p,
            &var,
            &format!("obdobie_{kod}_domov.png"),
        );
        uloz(
            &kreslenie::domov(&d, &vz(s_vyzdobou(&LAN, v), sk), 0.5).p,
            &var,
            &format!("obdobie_{kod}_domov_lan.png"),
        );
        uloz(
            &kreslenie::setric(&d, &vz(s_vyzdobou(&NOC, v), sk), 0.5).p,
            &var,
            &format!("obdobie_{kod}_setric.png"),
        );
    }
    // Nastavenia → Obraz → Vzhľad: zameraný riadok a otvorený výber (v Jarnej orchidei)
    let jar = s_vyzdobou(&NOC, Vyzdoba::Jar);
    let mut n =
        NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, UdajeSystemu { jazyk: sk, ..Default::default() });
    for _ in 0..40 {
        if n.zameranie() == Some(RiadokSystemu::VzhladObdobia) {
            break;
        }
        n.udalost(UdalostSystemu::Kluc(Kluc::Dole));
    }
    uloz(&n.kresli(&vz(jar, sk), 1.0).p, &var, "obdobie_nastavenia.png");
    n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
    uloz(&n.kresli(&vz(jar, sk), 1.0).p, &var, "obdobie_nastavenia_vyber.png");
}
