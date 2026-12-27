//! Skúšky podľa vzorov Večernice (`tests/vektory/*.json`, pôvod a licencia v `tests/vektory/zdroj.json`): malý
//! program s tromi vymyslenými stanicami – časová os, reklamy, témy, texty, párovanie, filter, večer, jedálniček.

mod spolocne;

use std::collections::HashSet;

use orchidea_media::json::Json;
use orchidea_tvprogram::json::filter_z_json;
use orchidea_tvprogram::krajiny::{KONIEC_CS, kod_krajiny};
use orchidea_tvprogram::slovnik::{najdi_druh, najdi_zanre};
use orchidea_tvprogram::temy::dopln_z_textu;
use orchidea_tvprogram::*;
use spolocne::*;

const PROGRAM: &str = include_str!("vektory/program.json");

struct Maly {
    relacie: Vec<Relacia>,
    kontext: Kontext,
}

fn maly() -> Maly {
    let j = rozober(PROGRAM);
    let k = j.kluc("kontext").unwrap();
    let mnozina = |m: &str| -> HashSet<String> { texty(k.kluc(m).unwrap()).into_iter().collect() };
    Maly {
        relacie: relacie(j.kluc("relacie").unwrap()),
        kontext: Kontext {
            teraz: cele(j.kluc("teraz").unwrap()),
            polnoc: cele(j.kluc("polnoc").unwrap()),
            videne: mnozina("videne"),
            chcem: mnozina("chcem"),
            oblubene_stanice: mnozina("oblubeneStanice"),
            pasmo: Pasmo::default(),
        },
    }
}

#[test]
fn casova_os() {
    let j = rozober(include_str!("vektory/casova-os.json"));
    let s = Sosovka {
        od: cele(j.kluc("od").unwrap()),
        do_: cele(j.kluc("do").unwrap()),
        stred: cele(j.kluc("stred").unwrap()),
        sila: j.kluc("sila").unwrap().desatinne().unwrap(),
    };
    for p in j.kluc("polohy").unwrap().prvky() {
        let t = cele(p.kluc("cas").unwrap());
        let ocakavana = p.kluc("poloha").unwrap().desatinne().unwrap();
        let poloha = s.na_polohu(t);
        assert!((poloha - ocakavana).abs() < 1e-6, "čas {t}: {poloha} ≠ {ocakavana}");
        assert!((s.na_cas(poloha) - t as f64).abs() < 1e-3);
    }
}

#[test]
fn reklamy() {
    let m = maly();
    for (r, v) in m.relacie.iter().zip(rozober(include_str!("vektory/reklamy.json")).prvky()) {
        let o = v.kluc("odhad").unwrap();
        let ocakavany = match o {
            Json::Null => None,
            _ => Some(match o.kluc("typ").unwrap().text().unwrap().as_str() {
                "reklamy" => Odhad::Reklamy { minuty: cele(o.kluc("minuty").unwrap()) },
                "strih" => Odhad::Strih { minuty: cele(o.kluc("minuty").unwrap()) },
                _ => Odhad::BezReklam,
            }),
        };
        assert_eq!(odhad_reklam(r), ocakavany, "relácia {}", r.id);
    }
}

#[test]
fn temy_a_produkcia() {
    let m = maly();
    for (r, v) in m.relacie.iter().zip(rozober(include_str!("vektory/temy.json")).prvky()) {
        let temy: Vec<&str> = temy_relacie(r, false).iter().map(|t| t.id()).collect();
        assert_eq!(temy, texty(v.kluc("temy").unwrap()), "relácia {}", r.id);
        let ano = |k: &str| v.kluc(k).unwrap().logicka().unwrap();
        assert_eq!(je_produkcia(r, "SK", KONIEC_CS), ano("slovenska"), "{}", r.id);
        assert_eq!(je_produkcia(r, "CZ", KONIEC_CS), ano("ceska"), "{}", r.id);
        assert_eq!(je_produkcia(r, "CS", KONIEC_CS), ano("ceskoslovenska"), "{}", r.id);
        assert_eq!(je_produkcia(r, "CS", 1989), ano("ceskoslovenskaDo1989"), "{}", r.id);
    }
}

#[test]
fn texty_krajina_rok_druh_zanre() {
    let j = rozober(include_str!("vektory/texty.json"));
    for o in j.kluc("opisy").unwrap().prvky() {
        let opis = o.kluc("opis").unwrap().text().unwrap();
        let (k, rok) = vyroba_z_opisu(Some(&opis));
        assert_eq!(k, texty(o.kluc("krajiny").unwrap()), "opis „{opis}“");
        assert_eq!(rok.map(i64::from), o.kluc("rok").map(cele), "rok z „{opis}“");
    }
    for o in j.kluc("krajiny").unwrap().prvky() {
        let zapis = o.kluc("zapis").unwrap().text().unwrap();
        assert_eq!(najdi_krajiny(&[zapis.as_str()]), texty(o.kluc("kody").unwrap()), "zápis „{zapis}“");
    }
    assert_eq!(kod_krajiny("Slovenská republika").as_deref(), Some("SK"));
    for o in j.kluc("kategorie").unwrap().prvky() {
        let kat = texty(o.kluc("kategorie").unwrap());
        let minuty = o.kluc("minuty").unwrap().desatinne().unwrap();
        let ma_cast = o.kluc("maCast").unwrap().logicka().unwrap();
        assert_eq!(
            najdi_druh(&kat, minuty, ma_cast).id(),
            o.kluc("druh").unwrap().text().unwrap(),
            "{kat:?}"
        );
        assert_eq!(najdi_zanre(&kat), texty(o.kluc("zanre").unwrap()), "{kat:?}");
    }
    for o in j.kluc("temyZUvodu").unwrap().prvky() {
        let druh = Druh::z_id(&o.kluc("druh").unwrap().text().unwrap()).unwrap();
        let mut r = Relacia::nova("x", "a", 0, 90 * 60, o.kluc("nazov").unwrap().text().unwrap(), druh);
        r.opis = o.kluc("opis").and_then(Json::text);
        dopln_z_textu(&mut r);
        assert_eq!(r.zanre, texty(o.kluc("zanre").unwrap()), "úvod „{}“", r.nazov);
    }
}

#[test]
fn parovanie() {
    let j = rozober(include_str!("vektory/parovanie.json"));
    let tituly = j.kluc("tituly").unwrap().prvky().into_iter().map(|t| Titul {
        druh: if t.kluc("druh").unwrap().text().unwrap() == "movie" {
            DruhTitulu::Film
        } else {
            DruhTitulu::Serial
        },
        cislo: t.kluc("cislo").unwrap().cele().unwrap(),
        nazov: t.kluc("nazov").unwrap().text().unwrap(),
        povodny: t.kluc("povodny").unwrap().text().unwrap(),
        rok: t.kluc("rok").map(|x| cele(x) as i32),
        tmdb: t.kluc("tmdb").and_then(Json::cele),
        imdb: None,
        hodnotenie: None,
        dlzka: t.kluc("dlzka").and_then(Json::desatinne),
        opis: None,
    });
    let mut index = Index::novy(tituly);
    for h in j.kluc("hladane").unwrap().prvky() {
        let druh = Druh::z_id(&h.kluc("druh").unwrap().text().unwrap()).unwrap();
        let minuty = cele(h.kluc("minuty").unwrap());
        let mut r = Relacia::nova("x", "a", 0, minuty * 60, h.kluc("nazov").unwrap().text().unwrap(), druh);
        r.rok = h.kluc("rok").map(|x| cele(x) as i32);
        r.tmdb = h.kluc("tmdb").and_then(Json::text);
        let najdene = index.najdi(&r).map(|t| t.cislo);
        assert_eq!(najdene, h.kluc("najdene").unwrap().cele(), "hľadané „{}“ ({minuty} min)", r.nazov);
    }
}

#[test]
fn filter_a_sito() {
    let m = maly();
    let mut pocet = 0;
    for v in rozober(include_str!("vektory/poziadavky.json")).prvky() {
        let f = filter_z_json(v.kluc("filter").unwrap());
        let s = sito(&f, &m.kontext);
        let vyhovuju: Vec<&str> = m.relacie.iter().filter(|r| s.vyhovuje(r)).map(|r| r.id.as_str()).collect();
        assert_eq!(
            vyhovuju,
            texty(v.kluc("vyhovuju").unwrap()),
            "veta „{}“",
            v.kluc("veta").unwrap().text().unwrap()
        );
        // zápis a čítanie filtra nič nezmení
        let znova = filter_z_json(&orchidea_tvprogram::json::filter_do_json(&f));
        assert_eq!(znova, f);
        pocet += 1;
    }
    assert_eq!(pocet, 30);
}

#[test]
fn vecer() {
    let m = maly();
    for v in rozober(include_str!("vektory/vecer.json")).prvky() {
        let povaha = Povaha::z_id(&v.kluc("povaha").unwrap().text().unwrap()).unwrap();
        let z = Zadanie::nove(cele(v.kluc("od").unwrap()), cele(v.kluc("do").unwrap()), povaha);
        let vecer = zloz_vecer(&m.relacie, &z);
        let ids: Vec<&str> = vecer.relacie.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, texty(v.kluc("vyber").unwrap()), "povaha {}", povaha.id());
    }
}

#[test]
fn jedalnicek() {
    let m = maly();
    let p = m.kontext.polnoc;
    let chody = CHODY.iter().map(|c| c.chod).collect();
    let z = ZadanieJedalnicka::nove(vec![p, p + 24 * 3600], chody, m.kontext.teraz);
    let dni = zloz_jedalnicek(&m.relacie, &z);
    let ocakavane = rozober(include_str!("vektory/jedalnicek.json"));
    assert_eq!(dni.len(), ocakavane.prvky().len());
    for (den, oc) in dni.iter().zip(ocakavane.prvky()) {
        for (j, o) in den.iter().zip(oc.prvky()) {
            assert_eq!(j.chod.id(), o.kluc("chod").unwrap().text().unwrap());
            assert_eq!(
                j.relacia.as_ref().map(|r| r.id.clone()),
                o.kluc("relacia").unwrap().text(),
                "chod {}",
                j.chod.id()
            );
            let ine: Vec<&str> = j.ine.iter().map(|r| r.id.as_str()).collect();
            assert_eq!(ine, texty(o.kluc("ine").unwrap()), "náhrady {}", j.chod.id());
        }
    }
}
