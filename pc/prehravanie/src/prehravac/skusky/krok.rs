// SPDX-License-Identifier: Apache-2.0
//! Krok o snímku pri pozastavení a prehratie úseku, ktoré sa samo zastaví.

use super::*;

/// Poradie ukázanej snímky podľa času, ktorý dostane editor.
fn snimka<D: Dekoder<Snimka = (i64, Rc<()>)>>(x: &Pokus<D>) -> Option<i64> {
    let s = x.s.stav(x.teraz.get());
    assert_eq!(s.faza, Faza::Pozastavene);
    s.snimka_ns
}

fn krok<D: Dekoder<Snimka = (i64, Rc<()>)> + 'static>(x: &mut Pokus<D>, o: i32) -> i64 {
    x.s.krok_o(o, x.teraz.get());
    assert_eq!(x.bez(3 * S), Cakanie::default(), "po kroku zase spí");
    let t = snimka(x).unwrap();
    assert_eq!(x.s.poloha_ns(x.teraz.get()), t, "miesto je čas snímky");
    t
}

#[test]
fn krok_o_snimku_je_presny() {
    for (zvuk, trvanie) in [(true, 0), (true, 9 * MS), (false, 0)] {
        let subor = if zvuk { film } else { || Subor::novy(true, false, false) };
        let mut x = Pokus::s_dekoderom(subor, vec![true], None, (false, trvanie));
        x.bez(3 * S);
        // krok najprv sám pozastaví
        let n = x.s.platno.0.last().unwrap().1;
        x.snimky();
        let mut ma_byt = n;
        for o in [1, 1, 1, -1, -1, -1, -1, -1, 1, 5, -7, 1] {
            ma_byt += i64::from(o);
            assert_eq!(krok(&mut x, o), cas_snimky(ma_byt), "zvuk {zvuk}: krok {o}");
            assert_eq!(x.snimky().last().unwrap().1, ma_byt, "a je aj na obrazovke");
        }
        // toľko snímok dopredu sa bez odobratia zvuku nenačíta
        assert_eq!(krok(&mut x, 150), cas_snimky(ma_byt + 150));
        let videne = x.snimky();
        assert_eq!(videne.len(), 150, "každá raz");
        assert!(videne.iter().zip(ma_byt + 1..).all(|(v, n)| v.1 == n));
        assert_eq!(krok(&mut x, -150), cas_snimky(ma_byt));

        assert_eq!(x.s.stav(x.teraz.get()).pocty.vynechanych, 0);
        // pokračuje od ukázanej snímky, zvuk s ňou
        x.snimky();
        x.s.pozastav(false, x.teraz.get());
        x.bez(2 * S);
        assert_eq!(x.snimky()[0].1, ma_byt);
        // prvá snímka sa dekóduje od kľúčovej, o to začne neskôr
        let zahral = x.poloha_ms() - cas_snimky(ma_byt) / MS;
        assert!((1_940 - trvanie * KLUC / MS..2_060).contains(&zahral), "{zahral}");
        assert!(x.meskanie_ms().abs() <= 42);
    }
}

/// Obrazovka nestíha a snímku prijme až na niekoľký pokus: žiadna sa pri krokoch ani po posune nestratí.
#[test]
fn kroky_na_pomalej_obrazovke() {
    for (zvuk, odmietne) in [(false, 1), (false, 2), (false, 5), (true, 1), (true, 5)] {
        let subor = if zvuk { film } else { || Subor::novy(true, false, false) };
        let mut x = Pokus::s_dekoderom(subor, vec![true], None, (false, 3 * MS));
        x.bez(S);
        x.s.pozastav(true, x.teraz.get());
        x.bez(S);
        x.s.platno.4 = Nestiha { odmietne, neskor: 45 * MS, ..Nestiha::default() };
        for n in 50..130 {
            x.s.posun(cas_snimky(n), x.teraz.get());
            x.bez(S);
            assert_eq!(snimka(&x), Some(cas_snimky(n)), "zvuk {zvuk}, odmietne {odmietne}: posun");
        }
        let mut ma_byt = 129;
        for o in [1, 1, -1, -1, -1, 1, 10, 30, -20] {
            ma_byt += i64::from(o);
            assert_eq!(krok(&mut x, o), cas_snimky(ma_byt), "zvuk {zvuk}, odmietne {odmietne}: krok {o}");
        }
        assert_eq!(x.s.stav(x.teraz.get()).pocty.vynechanych, 0);
    }
}

/// Počítač pri prehrávaní nestíhal a dekodér časť snímok vynechával. Pri pozastavení na ne čas je: krok ich ukáže.
#[test]
fn kroky_po_vynechavani_snimok() {
    for zvuk in [true, false] {
        let subor = if zvuk { film } else { || Subor::novy(true, false, false) };
        let mut x = Pokus::s_dekoderom(subor, vec![true], None, (false, 3 * MS));
        x.bez(S);
        x.s.ubrat_do = i64::MAX;
        x.bez(S);
        let videne = x.snimky();
        assert!(videne.iter().filter(|v| v.1 % 2 == 1).count() < 40, "nepárne sa vynechávajú");
        x.s.pozastav(true, x.teraz.get());
        let mut ma_byt = videne.last().unwrap().1;
        for o in [1, 1, 1, -1, -2, 1, 5] {
            ma_byt += i64::from(o);
            assert_eq!(krok(&mut x, o), cas_snimky(ma_byt), "zvuk {zvuk}: krok {o}");
        }
        x.s.posun(cas_snimky(151), x.teraz.get());
        x.bez(S);
        assert_eq!(snimka(&x), Some(cas_snimky(151)), "aj posun ukáže presnú snímku");
    }
}

#[test]
fn kroky_na_okrajoch() {
    let posledna = (0..).take_while(|&n| cas_snimky(n) < TRVANIE).last().unwrap();
    let mut x = Pokus::novy(film, vec![true], None);
    x.s.pozastav(true, x.teraz.get());
    x.bez(S);
    assert_eq!(krok(&mut x, -1), 0, "pred prvou nie je nič");
    assert_eq!(krok(&mut x, 1), cas_snimky(1));
    assert_eq!(krok(&mut x, -3), 0);
    x.s.posun(TRVANIE - 100 * MS, x.teraz.get());
    x.bez(S);
    assert_eq!(krok(&mut x, 20), cas_snimky(posledna), "za poslednou nie je nič");
    assert_eq!(krok(&mut x, 1), cas_snimky(posledna));
    assert_eq!(krok(&mut x, -1), cas_snimky(posledna - 1));
    // posun za poslednú snímku: krok späť ju nájde
    x.s.posun(TRVANIE, x.teraz.get());
    x.bez(S);
    assert_eq!(snimka(&x), None);
    assert_eq!(krok(&mut x, -1), cas_snimky(posledna));
    // po konci filmu ostáva posledná; krok dozadu ho pozastaví
    x.s.pozastav(false, x.teraz.get());
    x.bez(2 * S);
    assert_eq!(x.s.stav(x.teraz.get()).faza, Faza::Skoncene);
    x.s.krok_o(1, x.teraz.get());
    x.bez(S);
    assert_eq!(x.s.stav(x.teraz.get()).faza, Faza::Skoncene);
    assert_eq!(krok(&mut x, -1), cas_snimky(posledna - 1));
}

/// Dielo otvorené až na konci a hneď krok späť: tak ho po dohraní otvorí okno.
#[test]
fn krok_spat_od_konca_suboru() {
    let mut x = Pokus::novy(film, vec![true; 2], None);
    x.s.zacni(TRVANIE, x.teraz.get());
    let t = krok(&mut x, -1);
    assert!((TRVANIE - 42 * MS..TRVANIE).contains(&t), "{t}");
}

/// Zo servera by bol každý krok späť nová požiadavka.
#[test]
fn zo_siete_sa_nekrokuje() {
    let mut x = Pokus::novy(film, vec![true], None);
    x.s.nastav_povod(Povod::Siet);
    x.bez(S);
    x.s.krok_o(-1, x.teraz.get());
    x.s.prehraj_usek(5 * S, 6 * S, x.teraz.get());
    x.bez(S);
    assert_eq!(x.s.stav(x.teraz.get()).faza, Faza::Hra);
    assert!((x.poloha_ms() - 2_000).abs() < 60);
}

/// Kroky, ktoré prídu, kým sa ešte len hľadá, sa spočítajú.
#[test]
fn rychle_kroky_za_sebou() {
    let mut x = Pokus::s_dekoderom(film, vec![true], None, (false, 5 * MS));
    x.s.posun(5 * S, x.teraz.get());
    x.s.pozastav(true, x.teraz.get());
    x.bez(3 * S);
    let od = snimka(&x).unwrap();
    for _ in 0..12 {
        x.s.krok_o(-1, x.teraz.get());
        x.bez(30 * MS);
    }
    x.bez(5 * S);
    let n = (0..).find(|&n| cas_snimky(n) == od).unwrap();
    assert_eq!(snimka(&x), Some(cas_snimky(n - 12)));
    for o in [1, 1, 1, -1] {
        x.s.krok_o(o, x.teraz.get());
    }
    x.bez(5 * S);
    assert_eq!(snimka(&x), Some(cas_snimky(n - 10)));
}

/// Strih: skryté snímky krok preskočí a medzera na spoji mu neprekáža.
#[test]
fn krok_cez_spoj_po_strihu() {
    let ma_byt = strih::viditelne();
    let mut x = strih::pokus(MS);
    x.s.pozastav(true, x.teraz.get());
    x.bez(S);
    let miesto = |x: &Pokus<_>| snimka(x).unwrap() / MS;
    assert_eq!(miesto(&x), ma_byt[0]);
    for t in &ma_byt[1..] {
        krok(&mut x, 1);
        assert_eq!(miesto(&x), *t, "dopredu");
    }
    for t in ma_byt.iter().rev().skip(1) {
        krok(&mut x, -1);
        assert_eq!(miesto(&x), *t, "dozadu");
    }
}

#[test]
fn usek_sa_sam_zastavi() {
    let useky = [(3_000, 4_000), (1_234, 1_900), (6_000, 6_020)];
    // koniec na každom mieste snímky a obnovy obrazovky
    for (od, po) in useky.into_iter().chain((0..45).map(|n| (2_000 + n, 2_500 + n))) {
        let mut x = Pokus::novy(film, vec![true], None);
        x.bez(S);
        x.snimky();
        x.s.prehraj_usek(od * MS, po * MS, x.teraz.get());
        assert_eq!(x.bez(4 * S), Cakanie::default(), "na konci spí");
        let videne: Vec<i64> = x.snimky().iter().map(|v| v.1).collect();
        // snímka patrí tam, kde je jej väčšia časť, ako v `lyra_stiahnutie::strih`
        let stred = |n: i64| (cas_snimky(n) + cas_snimky(n + 1)) / 2;
        let ma_byt: Vec<i64> =
            (0..).skip_while(|&n| stred(n) <= od * MS).take_while(|&n| stred(n) <= po * MS).collect();
        // úsek kratší než snímka ukáže aspoň tú, ktorou by sa začínal
        assert!(videne == ma_byt || ma_byt.is_empty() && videne.len() == 1, "{od}–{po}: {videne:?}");
        assert_eq!(snimka(&x), videne.last().map(|&n| cas_snimky(n)));
        assert!((x.poloha_ms() - po).abs() <= 63, "{po}: {}", x.poloha_ms());
        // ďalej sa hrá bez zastavenia
        x.s.pozastav(false, x.teraz.get());
        x.bez(S);
        assert_eq!(x.s.stav(x.teraz.get()).faza, Faza::Hra);
    }
}

#[test]
fn usek_zrusi_clovek_alebo_koniec_filmu() {
    let mut x = Pokus::novy(film, vec![true], None);
    x.s.prehraj_usek(2 * S, 3 * S, x.teraz.get());
    x.bez(S / 2);
    x.s.posun(5 * S, x.teraz.get());
    x.bez(S);
    assert_eq!(x.s.stav(x.teraz.get()).faza, Faza::Hra);
    x.s.prehraj_usek(2 * S, 3 * S, x.teraz.get());
    x.bez(S / 2);
    x.s.pozastav(true, x.teraz.get());
    x.s.pozastav(false, x.teraz.get());
    x.bez(S);
    assert_eq!(x.s.stav(x.teraz.get()).faza, Faza::Hra);
    // po konci filmu, z pauzy aj znova: vždy ostane stáť na poslednej snímke
    for po in (0..15).map(|n| TRVANIE + (n * 7 - 60) * MS).chain([20 * S, 20 * S]) {
        x.s.prehraj_usek(9 * S, po, x.teraz.get());
        x.bez(3 * S);
        let posledna = snimka(&x).unwrap();
        assert!(posledna > po.min(TRVANIE) - 63 * MS, "{posledna}");
    }
    x.s.pozastav(false, x.teraz.get());
    x.bez(S);
    assert_eq!(x.s.stav(x.teraz.get()).faza, Faza::Skoncene);
    x.s.prehraj_usek(S, 2 * S, x.teraz.get());
    x.bez(2 * S);
    assert!(snimka(&x).is_some_and(|t| (S..2 * S).contains(&t)));
}
