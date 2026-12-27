//! Veľké vzory Večernice: 539 vymyslených relácií na ôsmich staniciach cez víkend 26.–29. 3. 2027, keď sa mení
//! letný čas (`velky-program.json`), a výsledky (`velky-vysledky.json`): kľúče titulov a televízne dni, 89
//! požiadaviek (filter → sito), témy, produkcia, večer, 255 skladieb staníc pre večer a jedálniček. Výsledky sú
//! zapísané ako počet, prvé poradové čísla a odtlačok FNV-1a.
//!
//! **Súbory nie sú v repozitári ORCHIDEA:** vymyslené stanice v nich majú mená zhodné so skutočnými stanicami
//! a tie do repozitára nepatria (pravidlo ORCHIDEA). Skúška ich číta z priečinka v premennej `VECERNICA_VEKTORY`
//! (napr. klon Večernice `03-data/vektory`); bez nej sa preskočí.
#![cfg(not(target_family = "wasm"))]

mod spolocne;

use std::collections::{BTreeMap, HashSet};

use orchidea_media::json::Json;
use orchidea_tvprogram::json::filter_z_json;
use orchidea_tvprogram::krajiny::KONIEC_CS;
use orchidea_tvprogram::*;
use spolocne::*;

struct Velky {
    stanice: Vec<Stanica>,
    relacie: Vec<Relacia>,
    kontext: Kontext,
    vysledky: Json,
}

fn subor(meno: &str) -> Option<String> {
    let d = std::env::var_os("VECERNICA_VEKTORY")?;
    std::fs::read_to_string(std::path::Path::new(&d).join(meno)).ok()
}

fn velky() -> Option<Velky> {
    let (Some(program), Some(vysledky)) = (subor("velky-program.json"), subor("velky-vysledky.json")) else {
        eprintln!("veľké vzory Večernice: VECERNICA_VEKTORY nie je nastavená – preskočené");
        return None;
    };
    let j = rozober(&program);
    let k = j.kluc("kontext").unwrap();
    let mnozina = |m: &str| -> HashSet<String> { texty(k.kluc(m).unwrap()).into_iter().collect() };
    Some(Velky {
        stanice: stanice(j.kluc("stanice").unwrap()),
        relacie: relacie(j.kluc("relacie").unwrap()),
        kontext: Kontext {
            teraz: cele(k.kluc("teraz").unwrap()),
            polnoc: cele(k.kluc("polnoc").unwrap()),
            videne: mnozina("videne"),
            chcem: mnozina("chcem"),
            oblubene_stanice: mnozina("oblubeneStanice"),
            pasmo: Pasmo::default(),
        },
        vysledky: rozober(&vysledky),
    })
}

fn poradie(r: &Relacia) -> u32 {
    r.id.parse().expect("poradové číslo")
}

/// Porovná zoznam relácií so záznamom {pocet, odtlacok, prve}.
fn zaznam(nazov: &str, z: &[&Relacia], o: &Json) {
    let c: Vec<u32> = z.iter().map(|r| poradie(r)).collect();
    assert_eq!(c.len() as i64, cele(o.kluc("pocet").unwrap()), "{nazov}: počet");
    let prve: Vec<i64> = o.kluc("prve").unwrap().prvky().into_iter().map(cele).collect();
    assert_eq!(c.iter().take(5).map(|&x| i64::from(x)).collect::<Vec<_>>(), prve, "{nazov}: prvé");
    assert_eq!(odtlacok(c), o.kluc("odtlacok").unwrap().text().unwrap(), "{nazov}: odtlačok");
}

#[test]
fn kluce_a_dni() {
    let Some(v) = velky() else { return };
    let k = v.vysledky.kluc("kluce").unwrap();
    let tituly: HashSet<String> = v.relacie.iter().map(kluc_titulu).collect();
    assert_eq!(tituly.len() as i64, cele(k.kluc("titulov").unwrap()));
    let casti: HashSet<String> = v.relacie.iter().filter_map(kluc_casti).collect();
    assert_eq!(casti.len() as i64, cele(k.kluc("casti").unwrap()));
    let dni: BTreeMap<String, i64> =
        rozdel_na_dni(&v.relacie, Pasmo::default()).into_iter().map(|(d, r)| (d, r.len() as i64)).collect();
    let ocakavane: BTreeMap<String, i64> = match k.kluc("dni").unwrap() {
        Json::Objekt(o) => o.iter().map(|(d, n)| (d.clone(), cele(n))).collect(),
        _ => panic!("dni"),
    };
    assert_eq!(dni, ocakavane);
}

#[test]
fn poziadavky() {
    let Some(v) = velky() else { return };
    let vety = v.vysledky.kluc("vety").unwrap().prvky();
    assert_eq!(vety.len(), 89);
    for o in vety {
        let veta = o.kluc("veta").unwrap().text().unwrap();
        let f = filter_z_json(o.kluc("filter").unwrap());
        let s = sito(&f, &v.kontext);
        let z: Vec<&Relacia> = v.relacie.iter().filter(|r| s.vyhovuje(r)).collect();
        zaznam(&format!("veta „{veta}“"), &z, o);
    }
}

#[test]
fn temy_a_produkcia() {
    let Some(v) = velky() else { return };
    let Json::Objekt(temy) = v.vysledky.kluc("temy").unwrap() else { panic!("témy") };
    for (t, o) in temy {
        let tema = Tema::z_id(t).unwrap();
        let z: Vec<&Relacia> = v.relacie.iter().filter(|r| temy_relacie(r, false).contains(&tema)).collect();
        zaznam(&format!("téma {t}"), &z, o);
    }
    for (k, kod, cs_do) in
        [("SK", "SK", KONIEC_CS), ("CZ", "CZ", KONIEC_CS), ("CS", "CS", KONIEC_CS), ("CS-1989", "CS", 1989)]
    {
        let z: Vec<&Relacia> = v.relacie.iter().filter(|r| je_produkcia(r, kod, cs_do)).collect();
        zaznam(&format!("produkcia {k}"), &z, v.vysledky.kluc("produkcia").unwrap().kluc(k).unwrap());
    }
}

fn vecer_okno(v: &Velky, den: i64, od: i64, do_: i64) -> (i64, i64) {
    let p = v.kontext.pasmo;
    let polnoc = p.posun_dni(v.kontext.polnoc, den);
    (p.cas_dna(polnoc, od), p.cas_dna(polnoc, do_))
}

#[test]
fn vecer() {
    let Some(v) = velky() else { return };
    let mut i = 0;
    for povaha in [Povaha::Najlepsi, Povaha::Pokojny, Povaha::Pestry] {
        for (den, od, do_) in [(0, 1080, 1440), (1, 720, 1500)] {
            let o = &v.vysledky.kluc("vecer").unwrap().prvky()[i];
            i += 1;
            let (a, b) = vecer_okno(&v, den, od, do_);
            assert_eq!((a, b), (cele(o.kluc("od").unwrap()), cele(o.kluc("do").unwrap())), "okno večera");
            let vec = zloz_vecer(&v.relacie, &Zadanie::nove(a, b, povaha));
            assert_eq!(vec.volne, cele(o.kluc("volne").unwrap()), "{} {den}: voľné", povaha.id());
            let vyber: Vec<i64> = vec.relacie.iter().map(|r| i64::from(poradie(r))).collect();
            let oc: Vec<i64> = o.kluc("vyber").unwrap().prvky().into_iter().map(cele).collect();
            assert_eq!(vyber, oc, "{} deň {den}", povaha.id());
        }
    }
}

/// Každá podmnožina ôsmich staníc (bit j čísla poradie + 1 = stanica j).
fn podmnoziny(v: &Velky) -> Vec<Vec<Relacia>> {
    (1..=255u32)
        .map(|m| {
            let st: HashSet<&str> = v
                .stanice
                .iter()
                .enumerate()
                .filter(|(j, _)| m & (1 << j) != 0)
                .map(|(_, s)| s.id.as_str())
                .collect();
            v.relacie.iter().filter(|r| st.contains(r.stanica.as_str())).cloned().collect()
        })
        .collect()
}

#[test]
fn vecer_podmnoziny() {
    let Some(v) = velky() else { return };
    let o = v.vysledky.kluc("vecerPodmnoziny").unwrap();
    let (a, b) = vecer_okno(&v, 0, 840, 1440);
    let pod = podmnoziny(&v);
    for povaha in [Povaha::Najlepsi, Povaha::Pokojny, Povaha::Pestry] {
        let oc = o.kluc(povaha.id()).unwrap().prvky();
        for (i, rel) in pod.iter().enumerate() {
            let vec = zloz_vecer(rel, &Zadanie::nove(a, b, povaha));
            let p = oc[i].prvky();
            let u = p[0].desatinne().unwrap();
            assert!(
                rovne4(vec.uzitok, u),
                "{} podmnožina {}: úžitok {} ≠ {u}",
                povaha.id(),
                i + 1,
                vec.uzitok
            );
            assert_eq!(vec.volne, cele(p[1]), "{} podmnožina {}: voľné", povaha.id(), i + 1);
        }
    }
    let chcem = v.kontext.chcem.clone();
    let bonus = move |r: &Relacia| if chcem.contains(&kluc_titulu(r)) { 60.0 } else { 0.0 };
    let oc = o.kluc("pripnute").unwrap().prvky();
    for (i, rel) in pod.iter().enumerate() {
        let mut z = Zadanie::nove(a, b, Povaha::Pestry);
        if let Some(pin) = rel.iter().find(|r| r.od >= a + 6 * 3600 && r.do_ <= b) {
            z.pripnute.insert(pin.id.clone());
        }
        z.bonus = Some(&bonus);
        let vec = zloz_vecer(rel, &z);
        let p = oc[i].prvky();
        assert!(rovne4(vec.uzitok % 1e6, p[0].desatinne().unwrap()), "pripnuté {}: úžitok", i + 1);
        assert_eq!(
            odtlacok(vec.relacie.iter().map(poradie)),
            p[1].text().unwrap(),
            "pripnuté {}: výber",
            i + 1
        );
    }
}

fn vsetky_chody() -> Vec<Chod> {
    CHODY.iter().map(|c| c.chod).collect()
}

#[test]
fn jedalnicek() {
    let Some(v) = velky() else { return };
    let p = v.kontext.pasmo;
    let dni = vec![p.posun_dni(v.kontext.polnoc, 0), p.posun_dni(v.kontext.polnoc, 1)];
    let vys = zloz_jedalnicek(&v.relacie, &ZadanieJedalnicka::nove(dni, vsetky_chody(), v.kontext.teraz));
    let oc = v.vysledky.kluc("jedalnicek").unwrap().prvky();
    for (den, o) in vys.iter().zip(oc) {
        for (j, x) in den.iter().zip(o.prvky()) {
            assert_eq!(j.chod.id(), x.kluc("chod").unwrap().text().unwrap());
            assert_eq!(
                j.relacia.as_ref().map(|r| i64::from(poradie(r))),
                x.kluc("relacia").unwrap().cele_so_znamienkom(),
                "{}",
                j.chod.id()
            );
            let ine: Vec<i64> = j.ine.iter().map(|r| i64::from(poradie(r))).collect();
            assert_eq!(
                ine,
                x.kluc("ine").unwrap().prvky().into_iter().map(cele).collect::<Vec<_>>(),
                "{}",
                j.chod.id()
            );
        }
    }
}

#[test]
fn jedalnicek_podmnoziny() {
    let Some(v) = velky() else { return };
    let p = v.kontext.pasmo;
    let polnoc = v.kontext.polnoc;
    let dni: Vec<i64> = [-1, 0, 1].iter().map(|&d| p.posun_dni(polnoc, d)).collect();
    let o = v.vysledky.kluc("jedalnicekPodmnoziny").unwrap();
    let oc = o.kluc("vysledky").unwrap().prvky();
    let pod = podmnoziny(&v);
    for (i, rel) in pod.iter().enumerate() {
        let z = ZadanieJedalnicka::nove(dni.clone(), vsetky_chody(), polnoc - 24 * 3600 + 427 * 60);
        let vys: Vec<Jedlo> = zloz_jedalnicek(rel, &z).into_iter().flatten().collect();
        let sucet: f64 = vys.iter().map(|j| j.body).sum();
        let cisla = vys.iter().flat_map(|j| {
            std::iter::once(j.relacia.as_ref().map_or(u32::MAX, poradie)).chain(j.ine.iter().map(poradie))
        });
        let x = oc[i].prvky();
        assert!(rovne4(sucet, x[0].desatinne().unwrap()), "podmnožina {}: body {sucet}", i + 1);
        assert_eq!(odtlacok(cisla), x[1].text().unwrap(), "podmnožina {}: výber", i + 1);
    }
    let Json::Objekt(po_chodoch) = o.kluc("poChodoch").unwrap() else { panic!("po chodoch") };
    for (c, zoznam) in po_chodoch {
        let chod = Chod::z_id(c).unwrap();
        let jednotlive: Vec<&Vec<Relacia>> =
            pod.iter().enumerate().filter(|(i, _)| (i + 1) & i == 0).map(|x| x.1).collect();
        for (rel, ocak) in jednotlive.iter().zip(zoznam.prvky()) {
            let z = ZadanieJedalnicka::nove(dni.clone(), vec![chod], polnoc - 24 * 3600);
            for (den, x) in zloz_jedalnicek(rel, &z).iter().zip(ocak.prvky()) {
                let j = &den[0];
                let d = x.prvky();
                assert_eq!(
                    j.relacia.as_ref().map(|r| i64::from(poradie(r))),
                    d[0].cele_so_znamienkom(),
                    "chod {c}"
                );
                assert!(rovne4(j.body, d[1].desatinne().unwrap()), "chod {c}: body {}", j.body);
            }
        }
    }
}
