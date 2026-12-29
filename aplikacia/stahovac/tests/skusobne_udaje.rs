//! Program so skúšobnými údajmi (`--skuska`) má vlastný priečinok a skutočných údajov sa nedotkne.

// v Androide domovský priečinok nie je a program preň nie je
#![cfg(not(any(target_family = "wasm", target_os = "android")))]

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
