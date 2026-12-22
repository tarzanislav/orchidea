//! **H206 – obrázky návrhu tematických zoznamov S3** z programu obrazovky (ten istý kód, ktorý pobeží na krabičke):
//! ľavé menu S3 s blokom tematických zoznamov pod Hľadať (tituly zoznamu Vianoce CZ/SK vpravo, téma Noc vo
//! vianočnej výzdobe, 02 – 95 × 54 cm, bežné písmo; ďalej len ikony a najväčšie písmo v polovičnej veľkosti),
//! Nastavenia S3 s riadkom Tematické zoznamy a otvorený panel zoznamov. Mená zoznamov z tabuľky vlastníka.
//!
//! **H214:** v menu verejné tematické zoznamy ORCHIDEA (id `verejny:<MENO>`) – len tie v období s aspoň jedným
//! titulom v knižnici krabičky; v paneli stav „hľadá sa v knižnici“ (párovanie nedobehlo) a „nie je v knižnici“.
//!
//! `cargo run --release -p orchidea-tv --example navrh_tematickych [priečinok]` (predvolený `vzhlad/navrh/varianty`).

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
#[allow(dead_code)]
mod obrazky;
#[path = "navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_pismo::Platno;
use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::nastavenia::StavPravidla;
use orchidea_tv::s3::{
    KniznicaS3, NastaveniaS3, PolozkaNavigacie as P, SluzbaNastaveni, TematickeNastavenia, TematickyRiadok,
    UdajeNastaveni, UdalostKniznice, UdalostNastaveni, menu_s3_s_tematickymi,
};
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{LAN, NOC, Tema, Vyzdoba, s_vyzdobou};
use std::path::Path;

fn uloz(p: &Platno, priecinok: &Path, meno: &str) {
    let cesta = priecinok.join(meno);
    std::fs::write(&cesta, p.png()).expect("zápis obrázka");
    println!("{} ({} × {})", cesta.display(), p.sirka, p.vyska);
}

/// Tituly tematického zoznamu s ľavým menu (zameraný prvý tematický zoznam v menu).
fn menu_s_titulmi(st: StupnicaTv, t: &'static Tema, rozbalene: bool, mierka: f32) -> Platno {
    let v = Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let nadpisy: Vec<String> = ["Vianoce CZ/SK", "Zima"].iter().map(|s| s.to_string()).collect();
    let mut menu = menu_s3_s_tematickymi(st, P::Tematicky(0), rozbalene, &nadpisy);
    menu.zameraj(true);
    let mut kn = KniznicaS3::zoznamu(st, "verejny:VIANOCE-CZ-SK", "Vianoce CZ/SK");
    kn.nastav_lavy_okraj(menu.sirka());
    let f = kn.potrebna_strana().expect("strana");
    kn.udalost(UdalostKniznice::Strana(Box::new(f), Box::new(ukazka::strana_s3("vianoce", 0, 18, None))));
    for (i, z) in kn.potrebne_obrazky().into_iter().enumerate() {
        kn.udalost(UdalostKniznice::Obrazok(z.id, ukazka::obrazok_s3(i + 1, 210, 315)));
    }
    kn.nastav_aktivny(false);
    let mut k = kn.kresli(&v, mierka);
    // zameranie v menu na prvom tematickom zozname (otvorený zoznam)
    menu.kresli_na(&mut k, &v);
    k.p
}

fn tematicke() -> TematickeNastavenia {
    let r =
        |nadpis: &str, zapnuty, stav| TematickyRiadok { nadpis: nadpis.into(), zapnuty, stav, stale: false };
    TematickeNastavenia {
        blok: true,
        zoznamy: vec![
            r("Vianoce CZ/SK", true, StavPravidla::Teraz),
            r("Vianoce", true, StavPravidla::Hlada),
            r("Valentín", true, StavPravidla::MimoObdobia),
            r("Jarné prázdniny", true, StavPravidla::MimoObdobia),
            r("MDŽ", true, StavPravidla::MimoObdobia),
            r("Veľká noc", true, StavPravidla::MimoObdobia),
            r("SNP", false, StavPravidla::MimoObdobia),
            r("Zima", true, StavPravidla::Teraz),
            r("Jar", true, StavPravidla::MimoObdobia),
            r("Leto", true, StavPravidla::MimoObdobia),
            r("Jeseň", true, StavPravidla::MimoObdobia),
        ],
    }
}

fn main() {
    let var =
        std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "vzhlad/navrh/varianty".into()));
    std::fs::create_dir_all(&var).expect("priečinok");
    let st02 = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
    let najvacsie = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Najvacsie));
    let vianoce = s_vyzdobou(&NOC, Vyzdoba::Vianoce);
    uloz(&menu_s_titulmi(st02, vianoce, true, 1.0), &var, "s3_tematicke_menu.png");
    uloz(&menu_s_titulmi(st02, vianoce, false, 0.5), &var, "s3_tematicke_menu_ikony.png");
    uloz(&menu_s_titulmi(najvacsie, vianoce, true, 0.5), &var, "s3_tematicke_menu_najvacsie_pismo.png");
    uloz(
        &menu_s_titulmi(st02, s_vyzdobou(&LAN, Vyzdoba::Vianoce), true, 0.5),
        &var,
        "s3_tematicke_menu_lan.png",
    );
    // Nastavenia S3: riadok Tematické zoznamy (zameraný) a otvorený panel
    let v = Vzhlad { tema: vianoce, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let udaje = UdajeNastaveni {
        jazyk_titulkov: Some("sk".into()),
        inteligentny_zvuk: true,
        inteligentne_titulky: true,
        sluzby: vec![SluzbaNastaveni {
            id: "s1".into(),
            nazov: "Služba sledovania pozretého".into(),
            prepojenie_kodom: true,
            prepojena: Some(true),
        }],
        tematicke: Some(tematicke()),
        ..Default::default()
    };
    let mut n = NastaveniaS3::nove(st02, udaje);
    // H215: za veľkosťou titulkov verzia filmu a seriály
    for _ in 0..6 {
        n.udalost(UdalostNastaveni::Kluc(Kluc::Dole));
    }
    uloz(&n.kresli(&v, 1.0).p, &var, "s3_tematicke_nastavenia.png");
    n.udalost(UdalostNastaveni::Kluc(Kluc::Ok));
    n.udalost(UdalostNastaveni::Kluc(Kluc::Dole));
    uloz(&n.kresli(&v, 1.0).p, &var, "s3_tematicke_nastavenia_panel.png");
}
