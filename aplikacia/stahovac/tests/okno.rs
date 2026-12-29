//! **Okno ORCHIDEA bez okna** (H469): riadenie obrazoviek klávesmi ako diaľkovým ovládačom proti skúšobnému
//! serveru na 127.0.0.1 (vymyslené odpovede): prvé spustenie (pridanie zdroja Xtream → overenie → uloženie, priečinok
//! sťahovania), Živá TV, Filmy → detail → Stiahnuť → Na stiahnutie → Stiahnuť všetko (skutočné sťahovanie cez sieť
//! aplikácie), Sťahovanie (hotové → Prieskumník), archív stanice → návrh → rad, seriál po dieloch, nastavenia (aj
//! token – nikde čitateľne), rozpracované z minula, logá s pamäťou, kreslenie do obrazu a heslo nikde.

mod skusobny;

use lyra_stiahnutie::{
    ChybaStiahnutia, DruhChyby, Hotove, PlanStiahnutia, Udalost, VolbyStahovania, Zhrnutie,
};
use orchidea_stahovac::rad::{Stahovac, StavUlohy, stahovac_siete};
use orchidea_stahovac::riadenie::{Prostredie, Riadenie, Sekcia, ZiadostOkna};
use orchidea_stahovac::rozpracovane::{self, Rozpracovane, Zdroj};
use orchidea_stahovac::tajne::{TOKEN_TMDB, UloziskoTajnych};
use orchidea_stahovac::ucet::Ucet;
use orchidea_tv::Kluc;
use orchidea_tv::iptv::{StavRelacieArchivu, StavStahovania, ZalozkaStahovania};
use skusobny::{HESLO, MENO, Odpoved, Server, T, sluzba};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn hodiny() -> i64 {
    T
}

/// Priečinok aplikácie a priečinok sťahovania (v nastaveniach; ešte neexistuje – vytvorí ho ORCHIDEA).
fn priecinky(meno: &str) -> (PathBuf, PathBuf) {
    let d = std::env::temp_dir().join(format!("orchidea-okno-{meno}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let app = d.join("app");
    let videa = d.join("videa");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(app.join("nastavenia.txt"), format!("priecinok={}\n", videa.display())).unwrap();
    (app, videa)
}

/// Uloženie účtu v skúške: len značka (DPAPI je len vo Windows) – heslo sa nikam nezapisuje.
fn uloz_znacku(_u: &Ucet, p: &Path) -> std::io::Result<()> {
    std::fs::write(p.join("ucet-ulozeny"), b"ok")
}

/// Tajné údaje v skúške: len v pamäti (DPAPI je len vo Windows).
static TAJNE: Mutex<Vec<(PathBuf, String, String)>> = Mutex::new(Vec::new());

fn uloz_tajne(p: &Path, m: &str, h: &str) -> std::io::Result<()> {
    let mut t = TAJNE.lock().unwrap();
    t.retain(|x| !(x.0 == p && x.1 == m));
    t.push((p.to_path_buf(), m.to_string(), h.to_string()));
    Ok(())
}

fn nacitaj_tajne(p: &Path, m: &str) -> Option<String> {
    TAJNE.lock().unwrap().iter().find(|x| x.0 == p && x.1 == m).map(|x| x.2.clone())
}

fn zmaz_tajne(p: &Path, m: &str) -> std::io::Result<()> {
    TAJNE.lock().unwrap().retain(|x| !(x.0 == p && x.1 == m));
    Ok(())
}

fn prostredie(app: &Path, ucet: Option<Ucet>, stahovac: Stahovac) -> Prostredie {
    Prostredie {
        priecinok: app.to_path_buf(),
        ucet,
        hodiny,
        pasmo_min: 60,
        uloz_ucet: uloz_znacku,
        stahovac,
        vyber_priecinka: false,
        tajne: UloziskoTajnych { uloz: uloz_tajne, nacitaj: nacitaj_tajne, zmaz: zmaz_tajne },
        ucty: skusobny::ulozisko_uctov(),
        verejne: skusobny::bez_stranok(),
        testovaci: false,
    }
}

/// Server: služba Xtream a súbor filmu 502 (MP4 – uloží sa bez prevodu).
fn server(obsah: Vec<u8>) -> Server {
    Server::spusti(move |p, n| {
        if p.cesta == format!("/movie/{MENO}/{HESLO}/502.avi") {
            return Odpoved { stav: 200, telo: obsah.clone(), ..Odpoved::default() };
        }
        sluzba(p, n)
    })
}

/// Spracúva odpovede, kým neplatí podmienka (najviac 15 s).
fn cakaj(r: &mut Riadenie, co: &str, f: impl Fn(&Riadenie) -> bool) {
    let od = Instant::now();
    while !f(r) {
        assert!(od.elapsed() < Duration::from_secs(15), "čakanie: {co} (obrazovka {})", r.meno_obrazovky());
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

/// Ľavé menu Živej TV: položka `n` (0 Živá TV, 1 TV program, 2 Filmy, 3 Seriály, 4 Hľadať, 5 Obľúbené,
/// 6 História, 7 Na stiahnutie, 8 Sťahovanie, 9 Nastavenia – H473 pridal TV program) → OK.
fn menu(r: &mut Riadenie, n: usize) {
    if r.meno_obrazovky() != "ziva" {
        r.kluc(Kluc::Domov);
    }
    kluce(r, &[Kluc::Vlavo, Kluc::Vlavo, Kluc::Vlavo, Kluc::Zaciatok]);
    assert!(r.ziva().unwrap().menu().v_menu(), "zameranie v ľavom menu");
    for _ in 0..n {
        r.kluc(Kluc::Dole);
    }
    r.kluc(Kluc::Ok);
}

fn pis(r: &mut Riadenie, t: &str) {
    for c in t.chars() {
        r.kluc(Kluc::Znak(c));
    }
    // Enter pri písaní (okno: Koniec + OK)
    kluce(r, &[Kluc::Koniec, Kluc::Ok]);
}

/// Prvé spustenie: Xtream Codes (zameraný), server, meno, heslo, názov → overenie → Živá TV.
fn prihlas(r: &mut Riadenie, s: &Server) {
    assert_eq!(r.meno_obrazovky(), "pridanie");
    r.kluc(Kluc::Ok);
    pis(r, &s.adresa());
    pis(r, MENO);
    pis(r, HESLO);
    pis(r, "");
    cakaj(r, "Živá TV", |r| r.meno_obrazovky() == "ziva");
}

/// Všetky súbory v priečinku (rekurzívne).
fn subory(d: &Path, v: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            subory(&p, v);
        } else {
            v.push(p);
        }
    }
}

/// Žiadny súbor aplikácie neobsahuje tieto texty.
fn nikde(app: &Path, tajne: &[&str]) {
    let mut v = Vec::new();
    subory(app, &mut v);
    for p in &v {
        let t = String::from_utf8_lossy(&std::fs::read(p).unwrap()).into_owned();
        for x in tajne {
            assert!(!t.contains(x), "tajný údaj v {}", p.display());
        }
    }
}

#[test]
fn prve_spustenie_film_navrh_stiahnutie_a_heslo_nikde() {
    let obsah: Vec<u8> = (0..200_000u32).map(|i| (i % 253) as u8).collect();
    let s = server(obsah.clone());
    let (app, videa) = priecinky("film");
    let mut r = Riadenie::nova(prostredie(&app, None, stahovac_siete()), Arc::new(|| {}));
    // prvé spustenie: priečinok sťahovania si ORCHIDEA vytvorila sama
    assert!(videa.is_dir());
    let obraz_pridania = r.vykresli(1280, 720).to_vec();
    assert_eq!(obraz_pridania.len(), 1280 * 720);
    prihlas(&mut r, &s);
    assert!(app.join("ucet-ulozeny").exists(), "účet sa po overení uložil");
    assert_eq!(r.ziva().unwrap().stanice().len(), 2, "obe stanice zo služby");
    assert_eq!(r.sekcia(), Sekcia::Iptv);
    let obraz_zivej = r.vykresli(1280, 720).to_vec();
    assert_ne!(obraz_zivej, obraz_pridania);
    assert!(obraz_zivej.iter().any(|&b| b != obraz_zivej[0]), "obraz nie je prázdny");

    // ľavé menu → Filmy → kategórie VOD a položky; mriežka: druhý film (MP4) → detail
    menu(&mut r, 2);
    cakaj(&mut r, "položky filmov", |r| {
        r.ziva().unwrap().vod().is_some_and(|k| k.polozky().is_some_and(|p| p.len() == 2))
    });
    kluce(&mut r, &[Kluc::Vpravo, Kluc::Vpravo, Kluc::Ok]);
    cakaj(&mut r, "detail filmu", |r| r.meno_obrazovky() == "detail");
    assert!(r.detail_vod().unwrap().na_stiahnuti(), "bez prehrávania je zamerané Stiahnuť");
    let obraz_detailu = r.vykresli(1280, 720).to_vec();
    assert_ne!(obraz_detailu, obraz_zivej);

    // OK = Stiahnuť → návrh k stiahnutiu (ešte sa nesťahuje); druhé OK – už je v návrhu
    r.kluc(Kluc::Ok);
    assert!(r.hlasenie().is_some_and(|h| h.contains("Pridané do návrhu")), "{:?}", r.hlasenie());
    assert_eq!(r.navrh().len(), 1);
    assert!(r.rad().snimka().is_empty());
    r.kluc(Kluc::Ok);
    assert!(r.hlasenie().is_some_and(|h| h.contains("už je v návrhu")));
    assert_eq!(r.navrh().len(), 1);

    // menu → Na stiahnutie → OK na Stiahnuť všetko → rad → hotové
    menu(&mut r, 7);
    assert_eq!(r.sekcia(), Sekcia::NavrhKStiahnutiu);
    assert_eq!(r.stahovanie().unwrap().udaje().navrh.len(), 2, "Stiahnuť všetko a položka");
    r.kluc(Kluc::Ok);
    assert!(r.navrh().is_empty());
    cakaj(&mut r, "hotové sťahovanie", |r| r.rad().snimka().iter().any(|u| u.stav == StavUlohy::Hotova));
    let u = &r.rad().snimka()[0];
    // H480: hotový súbor v knižnici – MOVIES\Názov\meno podľa názvoslovia č. 2 (AVI bez stôp MKV)
    assert_eq!(u.subor(), videa.join("MOVIES").join("Druhý film").join("Druhy.Film.avi"));
    assert_eq!(std::fs::read(u.subor()).unwrap(), obsah);

    // záložka Sťahovanie: hotové, OK = Prieskumník
    kluce(&mut r, &[Kluc::Hore, Kluc::Vpravo, Kluc::Dole]);
    assert_eq!(r.sekcia(), Sekcia::Stahovanie);
    let st = r.stahovanie().unwrap();
    assert_eq!(st.zalozka(), ZalozkaStahovania::Stahovanie);
    assert_eq!(st.udaje().polozky[0].stav, StavStahovania::Hotove);
    r.kluc(Kluc::Ok);
    let v_kniznici = videa.join("MOVIES").join("Druhý film").join("Druhy.Film.avi");
    assert_eq!(r.vezmi_ziadost(), Some(ZiadostOkna::UkazSubor(v_kniznici)));
    // Domov (Home) → Živá TV
    r.kluc(Kluc::Domov);
    assert_eq!(r.meno_obrazovky(), "ziva");

    // heslo nie je v žiadnom súbore aplikácie ani v texte na obrazovke
    let mut v = Vec::new();
    subory(&app, &mut v);
    assert!(v.iter().any(|p| p.ends_with("dennik.txt")), "denník sťahovania");
    nikde(&app, &[HESLO]);
    for u in r.rad().snimka() {
        assert!(!format!("{} {:?}", u.nazov, u.zaznam).contains(HESLO));
    }
    assert!(!format!("{r:?}").contains(HESLO));
    assert_eq!(s.naraz_najviac.load(std::sync::atomic::Ordering::SeqCst), 1, "vždy len jedno spojenie");
    drop(r);
    let _ = std::fs::remove_dir_all(app.parent().unwrap());
}

/// Sťahovač, ktorý si plány len zapíše (archív – adresy timeshift skúšobný server nemá).
fn zapisovac(plany: Arc<Mutex<Vec<PlanStiahnutia>>>) -> Stahovac {
    Box::new(
        move |plan: &PlanStiahnutia,
              _p: &Path,
              v: &VolbyStahovania,
              _z: &AtomicBool,
              _u: &mut dyn FnMut(&Udalost)| {
            assert!(!v.orezat, "minúty navyše ostanú v súbore, podľa programu staníc sa nereže");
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
fn archiv_nastavenia_token_a_rozpracovane() {
    let s = Server::spusti(sluzba);
    let (app, videa) = priecinky("archiv");
    // rozpracované z minula: film 501
    let z = Rozpracovane::novy(
        Zdroj::Film { id: 501, meno: "Prvý film".into(), rok: Some(2001), pripona: Some("ts".into()) },
        videa.clone(),
    );
    rozpracovane::pridaj(&app, &z).unwrap();
    let plany = Arc::new(Mutex::new(Vec::new()));
    let u = Ucet::novy(&s.adresa(), MENO, HESLO).unwrap();
    let mut r = Riadenie::nova(prostredie(&app, Some(u), zapisovac(plany.clone())), Arc::new(|| {}));
    assert_eq!(r.meno_obrazovky(), "uvod");
    let rad = r.rad().snimka();
    assert_eq!(rad.len(), 1);
    assert_eq!(rad[0].stav, StavUlohy::Pozastavena, "rozpracované sa ponúknu na pokračovanie");
    cakaj(&mut r, "Živá TV", |r| r.meno_obrazovky() == "ziva");

    // stanica s archívom (prvá) → archív stanice → posledná dostupná relácia dneška → návrh
    assert_eq!(r.ziva().unwrap().zameranie().1, Some(0));
    r.kluc(Kluc::Ok);
    assert_eq!(r.meno_obrazovky(), "archiv");
    cakaj(&mut r, "program archívu", |r| !r.archiv_stanice().unwrap().udaje().nacitava);
    let a = r.archiv_stanice().unwrap();
    assert_eq!(a.udaje().dni.len(), 4, "dnes a tri dni dozadu");
    assert_eq!(a.udaje().dni[0].relacie.len(), 1);
    assert_eq!(a.udaje().dni[1].relacie.len(), 2);
    let obraz = r.vykresli(1280, 720).to_vec();
    assert!(obraz.iter().any(|&b| b != obraz[0]));
    r.kluc(Kluc::Ok);
    assert_eq!(r.navrh().len(), 1);
    assert!(r.navrh()[0].zaznam.kluc().starts_with("archiv:42:"));
    assert!(r.navrh()[0].nazov.contains("Ranná relácia"), "{}", r.navrh()[0].nazov);
    // relácia je v návrhu – ďalšie OK nič nepridá
    assert_eq!(r.archiv_stanice().unwrap().udaje().dni[0].relacie[0].stav, StavRelacieArchivu::VRade);
    r.kluc(Kluc::Ok);
    assert_eq!(r.navrh().len(), 1);
    assert!(std::fs::read_to_string(app.join("navrh.txt")).unwrap().contains("archiv"), "návrh na disku");

    // Na stiahnutie → Stiahnuť všetko → plán archívu; minúty navyše zmenené až po pridaní do zoznamu platia tiež
    for (kluc, hodnota) in [("predstih_min", 15), ("presah_min", 20)] {
        let o = r.most(&format!(r#"{{"prikaz":"nastav","kluc":"{kluc}","hodnota":"{hodnota}"}}"#));
        assert!(o.contains(&format!(r#""{kluc}":{hodnota}"#)), "{o}");
    }
    menu(&mut r, 7);
    r.kluc(Kluc::Ok);
    cakaj(&mut r, "plán archívu", |_| !plany.lock().unwrap().is_empty());
    let p = plany.lock().unwrap()[0].clone();
    assert!(p.kluc.starts_with("archiv:42:"), "{}", p.kluc);
    let (okno, relacia) = (p.okno.unwrap(), p.orezanie.unwrap());
    assert_eq!(relacia.zaciatok_s, 900.0, "15 minút pred začiatkom relácie");
    assert_eq!(okno.dlzka_min * 60, relacia.koniec_s as i64 + 1200, "a 20 minút po jej konci");
    assert!(p.meno_suboru.contains("Ranná relácia"), "{}", p.meno_suboru);

    // menu → Nastavenia → archív skôr o 7 min (riadok 7)
    menu(&mut r, 9);
    assert_eq!(r.meno_obrazovky(), "stahovanie");
    assert_eq!(r.sekcia(), Sekcia::Nastavenia);
    assert_eq!(r.stahovanie().unwrap().udaje().nastavenia.len(), 17);
    for _ in 0..7 {
        r.kluc(Kluc::Dole);
    }
    r.kluc(Kluc::Ok);
    assert_eq!(r.meno_obrazovky(), "zadanie");
    kluce(&mut r, &[Kluc::Zmaz, Kluc::Zmaz]);
    pis(&mut r, "7");
    assert_eq!(r.meno_obrazovky(), "stahovanie");
    let t = std::fs::read_to_string(app.join("nastavenia.txt")).unwrap();
    assert!(t.contains("predstih_min=7"), "{t}");
    // nesprávna hodnota – chyba, zadanie ostane
    r.kluc(Kluc::Ok);
    kluce(&mut r, &[Kluc::Zmaz]);
    pis(&mut r, "999");
    assert_eq!(r.meno_obrazovky(), "zadanie");
    r.kluc(Kluc::Spat);
    assert_eq!(r.meno_obrazovky(), "stahovanie");

    // token TMDB (riadok 5): skryté pole, uloží sa šifrovane (tu v pamäti skúšky) – nikde čitateľne
    kluce(&mut r, &[Kluc::Hore, Kluc::Hore, Kluc::Ok]);
    assert_eq!(r.meno_obrazovky(), "zadanie");
    pis(&mut r, "TajnyTokenTmdb42");
    assert_eq!(r.meno_obrazovky(), "stahovanie");
    assert_eq!(nacitaj_tajne(&app, TOKEN_TMDB).as_deref(), Some("TajnyTokenTmdb42"));
    assert_eq!(r.stahovanie().unwrap().udaje().nastavenia[5].hodnota, "uložený (zašifrovaný)");
    nikde(&app, &["TajnyTokenTmdb42", HESLO]);
    // ďalšie spôsoby prihlásenia (riadok 2) – zatiaľ hlásenie
    kluce(&mut r, &[Kluc::Hore, Kluc::Hore, Kluc::Hore, Kluc::Ok]);
    assert!(r.hlasenie().is_some_and(|h| h.contains("čoskoro")), "{:?}", r.hlasenie());
    drop(r);
    let _ = std::fs::remove_dir_all(app.parent().unwrap());
}

#[test]
fn odmietnuty_ucet_ostane_na_pridani() {
    let s = Server::spusti(sluzba);
    let (app, _) = priecinky("odmietnuty");
    let mut r = Riadenie::nova(prostredie(&app, None, stahovac_siete()), Arc::new(|| {}));
    r.kluc(Kluc::Ok);
    pis(&mut r, &s.adresa());
    pis(&mut r, MENO);
    pis(&mut r, "zle-heslo");
    pis(&mut r, "");
    cakaj(&mut r, "chyba prihlásenia", |r| r.hlasenie().is_some());
    assert_eq!(r.meno_obrazovky(), "pridanie");
    assert!(!app.join("ucet-ulozeny").exists());
    assert!(!r.hlasenie().unwrap().contains("zle-heslo"));
    let _ = std::fs::remove_dir_all(app.parent().unwrap());
}

#[test]
fn logo_stanice_zo_siete_a_z_pamate() {
    // PNG loga nakreslené vlastným kresličom (vymyslený obrázok)
    let d = std::env::temp_dir().join(format!("orchidea-okno-logo-png-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let mut k = orchidea_vzhlad::kreslic::Kreslic::novy(64.0, 32.0, 1.0, 0x204080);
    k.obdlznik(8.0, 8.0, 48.0, 16.0, 4.0, 0xF0C020);
    k.uloz_png(&d.join("logo.png")).unwrap();
    let png = std::fs::read(d.join("logo.png")).unwrap();
    let port = Arc::new(Mutex::new(0u16));
    let p2 = port.clone();
    let s = Server::spusti(move |p, n| {
        if p.cesta == "/logo.png" {
            return Odpoved { stav: 200, telo: png.clone(), ..Odpoved::default() };
        }
        if p.akcia() == Some("get_live_streams") {
            let a = format!("http://127.0.0.1:{}/logo.png", p2.lock().unwrap());
            return Odpoved::json(&format!(
                r#"[{{"stream_id":42,"name":"Stanica s logom","stream_icon":"{a}","tv_archive":0}}]"#
            ));
        }
        sluzba(p, n)
    });
    *port.lock().unwrap() = s.port;
    let (app, _) = priecinky("logo");
    let u = Ucet::novy(&s.adresa(), MENO, HESLO).unwrap();
    let mut r = Riadenie::nova(prostredie(&app, Some(u.clone()), stahovac_siete()), Arc::new(|| {}));
    cakaj(&mut r, "Živá TV", |r| r.meno_obrazovky() == "ziva");
    cakaj(&mut r, "logo stanice", |r| r.ziva().unwrap().logo_stanice(0).is_some());
    let mut v = Vec::new();
    subory(&app.join("pamat").join("obrazky"), &mut v);
    assert_eq!(v.len(), 1, "logo v pamäti na disku");
    assert_eq!(s.poziadavky().iter().filter(|p| p.cesta == "/logo.png").count(), 1);
    drop(r);
    // druhé spustenie – logo z pamäte, bez siete
    let mut r = Riadenie::nova(prostredie(&app, Some(u), stahovac_siete()), Arc::new(|| {}));
    cakaj(&mut r, "Živá TV", |r| r.meno_obrazovky() == "ziva");
    cakaj(&mut r, "logo z pamäte", |r| r.ziva().unwrap().logo_stanice(0).is_some());
    assert_eq!(s.poziadavky().iter().filter(|p| p.cesta == "/logo.png").count(), 1);
    drop(r);
    let _ = std::fs::remove_dir_all(app.parent().unwrap());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn serial_cela_seria_do_navrhu_a_po_dieloch() {
    let s = Server::spusti(sluzba);
    let (app, _) = priecinky("serial");
    let plany = Arc::new(Mutex::new(Vec::new()));
    let u = Ucet::novy(&s.adresa(), MENO, HESLO).unwrap();
    let mut r = Riadenie::nova(prostredie(&app, Some(u), zapisovac(plany.clone())), Arc::new(|| {}));
    cakaj(&mut r, "Živá TV", |r| r.meno_obrazovky() == "ziva");
    // menu → Seriály → položky → detail
    menu(&mut r, 3);
    cakaj(&mut r, "seriály", |r| {
        r.ziva().unwrap().vod().is_some_and(|k| k.polozky().is_some_and(|p| p.len() == 1))
    });
    kluce(&mut r, &[Kluc::Vpravo, Kluc::Ok]);
    cakaj(&mut r, "detail seriálu", |r| r.meno_obrazovky() == "detail");
    assert!(r.detail_vod().unwrap().je_serial());
    // ▲ sezóny, ▶ sezóna 2, ▶ Stiahnuť sezónu, OK
    kluce(&mut r, &[Kluc::Hore, Kluc::Vpravo, Kluc::Vpravo, Kluc::Ok]);
    assert!(
        r.hlasenie().is_some_and(|h| h.contains("Sezóna 2") && h.contains("1 z 1")),
        "{:?}",
        r.hlasenie()
    );
    // ▼ do dielov, OK = diel 2×01 je už v návrhu; ▲ ◀ sezóna 1, ▼ OK = diel 1×01
    kluce(&mut r, &[Kluc::Dole, Kluc::Ok]);
    assert!(r.hlasenie().is_some_and(|h| h.contains("už je v návrhu")), "{:?}", r.hlasenie());
    kluce(&mut r, &[Kluc::Hore, Kluc::Vlavo, Kluc::Dole, Kluc::Ok]);
    let n = r.navrh();
    assert_eq!(n.len(), 2);
    assert_eq!(n[0].zaznam.kluc(), "vod:diel:9003");
    assert_eq!(n[1].zaznam.kluc(), "vod:diel:9001");
    assert!(n[1].nazov.contains("S01E01 Pilot"), "{}", n[1].nazov);
    assert!(n.iter().all(|p| p.stopy.is_none()), "všetky stopy (výber stôp až v návrhu)");
    // Na stiahnutie → druhá položka: ☰ okno (Stopy a titulky · Stiahnuť teraz · Odobrať) → Stiahnuť teraz;
    // potom Stiahnuť všetko
    menu(&mut r, 7);
    kluce(&mut r, &[Kluc::Dole, Kluc::Dole, Kluc::Ponuka, Kluc::Dole, Kluc::Ok]);
    assert_eq!(r.navrh().len(), 1);
    assert_eq!(r.rad().snimka()[0].kluc(), "vod:diel:9001");
    // H479: diel seriálu s automatickými kapitolami od 20 min (pretáčanie), všetky stopy
    assert_eq!(r.rad().snimka()[0].volby.kapitoly, None);
    assert_eq!(r.rad().snimka()[0].volby.kapitoly_od_min, Some(20));
    assert_eq!(r.rad().snimka()[0].volby.vyber, lyra_stiahnutie::VyberStop::Vsetky);
    kluce(&mut r, &[Kluc::Zaciatok, Kluc::Ok]);
    assert!(r.navrh().is_empty());
    assert_eq!(r.rad().snimka().len(), 2);
    cakaj(&mut r, "oba plány", |_| plany.lock().unwrap().len() == 2);
    drop(r);
    let _ = std::fs::remove_dir_all(app.parent().unwrap());
}
