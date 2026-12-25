//! Kontrola vstavaných skladieb (H435): zápis sa prečíta bez neznámych znakov, má pôvod, dôvod voľnosti a profil,
//! takty sú úplné a rozsah sedí s profilom (Š: najviac dve oktávy okolo c¹).

use crate::SKLADBY;
use crate::abc::{Skladba, citaj};

fn vsetky() -> Vec<(&'static str, Skladba)> {
    SKLADBY
        .iter()
        .map(|(meno, text)| (*meno, citaj(text).unwrap_or_else(|e| panic!("{meno}: {e:?}"))))
        .collect()
}

#[test]
fn skladby_su_uplne_a_volne() {
    let s = vsetky();
    assert_eq!(s.len(), SKLADBY.len());
    for (meno, sk) in &s {
        assert!(!sk.nazov.is_empty(), "{meno}: názov");
        assert_eq!(sk.nezname, 0, "{meno}: neznáme znaky");
        for kluc in ["povod", "volne", "profil"] {
            assert!(sk.doplnok(kluc).is_some_and(|v| !v.is_empty()), "{meno}: chýba %%orchidea-{kluc}");
        }
        assert!(
            sk.doplnok("povod").is_some_and(|v| v.contains("vlastná úprava")),
            "{meno}: úprava musí byť vlastná"
        );
        assert!(sk.neuplne_takty().is_empty(), "{meno}: neúplné takty {:?}", sk.neuplne_takty());
        assert!(sk.noty.len() >= 24 && !sk.akordy.is_empty(), "{meno}: noty a akordy");
        let (od, po) = sk.rozsah().expect("noty");
        assert!((48..=84).contains(&od) && (48..=84).contains(&po), "{meno}: rozsah {od}–{po}");
        if sk.doplnok("profil").is_some_and(|p| p.contains('Š')) {
            assert!(po - od <= 19, "{meno}: rozsah pre špeciálnu školu {od}–{po}");
        }
    }
}

#[test]
fn tri_skladby_spravne_vysky() {
    let s = vsetky();
    let noty = |m: &str, n: usize| -> Vec<u8> {
        s.iter()
            .find(|(k, _)| *k == m)
            .map(|(_, sk)| sk.noty.iter().take(n).map(|x| x.nota).collect())
            .unwrap_or_default()
    };
    // Tichá noc: g a g e, g a g e, d² d² h¹
    assert_eq!(noty("ticha-noc", 11), [67, 69, 67, 64, 67, 69, 67, 64, 74, 74, 71]);
    // Óda na radosť: e e f g g f e d c c d e e d d
    assert_eq!(noty("oda-na-radost", 15), [64, 64, 65, 67, 67, 65, 64, 62, 60, 60, 62, 64, 64, 62, 62]);
    // Kánon D: fis² e² d² cis² h¹ a¹ h¹ cis² dvakrát (opakovanie)
    assert_eq!(noty("kanon-d", 16), [78, 76, 74, 73, 71, 69, 71, 73, 78, 76, 74, 73, 71, 69, 71, 73]);
    let ticha = &s.iter().find(|(k, _)| *k == "ticha-noc").unwrap().1;
    assert_eq!((ticha.takt, ticha.tempo, ticha.dlzka), ((6, 8), 75.0, 12 * 1440));
}
