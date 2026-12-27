//! **H458 (vlastník 25. 12. na 02 – aktualizácia D):** „V hľadaní, keď klikám na písmenká, niečo strašne zdržiava
//! písanie“; v IPTV „zamŕza už počas cesty k písmenku“. Pohyb po klávesnici hľadania (Živá TV, 20 000 staníc)
//! prekreslí len kláves, ktorý stratil a dostal zameranie, a písmeno v Kinovni len pole (mriežku, len keď sa zmenilo,
//! čo ukazuje) – bod po bode ako celé kreslenie. Hľadanie samo pošle hostiteľ až po pauze v písaní (`sklenik-klic`).

#![allow(dead_code)]

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
mod obrazky;
#[path = "../examples/navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_tv::Kluc;
use orchidea_tv::iptv::{SkupinaZoznamu, StanicaZoznamu, UdajeStanic, UdalostStanic, ZivaTv, ZonaZivej};
use orchidea_tv::kreslenie::{Vzhlad, vyrez};
use orchidea_tv::navigacia::Obdlznik;
use orchidea_tv::s3::{AkciaS3, KniznicaS3, UdalostKniznice, Zalozka, ZonaKniznice};
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;
use std::time::Instant;

fn vzhlad() -> Vzhlad<'static> {
    Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk }
}

fn udaje(n: usize) -> UdajeStanic {
    UdajeStanic {
        zdroj: "Z".into(),
        skupiny: (0..40).map(|i| SkupinaZoznamu { meno: format!("Skupina {i}"), pocet: n / 40 }).collect(),
        stanice: (0..n)
            .map(|i| StanicaZoznamu {
                cislo: i as u32 + 1,
                meno: format!("Stanica {i} – Šport"),
                skupina: Some(format!("Skupina {}", i % 40)),
                logo: true,
                archiv: false,
            })
            .collect(),
        oblubene: vec![],
        posledna: None,
        vod: true,
        menu_rozbalene: false,
        historia: Vec::new(),
        oblubene_vod: Vec::new(),
    }
}

/// Body výrezov sa zhodujú s tými istými kusmi celého kreslenia.
fn ako_cele(casti: &[(Obdlznik, orchidea_pismo::Platno)], cele: &Kreslic, popis: &str) {
    for (o, p) in casti {
        let (_, c) = vyrez(cele, *o);
        assert_eq!((p.sirka, p.vyska), (c.sirka, c.vyska), "{popis}: rozmer výrezu {o:?}");
        let rozdiel = p.body.iter().zip(&c.body).filter(|(a, b)| a != b).count();
        assert_eq!(rozdiel, 0, "{popis}: {rozdiel} bodov výrezu {o:?} iných ako celé kreslenie");
    }
}

#[test]
fn h458_iptv_pohyb_po_klavesnici_len_klaves() {
    let v = vzhlad();
    let mut o = ZivaTv::nova(StupnicaTv::REFERENCNA, udaje(20_000));
    let kl = |o: &mut ZivaTv, k: Kluc| o.udalost(UdalostStanic::Kluc(k));
    for _ in 0..20 {
        if o.zameranie().0 == ZonaZivej::Menu {
            break;
        }
        kl(&mut o, Kluc::Vlavo);
    }
    kl(&mut o, Kluc::Zaciatok);
    for _ in 0..30 {
        if o.menu().zamerana() == Some(orchidea_tv::iptv::CastIptv::Hladat) {
            break;
        }
        kl(&mut o, Kluc::Dole);
    }
    kl(&mut o, Kluc::Ok);
    assert!(o.hladanie().is_some(), "hľadanie otvorené");
    let mut k = Kreslic::novy(1920.0, 1080.0, 1.0, 0);
    for klaves in [Kluc::Dole, Kluc::Vpravo, Kluc::Vpravo, Kluc::Dole, Kluc::Vlavo, Kluc::Hore, Kluc::Ok] {
        let od = kl(&mut o, klaves);
        let p = od.prekresli.expect("prekreslenie");
        let casti = if o.casti_prekreslenia().is_empty() { vec![p] } else { o.casti_prekreslenia().to_vec() };
        let plocha: f32 = casti.iter().map(|c| c.w * c.h).sum();
        assert!(plocha < 1920.0 * 1080.0 / 4.0, "{klaves:?}: prekreslenie {casti:?} – len kláves a pole");
        let t = Instant::now();
        let vyrezy = o.kresli_casti_do(&mut k, &v, &casti, false);
        let cas = t.elapsed();
        let cele = o.kresli_bez_menu(&v, 1.0);
        ako_cele(&vyrezy, &cele, &format!("{klaves:?}"));
        eprintln!("H458 IPTV {klaves:?}: výrezy {cas:?} (celé kreslenie sa nerobí)");
    }
}

#[test]
fn h458_kinovna_pismeno_len_pole() {
    let v = vzhlad();
    let st = StupnicaTv::REFERENCNA;
    let mut s = KniznicaS3::nova(st, Zalozka::Hladat);
    let kl = |s: &mut KniznicaS3, k: Kluc| s.udalost(UdalostKniznice::Kluc(k));
    kl(&mut s, Kluc::Ok);
    assert!(s.klavesnica_vidno());
    // prvé písmeno: výzva „Napíšte…“ → „Načítavam…“ – pole a mriežka (dve časti, nie celá obrazovka s klávesnicou)
    let a = kl(&mut s, Kluc::Ok);
    assert_eq!(s.hladany_text(), "q");
    let AkciaS3::Prekresli(o) = a else { panic!("{a:?}") };
    assert!(o.w * o.h < 1920.0 * 1080.0, "{o:?}");
    assert_eq!(s.casti_prekreslenia().len(), 2, "pole a mriežka");
    let vyrezy = s.kresli_casti(&v, 1.0, s.casti_prekreslenia());
    ako_cele(&vyrezy, &s.kresli(&v, 1.0), "prvé písmeno");
    // ďalšie písmeno (mriežka sa nemení – stále „Načítavam…“): len pole
    kl(&mut s, Kluc::Vpravo);
    let a = kl(&mut s, Kluc::Ok);
    assert_eq!(s.hladany_text(), "qw");
    let AkciaS3::Prekresli(o) = a else { panic!("{a:?}") };
    assert!(o.h < 200.0 && s.casti_prekreslenia().is_empty(), "len pole: {o:?}");
    let vyrezy = s.kresli_casti(&v, 1.0, &[o]);
    ako_cele(&vyrezy, &s.kresli(&v, 1.0), "druhé písmeno");
    // výsledky ako predtým: žiadosť s celým textom (staršia sa nahradí), strana nahradí mriežku
    let f = s.potrebna_strana().expect("hľadanie");
    assert_eq!(f.hladaj.as_deref(), Some("qw"));
    let a = s.udalost(UdalostKniznice::Strana(Box::new(f), Box::new(ukazka::strana_s3("q", 0, 12, None))));
    assert_eq!(s.pocet(), 12);
    assert!(matches!(a, AkciaS3::Prekresli(o) if o.w >= 1920.0 && o.h >= 1080.0), "výsledky – celá: {a:?}");
    // písmeno pri výsledkoch: tie zmiznú („Načítavam…“) – pole a mriežka; ⌫ tiež
    let a = kl(&mut s, Kluc::Ok);
    assert_eq!((s.hladany_text(), s.pocet()), ("qww", 0));
    assert!(matches!(a, AkciaS3::Prekresli(_)) && s.casti_prekreslenia().len() == 2, "{a:?}");
    let vyrezy = s.kresli_casti(&v, 1.0, s.casti_prekreslenia());
    ako_cele(&vyrezy, &s.kresli(&v, 1.0), "písmeno pri výsledkoch");
    kl(&mut s, Kluc::Zmaz);
    assert_eq!(s.hladany_text(), "qw");
    assert_eq!(s.potrebna_strana().and_then(|f| f.hladaj), Some("qw".into()), "novšia žiadosť");
    assert!(matches!(s.zameranie(), ZonaKniznice::Klavesnica(..)));
}
