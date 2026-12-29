//! **H473: TV program a Návrh k stiahnutiu s výberom stôp** v okne ORCHIDEA bez okna, proti skúšobnému serveru na
//! 127.0.0.1 (vymyslené odpovede): ľavé menu → TV program → program po staniciach → označenie relácie (aj dôvod,
//! keď sa nedá) → `vyber-relacii.json` s trvalým označením stanice z **vymysleného** katalógu v pamäti (bez siete)
//! → návrh → plán archívu; film MPEG-TS → návrh → **sonda stôp** (všetky zaškrtnuté) → odznačená anglická stopa
//! → skutočné sťahovanie a prebalenie do MKV → odznačená stopa vo výsledku chýba; jedno spojenie naraz, heslo nikde.
#![cfg(not(target_family = "wasm"))]

mod skusobny;
#[path = "../../../lyra/stiahnutie/tests/spolocne/mod.rs"]
mod ts;

use lyra_stiahnutie::{
    ChybaStiahnutia, DruhChyby, Hotove, PlanStiahnutia, Udalost, VolbyStahovania, Zhrnutie, sonda_stop,
};
use orchidea_stahovac::rad::{Stahovac, StavUlohy, stahovac_siete};
use orchidea_stahovac::riadenie::{MysOkna, Prostredie, Riadenie, Sekcia};
use orchidea_stahovac::tajne::UloziskoTajnych;
use orchidea_stahovac::ucet::Ucet;
use orchidea_tv::Kluc;
use orchidea_tv::tvprogram::{Ciel, DruhPrvku, DruhStopyNavrhu, StavSondy};
use orchidea_tvprogram::Zobrazenie;
use skusobny::{HESLO, MENO, Odpoved, Server, T, sluzba};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn hodiny() -> i64 {
    T
}

fn priecinky(meno: &str) -> (PathBuf, PathBuf) {
    let d = std::env::temp_dir().join(format!("orchidea-tvp-{meno}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let (app, videa) = (d.join("app"), d.join("videa"));
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(app.join("nastavenia.txt"), format!("priecinok={}\n", videa.display())).unwrap();
    (app, videa)
}

fn nic(_: &Ucet, _: &Path) -> std::io::Result<()> {
    Ok(())
}
fn uloz_t(_: &Path, _: &str, _: &str) -> std::io::Result<()> {
    Ok(())
}
fn nacitaj_t(_: &Path, _: &str) -> Option<String> {
    None
}
fn zmaz_t(_: &Path, _: &str) -> std::io::Result<()> {
    Ok(())
}

fn riadenie(app: &Path, s: &Server, stahovac: Stahovac) -> Riadenie {
    let u = Ucet::novy(&s.adresa(), MENO, HESLO).unwrap();
    let p = Prostredie {
        priecinok: app.to_path_buf(),
        ucet: Some(u),
        hodiny,
        pasmo_min: 60,
        uloz_ucet: nic,
        stahovac,
        vyber_priecinka: false,
        tajne: UloziskoTajnych { uloz: uloz_t, nacitaj: nacitaj_t, zmaz: zmaz_t },
        ucty: skusobny::ulozisko_uctov(),
        verejne: skusobny::bez_stranok(),
        testovaci: false,
    };
    let mut r = Riadenie::nova(p, Arc::new(|| {}));
    cakaj(&mut r, "Živá TV", |r| r.meno_obrazovky() == "ziva");
    r
}

fn cakaj(r: &mut Riadenie, co: &str, f: impl Fn(&Riadenie) -> bool) {
    let od = Instant::now();
    while !f(r) {
        assert!(od.elapsed() < Duration::from_secs(20), "čakanie: {co} (obrazovka {})", r.meno_obrazovky());
        r.spracuj();
        std::thread::sleep(Duration::from_millis(10));
    }
    r.spracuj();
}

fn kluce(r: &mut Riadenie, k: &[Kluc]) {
    for &x in k {
        r.kluc(x);
    }
}

/// Ľavé menu: 0 Živá TV, 1 TV program, 2 Filmy, 3 Seriály, 4 Hľadať, 5 Obľúbené, 6 História, 7 Na stiahnutie,
/// 8 Sťahovanie, 9 Nastavenia.
fn menu(r: &mut Riadenie, n: usize) {
    if r.meno_obrazovky() != "ziva" {
        r.kluc(Kluc::Domov);
    }
    kluce(r, &[Kluc::Vlavo, Kluc::Vlavo, Kluc::Vlavo, Kluc::Zaciatok]);
    for _ in 0..n {
        r.kluc(Kluc::Dole);
    }
    r.kluc(Kluc::Ok);
}

fn subory(d: &Path, v: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() { subory(&p, v) } else { v.push(p) }
    }
}

fn nikde(app: &Path, tajne: &str) {
    let mut v = Vec::new();
    subory(app, &mut v);
    for p in &v {
        assert!(
            !String::from_utf8_lossy(&std::fs::read(p).unwrap()).contains(tajne),
            "tajný údaj v {}",
            p.display()
        );
    }
}

/// Klik myšou na bod plochy TV (okno 1920 × 1080 → mierka 1).
fn klik(r: &mut Riadenie, x: f32, y: f32) {
    r.vykresli(1920, 1080);
    r.mys(MysOkna::Klik { x, y });
}

fn zapisovac(plany: Arc<Mutex<Vec<PlanStiahnutia>>>) -> Stahovac {
    Box::new(
        move |plan: &PlanStiahnutia,
              _p: &Path,
              _v: &VolbyStahovania,
              _z: &AtomicBool,
              _u: &mut dyn FnMut(&Udalost)| {
            plany.lock().unwrap().push(plan.clone());
            Err::<Hotove, _>(ChybaStiahnutia {
                druh: DruhChyby::Zrusene,
                dovod: "skúška".into(),
                zhrnutie: Zhrnutie {
                    druh: plan.druh,
                    forma: plan.kandidati[0].forma,
                    stav: "zrusene",
                    bajtov: 0,
                    ms: 0,
                    stop_zvuku: 0,
                    stop_titulkov: 0,
                    preskocenych: 0,
                    posun_pdt: None,
                    vystup_mb: 0,
                    trvanie_s: 0,
                },
            })
        },
    )
}

#[test]
fn tv_program_oznacenie_navrh_a_katalog_z_pamate() {
    let s = Server::spusti(sluzba);
    let (app, _) = priecinky("oznacenie");
    // vymyslený katalóg trvalých označení v pamäti aplikácie, čerstvý – sieť sa nepýta
    let pamat = app.join("pamat");
    std::fs::create_dir_all(&pamat).unwrap();
    std::fs::write(
        pamat.join("katalog-stanic.json"),
        r#"{"format":"katalog-stanic","verzia":1,"stanice":[{"id":"sk.vymyslenaarchivna","nazov":"Stanica s archívom","krajina":"SK","plati":["SK"]}]}"#,
    )
    .unwrap();
    std::fs::write(pamat.join("katalog-stanic.cas"), (T - 3600).to_string()).unwrap();
    let plany = Arc::new(Mutex::new(Vec::new()));
    let mut r = riadenie(&app, &s, zapisovac(plany.clone()));

    menu(&mut r, 1);
    assert_eq!(r.meno_obrazovky(), "tvprogram");
    assert_eq!(r.sekcia(), Sekcia::TvProgram);
    cakaj(&mut r, "program oboch staníc", |r| {
        r.tv_program().is_some_and(|t| t.relacie("x42").len() == 3 && t.relacie("x43").len() == 3)
    });
    cakaj(&mut r, "katalóg staníc", |r| !r.trvale_stanice().is_empty());
    assert_eq!(r.trvale_stanice(), [("x42".to_string(), "sk.vymyslenaarchivna".to_string())]);
    let obraz = r.vykresli(1280, 720).to_vec();
    assert!(obraz.iter().any(|&b| b != obraz[0]));

    // Zoznam (5) → včera (klik) → prvá relácia (klik = detail) → OK = Označiť na stiahnutie
    r.kluc(Kluc::Znak('5'));
    assert_eq!(r.tv_program().unwrap().zobrazenie(), Zobrazenie::Zoznam);
    let den = r.tv_program().unwrap().rozvrh().prvky.into_iter().find(|p| p.ciel == Ciel::Den(-1)).unwrap().p;
    klik(&mut r, den.x + 4.0, den.y + 4.0);
    assert_eq!(r.tv_program().unwrap().den(), -1);
    let t = r.tv_program().unwrap();
    let prvok = t
        .rozvrh()
        .prvky
        .into_iter()
        .find(|p| {
            p.druh == DruhPrvku::Riadok
                && matches!(&p.ciel, Ciel::Relacia { stanica, .. } if stanica == "x42")
        })
        .unwrap();
    let q = t.na_obrazovke(&prvok);
    klik(&mut r, q.x + 8.0, q.y + 8.0);
    assert!(r.tv_program().unwrap().detail().is_some(), "klik otvorí detail");
    r.kluc(Kluc::Ok);
    assert_eq!(r.oznacene().len(), 1);
    let o = &r.oznacene().relacie()[0];
    assert_eq!((o.stanica.as_str(), o.id_stanice.as_deref()), ("x42", Some("sk.vymyslenaarchivna")));
    let subor = std::fs::read_to_string(app.join("vyber-relacii.json")).unwrap();
    assert!(
        subor.contains(r#""format":"vyber-relacii""#)
            && subor.contains(r#""idStanice":"sk.vymyslenaarchivna""#),
        "{subor}"
    );
    // skončená relácia v archíve je hneď v návrhu
    assert_eq!(r.navrh().len(), 1);
    assert!(r.navrh()[0].zaznam.kluc().starts_with("archiv:42:"));
    r.kluc(Kluc::Spat);

    // stanica bez archívu: O = dôvod, nič sa neoznačí
    let t = r.tv_program().unwrap();
    let p43 = t
        .rozvrh()
        .prvky
        .into_iter()
        .find(|p| matches!(&p.ciel, Ciel::Relacia { stanica, .. } if stanica == "x43"))
        .unwrap();
    let q = r.tv_program().unwrap().na_obrazovke(&p43);
    r.mys(MysOkna::Pohyb { x: q.x + 8.0, y: q.y + 8.0 });
    r.kluc(Kluc::Znak('o'));
    assert_eq!(r.oznacene().len(), 1);
    assert!(r.tv_program().unwrap().hlasenie().is_some_and(|h| h.contains("nemá archív")));

    // lišta označených → Návrh k stiahnutiu: Stiahnuť všetko a položka; OK na položke = výber stôp (sonda – archív
    // skúšobný server nemá, stiahnu sa všetky stopy)
    for _ in 0..30 {
        r.kluc(Kluc::Dole);
    }
    assert_eq!(r.tv_program().unwrap().zameranie(), &Ciel::Lista);
    r.kluc(Kluc::Ok);
    assert_eq!(r.sekcia(), Sekcia::NavrhKStiahnutiu);
    assert_eq!(r.stahovanie().unwrap().udaje().navrh.len(), 2);
    kluce(&mut r, &[Kluc::Dole, Kluc::Ok]);
    assert_eq!(r.meno_obrazovky(), "stopy");
    cakaj(&mut r, "výsledok sondy", |r| matches!(r.stopy().unwrap().udaje().stav, StavSondy::Chyba(_)));
    // Stiahnuť (tlačidlo) → rad → plán archívu; z označených vyradená
    kluce(&mut r, &[Kluc::Koniec, Kluc::Ok]);
    assert!(r.navrh().is_empty());
    cakaj(&mut r, "plán archívu", |_| !plany.lock().unwrap().is_empty());
    assert!(plany.lock().unwrap()[0].kluc.starts_with("archiv:42:"));
    assert!(r.oznacene().is_empty(), "po zaradení do sťahovania už nie je označená");
    nikde(&app, HESLO);
    drop(r);
    let _ = std::fs::remove_dir_all(app.parent().unwrap());
}

#[test]
fn navrh_vyber_stop_sonda_a_odznacena_stopa_vo_vysledku_chyba() {
    let prud = ts::prud(&ts::Nastavenie::default());
    let s = Server::spusti(move |p, n| {
        if p.cesta == format!("/movie/{MENO}/{HESLO}/501.ts") {
            return Odpoved { stav: 200, telo: prud.clone(), ..Odpoved::default() };
        }
        sluzba(p, n)
    });
    let (app, videa) = priecinky("stopy");
    let mut r = riadenie(&app, &s, stahovac_siete());
    // Filmy → prvý film (MPEG-TS) → detail → Stiahnuť → návrh
    menu(&mut r, 2);
    cakaj(&mut r, "položky filmov", |r| {
        r.ziva().unwrap().vod().is_some_and(|k| k.polozky().is_some_and(|p| p.len() == 2))
    });
    kluce(&mut r, &[Kluc::Vpravo, Kluc::Ok]);
    cakaj(&mut r, "detail filmu", |r| r.meno_obrazovky() == "detail");
    r.kluc(Kluc::Ok);
    assert_eq!(r.navrh().len(), 1);
    assert_eq!(r.navrh()[0].zaznam.kluc(), "vod:film:501");
    // Na stiahnutie → položka → OK = výber stôp; sonda: obraz, dva zvuky, titulky DVB (všetko zaškrtnuté), teletext
    menu(&mut r, 7);
    kluce(&mut r, &[Kluc::Dole, Kluc::Ok]);
    assert_eq!(r.meno_obrazovky(), "stopy");
    cakaj(&mut r, "sonda stôp", |r| r.stopy().unwrap().udaje().stav == StavSondy::Hotovo);
    let stopy = r.stopy().unwrap().udaje().stopy.clone();
    let zvuky: Vec<_> = stopy.iter().filter(|x| x.druh == DruhStopyNavrhu::Zvuk).collect();
    assert_eq!(zvuky.len(), 2, "{stopy:?}");
    assert!(stopy.iter().any(|x| x.druh == DruhStopyNavrhu::Obraz));
    assert!(stopy.iter().any(|x| x.druh == DruhStopyNavrhu::Titulky));
    assert!(stopy.iter().filter(|x| x.zapisatelna).all(|x| x.oznacena), "všetky stopy zaškrtnuté");
    let anglicka = stopy.iter().position(|x| x.meno.contains("Angli")).expect("anglický zvuk");
    let obraz = r.vykresli(1280, 720).to_vec();
    assert!(obraz.iter().any(|&b| b != obraz[0]));
    // odznačiť angličtinu (medzera), Stiahnuť
    for _ in 0..anglicka {
        r.kluc(Kluc::Dole);
    }
    r.kluc(Kluc::Znak(' '));
    let v = r.navrh()[0].stopy.clone().unwrap();
    assert_eq!(v.iter().filter(|x| !x.oznacena && x.id == 0x102).count(), 1, "{v:?}");
    assert_eq!(r.navrh()[0].vyber(), lyra_stiahnutie::VyberStop::Okrem(vec![0x102]));
    kluce(&mut r, &[Kluc::Koniec, Kluc::Ok]);
    assert!(r.navrh().is_empty());
    cakaj(&mut r, "hotové sťahovanie", |r| {
        r.rad().snimka().iter().any(|u| matches!(u.stav, StavUlohy::Hotova | StavUlohy::Chyba(_)))
    });
    let u = r.rad().snimka()[0].clone();
    assert_eq!(u.stav, StavUlohy::Hotova, "{:?}", u.stav);
    let subor = u.subor();
    assert!(
        subor.starts_with(&videa) && subor.extension().is_some_and(|e| e == "mkv"),
        "{}",
        subor.display()
    );
    // výsledok: slovenský zvuk áno, anglický nie
    let mkv = std::fs::read(&subor).unwrap();
    let vysledok = sonda_stop(&mkv, Some(mkv.len() as u64)).unwrap();
    let jazyky: Vec<_> = vysledok.stopy.iter().filter_map(|x| x.jazyk.clone()).collect();
    assert!(jazyky.iter().any(|j| j == "sk"), "{jazyky:?}");
    assert!(!jazyky.iter().any(|j| j == "en"), "odznačená anglická stopa chýba: {jazyky:?}");
    let h = u.hotovy.unwrap();
    assert_eq!(h.zvuk.len(), 1, "{:?}", h.zvuk);
    assert_eq!(
        s.naraz_najviac.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "sonda aj sťahovanie – vždy jedno spojenie"
    );
    nikde(&app, HESLO);
    drop(r);
    let _ = std::fs::remove_dir_all(app.parent().unwrap());
}
