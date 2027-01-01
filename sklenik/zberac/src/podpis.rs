//! **H505 – stav podpisov na serveri zberača a na PC** ([`Stav`] v priečinku `_aktualizacia`).
//!
//! Podpis balíka overuje [`sklenik_korene::podpis_balika`] kľúčmi [`sklenik_korene::kanal::VEREJNY_KLUC`] – jediné miesto
//! s verejnými kľúčmi:
//!
//! - **server** po stiahnutí z GitHubu ([`crate::stahovanie`]);
//! - **zberač na PC** pri prevzatí zo servera ([`crate::synchronizacia::prevezmi_zberac`]) a znova pred výmenou seba
//!   a Zapisovača, teda aj pri ručne vloženom balíku ([`crate::aktualizacia`]);
//! - **krabička** pred zápisom na kartu (KLÍČ).
//!
//! Každé z nich podpis vyžaduje natrvalo odvtedy, čo samo raz overilo platný; dovtedy berie balíky ako pred H505.

use sklenik_korene::aktualizacia::Balik;
use sklenik_korene::podpis_balika::Stav;
use std::path::Path;
use std::sync::Mutex;

/// Balík `b` s platným podpisom sa prijal – podpis je odteraz povinný a starší balík už neplatí. Chyba zápisu prijatie
/// nezastaví (zapíše sa pri ďalšom balíku).
pub fn prijmi(akt: &Path, b: &Balik) {
    prijmi_cas(akt, &b.druh, &b.arch, b.cas);
}

/// [`prijmi`] pre obraz karty (H508).
pub fn prijmi_cas(akt: &Path, druh: &str, arch: &str, cas: u64) {
    let mut s = Stav::citaj(akt);
    s.prijmi_cas(druh, arch, cas);
    let _ = std::fs::create_dir_all(akt).and_then(|()| s.zapis(akt));
}

/// Riadok o stave podpisov do denníka – po štarte a potom len pri zmene.
pub fn veta_raz(akt: &Path) -> Option<String> {
    static POSLEDNA: Mutex<&str> = Mutex::new("");
    let v = Stav::citaj(akt).veta();
    let mut p = POSLEDNA.lock().ok()?;
    (std::mem::replace(&mut *p, v) != v).then(|| v.to_string())
}

/// Skúšobný podpis pre skúšky celého zberača: `popis.podpis` verejným skúšobným kľúčom k balíku v priečinku `d`.
#[cfg(test)]
pub fn skusobny(d: &Path) -> Vec<u8> {
    use orchidea_kryptografia::dvojpodpis::{SKUSOBNE_SEMENO, TajneKluce};
    use sklenik_korene::{aktualizacia::POPIS, podpis_balika};
    let popis = std::fs::read(d.join(POPIS)).unwrap();
    let t = TajneKluce::z_nahody(&SKUSOBNE_SEMENO).podpis(podpis_balika::KONTEXT, &popis, &[0; 16]).unwrap();
    std::fs::write(d.join(podpis_balika::SUBOR), &t).unwrap();
    t.into_bytes()
}
