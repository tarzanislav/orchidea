//! H62 (A 7488953200): verzia obrazu obrazoviek S3, IPTV a Doplnkov – kreslenie a otázky na obrázky ju nemenia
//! (obraz z rovnakej verzie je rovnaký), udalosť a nastavenie, ktoré môžu zmeniť obraz, ju zmenia. Hostiteľ si
//! podľa nej podrží obraz obrazovky v zásobníku.

#![allow(dead_code)]

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
mod obrazky;
#[path = "../examples/navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_tv::Kluc;
use orchidea_tv::iptv::{UdajeStanic, UdalostStanic, ZivaTv};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::{DomovS3, UdalostDomovaS3, UdalostZoznamov, ZoznamyS3};
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;

fn vzhlad() -> Vzhlad<'static> {
    Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk }
}

#[test]
fn verzia_sa_meni_len_zmenou() {
    let st = StupnicaTv::REFERENCNA;
    // domov S3
    let d = ukazka::domov_s3();
    let obr = ukazka::obrazky_s3(&d);
    let mut ds = DomovS3::novy(d, st);
    for (id, p) in obr {
        ds.udalost(UdalostDomovaS3::Obrazok(id, p));
    }
    let v0 = ds.verzia_obrazu();
    let a = ds.kresli(&vzhlad(), 1.0).p;
    let _ = ds.casti_prekreslenia();
    assert_eq!(ds.verzia_obrazu(), v0, "kreslenie verziu nemení");
    assert!(ds.kresli(&vzhlad(), 1.0).p == a, "rovnaká verzia = rovnaký obraz");
    ds.udalost(UdalostDomovaS3::Kluc(Kluc::Dole));
    let v1 = ds.verzia_obrazu();
    assert_ne!(v1, v0, "kláves mení verziu");
    ds.nastav_aktivny(false);
    assert_ne!(ds.verzia_obrazu(), v1, "zameranie menu mení verziu");
    // ľavý okraj: iný mení verziu, rovnaký nie (hostiteľ ho volá po každej zmene obrazovky)
    ds.nastav_lavy_okraj(240.0);
    let v2 = ds.verzia_obrazu();
    assert_ne!(v2, v1);
    let b = ds.kresli(&vzhlad(), 1.0).p;
    ds.nastav_lavy_okraj(240.0);
    assert_eq!(ds.verzia_obrazu(), v2, "rovnaký ľavý okraj verziu nemení");
    assert!(ds.kresli(&vzhlad(), 1.0).p == b);
    // Živá TV
    let mut zt = ZivaTv::nova(st, UdajeStanic::default());
    let v0 = zt.verzia_obrazu();
    let _ = zt.kresli(&vzhlad(), 1.0);
    assert_eq!(zt.verzia_obrazu(), v0);
    zt.udalost(UdalostStanic::Kluc(Kluc::Dole));
    assert_ne!(zt.verzia_obrazu(), v0);
    // Moje zoznamy: dve obrazovky majú rôzne verzie (globálne počítadlo)
    let mut zo = ZoznamyS3::nova(st);
    let v0 = zo.verzia_obrazu();
    assert_ne!(v0, ZoznamyS3::nova(st).verzia_obrazu(), "verzie sa neopakujú medzi obrazovkami");
    zo.udalost(UdalostZoznamov::Zoznamy(Vec::new()));
    assert_ne!(zo.verzia_obrazu(), v0);
    zo.nastav_lavy_okraj(240.0);
    let v1 = zo.verzia_obrazu();
    zo.nastav_lavy_okraj(240.0);
    assert_eq!(zo.verzia_obrazu(), v1, "rovnaký ľavý okraj verziu nemení");
    // knižnica S3 a prehľad a správa Doplnkov
    let mut kn = orchidea_tv::s3::KniznicaS3::nova(st, orchidea_tv::s3::Zalozka::Filmy);
    kn.nastav_lavy_okraj(240.0);
    let v1 = kn.verzia_obrazu();
    kn.nastav_lavy_okraj(240.0);
    assert_eq!(kn.verzia_obrazu(), v1);
    kn.nastav_lavy_okraj(260.0);
    assert_ne!(kn.verzia_obrazu(), v1);
    let mut pr = orchidea_tv::doplnky::PrehladDoplnkov::novy(st, Vec::new());
    pr.nastav_lavy_okraj(240.0);
    let v1 = pr.verzia_obrazu();
    pr.nastav_lavy_okraj(240.0);
    assert_eq!(pr.verzia_obrazu(), v1);
}
