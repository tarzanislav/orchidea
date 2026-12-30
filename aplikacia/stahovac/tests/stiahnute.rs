//! Zoznam stiahnutých súborov a orezanie: pôvodný súbor sa nikdy nestratí bez potvrdenia. Filmy sú vymyslené.

#[path = "../../../lyra/stiahnutie/tests/spolocne/mod.rs"]
mod spolocne;
#[path = "../../../lyra/stiahnutie/tests/zdroje/mod.rs"]
mod zdroje;

use lyra_stiahnutie::kapitoly::Kapitola;
use lyra_stiahnutie::strih::Usek;
use orchidea_stahovac::stiahnute::{StavStrihu, Stiahnute};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn kapitola(od_ms: i64, meno: &str) -> Kapitola {
    Kapitola { od_ms, meno: meno.into() }
}

fn priecinok(meno: &str) -> (PathBuf, PathBuf) {
    let d = std::env::temp_dir().join(format!("orchidea-stiahnute-{meno}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let (app, kniznica) = (d.join("app"), d.join("Videá"));
    std::fs::create_dir_all(&app).unwrap();
    std::fs::create_dir_all(kniznica.join("MOVIES")).unwrap();
    (app, kniznica)
}

fn film(c: &Path) {
    let k =
        vec![kapitola(0, "Pred reláciou"), kapitola(20_000, "Začiatok relácie"), kapitola(50_000, "Presah")];
    std::fs::write(c, zdroje::zdroj_mkv(60, k)).unwrap();
}

fn otvor(app: &Path) -> Stiahnute {
    Stiahnute::nove(app, Arc::new(|| {}))
}

fn cakaj(s: &mut Stiahnute, co: &str, f: impl Fn(&Stiahnute) -> bool) {
    let od = Instant::now();
    while !f(s) {
        assert!(od.elapsed() < Duration::from_secs(20), "nedočkal som sa: {co}");
        std::thread::sleep(Duration::from_millis(5));
        s.vezmi_zmenu();
    }
}

fn stav(s: &Stiahnute) -> StavStrihu {
    s.zoznam()[0].1.clone()
}

#[test]
fn orez_potvrdenie_a_vratenie() {
    let (app, kniznica) = priecinok("orez");
    let c = kniznica.join("MOVIES/Tichý prístav.mkv");
    film(&c);
    let povodny = std::fs::read(&c).unwrap();
    let mut s = otvor(&app);
    s.pribudol(c.clone(), "Tichý prístav", Some("Orbis"), Some(1000), 2000, 60_000);
    let id = s.zoznam()[0].0.id;

    // začiatok a koniec relácie sa predvyplnia z kapitol
    let p = s.podrobnosti(id).unwrap();
    assert_eq!(p.relacia, Some(Usek { od_ms: 20_000, do_ms: 50_000 }));
    assert_eq!((p.trvanie_ms / 1000, p.nas), (60, true));
    assert!(s.orez(id, Usek { od_ms: 5000, do_ms: 5000 }).is_err());

    s.orez(id, p.relacia.unwrap()).unwrap();
    cakaj(&mut s, "orezanie", |s| stav(s) == StavStrihu::Hotovo);
    assert_eq!(std::fs::read(&c).unwrap(), povodny, "pôvodný súbor čaká na potvrdenie");
    let (_, novy) = s.subor(id, true).unwrap();
    assert!(novy.metadata().unwrap().len() < povodny.len() as u64);

    // „Orezať inak“: nový zmizne, pôvodný ostane
    s.inak(id).unwrap();
    assert!(!novy.exists() && stav(&s) == StavStrihu::Nic);
    assert_eq!(std::fs::read(&c).unwrap(), povodny);

    // znova, a potvrdenie až po novom spustení programu
    s.orez(id, Usek { od_ms: 20_000, do_ms: 50_000 }).unwrap();
    cakaj(&mut s, "druhé orezanie", |s| stav(s) == StavStrihu::Hotovo);
    let obsah = std::fs::read(&novy).unwrap();
    drop(s);
    let s = otvor(&app);
    assert_eq!(stav(&s), StavStrihu::Hotovo);
    s.dobre(id).unwrap();
    let (p, _) = s.zoznam().remove(0);
    assert!(p.orezany && (29_000..=32_000).contains(&p.trvanie_ms), "{p:?}");
    assert_eq!(std::fs::read(&c).unwrap(), obsah);
    assert_eq!(std::fs::read_dir(kniznica.join("MOVIES")).unwrap().count(), 1, "nič navyše neostalo");
    // H.264 sa začne kľúčovou snímkou pred vybraným miestom; kapitola ostane presne na začiatku relácie
    assert!(s.podrobnosti(id).unwrap().relacia.is_some_and(|r| r.od_ms < 2000));

    // odobratie zo zoznamu súbor nezmaže a ani po novom spustení sa nevráti
    s.odober(id).unwrap();
    drop(s);
    let mut s = otvor(&app);
    s.prehladaj(&kniznica);
    std::thread::sleep(Duration::from_millis(300));
    s.vezmi_zmenu();
    assert!(s.zoznam().is_empty() && c.is_file());
}

/// Program skončil uprostred výmeny: podľa toho, kam sa dostala, sa dokončí alebo vráti.
#[test]
fn prerusena_vymena() {
    let (app, kniznica) = priecinok("vymena");
    let c = kniznica.join("Kalná voda.mkv");
    let (novy, odlozeny) = (c.with_extension("orezany.mkv"), c.with_extension("povodny"));
    film(&c);
    let mut s = otvor(&app);
    s.pribudol(c.clone(), "Kalná voda", None, None, 1, 60_000);
    let id = s.zoznam()[0].0.id;
    s.orez(id, Usek { od_ms: 0, do_ms: 10_000 }).unwrap();
    cakaj(&mut s, "orezanie", |s| stav(s) == StavStrihu::Hotovo);
    drop(s);
    let (povodny, orezany) = (std::fs::read(&c).unwrap(), std::fs::read(&novy).unwrap());

    // pôvodný je premenovaný, nový ešte nie je na mieste
    std::fs::rename(&c, &odlozeny).unwrap();
    let s = otvor(&app);
    assert!(std::fs::read(&c).unwrap() == povodny && novy.is_file() && stav(&s) == StavStrihu::Hotovo);
    drop(s);

    // nový už na mieste je, pôvodný sa len nestihol zmazať
    std::fs::rename(&c, &odlozeny).unwrap();
    std::fs::rename(&novy, &c).unwrap();
    let s = otvor(&app);
    assert!(std::fs::read(&c).unwrap() == orezany && !odlozeny.exists());
    assert!(s.zoznam()[0].0.orezany && stav(&s) == StavStrihu::Nic);
}

/// Čo sa stiahlo skôr, než zoznam vznikol, sa doň doplní; cudzie súbory nie. Zmazaný súbor ostane v zozname označený.
#[test]
fn starsie_subory_a_zmazany() {
    let (app, kniznica) = priecinok("starsie");
    film(&kniznica.join("MOVIES/Lipový med.mkv"));
    std::fs::write(kniznica.join("cudzi.mkv"), b"nie je to film").unwrap();
    let mut s = otvor(&app);
    s.prehladaj(&kniznica);
    cakaj(&mut s, "starší súbor", |s| !s.zoznam().is_empty());
    let v = s.zoznam();
    assert_eq!((v.len(), v[0].0.trvanie_ms / 1000), (1, 60));
    std::fs::remove_file(&v[0].0.subor).unwrap();
    let e = s.orez(v[0].0.id, Usek { od_ms: 0, do_ms: 1000 }).unwrap_err();
    assert!(e.contains("Súbor sa nenašiel"), "{e}");
}
