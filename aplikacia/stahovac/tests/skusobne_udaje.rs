//! Program so skúšobnými údajmi (`--skuska`) má vlastný priečinok a skutočných údajov sa nedotkne.

#![cfg(not(target_family = "wasm"))]

use orchidea_stahovac::nastavenia::Nastavenia;
use orchidea_stahovac::system;

#[test]
fn oddeleny_priecinok() {
    let ozajstny = system::priecinok_aplikacie().unwrap();
    system::zapni_skusku();
    let p = system::priecinok_aplikacie().unwrap();
    assert!(p.is_dir() && p != ozajstny && p.parent() == ozajstny.parent(), "{}", p.display());
    let n = Nastavenia::default();
    assert!(n.priecinok.starts_with(&p) && n.na_stiahnutie.starts_with(&p), "{:?}", n.na_stiahnutie);
    let _ = std::fs::remove_dir_all(p);
}
