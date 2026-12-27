//! **H469 – Stiahnuť v detaile filmu a seriálu** (aplikácia ORCHIDEA IPTV pre Windows): bez zapnutia
//! (`so_stiahnutim`) je detail ako doteraz (krabička), so zapnutím film Prehrať · Stiahnuť (◀ ▶), seriál Stiahnuť
//! sezónu za sezónami a Stiahnuť v riadku dielu; bez prehrávania OK rovno stiahne. Obraz sa líši len pri zapnutí.

use orchidea_tv::Kluc;
use orchidea_tv::iptv::{
    DetailVod, DielVod, OdozvaDetailuVod, PrikazDetailuVod, UdajeDetailuVod, UdalostDetailuVod,
    ZonaDetailuVod,
};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::TEMY;

fn film() -> UdajeDetailuVod {
    UdajeDetailuVod {
        nazov: "Skúšobný film".into(),
        rok: Some(2020),
        trvanie_min: Some(95),
        ..Default::default()
    }
}

fn serial() -> UdajeDetailuVod {
    let diel = |s: u32, c: u32| DielVod {
        id: format!("{s}-{c}"),
        sezona: s,
        cislo: Some(c),
        meno: format!("Diel {c}"),
        trvanie_min: Some(40),
    };
    UdajeDetailuVod {
        nazov: "Skúšobný seriál".into(),
        sezony: vec![1, 2],
        diely: vec![diel(1, 1), diel(1, 2), diel(2, 1)],
        ..Default::default()
    }
}

fn k(o: &mut DetailVod, kl: Kluc) -> OdozvaDetailuVod {
    o.udalost(UdalostDetailuVod::Kluc(kl))
}

fn v() -> Vzhlad<'static> {
    Vzhlad { tema: TEMY[0], pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk }
}

#[test]
fn bez_zapnutia_ako_doteraz() {
    let mut f = DetailVod::novy(StupnicaTv::REFERENCNA, film());
    assert_eq!(k(&mut f, Kluc::Vpravo).prikaz, None);
    assert!(!f.na_stiahnuti());
    assert_eq!(k(&mut f, Kluc::Ok).prikaz, Some(PrikazDetailuVod::Prehraj));
    let mut s = DetailVod::novy(StupnicaTv::REFERENCNA, serial());
    assert_eq!(k(&mut s, Kluc::Ok).prikaz, Some(PrikazDetailuVod::PrehrajDiel("1-1".into())));
}

#[test]
fn film_prehrat_a_stiahnut() {
    let mut f = DetailVod::novy(StupnicaTv::REFERENCNA, film()).so_stiahnutim(false);
    assert!(!f.na_stiahnuti());
    assert!(k(&mut f, Kluc::Vpravo).prekresli.is_some());
    assert!(f.na_stiahnuti());
    assert_eq!(k(&mut f, Kluc::Ok).prikaz, Some(PrikazDetailuVod::Stiahni(None)));
    k(&mut f, Kluc::Vlavo);
    assert_eq!(k(&mut f, Kluc::Ok).prikaz, Some(PrikazDetailuVod::Prehraj));
    // bez prehrávania je Stiahnuť jediné tlačidlo
    let mut b = DetailVod::novy(StupnicaTv::REFERENCNA, film()).so_stiahnutim(true);
    assert!(b.na_stiahnuti());
    k(&mut b, Kluc::Vlavo);
    assert_eq!(k(&mut b, Kluc::Ok).prikaz, Some(PrikazDetailuVod::Stiahni(None)));
}

#[test]
fn serial_seria_a_diel() {
    let mut s = DetailVod::novy(StupnicaTv::REFERENCNA, serial()).so_stiahnutim(false);
    // ▶ na dieli = Stiahnuť v riadku, OK stiahne diel; ◀ späť a OK prehrá
    k(&mut s, Kluc::Vpravo);
    assert!(s.na_stiahnuti());
    k(&mut s, Kluc::Dole);
    assert_eq!(k(&mut s, Kluc::Ok).prikaz, Some(PrikazDetailuVod::Stiahni(Some("1-2".into()))));
    k(&mut s, Kluc::Vlavo);
    assert_eq!(k(&mut s, Kluc::Ok).prikaz, Some(PrikazDetailuVod::PrehrajDiel("1-2".into())));
    // ▲ na sezóny, ▶ na sezónu 2, ▶ = Stiahnuť sezónu 2, ▼ do dielov
    k(&mut s, Kluc::Hore);
    k(&mut s, Kluc::Hore);
    assert_eq!(s.zameranie().0, ZonaDetailuVod::Sezony);
    k(&mut s, Kluc::Vpravo);
    assert!(!s.na_stiahnuti());
    k(&mut s, Kluc::Vpravo);
    assert!(s.na_stiahnuti());
    assert_eq!(k(&mut s, Kluc::Ok).prikaz, Some(PrikazDetailuVod::StiahniSeriu(2)));
    k(&mut s, Kluc::Dole);
    assert_eq!((s.zameranie().0, s.na_stiahnuti()), (ZonaDetailuVod::Diely, false));
    // bez prehrávania OK na dieli stiahne
    let mut b = DetailVod::novy(StupnicaTv::REFERENCNA, serial()).so_stiahnutim(true);
    assert_eq!(k(&mut b, Kluc::Ok).prikaz, Some(PrikazDetailuVod::Stiahni(Some("1-1".into()))));
}

#[test]
fn obraz_len_pri_zapnuti() {
    for u in [film(), serial()] {
        let povodny = DetailVod::novy(StupnicaTv::REFERENCNA, u.clone()).kresli(&v(), 0.5).p.body;
        let so = DetailVod::novy(StupnicaTv::REFERENCNA, u).so_stiahnutim(false);
        let obraz = so.kresli(&v(), 0.5).p;
        assert_eq!(obraz.body.len(), povodny.len());
        assert_ne!(obraz.body, povodny, "tlačidlo Stiahnuť je vidieť");
    }
}
