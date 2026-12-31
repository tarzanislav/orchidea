//! **Účty na sťahovanie** (H476) proti skúšobným serverom na 127.0.0.1 (vymyslené účty a tituly): bez účtov
//! na sťahovanie ide všetko účtom na pozeranie; účet na rovnakom serveri – čísla priamo, požiadavky len s jeho
//! menom; účet na inom serveri – prevod podľa názvu a roka a `epg_channel_id`, nejednoznačné → dôvod; dva účty na
//! rôznych serveroch – položka len na druhom stiahne druhý, dve položky súbežne (každý účet najviac jedno
//! spojenie), chyba prvého → ďalší účet; odstránenie účtov vráti sťahovanie na prvý; heslá nikde v súboroch;
//! riadenie okna: pridanie účtu v Nastaveniach, odstránenie s potvrdením; H476b: výbery z Večernice.

mod skusobny;

use lyra_stiahnutie::{
    ChybaStiahnutia, DruhChyby, Hotove, PlanStiahnutia, Udalost, VolbyArchivu, VolbyStahovania, Zhrnutie,
    plan_archivu, plan_filmu,
};
use orchidea_stahovac::katalog::relacia;
use orchidea_stahovac::rad::{Rad, Stahovac, StavUlohy, UcetRadu, stahovac_siete};
use orchidea_stahovac::riadenie::{Prostredie, Riadenie};
use orchidea_stahovac::rozpracovane::{self, Podklad, Rozpracovane, Zdroj, film};
use orchidea_stahovac::tajne::UloziskoTajnych;
use orchidea_stahovac::ucet::Ucet;
use orchidea_tv::Kluc;
use skusobny::{HESLO, MENO, Odpoved, Poziadavka, Server, T, den, sluzba};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MENO2: &str = "lipka";
const HESLO2: &str = "DruheHeslo5";
const MENO3: &str = "brest";
const HESLO3: &str = "TretieHeslo3";

fn hodiny() -> i64 {
    T
}

fn priecinky(meno: &str) -> (PathBuf, PathBuf) {
    let d = std::env::temp_dir().join(format!("orchidea-ucty-{meno}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let app = d.join("app");
    let videa = d.join("videa");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(
        app.join("nastavenia.txt"),
        format!("priecinok={}\nna_stiahnutie={}\n", videa.display(), d.join("Na stiahnutie").display()),
    )
    .unwrap();
    (app, videa)
}

fn obsah(n: u32) -> Vec<u8> {
    (0..50_000u32).map(|i| ((i + n) % 251) as u8).collect()
}

/// Vymyslená služba jedného účtu: zoznam filmov a staníc; súbory filmov `/movie/<meno>/<heslo>/<id>.avi`
/// (`chybne` = 404, `pomaly` = odpoveď súboru o 300 ms neskôr – súbežnosť). `naraz` – súbežné sťahovania súborov
/// na všetkých serveroch (max v `naraz_max`).
#[allow(clippy::too_many_arguments)]
fn sluzba_uctu(
    meno: &'static str,
    heslo: &'static str,
    filmy: &'static str,
    stanice: &'static str,
    chybne: &'static [u64],
    pomaly: bool,
    naraz: Arc<AtomicUsize>,
    naraz_max: Arc<AtomicUsize>,
) -> impl Fn(&Poziadavka, usize) -> Odpoved + Send + Sync + 'static {
    move |p, _| {
        if let Some(id) = p
            .cesta
            .strip_prefix(&format!("/movie/{meno}/{heslo}/"))
            .and_then(|x| x.strip_suffix(".avi"))
            .and_then(|x| x.parse::<u64>().ok())
        {
            if chybne.contains(&id) {
                return Odpoved { stav: 404, ..Odpoved::default() };
            }
            let n = naraz.fetch_add(1, Ordering::SeqCst) + 1;
            naraz_max.fetch_max(n, Ordering::SeqCst);
            if pomaly {
                std::thread::sleep(Duration::from_millis(300));
            }
            naraz.fetch_sub(1, Ordering::SeqCst);
            return Odpoved { stav: 200, telo: obsah(id as u32), ..Odpoved::default() };
        }
        if p.cesta != "/player_api.php"
            || p.otazka.get("username").map(String::as_str) != Some(meno)
            || p.otazka.get("password").map(String::as_str) != Some(heslo)
        {
            return Odpoved::json(r#"{"user_info":{"auth":0}}"#);
        }
        match p.akcia() {
            None => Odpoved::json(
                r#"{"user_info":{"auth":1,"status":"Active","exp_date":"1830211200","max_connections":"1","active_cons":"0"},"server_info":{"timestamp_now":1798300000,"time_now":"2026-12-26 16:46:40"}}"#,
            ),
            Some("get_vod_streams") => Odpoved::json(filmy),
            Some("get_live_streams") => Odpoved::json(stanice),
            _ => Odpoved::json("[]"),
        }
    }
}

fn nic_naraz() -> (Arc<AtomicUsize>, Arc<AtomicUsize>) {
    (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)))
}

fn rad(app: &Path, stahovac: Stahovac) -> Rad {
    let r = Rad::spusti(app, stahovac, hodiny, 60, Arc::new(|| {}));
    r.nastav_volby(VolbyStahovania {
        najviac_pokusov: 2,
        prva_pauza_ms: 10,
        najdlhsia_pauza_ms: 20,
        pauza_po_preruseni_ms: 10,
        pauza_medzi_kandidatmi_ms: 10,
        ..VolbyStahovania::default()
    });
    r
}

/// Film do radu: nominálny plán z účtu na pozeranie (`prvy`) a záznam bez adries.
fn pridaj_film(r: &Rad, prvy: &Ucet, videa: &Path, id: u64, meno: &str, rok: Option<u32>) {
    let f = film(id, meno, rok, Some("avi".into()));
    let z = Rozpracovane::novy(
        Zdroj::Film { id, meno: meno.into(), rok, pripona: Some("avi".into()) },
        videa.into(),
    );
    r.pridaj(meno, plan_filmu(&prvy.prihlasenie(), &f), z, false).unwrap();
}

/// Čaká, kým odpoveď na príkaz obsahuje text.
fn cakaj_most(r: &mut Riadenie, prikaz: &str, text: &str) {
    let od = Instant::now();
    loop {
        r.aktivovane();
        r.spracuj();
        let o = r.most(prikaz);
        if o.contains(text) {
            return;
        }
        assert!(od.elapsed() < Duration::from_secs(20), "čakanie na {text}: {o}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn cakaj(co: &str, f: impl Fn() -> bool) {
    let od = Instant::now();
    while !f() {
        assert!(od.elapsed() < Duration::from_secs(20), "čakanie: {co}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn hotove(r: &Rad) -> bool {
    r.snimka().iter().all(|u| !matches!(u.stav, StavUlohy::Caka | StavUlohy::Bezi))
}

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

/// Sťahovač, ktorý si plány len zapíše (a skončí ako zrušené – úloha sa pozastaví).
fn zapisovac(plany: Arc<Mutex<Vec<PlanStiahnutia>>>) -> Stahovac {
    Box::new(
        move |plan: &PlanStiahnutia,
              _: &Path,
              _: &VolbyStahovania,
              _: &AtomicBool,
              _: &mut dyn FnMut(&Udalost)| {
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
fn rovnaky_server_cisla_priamo_bez_uctov_prvy_ucet() {
    let (n, nm) = nic_naraz();
    let filmy = r#"[{"stream_id":502,"name":"Druhý film","container_extension":"avi"}]"#;
    let druhy = sluzba_uctu(MENO2, HESLO2, filmy, "[]", &[], false, n.clone(), nm.clone());
    let prvy_obsah = obsah(9);
    let s = Server::spusti(move |p, i| {
        if p.cesta == format!("/movie/{MENO}/{HESLO}/502.avi") {
            return Odpoved { stav: 200, telo: prvy_obsah.clone(), ..Odpoved::default() };
        }
        if p.otazka.get("username").map(String::as_str) == Some(MENO) {
            return sluzba(p, i);
        }
        druhy(p, i)
    });
    let (app, videa) = priecinky("rovnaky");
    let prvy = Ucet::novy(&s.adresa(), MENO, HESLO).unwrap();
    let druhy = Ucet::novy(&s.adresa(), MENO2, HESLO2).unwrap();
    let r = rad(&app, stahovac_siete());
    r.nastav_ucty(Some(prvy.clone()), vec![UcetRadu { id: 1, meno: "Účet B".into(), ucet: druhy }], 2);
    pridaj_film(&r, &prvy, &videa, 502, "Druhý film", None);
    cakaj("hotové druhým účtom", || hotove(&r));
    let u = &r.snimka()[0];
    assert_eq!(u.stav, StavUlohy::Hotova, "{:?}", u.stav);
    assert_eq!(u.ucet.as_deref(), Some("Účet B"));
    // H480: hotový súbor v knižnici (MOVIES\Názov\meno podľa názvoslovia č. 2)
    assert_eq!(u.subor(), videa.join("MOVIES").join("Druhý film").join("Druhy.Film.avi"));
    assert_eq!(std::fs::read(u.subor()).unwrap(), obsah(502));
    // rovnaký server: žiadny prevod (bez volaní API), súbor len s menom druhého účtu
    let poz = s.poziadavky();
    assert_eq!(poz.len(), 1, "{poz:?}");
    assert_eq!(poz[0].cesta, format!("/movie/{MENO2}/{HESLO2}/502.avi"));
    nikde(&app, &[HESLO, HESLO2]);

    // odstránenie účtov na sťahovanie → sťahuje sa účtom na pozeranie
    r.odober(u.id);
    let v_kniznici = u.subor();
    std::fs::remove_file(&v_kniznici).unwrap();
    r.nastav_ucty(Some(prvy.clone()), Vec::new(), 2);
    pridaj_film(&r, &prvy, &videa, 502, "Druhý film", None);
    cakaj("hotové prvým účtom", || hotove(&r));
    let u = &r.snimka()[0];
    assert_eq!(u.stav, StavUlohy::Hotova, "{:?}", u.stav);
    assert_eq!(u.ucet, None);
    assert_eq!(u.subor(), v_kniznici);
    assert_eq!(std::fs::read(&v_kniznici).unwrap(), obsah(9));
    assert_eq!(s.poziadavky().last().unwrap().cesta, format!("/movie/{MENO}/{HESLO}/502.avi"));
    assert_eq!(s.naraz_najviac.load(Ordering::SeqCst), 1);
    drop(r);
    let _ = std::fs::remove_dir_all(app.parent().unwrap());
}

#[test]
fn iny_server_prevod_podla_nazvu_roka_epg_a_nejednoznacne() {
    let (n, nm) = nic_naraz();
    let a = Server::spusti(sluzba);
    let filmy = r#"[{"stream_id":7001,"name":"SK: Druhý film [HD]","container_extension":"avi"},
        {"stream_id":7002,"name":"Prvý film (2001)","container_extension":"avi"},
        {"stream_id":7003,"name":"Prvý film 4K","year":"2001","container_extension":"avi"},
        {"stream_id":7005,"name":"Tretí film","year":"1990","container_extension":"mkv"},
        {"stream_id":7006,"name":"Tretí film","year":"2011","container_extension":"mp4"}]"#;
    let stanice = r#"[{"stream_id":900,"name":"Celkom iné meno","tv_archive":1,"tv_archive_duration":3,"epg_channel_id":"st.a"},
        {"stream_id":901,"name":"Stanica s archívom","tv_archive":0}]"#;
    let b = Server::spusti(sluzba_uctu(MENO2, HESLO2, filmy, stanice, &[], false, n, nm));
    let (app, videa) = priecinky("iny");
    let prvy = Ucet::novy(&a.adresa(), MENO, HESLO).unwrap();
    let druhy = Ucet::novy(&b.adresa(), MENO2, HESLO2).unwrap();
    let plany = Arc::new(Mutex::new(Vec::new()));
    let r = rad(&app, zapisovac(plany.clone()));
    r.nastav_ucty(
        Some(prvy.clone()),
        vec![UcetRadu { id: 1, meno: "Účet B".into(), ucet: druhy.clone() }],
        2,
    );
    pridaj_film(&r, &prvy, &videa, 502, "Druhý film", None);
    pridaj_film(&r, &prvy, &videa, 501, "Prvý film", Some(2001));
    pridaj_film(&r, &prvy, &videa, 503, "Tretí film", Some(2011));
    pridaj_film(&r, &prvy, &videa, 504, "Neznámy film", None);
    // archív: včera 20:00 – 21:00 miestneho času na stanici 42 (epg „st.a“)
    let vcera = den(2026, 12, 25);
    let rel = relacia(vcera + 19 * 3600, Some(vcera + 20 * 3600), "Večerná relácia", true);
    let v = VolbyArchivu::default();
    let plan = plan_archivu(&prvy.prihlasenie(), 42, 3, &rel, T, &v).unwrap();
    let z = Rozpracovane {
        podklad: Podklad { stanica: Some("Stanica s archívom".into()), epg: Some("st.a".into()) },
        ..Rozpracovane::novy(
            Zdroj::Archiv {
                stream_id: 42,
                archiv_dni: 3,
                zaciatok: rel.zaciatok,
                koniec: rel.koniec.unwrap(),
                nazov: rel.nazov.clone(),
                teraz: T,
                predstih_s: v.predstih_s,
                presah_s: v.presah_s,
                posun_servera_min: v.posun_servera_min,
                pasmo_mena_min: v.pasmo_mena_min,
            },
            videa.clone(),
        )
    };
    r.pridaj("archív", plan.clone(), z, false).unwrap();
    cakaj("všetky položky vybavené", || hotove(&r));
    let snimka = r.snimka();
    let stav = |k: &str| snimka.iter().find(|u| u.kluc() == k).unwrap().stav.clone();
    let plany = plany.lock().unwrap().clone();
    let plan_k = |k: &str| plany.iter().find(|p| p.kluc.starts_with(&format!("{k}@"))).cloned();
    // film podľa názvu (bez „SK:“ a „[HD]“), meno súboru podľa účtu na pozeranie
    let p = plan_k("vod:film:502").expect("plán filmu 502");
    assert!(p.kandidati[0].adresa.odkaz().ends_with(&format!("/movie/{MENO2}/{HESLO2}/7001.avi")));
    assert_eq!(p.meno_suboru, "Druhý film.avi");
    // podľa roka z dvoch rovnakých názvov
    let p = plan_k("vod:film:503").expect("plán filmu 503");
    assert!(p.kandidati[0].adresa.odkaz().ends_with("/7006.mp4"), "{}", p.meno_suboru);
    assert_eq!(p.meno_suboru, "Tretí film (2011).mkv", "MP4 sa prebalí do MKV");
    // nejednoznačné a nenájdené → dôvod, nespadne
    assert!(
        matches!(stav("vod:film:501"), StavUlohy::Chyba(t) if t.contains("jednoznačne")),
        "{:?}",
        stav("vod:film:501")
    );
    assert!(matches!(stav("vod:film:504"), StavUlohy::Chyba(t) if t.contains("nenašiel")));
    // archív: stanica podľa epg_channel_id (iné meno, má archív)
    let p = plan_k(&plan.kluc).expect("plán archívu");
    assert!(p.kandidati.iter().all(|k| k.adresa.odkaz().contains("900")), "stanica 900");
    assert_eq!(p.meno_suboru, plan.meno_suboru);
    // na servery: účet na pozeranie sa nepýtal, druhý len svojím menom
    assert!(a.poziadavky().is_empty());
    assert!(b.poziadavky().iter().all(|p| p.otazka.get("username").map(String::as_str) == Some(MENO2)));
    assert_eq!(b.naraz_najviac.load(Ordering::SeqCst), 1);
    nikde(&app, &[HESLO, HESLO2]);
    drop(r);
    let _ = std::fs::remove_dir_all(app.parent().unwrap());
}

#[test]
fn dva_ucty_polozka_len_na_druhom_subezne_a_chyba_prveho_dalsi() {
    let (n, nm) = nic_naraz();
    let f1 = r#"[{"stream_id":12,"name":"Javorový film","container_extension":"avi"},
        {"stream_id":13,"name":"Lipový film","container_extension":"avi"},
        {"stream_id":14,"name":"Chybný film","container_extension":"avi"}]"#;
    let f2 = r#"[{"stream_id":21,"name":"Len na druhom","container_extension":"avi"},
        {"stream_id":22,"name":"Javorový film","container_extension":"avi"},
        {"stream_id":23,"name":"Lipový film","container_extension":"avi"},
        {"stream_id":24,"name":"Chybný film","container_extension":"avi"}]"#;
    let s1 = Server::spusti(sluzba_uctu(MENO2, HESLO2, f1, "[]", &[14], true, n.clone(), nm.clone()));
    let s2 = Server::spusti(sluzba_uctu(MENO3, HESLO3, f2, "[]", &[], true, n.clone(), nm.clone()));
    let a = Server::spusti(sluzba);
    let (app, videa) = priecinky("dva");
    let prvy = Ucet::novy(&a.adresa(), MENO, HESLO).unwrap();
    let u1 = Ucet::novy(&s1.adresa(), MENO2, HESLO2).unwrap();
    let u2 = Ucet::novy(&s2.adresa(), MENO3, HESLO3).unwrap();
    let r = rad(&app, stahovac_siete());
    r.nastav_ucty(
        Some(prvy.clone()),
        vec![
            UcetRadu { id: 1, meno: "Účet A".into(), ucet: u1 },
            UcetRadu { id: 2, meno: "Účet B".into(), ucet: u2 },
        ],
        2,
    );
    // chybný ide sám ako prvý: keby bol prvý účet práve obsadený, vzal by ho rovno druhý
    pridaj_film(&r, &prvy, &videa, 604, "Chybný film", None);
    cakaj("prvý účet skúsil a dostal 404", || {
        s1.poziadavky().iter().any(|p| p.cesta.ends_with("/14.avi"))
    });
    pridaj_film(&r, &prvy, &videa, 601, "Len na druhom", None);
    pridaj_film(&r, &prvy, &videa, 602, "Javorový film", None);
    pridaj_film(&r, &prvy, &videa, 603, "Lipový film", None);
    cakaj("všetky hotové", || hotove(&r));
    let snimka = r.snimka();
    for u in &snimka {
        assert_eq!(u.stav, StavUlohy::Hotova, "{}: {:?}", u.nazov, u.stav);
    }
    let ucet = |k: &str| snimka.iter().find(|u| u.kluc() == k).unwrap().ucet.clone();
    assert_eq!(ucet("vod:film:601").as_deref(), Some("Účet B"), "len na druhom účte");
    assert_eq!(ucet("vod:film:604").as_deref(), Some("Účet B"), "chyba prvého → druhý");
    let subor = |k: &str| snimka.iter().find(|u| u.kluc() == k).unwrap().subor();
    assert_eq!(subor("vod:film:601"), videa.join("MOVIES").join("Len na druhom").join("Len.Na.Druhom.avi"));
    assert_eq!(std::fs::read(subor("vod:film:601")).unwrap(), obsah(21));
    assert_eq!(std::fs::read(subor("vod:film:604")).unwrap(), obsah(24));
    // súbežne dva súbory (dva účty), každý účet najviac jedno spojenie
    assert_eq!(nm.load(Ordering::SeqCst), 2, "súbežne dve sťahovania");
    assert_eq!(s1.naraz_najviac.load(Ordering::SeqCst), 1);
    assert_eq!(s2.naraz_najviac.load(Ordering::SeqCst), 1);
    assert!(a.poziadavky().is_empty(), "účet na pozeranie sa nepoužil");
    nikde(&app, &[HESLO, HESLO2, HESLO3]);
    drop(r);
    let _ = std::fs::remove_dir_all(app.parent().unwrap());
}

#[test]
fn rozpracovane_inym_uctom_ponukne_zacat_znova() {
    let a = Server::spusti(sluzba);
    let (app, videa) = priecinky("rozpracovane");
    let prvy = Ucet::novy(&a.adresa(), MENO, HESLO).unwrap();
    let u2 = Ucet::novy(&a.adresa(), MENO2, HESLO2).unwrap();
    let u3 = Ucet::novy(&a.adresa(), MENO3, HESLO3).unwrap();
    // rozpracované účtom 1 (u2)
    let z = Rozpracovane {
        ucet: Some(UcetRadu { id: 1, meno: "Účet B".into(), ucet: u2.clone() }.oznacenie()),
        ..Rozpracovane::novy(
            Zdroj::Film { id: 502, meno: "Druhý film".into(), rok: None, pripona: Some("avi".into()) },
            videa.clone(),
        )
    };
    rozpracovane::pridaj(&app, &z).unwrap();
    let plany = Arc::new(Mutex::new(Vec::new()));
    let r = rad(&app, zapisovac(plany.clone()));
    // ten istý účet je → pozastavené na pokračovanie tým účtom
    r.nastav_ucty(Some(prvy.clone()), vec![UcetRadu { id: 1, meno: "Účet B".into(), ucet: u2 }], 2);
    let z = rozpracovane::nacitaj(&app).remove(0);
    let f = film(502, "Druhý film", None, Some("avi".into()));
    r.pridaj("Druhý film", plan_filmu(&prvy.prihlasenie(), &f), z, true).unwrap();
    assert_eq!(r.snimka()[0].stav, StavUlohy::Pozastavena);
    assert_eq!(r.snimka()[0].ucet.as_deref(), Some("Účet B"));
    // účet 1 dostal iné údaje (iný odtlačok) → ponuka začať znova
    r.nastav_ucty(Some(prvy.clone()), vec![UcetRadu { id: 1, meno: "Účet B".into(), ucet: u3 }], 2);
    let u = r.snimka()[0].clone();
    assert!(matches!(&u.stav, StavUlohy::Chyba(t) if t.contains("znova od začiatku")), "{:?}", u.stav);
    assert_eq!(u.zaznam.ucet, None);
    // Pokračovať = začať znova novým účtom
    r.pokracuj(u.id);
    cakaj("plán novým účtom", || !plany.lock().unwrap().is_empty());
    let p = plany.lock().unwrap()[0].clone();
    assert!(p.kandidati[0].adresa.odkaz().contains(&format!("/movie/{MENO3}/")));
    cakaj("pozastavené", || hotove(&r));
    let t = std::fs::read_to_string(app.join(rozpracovane::SUBOR)).unwrap();
    assert!(t.contains("\t1:"), "rozpracované si pamätá číslo účtu: {t}");
    nikde(&app, &[HESLO, HESLO2, HESLO3, MENO2, MENO3]);
    drop(r);
    let _ = std::fs::remove_dir_all(app.parent().unwrap());
}

// ------------------------------------------------------------------------------------------ riadenie okna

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
    let p = Prostredie {
        priecinok: app.to_path_buf(),
        ucet: Some(Ucet::novy(&s.adresa(), MENO, HESLO).unwrap()),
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
    cakaj_r(&mut r, "Živá TV", |r| r.meno_obrazovky() == "ziva");
    r
}

fn cakaj_r(r: &mut Riadenie, co: &str, f: impl Fn(&Riadenie) -> bool) {
    let od = Instant::now();
    while !f(r) {
        assert!(od.elapsed() < Duration::from_secs(15), "čakanie: {co} (obrazovka {})", r.meno_obrazovky());
        r.spracuj();
        std::thread::sleep(Duration::from_millis(10));
    }
    r.spracuj();
}

fn pis(r: &mut Riadenie, t: &str) {
    for c in t.chars() {
        r.kluc(Kluc::Znak(c));
    }
    r.kluc(Kluc::Koniec);
    r.kluc(Kluc::Ok);
}

/// Ľavé menu → Nastavenia (9) → riadok `riadok` → OK.
fn nastavenie(r: &mut Riadenie, riadok: usize) {
    if r.meno_obrazovky() != "ziva" {
        r.kluc(Kluc::Domov);
    }
    for k in [Kluc::Vlavo, Kluc::Vlavo, Kluc::Vlavo, Kluc::Zaciatok] {
        r.kluc(k);
    }
    for _ in 0..9 {
        r.kluc(Kluc::Dole);
    }
    r.kluc(Kluc::Ok);
    assert_eq!(r.meno_obrazovky(), "stahovanie");
    for _ in 0..riadok {
        r.kluc(Kluc::Dole);
    }
    r.kluc(Kluc::Ok);
}

#[test]
fn okno_pridanie_uctu_odstranenie_a_vecernica() {
    let s = Server::spusti(sluzba);
    let (n, nm) = nic_naraz();
    let b = Server::spusti(sluzba_uctu(MENO2, HESLO2, "[]", "[]", &[], false, n, nm));
    let (app, _videa) = priecinky("okno");
    let vst = app.parent().unwrap().join("Na stiahnutie");
    let plany = Arc::new(Mutex::new(Vec::new()));
    let mut r = riadenie(&app, &s, zapisovac(plany));
    assert!(vst.is_dir(), "priečinok Na stiahnutie vytvorený");

    // Nastavenia → Účty na sťahovanie (riadok 13) → Pridať → Xtream Codes → server, meno, heslo
    nastavenie(&mut r, 13);
    assert_eq!(r.meno_obrazovky(), "ucty");
    r.kluc(Kluc::Ok);
    assert_eq!(r.meno_obrazovky(), "pridanie_stahovania");
    r.kluc(Kluc::Ok);
    pis(&mut r, &b.adresa());
    pis(&mut r, MENO2);
    pis(&mut r, "ZleHeslo");
    pis(&mut r, "");
    cakaj_r(&mut r, "odmietnutý účet", |r| r.hlasenie().is_some());
    assert_eq!(r.meno_obrazovky(), "pridanie_stahovania", "zlé heslo – ostane na zadávaní");
    r.kluc(Kluc::Spat);
    for _ in 0..6 {
        if r.meno_obrazovky() == "ucty" {
            break;
        }
        r.kluc(Kluc::Spat);
    }
    assert_eq!(r.meno_obrazovky(), "ucty");
    r.kluc(Kluc::Ok);
    r.kluc(Kluc::Ok);
    pis(&mut r, &b.adresa());
    pis(&mut r, MENO2);
    pis(&mut r, HESLO2);
    pis(&mut r, "");
    cakaj_r(&mut r, "účet uložený", |r| r.meno_obrazovky() == "ucty");
    assert!(r.hlasenie().is_some_and(|h| h.contains("Účet A je overený")), "{:?}", r.hlasenie());
    assert!(r.rad().ma_ucty());
    let t = std::fs::read_to_string(app.join("ucty-stahovanie.txt")).unwrap();
    assert!(t.contains("Účet A") && t.contains("aktivny:1830211200"), "{t}");
    nikde(&app, &[HESLO, HESLO2, MENO2]);
    // obrazovka sa nakreslí (len meno a stav účtu)
    let obraz = r.vykresli(1280, 720).to_vec();
    assert!(obraz.iter().any(|&b| b != obraz[0]));

    // Účet A → voľby → Odstrániť → potvrdenie (predvolené Ponechať; ◀ Odstrániť)
    for _ in 0..2 {
        r.kluc(Kluc::Dole);
    }
    r.kluc(Kluc::Ok);
    assert_eq!(r.meno_obrazovky(), "ucet");
    for _ in 0..4 {
        r.kluc(Kluc::Dole);
    }
    r.kluc(Kluc::Ok);
    assert_eq!(r.meno_obrazovky(), "odstranit");
    r.kluc(Kluc::Ok);
    assert_eq!(r.meno_obrazovky(), "ucet", "Ponechať");
    r.kluc(Kluc::Ok);
    r.kluc(Kluc::Vlavo);
    r.kluc(Kluc::Ok);
    assert_eq!(r.meno_obrazovky(), "ucty");
    assert!(!r.rad().ma_ucty(), "bez účtov sa sťahuje účtom na pozeranie");
    let t = std::fs::read_to_string(app.join("ucty-stahovanie.txt")).unwrap();
    assert!(!t.contains("Účet A"));

    // H476b: dva výbery z Večernice s tou istou reláciou → jedna položka návrhu; súbor v2 odmietnutý
    let vcera = den(2026, 12, 25);
    let rel = |st: &str, id: &str, od: i64, n: &str| {
        format!(
            r#"{{"stanica":"{st}","idStanice":"{id}","nazovStanice":"Stanica s archívom","od":{od},"do":{},"nazov":"{n}"}}"#,
            od + 3600
        )
    };
    let a1 = format!(
        r#"{{"format":"vyber-relacii","verzia":1,"relacie":[{}]}}"#,
        rel("x42", "sk.javor", vcera + 19 * 3600, "Večerná relácia")
    );
    let a2 = format!(
        r#"{{"format":"vyber-relacii","verzia":1,"relacie":[{},{}]}}"#,
        rel("x42", "sk.javor", vcera + 19 * 3600, "Večerná relácia"),
        rel("x42", "sk.javor", T + 86_400, "Budúca relácia")
    );
    let a3 = r#"{"format":"vyber-relacii","verzia":2,"relacie":[]}"#;
    std::fs::write(vst.join("vyber-relacii-20261227T113000Z.json"), &a1).unwrap();
    std::fs::write(vst.join("vyber-relacii-20261227T114500Z.json"), &a2).unwrap();
    std::fs::write(vst.join("vyber-relacii-20261227T120000Z.json"), a3).unwrap();
    r.aktivovane();
    assert_eq!(r.navrh().len(), 1, "rovnaká relácia z dvoch súborov raz");
    assert!(r.navrh()[0].zaznam.kluc().starts_with("archiv:42:"));
    assert_eq!(r.oznacene().relacie().len(), 2, "budúca čaká do odvysielania");
    r.aktivovane();
    assert_eq!(r.navrh().len(), 1, "druhá kontrola nič nepridá");
    assert_eq!(std::fs::read_to_string(vst.join("vyber-relacii-20261227T113000Z.json")).unwrap(), a1);
    assert_eq!(std::fs::read_to_string(vst.join("vyber-relacii-20261227T114500Z.json")).unwrap(), a2);
    assert_eq!(
        std::fs::read_dir(&vst).unwrap().count(),
        5,
        "súbory Večernice sa nemažú, pribudol stav a stanice"
    );

    // stav späť pre Večernicu: presne to, čo prišlo, a čo sa s tým deje
    let stav = |vst: &Path| std::fs::read_to_string(vst.join("stav-relacii.json")).unwrap();
    let t = stav(&vst);
    let zaznam = |od: i64, n: &str, s: &str| {
        format!(
            r#"{{"stanica":"x42","idStanice":"sk.javor","od":{od},"do":{},"nazov":"{n}","stav":"{s}"}}"#,
            od + 3600
        )
    };
    assert!(t.starts_with(r#"{"format":"stav-relacii","verzia":1,"kedy":"#), "{t}");
    assert!(t.contains(&zaznam(vcera + 19 * 3600, "Večerná relácia", "pripravene")), "{t}");
    assert!(t.contains(&zaznam(T + 86_400, "Budúca relácia", "caka")), "{t}");

    // stanica, ktorú zoznam nepozná: povie sa to, relácia ostane vypísaná s dôvodom, kým ju človek neskryje
    let neznama = format!(
        r#"{{"format":"vyber-relacii","verzia":1,"relacie":[{{"stanica":"777","nazovStanice":"Dolina","od":{},"do":{},"nazov":"Stratená relácia"}}]}}"#,
        T - 7200,
        T - 3600
    );
    std::fs::write(vst.join("vyber-relacii-20261227T123000Z.json"), neznama).unwrap();
    r.aktivovane();
    let h = r.hlasenie().unwrap_or_default().to_string();
    assert!(h.contains("Stratená relácia") && h.contains("Dolina sa v zozname IPTV nenašla"), "{h}");
    assert!(stav(&vst).contains(r#""stav":"nejde","dovod":"Stanica Dolina sa v zozname IPTV nenašla.""#));
    assert_eq!((r.navrh().len(), r.oznacene().relacie().len()), (1, 3));
    let o = r.most(r#"{"prikaz":"stahovanie"}"#);
    assert!(o.contains(r#""nedostupne":[{"kluc":"777|"#) && o.contains("Budúca relácia"), "{o}");
    let kluc = format!("777|{}", T - 7200);
    r.most(&format!(r#"{{"prikaz":"navrh","urob":"skryt","kluc":"{kluc}"}}"#));
    assert!(r.most(r#"{"prikaz":"stahovanie"}"#).contains(r#""nedostupne":[]"#));
    assert!(stav(&vst).contains("Stratená"), "pre Večernicu dôvod ostáva");

    // odobratá v ORCHIDEI; poslaná z Večernice znova sa skúsi ešte raz
    let kluc = r.navrh()[0].zaznam.kluc();
    r.most(&format!(r#"{{"prikaz":"navrh","urob":"odobrat","kluc":"{kluc}"}}"#));
    r.aktivovane();
    assert!(r.navrh().is_empty());
    assert!(stav(&vst).contains(r#""stav":"nejde","dovod":"Odobratá v ORCHIDEI.""#), "{}", stav(&vst));
    std::fs::write(vst.join("vyber-relacii-20261227T124500Z.json"), &a1).unwrap();
    r.aktivovane();
    assert_eq!(r.navrh().len(), 1, "znova poslaná odobratá relácia sa vráti do frontu");
    assert!(stav(&vst).contains(&zaznam(vcera + 19 * 3600, "Večerná relácia", "pripravene")));

    // moje TV stanice: zoznam z Večernice sa premietne do obľúbených, zmena v ORCHIDEI ide späť
    let moje = |zmenene: i64, nazvy: &[&str]| {
        let s: Vec<String> =
            nazvy.iter().map(|n| format!(r#"{{"stanica":"v-{n}","nazovStanice":"{n}"}}"#)).collect();
        let t = format!(
            r#"{{"format":"moje-stanice","verzia":1,"zmenene":{zmenene},"stanice":[{}]}}"#,
            s.join(",")
        );
        std::fs::write(vst.join("moje-stanice-vecernica.json"), t).unwrap();
    };
    moje(T - 60, &["Stanica s archívom", "Dolina"]);
    r.aktivovane();
    assert!(r.hlasenie().unwrap_or_default().contains("Moje TV stanice"), "{:?}", r.hlasenie());
    r.zapni_pc(None);
    let o = r.most(r#"{"prikaz":"stanice"}"#);
    assert_eq!(o.matches(r#""oblubena":true"#).count(), 1, "{o}");
    let nas = |vst: &Path| std::fs::read_to_string(vst.join("moje-stanice-orchidea.json")).unwrap();
    assert!(nas(&vst).contains("Dolina"), "neznáma stanica sa nezahodí");
    r.most(r#"{"prikaz":"oblubena","stanica":"x42"}"#);
    r.aktivovane();
    let t = nas(&vst);
    assert!(t.contains(&format!(r#""zmenene":{T}"#)) && !t.contains("Stanica s archívom"), "{t}");
    // poradie z Večernice je v rozhraní, zmena zoznamu mení aj stav
    moje(T + 60, &["Bez archívu", "Stanica s archívom"]);
    r.aktivovane();
    let o = r.most(r#"{"prikaz":"stanice"}"#);
    assert!(
        o.contains(r#""oblubena":true,"poradie":1"#) && o.contains(r#""oblubena":true,"poradie":0"#),
        "{o}"
    );
    let o = r.most(r#"{"prikaz":"stav"}"#);
    assert!(o.contains(r#""moje_stanice":"43,42""#), "{o}");
    // program stanice, ktorej ho poskytovateľ nedal, sa doplní z Večernice sám
    let program = r#"{"prikaz":"program","stanice":["x43"],"den":0}"#;
    assert!(!r.most(program).contains("Z Večernice"));
    let rel = format!(
        r#"{{"format":"program-stanic","verzia":1,"stanice":[{{"id":"b","nazov":"Bez archívu"}}],
            "relacie":[{{"stanica":"b","od":{},"do":{},"nazov":"Z Večernice"}}]}}"#,
        T - 600,
        T + 600
    );
    std::fs::write(vst.join("program-vecernica.json"), rel).unwrap();
    cakaj_most(&mut r, program, "Z Večernice");
    // hľadanie v uloženom programe: bez diakritiky, stanica programu podľa názvu, servera sa nepýta
    let hladaj =
        |r: &mut Riadenie, t: &str| r.most(&format!(r#"{{"prikaz":"program_hladaj","hladat":"{t}"}}"#));
    let o = hladaj(&mut r, "vecernice z");
    assert!(o.contains(r#""celkom":1,"#) && o.contains(r#""stanica":"x43","bezi":true"#), "{o}");
    assert!(hladaj(&mut r, "vecernice javor").contains(r#""celkom":0,"#));
    assert!(hladaj(&mut r, "z").contains(r#""celkom":0,"#), "jedno písmeno nestačí");
    nikde(&vst, &[HESLO, HESLO2, MENO, MENO2, "127.0.0.1", "http"]);
    drop(r);
    let _ = std::fs::remove_dir_all(app.parent().unwrap());
}

/// Server, ktorý začína archív v miestnom čase (+60 min), hoci to neuvádza: prvý pokus nič nestiahne, druhý sa pýta
/// o hodinu neskôr a posun sa zapamätá – ďalšia relácia ide správne na prvý raz.
#[test]
fn posun_casu_archivu_sa_opravi_a_zapamata() {
    let starty: Arc<Mutex<Vec<i64>>> = Arc::default();
    let zapis = starty.clone();
    let zacina: Stahovac = Box::new(
        move |plan: &PlanStiahnutia,
              _: &Path,
              v: &VolbyStahovania,
              _: &AtomicBool,
              _: &mut dyn FnMut(&Udalost)| {
            let o = plan.okno.unwrap();
            zapis.lock().unwrap().push(o.start - o.zaciatok);
            assert!(v.over_cas_servera, "archív sa overuje");
            // čas prvého segmentu = start − 60 min; −7 s zarovnanie segmentu
            let rozdiel = o.zaciatok - (o.start - 3600 - 7);
            let sedi = rozdiel.abs() <= 900;
            Err::<Hotove, _>(ChybaStiahnutia {
                druh: if sedi { DruhChyby::Zrusene } else { DruhChyby::CasServera },
                dovod: "skúška".into(),
                zhrnutie: Zhrnutie {
                    druh: plan.druh,
                    forma: plan.kandidati[0].forma,
                    stav: "skuska",
                    bajtov: 0,
                    ms: 0,
                    stop_zvuku: 0,
                    stop_titulkov: 0,
                    preskocenych: 0,
                    posun_pdt: Some((rozdiel, sedi)),
                    vystup_mb: 0,
                    trvanie_s: 0,
                },
            })
        },
    );
    let (app, videa) = priecinky("cas");
    let prvy = Ucet::novy("http://127.0.0.1:9", MENO, HESLO).unwrap();
    let r = rad(&app, zacina);
    r.nastav_ucty(Some(prvy.clone()), Vec::new(), 1);
    for (i, h) in [10, 5].into_iter().enumerate() {
        let z = Rozpracovane::novy(
            Zdroj::Archiv {
                stream_id: 42,
                archiv_dni: 3,
                zaciatok: T - h * 3600,
                koniec: T - h * 3600 + 1800,
                nazov: "Vymyslená relácia".into(),
                teraz: T,
                predstih_s: 300,
                presah_s: 600,
                posun_servera_min: 0,
                pasmo_mena_min: 60,
            },
            videa.clone(),
        );
        let plan = z.plan(&prvy.prihlasenie()).unwrap();
        r.pridaj("archív", plan, z, false).unwrap();
        cakaj("koniec", || r.snimka().len() == i + 1 && hotove(&r));
    }
    assert_eq!(*starty.lock().unwrap(), [0, 3600, 3600]);
    let t = std::fs::read_to_string(app.join("cas-servera.txt")).unwrap();
    assert!(t.trim_end().ends_with(" 60"), "{t}");
    nikde(&app, &[HESLO]);
    drop(r);
    let _ = std::fs::remove_dir_all(app.parent().unwrap());
}

/// Stiahnutý film z Večernice: ORCHIDEA zapíše `stav-titulov-orchidea.json`, prečíta stav a odporúčania Večernice a
/// oboje ukáže v TV programe, aj po novom spustení. Odporúčanie samo nič nesťahuje.
#[test]
fn stav_titulov_a_odporucania_s_vecernicou() {
    let s = Server::spusti(sluzba);
    let (app, videa) = priecinky("tituly");
    let vst = app.parent().unwrap().join("Na stiahnutie");
    let hotovo = || -> Stahovac {
        Box::new(
            move |plan: &PlanStiahnutia,
                  p: &Path,
                  _: &VolbyStahovania,
                  _: &AtomicBool,
                  _: &mut dyn FnMut(&Udalost)| {
                let subor = p.join(&plan.meno_suboru);
                std::fs::write(&subor, "x").unwrap();
                Ok(Hotove {
                    subor,
                    trvanie_ms: 3_600_000,
                    stopy: Vec::new(),
                    zhrnutie: Zhrnutie {
                        druh: plan.druh,
                        forma: plan.kandidati[0].forma,
                        stav: "hotovo",
                        bajtov: 1,
                        ms: 1,
                        stop_zvuku: 0,
                        stop_titulkov: 0,
                        preskocenych: 0,
                        posun_pdt: None,
                        vystup_mb: 1,
                        trvanie_s: 3600,
                    },
                })
            },
        )
    };
    let mut r = riadenie(&app, &s, hotovo());
    r.zapni_pc(None);
    let vcera = den(2026, 12, 25) + 20 * 3600;
    let film = |od: i64, dalsie: &str| {
        format!(
            r#"{{"stanica":"v7","nazovStanice":"Stanica s archívom","od":{od},"do":{},"nazov":"Neskorá relácia","rok":2012,"druh":"film","tmdb":"movie/990000001"{dalsie}}}"#,
            od + 5400
        )
    };

    // odporúčania: budúca relácia sa ukáže, skončená nie, do frontu ani do sťahovania nejde nič
    let odporucania = format!(
        r#"{{"format":"odporucania","verzia":1,"vytvorene":{T},"zostava":"plagaty","relacie":[{},{},
            {{"stanica":"q","nazovStanice":"Neznáma","od":{T},"do":{},"nazov":"Iná","poradie":1}}]}}"#,
        film(vcera, ""),
        film(T + 3600, r#","poradie":2,"preco":"hodnotenie""#),
        T + 60
    );
    std::fs::write(vst.join("odporucania-plagaty-vecernica.json"), odporucania).unwrap();
    r.aktivovane();
    let o = r.most(r#"{"prikaz":"odporucania"}"#);
    assert_eq!(o.matches(r#""relacia":"#).count(), 2, "{o}");
    assert!(o.contains(r#"{"kluc":null,"stanica":"Neznáma","den":0,"preco":null"#), "{o}");
    assert!(o.contains(r#""kluc":"x42","stanica":"Stanica s archívom","den":0,"preco":"hodnotenie""#), "{o}");
    assert!(o.contains(r#""stav":"buduca""#) && r.navrh().is_empty() && r.rad().snimka().is_empty());
    r.most(r#"{"prikaz":"nastav","kluc":"odporucania","hodnota":"false"}"#);
    assert_eq!(r.most(r#"{"prikaz":"odporucania"}"#), r#"{"ok":{"zostavy":[]}}"#);

    // film sa stiahne a zapíše do nášho súboru; v programe je pri relácii vidieť
    let vyber = format!(r#"{{"format":"vyber-relacii","verzia":1,"relacie":[{}]}}"#, film(vcera, ""));
    std::fs::write(vst.join("vyber-relacii-20261227T113000Z.json"), vyber).unwrap();
    r.aktivovane();
    r.most(r#"{"prikaz":"navrh","urob":"vsetko"}"#);
    cakaj_most(&mut r, r#"{"prikaz":"stahovanie"}"#, r#""stav":"hotova""#);
    r.aktivovane();
    let nas = std::fs::read_to_string(vst.join("stav-titulov-orchidea.json")).unwrap();
    assert!(
        nas.contains(&format!(
            r#"{{"druh":"film","tmdb":"movie/990000001","klucTitulu":"neskora relacia|2012","nazov":"Neskorá relácia","rok":2012,"stiahnute":{{"ano":true,"zmenene":{T}}}}}"#
        )),
        "{nas}"
    );
    nikde(&vst, &[HESLO, MENO, "127.0.0.1", "http", &videa.display().to_string()]);

    // pozreté z Večernice; po novom spustení je v programe oboje, úloha v zozname sťahovania už nie je
    let jej = format!(
        r#"{{"format":"stav-titulov","verzia":1,"program":"vecernica","zariadenie":"v1v1v1v1","tituly":[
            {{"druh":"film","tmdb":"movie/990000001","klucTitulu":"neskora relacia|2012","pozrete":{{"ano":true,"zmenene":{T}}}}}]}}"#
    );
    std::fs::write(vst.join("stav-titulov-vecernica.json"), jej).unwrap();
    let rel = format!(
        r#"{{"format":"program-stanic","verzia":1,"stanice":[{{"id":"a","nazov":"Stanica s archívom"}}],"relacie":[{}]}}"#,
        film(vcera, "").replace("v7", "a")
    );
    std::fs::write(vst.join("program-vecernica.json"), rel).unwrap();
    drop(r);
    let mut r = riadenie(&app, &s, hotovo());
    r.zapni_pc(None);
    let program = r#"{"prikaz":"program","stanice":["x42"],"den":-1}"#;
    cakaj_most(&mut r, program, r#""stiahnute":true,"stiahnute_inde":false,"pozrete":true"#);
    let o = r.most(program);
    assert!(o.contains(r#""stav":"stiahnut","popis":null"#), "dá sa stiahnuť znova: {o}");
    drop(r);
    let _ = std::fs::remove_dir_all(app.parent().unwrap());
}
