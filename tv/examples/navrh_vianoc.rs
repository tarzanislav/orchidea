//! **H174 – obrázky návrhu vianočného vzhľadu** (Zimná orchidea) z programu obrazovky – ten istý kód, ktorý pobeží
//! na krabičke: Domov (Mozaika aj po radoch) v dňoch s pozdravom, téma Polnoc, šetrič Nočná orchidea so snehom
//! (a o minútu neskôr), Nastavenia → Obraz → Vzhľad (H201) a znak bežný a vianočný.
//!
//! `cargo run --release -p orchidea-tv --example navrh_vianoc [priečinok]` (predvolený `vzhlad/navrh/varianty`).

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
#[allow(dead_code)]
mod obrazky;
#[path = "navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_pismo::Platno;
use orchidea_tv::kreslenie::{self, Vzhlad};
use orchidea_tv::nastavenia::{NastaveniaSystemu, RiadokSystemu, UdajeSystemu, UdalostSystemu};
use orchidea_tv::texty::Jazyk;
use orchidea_tv::udalosti::{Cas, Datum, Meniny, UdajeDomova};
use orchidea_tv::{Domov, Kluc, Udalost};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, NOC_VIANOCE, POLNOC_VIANOCE, Tema};
use orchidea_vzhlad::znak::{self, Znak};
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

fn meniny(skupiny: &[(&str, &[&str])]) -> Vec<Meniny> {
    skupiny
        .iter()
        .map(|(k, m)| Meniny { krajina: k.to_string(), mena: m.iter().map(|s| s.to_string()).collect() })
        .collect()
}

fn udaje(j: Jazyk, d: Datum, m: Vec<Meniny>) -> UdajeDomova {
    UdajeDomova { datum: d, meniny: m, ..ukazka::udaje(j, true, 1.0) }
}

fn main() {
    let var =
        std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "vzhlad/navrh/varianty".into()));
    std::fs::create_dir_all(&var).expect("priečinok");
    let v = |t: &'static Tema, j| Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j };
    let (sk, cs, en) = (Jazyk::Sk, Jazyk::Cs, Jazyk::En);
    let adam_eva = meniny(&[("SK", &["Adam", "Eva"]), ("CZ", &["Adam", "Eva"])]);

    // Domov – Mozaika: Štedrý deň (sk), 26. 12. (cs), Silvester (en), Polnoc (OLED)
    let d = Domov::novy(udaje(sk, datum(2026, 12, 24), adam_eva.clone()));
    uloz(&kreslenie::domov(&d, &v(&NOC_VIANOCE, sk), 1.0).p, &var, "vianoce_domov_2.png");
    let d = Domov::novy(udaje(cs, datum(2026, 12, 26), meniny(&[("CZ", &["Štěpán"]), ("SK", &["Štefan"])])));
    uloz(&kreslenie::domov(&d, &v(&NOC_VIANOCE, cs), 1.0).p, &var, "vianoce_domov_2_cs.png");
    let d =
        Domov::novy(udaje(en, datum(2026, 12, 31), meniny(&[("CZ", &["Silvestr"]), ("SK", &["Silvester"])])));
    uloz(&kreslenie::domov(&d, &v(&NOC_VIANOCE, en), 1.0).p, &var, "vianoce_domov_2_en.png");
    let d = Domov::novy(udaje(sk, datum(2026, 12, 24), adam_eva.clone()));
    uloz(&kreslenie::domov(&d, &v(&POLNOC_VIANOCE, sk), 1.0).p, &var, "vianoce_domov_2_polnoc.png");
    // bežný Domov v ten istý deň na porovnanie (bez ozdôb a pozdravu)
    uloz(&kreslenie::domov(&d, &v(&NOC, sk), 1.0).p, &var, "vianoce_domov_2_bez.png");

    // po radoch (najväčšie písmo) – Traja králi
    let najvacsie = StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, VelkostPisma::Najvacsie));
    let traja = meniny(&[("SK", &["Antónia"]), ("CZ", &["Baltazar", "Kašpar", "Melichar"])]);
    let mut d = Domov::so_stupnicou(udaje(sk, datum(2027, 1, 6), traja), najvacsie);
    // hlavička s pozdravom na obrazovke (zameranie na Počasí)
    d.zamer(orchidea_tv::PrvokDomova::Pocasie);
    uloz(&kreslenie::domov(&d, &v(&NOC_VIANOCE, sk), 1.0).p, &var, "vianoce_domov_2_najvacsie_pismo.png");

    // šetrič Nočná orchidea so snehom a o minútu neskôr (sneh sa posunie s hodinami)
    let mut d = Domov::novy(udaje(sk, datum(2026, 12, 24), adam_eva.clone()));
    uloz(&kreslenie::setric(&d, &v(&NOC_VIANOCE, sk), 1.0).p, &var, "vianoce_setric.png");
    let _ = d.udalost(Udalost::Minuta(Cas { hodina: 20, minuta: 46 }, datum(2026, 12, 24)));
    uloz(&kreslenie::setric(&d, &v(&NOC_VIANOCE, sk), 1.0).p, &var, "vianoce_setric_o_minutu.png");

    // Nastavenia → Obraz → Vianočný vzhľad: zameraný riadok a otvorený výber
    let mut n =
        NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, UdajeSystemu { jazyk: sk, ..Default::default() });
    for _ in 0..40 {
        if n.zameranie() == Some(RiadokSystemu::VzhladObdobia) {
            break;
        }
        n.udalost(UdalostSystemu::Kluc(Kluc::Dole));
    }
    uloz(&n.kresli(&v(&NOC_VIANOCE, sk), 1.0).p, &var, "vianoce_nastavenia_systemu.png");
    n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
    uloz(&n.kresli(&v(&NOC_VIANOCE, sk), 1.0).p, &var, "vianoce_nastavenia_systemu_vyber.png");

    // znak bežný a vianočný: 48, 128 a 640 bodov (šetrič stlmený na 22 %)
    let mut k = Kreslic::novy(1920.0, 760.0, 1.0, NOC.plocha);
    for (i, t) in [&NOC, &NOC_VIANOCE].into_iter().enumerate() {
        let x = 40.0 + i as f32 * 940.0;
        znak::kresli(&mut k, Znak::Orchidea, t, x, 40.0, 48.0);
        znak::kresli(&mut k, Znak::Orchidea, t, x + 80.0, 40.0, 128.0);
        let mut kv = Kreslic::novy(640.0, 640.0, 1.0, 0x000000);
        znak::kresli(&mut kv, Znak::Orchidea, t, 0.0, 0.0, 640.0);
        let stlmeny: Vec<u32> = kv.p.body.iter().map(|&b| orchidea_pismo::zmiesaj(0, b, 56)).collect();
        k.obraz(&stlmeny, 640, 640, x + 240.0, 100.0, 640.0, 640.0, 0.0);
    }
    uloz(&k.p, &var, "vianoce_znak.png");
}
