//! H489: pamäť plagátov na karte, ktorú má chvíľu iný proces.

use super::*;
use crate::karta_pripojenie::skusobne_jadro::Karta;

/// **H489:** zaneprázdnená karta vypne pamäť na karte len na chvíľu – potom sa obrázky berú znova z nej, nie zo servera
/// (doteraz do konca behu všetky zo siete).
#[test]
fn h489_zaneprazdnena_karta_len_na_chvilu() {
    let k = Karta::nova("plagaty");
    let dir = k.koren.join("p2").join(PRIECINOK_NA_DATOVOM);
    let s = server(8, 0);
    karta_s_plagatmi(&s, &dir, 8);
    k.zaneprazdni(u32::MAX);
    let miesto = Box::new(MiestoPlagatov::Datovy(k.oddiely()));
    let (pl, riadky) = sluzba_h78(&s, 1, KartaPlagatov { miesto, ..karta_skusky(&dir) });
    // držanie oddielu (H78) potrebuje skutočné pripojenie – skúšobné jadro ho nemá
    pl.v.stav().drzanie_nejde = true;
    let (d, dorucene) = kanal_h78(&pl);
    pl.nastav("a", Arc::clone(&d), vec![z(0)]);
    cakaj_dorucene(&dorucene, 1);
    let r = cakaj_riadok(&riadky, "karta nejde");
    assert!(r.contains("zatiaľ len pamäť RAM"), "{r}");
    k.uvolni();
    let zo_siete = s.ziadosti.lock().unwrap().len();
    std::thread::sleep(Duration::from_millis(60));
    pl.nastav("a", d, (1..8).map(z).collect());
    cakaj_dorucene(&dorucene, 8);
    assert_eq!(s.ziadosti.lock().unwrap().len(), zo_siete, "z karty, nie zo servera");
    pl.skonci();
}
