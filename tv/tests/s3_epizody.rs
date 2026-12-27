//! **Kinovňa – epizódy seriálu v náhľade dielu** (vlastník 25. 12. 23:46–23:49, plán 25. 12. bod 6a; vlákno C):
//! v náhľade každého dielu (aj z Pokračovať v sledovaní) tlačidlá „Prejsť na seriál“ (detail seriálu o úroveň
//! vyššie) a „Predchádzajúca epizóda“ (náhľad predošlého dielu, aj z predošlej série). Predošlý diel si náhľad nájde
//! v deťoch seriálu – vypýta ich až po stlačení (minimum požiadaviek na server), každé raz; pri prvom dieli tlačidlo
//! nie je; keď hľadanie nič nenájde, tlačidlo zmizne. Obraz: tlačidlá v bezpečnej ploche, celé popisy, čitateľné
//! pri každej veľkosti písma a jazyku.

#![allow(dead_code)]

#[path = "../../vzhlad/examples/navrh/obrazky.rs"]
mod obrazky;
#[path = "../examples/navrh_domova/ukazka.rs"]
mod ukazka;

use lyra_s3::typy::{DetailPolozky, SuhrnPolozky};
use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::{AkciaS3, DetailS3, UdalostDetailuS3, ZonaDetailu};
use orchidea_tv::texty::{self, Jazyk};
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_OKRAJ_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_Y, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;

fn stupnica(v: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, v))
}

/// Diel ukážkového seriálu podľa identifikátora (súhrn z detí sezóny – ako karta Pokračovať v sledovaní).
fn suhrn_dielu(id: &str) -> SuhrnPolozky {
    ["s1x0", "s1x1", "s1x2"]
        .iter()
        .flat_map(|s| ukazka::diely_s3(s))
        .find(|d| d.id == id)
        .unwrap_or_else(|| panic!("diel {id}"))
}

/// Náhľad dielu hneď zo súhrnu (H117).
fn nahlad(id: &str, st: StupnicaTv) -> DetailS3 {
    DetailS3::novy(DetailPolozky::zo_suhrnu(suhrn_dielu(id)), st)
}

/// Hostiteľ: dodá deti, o ktoré náhľad požiada (seriál `s1` → sezóny, sezóna → diely); vráti vypýtané
/// identifikátory a poslednú akciu, ktorú náhľad po deťoch vrátil (Otvor predošlého dielu).
fn obsluz(d: &mut DetailS3) -> (Vec<String>, Option<AkciaS3>) {
    let mut ziadane = Vec::new();
    let mut akcia = None;
    loop {
        let v = d.potrebne_deti();
        if v.is_empty() {
            return (ziadane, akcia);
        }
        for id in v {
            let deti = if id == "s1" { ukazka::sezony_s3() } else { ukazka::diely_s3(&id) };
            ziadane.push(id.clone());
            let a = d.udalost(UdalostDetailuS3::Deti(id, deti));
            if !matches!(a, AkciaS3::Nic) {
                akcia = Some(a);
            }
        }
    }
}

fn kluc(d: &mut DetailS3, k: Kluc) -> AkciaS3 {
    d.udalost(UdalostDetailuS3::Kluc(k))
}

/// Počet tlačidiel hlavnej časti (◀ ▶ po rade).
fn pocet_tlacidiel(d: &DetailS3) -> usize {
    let mut d = d.clone();
    while d.zameranie().is_some_and(|z| z.0 == ZonaDetailu::Tlacidla && z.1 > 0) {
        kluc(&mut d, Kluc::Vlavo);
    }
    let mut n = 1;
    loop {
        let pred = d.zameranie();
        kluc(&mut d, Kluc::Vpravo);
        if d.zameranie() == pred {
            return n;
        }
        n += 1;
    }
}

fn na_tlacidlo(d: &mut DetailS3, i: usize) {
    while d.zameranie().is_some_and(|z| z.0 == ZonaDetailu::Tlacidla && z.1 > 0) {
        kluc(d, Kluc::Vlavo);
    }
    for _ in 0..i {
        kluc(d, Kluc::Vpravo);
    }
    assert_eq!(d.zameranie(), Some((ZonaDetailu::Tlacidla, i)));
}

/// Akcia každého tlačidla po OK (s hostiteľom, ktorý dodá deti): (akcia po OK, akcia po deťoch, vypýtané deti).
fn akcie_tlacidiel(d: &DetailS3) -> Vec<(AkciaS3, Option<AkciaS3>, Vec<String>)> {
    (0..pocet_tlacidiel(d))
        .map(|i| {
            let mut d = d.clone();
            na_tlacidlo(&mut d, i);
            let a = kluc(&mut d, Kluc::Ok);
            let (ziadane, po) = obsluz(&mut d);
            (a, po, ziadane)
        })
        .collect()
}

/// Predošlý diel, ktorý náhľad otvorí po „Predchádzajúca epizóda“ (a vypýtané deti), alebo `None` – tlačidlo nie je.
fn predosly(id: &str) -> Option<(String, Vec<String>)> {
    let d = nahlad(id, stupnica(VelkostPisma::Bezne));
    akcie_tlacidiel(&d).into_iter().find_map(|(a, po, ziadane)| match (a, po) {
        (AkciaS3::Otvor(x), _) | (_, Some(AkciaS3::Otvor(x))) if x != "s1" => Some((x, ziadane)),
        _ => None,
    })
}

#[test]
fn prejst_na_serial_z_nahladu_dielu() {
    let st = stupnica(VelkostPisma::Bezne);
    for id in ["e1", "s1x1e1", "s1x0e2"] {
        let akcie = akcie_tlacidiel(&nahlad(id, st));
        let na_serial = akcie.iter().filter(|(a, ..)| matches!(a, AkciaS3::Otvor(x) if x == "s1")).count();
        assert_eq!(na_serial, 1, "{id}: Prejsť na seriál otvorí detail seriálu s1");
        assert!(
            akcie.iter().all(|(a, _, z)| !matches!(a, AkciaS3::Otvor(x) if x == "s1") || z.is_empty()),
            "{id}: na seriál bez požiadaviek na deti"
        );
    }
    // detail seriálu a filmu tlačidlá dielu nemajú (5 a 7 ako doteraz)
    let s = DetailS3::novy(ukazka::detail_serialu_s3(), st);
    assert_eq!(pocet_tlacidiel(&s), 5);
    let f = DetailS3::novy(ukazka::detail_filmu_s3(), st);
    assert_eq!(pocet_tlacidiel(&f), 7);
}

#[test]
fn predchadzajuca_epizoda_v_sezone_aj_z_predoslej() {
    // v sezóne: S2E3 → S2E2 (sezóny, diely S2)
    assert_eq!(predosly("e1"), Some(("s1x2e2".into(), vec!["s1".into(), "s1x2".into()])));
    // S2E5 → S2E4 nemá súbor → najbližší dostupný S2E3
    assert_eq!(predosly("s1x2e5").map(|p| p.0), Some("e1".into()));
    // prvý diel S2 → posledný diel S1 (sezóny, S2, S1 – každé raz)
    assert_eq!(predosly("s1x2e1"), Some(("s1x1e5".into(), vec!["s1".into(), "s1x2".into(), "s1x1".into()])));
    // špeciály sa s riadnymi sériami nemiešajú
    assert_eq!(predosly("s1x0e2").map(|p| p.0), Some("s1x0e1".into()));
    // prvý diel prvej série a prvý špeciál – tlačidlo nie je (ani požiadavka)
    for id in ["s1x1e1", "s1x0e1"] {
        let d = nahlad(id, stupnica(VelkostPisma::Bezne));
        assert_eq!(pocet_tlacidiel(&d), 6, "{id}: Prehrať, Prejsť na seriál a 4 okrúhle");
        assert!(akcie_tlacidiel(&d).iter().all(|(.., z)| z.is_empty()), "{id}: žiadne deti");
        assert_eq!(predosly(id), None);
    }
    assert_eq!(
        pocet_tlacidiel(&nahlad("e1", stupnica(VelkostPisma::Bezne))),
        8,
        "s Od začiatku a Predchádzajúcou"
    );
}

/// Deti len po stlačení, každé raz; opakované stlačenie (napr. po chybe siete) vypýta chýbajúce znova; predošlý
/// diel sa otvorí, až keď deti prídu; keď predošlý diel nie je, tlačidlo zmizne a zameranie ostane v rade.
#[test]
fn predchadzajuca_epizoda_poziadavky_a_bez_vysledku() {
    let st = stupnica(VelkostPisma::Bezne);
    let mut d = nahlad("s1x2e1", st);
    assert!(d.potrebne_deti().is_empty(), "pred stlačením nič");
    let i = (0..pocet_tlacidiel(&d))
        .find(|&i| {
            let mut c = d.clone();
            na_tlacidlo(&mut c, i);
            kluc(&mut c, Kluc::Ok);
            c.potrebne_deti() == ["s1"]
        })
        .expect("tlačidlo Predchádzajúca epizóda");
    na_tlacidlo(&mut d, i);
    assert_eq!(kluc(&mut d, Kluc::Ok), AkciaS3::Nic, "čaká na deti");
    assert_eq!(d.potrebne_deti(), ["s1"]);
    assert!(d.potrebne_deti().is_empty(), "každé raz");
    // server neodpovedal – druhé stlačenie vypýta znova
    assert_eq!(kluc(&mut d, Kluc::Ok), AkciaS3::Nic);
    assert_eq!(d.potrebne_deti(), ["s1"]);
    assert_eq!(
        d.udalost(UdalostDetailuS3::Deti("s1".into(), ukazka::sezony_s3())),
        AkciaS3::Nic,
        "ešte diely"
    );
    let (ziadane, po) = obsluz(&mut d);
    assert_eq!(ziadane, ["s1x2", "s1x1"]);
    assert_eq!(po, Some(AkciaS3::Otvor("s1x1e5".into())));
    // deti už sú – ďalšie stlačenie otvorí hneď, bez požiadaviek
    assert_eq!(kluc(&mut d, Kluc::Ok), AkciaS3::Otvor("s1x1e5".into()));
    assert!(d.potrebne_deti().is_empty());

    // diel bez čísel, ktorý v sezónach nie je – hľadanie nič nenájde → tlačidlo zmizne
    let mut s = suhrn_dielu("e1");
    (s.id, s.cislo_sezony, s.cislo_dielu) = ("x9".into(), None, None);
    let mut d = DetailS3::novy(DetailPolozky::zo_suhrnu(s), st);
    let n = pocet_tlacidiel(&d);
    let i = (0..n)
        .find(|&i| {
            let mut c = d.clone();
            na_tlacidlo(&mut c, i);
            kluc(&mut c, Kluc::Ok);
            c.potrebne_deti() == ["s1"]
        })
        .expect("tlačidlo Predchádzajúca epizóda");
    na_tlacidlo(&mut d, i);
    kluc(&mut d, Kluc::Ok);
    let (ziadane, po) = obsluz(&mut d);
    assert_eq!(ziadane, ["s1"], "sezóna bez čísla sa nedá určiť – diely netreba");
    assert!(matches!(po, Some(AkciaS3::Prekresli(_))), "prekresliť bez tlačidla: {po:?}");
    assert_eq!(pocet_tlacidiel(&d), n - 1);
    assert!(d.zameranie().is_some_and(|z| z.0 == ZonaDetailu::Tlacidla && z.1 < n - 1));
}

fn v_bezpecnej_ploche(x: f32, y: f32, w: f32, h: f32) -> bool {
    x >= TV_OKRAJ_BEZ_OREZANIA_X - 0.5
        && x + w <= 1920.0 - TV_OKRAJ_BEZ_OREZANIA_X + 0.5
        && y >= TV_OKRAJ_BEZ_OREZANIA_Y - 0.5
        && y + h <= 1080.0 - TV_OKRAJ_BEZ_OREZANIA_Y + 0.5
}

/// Náhľad dielu pri každej veľkosti písma, troch televízoroch a jazyku: každé tlačidlo dosiahnuteľné a celé
/// v bezpečnej ploche, popisy „Prejsť na seriál“ a „Predchádzajúca epizóda“ celé, texty čitateľné (kontrast, nie
/// menšie ako popis, bez prekrytia).
#[test]
fn nahlad_dielu_citatelny_pri_kazdom_pisme_a_jazyku() {
    let mut chyby = Vec::new();
    for vp in VelkostPisma::VSETKY {
        for (sw, sh) in [(95, 54), (111, 62), (70, 39)] {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
            let d = nahlad("e1", st);
            let mut c = d.clone();
            for i in 0..pocet_tlacidiel(&d) {
                na_tlacidlo(&mut c, i);
                let o = c.zamerany_prvok().expect("tlačidlo");
                if !v_bezpecnej_ploche(o.x, o.y, o.w, o.h) {
                    chyby.push(format!("{} {sw}×{sh}: tlačidlo {i} {o:?} mimo bezpečnej plochy", vp.text()));
                }
            }
            for j in Jazyk::VSETKY {
                let meno = format!("{} {sw}×{sh} {}", vp.text(), j.kod());
                merat_kontrast(true);
                let mut k = d.kresli(&Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j }, 1.0);
                merat_kontrast(false);
                let m: Vec<Meranie> = k.merania.take().unwrap_or_default();
                for kl in ["s3.detail.na_serial", "s3.detail.predosla_epizoda"] {
                    if !m.iter().any(|x| x.co == texty::text(j, kl)) {
                        chyby.push(format!("{meno}: „{}“ sa nezmestil celý", texty::text(j, kl)));
                    }
                }
                for x in &m {
                    if let Some(min) = pozadovany_kontrast(&NOC, x, true)
                        && x.najmensi + 1e-6 < min
                    {
                        chyby.push(format!("{meno}: „{}“ {:.2} : 1, treba {min}", x.co, x.najmensi));
                    }
                }
                let t: Vec<&Meranie> = m.iter().filter(|x| !x.ikona && !x.co.trim().is_empty()).collect();
                let popis = d.stupnica().popis.velkost;
                for (i, a) in t.iter().enumerate() {
                    if !v_bezpecnej_ploche(a.x, a.y, a.w, a.h) {
                        chyby.push(format!("{meno}: „{}“ mimo bezpečnej plochy", a.co));
                    }
                    if a.velkost + 1e-3 < popis {
                        chyby.push(format!("{meno}: „{}“ menší ako popis", a.co));
                    }
                    for b in &t[i + 1..] {
                        if a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y {
                            chyby.push(format!("{meno}: „{}“ sa prekrýva s „{}“", a.co, b.co));
                        }
                    }
                }
            }
        }
    }
    chyby.dedup();
    assert!(
        chyby.is_empty(),
        "{} chýb:\n{}",
        chyby.len(),
        chyby.iter().take(40).cloned().collect::<Vec<_>>().join("\n")
    );
}
