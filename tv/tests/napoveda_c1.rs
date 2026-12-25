//! **Fronta C, bod 1 – riadok nápovedy** (posudok Fable 25. 12., bod 7): texty (cs/sk/en, každý znak v písme,
//! kľúč v jedinom katalógu), obsah riadku podľa stavu obrazovky a viditeľnosť dôležitých položiek pri každej
//! veľkosti písma a jazyku.

#![allow(dead_code)]

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
mod obrazky;
#[path = "../examples/navrh_domova/ukazka.rs"]
mod ukazka;

use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::napoveda::{KATALOG, Tlacidlo};
use orchidea_tv::nastavenia::{
    NastaveniaSystemu, OknoSystemu, RiadokSystemu, StrankaSystemu, UdajeSystemu, UdalostSystemu,
};
use orchidea_tv::s3::{AkciaS3, KniznicaS3, UdalostKniznice, Zalozka};
use orchidea_tv::texty::{self, Jazyk};
use orchidea_vzhlad::kreslic::merat_kontrast;
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;

#[test]
fn c1_katalog_napovedy_uplny_a_v_pisme() {
    let p = orchidea_pismo::Pismo::stonka();
    for (i, (k, cs, sk, en)) in KATALOG.iter().enumerate() {
        assert!(k.starts_with("napoveda."), "{k}");
        assert!(KATALOG[i + 1..].iter().all(|(d, ..)| d != k), "{k} dvakrát");
        for t in [cs, sk, en] {
            assert!(!t.trim().is_empty(), "{k}");
            for c in t.chars().filter(|c| !c.is_whitespace()) {
                assert!(p.ma(c), "{k}: znak „{c}“ nie je v písme");
            }
        }
        // kľúč sa nájde (žiadny iný katalóg ho nezakryje inou hodnotou)
        assert_eq!(texty::text(Jazyk::Sk, k), *sk, "{k}");
        assert_eq!(texty::text(Jazyk::Cs, k), *cs, "{k}");
        assert_eq!(texty::text(Jazyk::En, k), *en, "{k}");
    }
}

fn udaje(j: Jazyk) -> UdajeSystemu {
    UdajeSystemu { jazyk: j, priestorovy_zvuk: Some(true), ..UdajeSystemu::default() }
}

fn texty_na_obrazovke(n: &NastaveniaSystemu, j: Jazyk) -> Vec<String> {
    let vz = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
    merat_kontrast(true);
    let mut k = n.kresli(&vz, 1.0);
    merat_kontrast(false);
    k.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect()
}

/// Nastavenia: riadok podľa stavu (zoznam Základné / Rozšírené, okno výberu, kalibrácia okrajov bez riadku).
#[test]
fn c1_nastavenia_obsah_podla_stavu() {
    let mut n = NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, udaje(Jazyk::Sk));
    assert_eq!(
        n.riadok_napovedy(),
        vec![
            (Tlacidlo::Ok, "napoveda.otvorit"),
            (Tlacidlo::Spat, "napoveda.zavriet"),
            (Tlacidlo::Strana, "napoveda.strana"),
            (Tlacidlo::Cislice, "napoveda.pismeno"),
        ]
    );
    while n.zameranie() != Some(RiadokSystemu::Jazyk) {
        n.udalost(UdalostSystemu::Kluc(Kluc::Dole));
    }
    let o = n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
    assert!(matches!(n.okno(), OknoSystemu::Vyber(RiadokSystemu::Jazyk, _)));
    assert_eq!(
        n.riadok_napovedy(),
        vec![(Tlacidlo::Ok, "napoveda.vybrat"), (Tlacidlo::Spat, "napoveda.zrusit")]
    );
    // otvorenie výberu prekreslí aj riadok nápovedy (vpravo v riadku nadpisu)
    let p = o.prekresli.expect("prekreslenie");
    assert!(p.y < StupnicaTv::REFERENCNA.okraj_y() + 10.0, "prekreslenie bez riadku nadpisu: {p:?}");
    n.udalost(UdalostSystemu::Kluc(Kluc::Spat));
    n.udalost(UdalostSystemu::Kluc(Kluc::Koniec));
    n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
    assert_eq!(n.stranka(), StrankaSystemu::Rozsirene);
    assert_eq!(n.riadok_napovedy()[1], (Tlacidlo::Spat, "napoveda.spat"));
}

/// Nastavenia: OK a Späť (prvé dve položky) sú na obrazovke pri každej veľkosti písma a jazyku – v riadku nadpisu
/// vpravo; menej dôležité (CH, číslice) môžu pri väčšom písme vypadnúť.
#[test]
fn c1_nastavenia_ok_a_spat_vzdy_vidno() {
    for vp in VelkostPisma::VSETKY {
        for (palce_sirka, palce_vyska) in [(95, 54), (111, 62), (70, 39)] {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(palce_sirka, palce_vyska, vp));
            for j in Jazyk::VSETKY {
                let n = NastaveniaSystemu::nove(st, udaje(j));
                let t = texty_na_obrazovke(&n, j);
                for kl in ["napoveda.otvorit", "napoveda.zavriet"] {
                    let text = texty::text(j, kl);
                    assert!(
                        t.iter().any(|x| x == text),
                        "{vp:?} {palce_sirka}×{palce_vyska} {j:?}: chýba „{text}“"
                    );
                }
                assert!(t.iter().any(|x| x == "OK"), "{vp:?} {j:?}: chýba kláves OK");
            }
        }
    }
}

fn s_filmami(st: StupnicaTv) -> KniznicaS3 {
    let mut s = KniznicaS3::nova(st, Zalozka::Filmy);
    let f = s.potrebna_strana().expect("žiadosť");
    s.udalost(UdalostKniznice::Strana(Box::new(f), Box::new(ukazka::strana_s3("m", 0, 60, Some("k2")))));
    s
}

/// Kinovňa – knižnica: na karte skryté skratky (☰ obľúbené, číslice skok na písmeno, Späť menu), na Filtroch OK;
/// prechod medzi hlavičkou a mriežkou prekreslí hlavičku (riadok je v nej); na obrazovke pri každom písme aspoň
/// prvá položka.
#[test]
fn c1_kinovna_kniznica_podla_zony() {
    let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
    let mut s = s_filmami(st);
    // na karte
    while !matches!(s.riadok_napovedy().first(), Some((Tlacidlo::Ponuka, _))) {
        assert_ne!(s.udalost(UdalostKniznice::Kluc(Kluc::Dole)), AkciaS3::Nic, "karta sa nedá zamerať");
    }
    assert_eq!(
        s.riadok_napovedy(),
        vec![
            (Tlacidlo::Ponuka, "napoveda.oblubene"),
            (Tlacidlo::Cislice, "napoveda.pismeno"),
            (Tlacidlo::Spat, "napoveda.menu"),
        ]
    );
    // hore na Filtre – prekreslí sa pás hlavičky s riadkom
    let mut a = AkciaS3::Nic;
    for _ in 0..10 {
        a = s.udalost(UdalostKniznice::Kluc(Kluc::Hore));
        if s.riadok_napovedy().first() == Some(&(Tlacidlo::Ok, "napoveda.otvorit")) {
            break;
        }
    }
    assert_eq!(
        s.riadok_napovedy(),
        vec![(Tlacidlo::Ok, "napoveda.otvorit"), (Tlacidlo::Spat, "napoveda.menu")]
    );
    let AkciaS3::Prekresli(o) = a else { panic!("prechod do hlavičky bez prekreslenia: {a:?}") };
    assert!(o.y <= st.akcia_y() + 1.0, "prekreslenie bez hlavičky: {o:?}");
    // pri každom písme a jazyku aspoň „obľúbené“ (prvá položka) na obrazovke
    for vp in VelkostPisma::VSETKY {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        for j in Jazyk::VSETKY {
            let mut s = s_filmami(st);
            while !matches!(s.riadok_napovedy().first(), Some((Tlacidlo::Ponuka, _))) {
                s.udalost(UdalostKniznice::Kluc(Kluc::Dole));
            }
            let vz = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
            merat_kontrast(true);
            let mut k = s.kresli(&vz, 1.0);
            merat_kontrast(false);
            let t: Vec<String> = k.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect();
            let text = texty::text(j, "napoveda.oblubene");
            assert!(t.iter().any(|x| x == text), "{vp:?} {j:?}: chýba „{text}“");
        }
    }
    // Hľadať a panel filtrov: riadok nie je (plná hlavička)
    let s = KniznicaS3::nova(st, Zalozka::Hladat);
    assert!(s.riadok_napovedy().is_empty());
}
