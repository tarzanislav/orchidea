//! Skúšky jadra aplikácie Orchidea bez okna a bez siete: ľavé menu a časti, zameranie (klávesnica aj myš),
//! **prihlásenie S3 párovaním proti falošnému serveru** (prenos v pamäti – skutočný server sa nikdy nevolá),
//! knižnica, odhlásenie, a **zdroj IPTV Xtream Codes** (predvolený) proti falošnej službe. Tajomstvá idú cez
//! trezor – skúšobný trezor obráti bajty, takže v úložisku nesmie byť nič čitateľné.

use lyra_s3::{Chyba, Odpoved, Prenos};
use orchidea_aplikacia::iptv::StavIptv;
use orchidea_aplikacia::praca::Vykonavac;
use orchidea_aplikacia::s3::StavS3;
use orchidea_aplikacia::ulozisko::{SUBOR_ADRESY_S3, SUBOR_TOKENOV_S3, SUBOR_ZDROJOV_IPTV};
use orchidea_aplikacia::{Aplikacia, Cast, Kluc, MysOkna, Platno, Tajomstva, Trezor, UloziskoPamate, Vstup};
use orchidea_siet::http::{Hlavicka, Metoda, Url};
use std::io;
use std::sync::{Arc, Mutex};

/// Skúšobný trezor: značka a obrátené bajty.
struct Obracac;
impl Trezor for Obracac {
    fn zamkni(&self, d: &[u8]) -> io::Result<Vec<u8>> {
        Ok(b"Z1".iter().copied().chain(d.iter().rev().copied()).collect())
    }
    fn odomkni(&self, d: &[u8]) -> io::Result<Vec<u8>> {
        d.strip_prefix(b"Z1")
            .map(|d| d.iter().rev().copied().collect())
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "nie je zamknuté"))
    }
}

fn tajomstva() -> (Tajomstva, Arc<UloziskoPamate>) {
    let u = Arc::new(UloziskoPamate::default());
    (Tajomstva::nove(u.clone(), Arc::new(Obracac)), u)
}

// ------------------------------------------------------------------------------------ falošný server S3

#[derive(Debug, Default)]
struct StavServera {
    log: Vec<String>,
    otazok: usize,
    odhlasene: bool,
    autorizacie: Vec<String>,
}

#[derive(Clone, Default)]
struct FalosnyS3(Arc<Mutex<StavServera>>);

fn odpoved(stav: u16, telo: &str) -> Odpoved {
    Odpoved {
        hlavicka: Hlavicka {
            stav,
            dovod: String::new(),
            polia: vec![("content-type".into(), "application/json".into())],
        },
        telo: Box::new(io::Cursor::new(telo.as_bytes().to_vec())),
    }
}

impl Prenos for FalosnyS3 {
    fn posli(
        &mut self,
        metoda: Metoda,
        url: &Url,
        polia: &[(&str, &str)],
        _telo: Option<&[u8]>,
    ) -> Result<Odpoved, Chyba> {
        let mut s = self.0.lock().unwrap();
        let cesta = url.cesta.split('?').next().unwrap_or_default().to_string();
        s.log.push(format!("{metoda:?} {cesta}"));
        if let Some((_, a)) = polia.iter().find(|(k, _)| k.eq_ignore_ascii_case("authorization")) {
            s.autorizacie.push(a.to_string());
        }
        Ok(match cesta.as_str() {
            "/api/v1/auth/pair/start" => odpoved(200, r#"{"code":"KOD-1234","expires_in":600,"interval":1}"#),
            "/api/v1/auth/pair/poll" => {
                s.otazok += 1;
                if s.otazok < 2 {
                    odpoved(200, r#"{"status":"pending"}"#)
                } else {
                    odpoved(
                        200,
                        r#"{"access_token":"pristup-1","refresh_token":"obnova-1","expires_in":3600,"device_id":"z1",
                        "token_type":"Bearer","user":{"id":"u1","name":"Skúška"}}"#,
                    )
                }
            }
            "/api/v1/items" => odpoved(
                200,
                r#"{"items":[
                {"id":"m1","kind":"movie","title":"Prvý film","year":2020,"images":{"poster":"/img/m1?s=1"}},
                {"id":"m2","kind":"movie","title":"Druhý film","year":2021,"images":{"poster":"/img/m2?s=1"}},
                {"id":"m3","kind":"movie","title":"Tretí film","year":2022}],"next_cursor":null}"#,
            ),
            "/api/v1/auth/logout" => {
                s.odhlasene = true;
                odpoved(204, "")
            }
            _ => odpoved(404, r#"{"status":404,"title":"nie je"}"#),
        })
    }
}

// ------------------------------------------------------------------------------------ falošná služba IPTV

#[derive(Clone, Default)]
struct FalosnaIptv(Arc<Mutex<Vec<String>>>);

impl lyra_iptv::Prenos for FalosnaIptv {
    fn posli(&mut self, url: &Url, _polia: &[(&str, &str)]) -> Result<lyra_iptv::Odpoved, lyra_iptv::Chyba> {
        self.0.lock().unwrap().push(url.cesta.clone());
        let telo = match url.cesta.strip_prefix("/player_api.php?username=meno&password=tajne") {
            Some("") => {
                r#"{"user_info":{"username":"meno","auth":1,"status":"Active","allowed_output_formats":["ts"]},
                "server_info":{"url":"iptv.skuska","port":"8080","server_protocol":"http"}}"#
            }
            Some("&action=get_live_categories") => {
                r#"[{"category_id":"1","category_name":"Správy","parent_id":0}]"#
            }
            Some("&action=get_live_streams") => {
                r#"[{"num":1,"name":"Jednotka","stream_id":101,"category_id":"1"},
                {"num":2,"name":"Dvojka","stream_id":102,"category_id":"1"},
                {"num":3,"name":"Trojka","stream_id":103,"category_id":"1"}]"#
            }
            Some(_) => "[]",
            // zlé meno alebo heslo
            None => r#"{"user_info":{"auth":0,"status":"Disabled"}}"#,
        };
        Ok(lyra_iptv::Odpoved {
            hlavicka: Hlavicka { stav: 200, dovod: String::new(), polia: Vec::new() },
            telo: Box::new(io::Cursor::new(telo.as_bytes().to_vec())),
        })
    }
}

fn vykonavac(t: &Tajomstva, s3: &FalosnyS3, iptv: &FalosnaIptv) -> Vykonavac {
    let (s3, iptv) = (s3.clone(), iptv.clone());
    Vykonavac::novy(
        t.clone(),
        Box::new(move |adresa, ulozenie| lyra_s3::Klient::novy(adresa, Box::new(s3.clone()), ulozenie)),
        Box::new(move || lyra_iptv::Klient::novy(Box::new(iptv.clone()))),
    )
    .so_spankom(Box::new(|_| {}))
}

/// Vykoná úlohy jadra synchrónne, kým nejaké sú (najviac 200 – inak by skúška visela).
fn dokonci_ulohy(app: &mut Aplikacia, v: &mut Vykonavac) -> usize {
    let mut n = 0;
    loop {
        let u = app.vezmi_ulohy();
        if u.is_empty() {
            break;
        }
        for x in u {
            n += 1;
            assert!(n < 200, "úlohy sa nekončia");
            let r = v.vykonaj(x);
            app.vstup(Vstup::Vysledok(r));
        }
    }
    assert_eq!(app.beziace(), 0);
    n
}

fn k(app: &mut Aplikacia, kluc: Kluc) -> bool {
    app.vstup(Vstup::Kluc(kluc))
}

fn pis(app: &mut Aplikacia, t: &str) {
    for c in t.chars() {
        app.vstup(Vstup::Znak(c));
    }
}

fn farieb(p: &Platno) -> usize {
    let mut f: Vec<u32> = p.body.iter().step_by(7).copied().collect();
    f.sort_unstable();
    f.dedup();
    f.len()
}

// ----------------------------------------------------------------------------------------------- skúšky

#[test]
fn menu_casti_a_zameranie() {
    let (t, _) = tajomstva();
    let mut app = Aplikacia::nova(t, 1920, 1080);
    assert_eq!((app.cast(), app.v_menu()), (Cast::Domov, true));
    assert!(app.vezmi_ulohy().is_empty(), "bez servera a zdroja nič nebeží");
    // ▼ v menu: zameraná S3, po pokoji náhľad časti (zameranie ostáva v menu)
    assert!(k(&mut app, Kluc::Dole));
    assert_eq!(app.casovac_pokoja(), Some(300));
    assert!(app.vstup(Vstup::Pokoj));
    assert_eq!((app.cast(), app.v_menu()), (Cast::S3, true));
    assert_eq!(app.casovac_pokoja(), None);
    // ▶ do obsahu, Späť do menu
    k(&mut app, Kluc::Vpravo);
    assert!(!app.v_menu());
    k(&mut app, Kluc::Spat);
    assert!(app.v_menu());
    // OK na Živej TV – časť a zameranie v obsahu
    k(&mut app, Kluc::Dole);
    k(&mut app, Kluc::Ok);
    assert_eq!((app.cast(), app.v_menu()), (Cast::Iptv, false));
    // Nastavenia sú v dolnej skupine – len OK (bez náhľadu po pokoji)
    k(&mut app, Kluc::Spat);
    k(&mut app, Kluc::Dole);
    assert_eq!(app.casovac_pokoja(), None);
    k(&mut app, Kluc::Ok);
    assert_eq!(app.cast(), Cast::Nastavenia);
    // Domov odkiaľkoľvek
    k(&mut app, Kluc::Domov);
    assert_eq!((app.cast(), app.v_menu()), (Cast::Domov, true));
    // Domov: ▶ do obsahu, ▶ na Živú TV, OK ju otvorí
    k(&mut app, Kluc::Vpravo);
    k(&mut app, Kluc::Vpravo);
    k(&mut app, Kluc::Ok);
    assert_eq!(app.cast(), Cast::Iptv);
    // znak mimo poľa sa ignoruje, Backspace mimo poľa = Späť
    assert!(!app.vstup(Vstup::Znak('a')));
    k(&mut app, Kluc::Zmaz);
    assert!(app.v_menu());
    assert!(app.titulok().starts_with("Orchidea"));
}

#[test]
fn mys_menu_a_obsah() {
    let (t, _) = tajomstva();
    // okno 1280 × 800 – mierka 2/3, pruhy hore a dole po 40 px
    let mut app = Aplikacia::nova(t, 1280, 800);
    let m = 2.0 / 3.0;
    let menu = app.menu().clone();
    let polozka = menu.polozka(1);
    let (x, y) = ((polozka.x + polozka.w / 2.0) * m, 40.0 + (polozka.y + polozka.h / 2.0) * m);
    app.vstup(Vstup::Mys(MysOkna::Pohyb { x, y }));
    assert!(app.vstup(Vstup::Mys(MysOkna::Stlacenie { x, y })));
    assert_eq!((app.cast(), app.v_menu()), (Cast::S3, false), "klik na Server médií ho otvorí");
    // Domov: kurzor nad dlaždicou zameria obsah, klik ju otvorí
    k(&mut app, Kluc::Domov);
    let lavy = app.menu().sirka();
    let d =
        orchidea_aplikacia::obrazovky::Domov::dlazdice(&orchidea_vzhlad::miery::StupnicaTv::REFERENCNA, lavy);
    let (x, y) = ((d[2].x + 10.0) * m, 40.0 + (d[2].y + 10.0) * m);
    assert!(app.vstup(Vstup::Mys(MysOkna::Pohyb { x, y })));
    assert!(!app.v_menu());
    app.vstup(Vstup::Mys(MysOkna::Stlacenie { x, y }));
    assert_eq!(app.cast(), Cast::Nastavenia);
    // kreslenie: rozmer okna, pruhy vo farbe okolia, obsah pestrý
    let mut p = Platno::nove(1, 1, 0);
    app.vykresli(&mut p);
    assert_eq!((p.sirka, p.vyska), (1280, 800));
    assert_eq!(p.body[0], p.body[1279], "pruh hore");
    assert!(farieb(&p) > 50, "obraz je jednofarebný");
}

#[test]
fn s3_prihlasenie_parovanim_a_kniznica() {
    let (t, u) = tajomstva();
    let (s3, iptv) = (FalosnyS3::default(), FalosnaIptv::default());
    let mut v = vykonavac(&t, &s3, &iptv);
    let mut app = Aplikacia::nova(t.clone(), 1920, 1080);
    // menu → Server médií → panel „Zadať adresu“ → zadanie adresy (celá obrazovka, píše sa)
    k(&mut app, Kluc::Dole);
    k(&mut app, Kluc::Ok);
    assert!(matches!(app.s3().stav, StavS3::Nenastaveny));
    k(&mut app, Kluc::Ok);
    assert!(matches!(app.s3().stav, StavS3::Adresa(_)) && app.pise());
    pis(&mut app, "http://s3.skuska");
    // po písaní je zameraný kláves Hotovo – Enter potvrdí
    k(&mut app, Kluc::Ok);
    assert!(matches!(app.s3().stav, StavS3::Pripajam));
    assert_eq!(dokonci_ulohy(&mut app, &mut v), 1);
    assert!(matches!(app.s3().stav, StavS3::Nesparovane));
    // adresa je v trezore (nie čitateľne)
    let surova =
        String::from_utf8_lossy(&orchidea_aplikacia::Ulozisko::citaj(&*u, SUBOR_ADRESY_S3).unwrap().unwrap())
            .to_string();
    assert!(!surova.contains("s3.skuska"));
    assert_eq!(t.citaj_text(SUBOR_ADRESY_S3).unwrap().as_deref(), Some("http://s3.skuska"));
    // Spárovať: kód, raz „čaká“, potom schválené → knižnica s titulmi
    k(&mut app, Kluc::Ok);
    assert!(matches!(app.s3().stav, StavS3::Parovanie(_)));
    let mut p = Platno::nove(1, 1, 0);
    app.vykresli(&mut p);
    dokonci_ulohy(&mut app, &mut v);
    let StavS3::Kniznica(kn) = &app.s3().stav else {
        panic!("po schválení má byť knižnica: {:?}", app.s3().stav)
    };
    assert_eq!(kn.pocet(), 3);
    {
        let s = s3.0.lock().unwrap();
        assert_eq!(s.otazok, 2);
        assert!(s.log.contains(&"Post /api/v1/auth/pair/start".to_string()), "{:?}", s.log);
        assert!(s.log.iter().any(|l| l == "Get /api/v1/items"), "{:?}", s.log);
        assert!(s.autorizacie.iter().any(|a| a == "Bearer pristup-1"), "knižnica s tokenom");
    }
    let tok = String::from_utf8_lossy(
        &orchidea_aplikacia::Ulozisko::citaj(&*u, SUBOR_TOKENOV_S3).unwrap().unwrap(),
    )
    .to_string();
    assert!(!tok.contains("obnova-1"), "tokeny v úložisku nezašifrované");
    app.vykresli(&mut p);
    assert!(farieb(&p) > 50);
    // titul → oznam „prehrávanie pripravujeme“, OK ho zavrie
    k(&mut app, Kluc::Ok);
    assert!(matches!(
        app.prehravanie(),
        orchidea_aplikacia::prehravanie::StavPrehravania::Pripravujem { .. }
    ));
    k(&mut app, Kluc::Ok);
    assert_eq!(*app.prehravanie(), orchidea_aplikacia::prehravanie::StavPrehravania::Nic);

    // nový štart: adresa a tokeny z trezora → rovno knižnica, bez párovania
    let mut v2 = vykonavac(&t, &s3, &iptv);
    let mut app2 = Aplikacia::nova(t.clone(), 1920, 1080);
    dokonci_ulohy(&mut app2, &mut v2);
    assert!(matches!(app2.s3().stav, StavS3::Kniznica(_)));
    assert_eq!(s3.0.lock().unwrap().otazok, 2, "druhé párovanie nebolo");

    // Nastavenia → Server médií → Odhlásiť a zabudnúť: odhlásenie na serveri, adresa a tokeny preč
    k(&mut app2, Kluc::Dole);
    k(&mut app2, Kluc::Dole);
    k(&mut app2, Kluc::Dole);
    k(&mut app2, Kluc::Ok);
    assert_eq!(app2.cast(), Cast::Nastavenia);
    k(&mut app2, Kluc::Dole);
    k(&mut app2, Kluc::Dole);
    k(&mut app2, Kluc::Ok);
    dokonci_ulohy(&mut app2, &mut v2);
    assert!(s3.0.lock().unwrap().odhlasene);
    assert!(matches!(app2.s3().stav, StavS3::Nenastaveny));
    assert!(t.citaj(SUBOR_ADRESY_S3).unwrap().is_none() && t.citaj(SUBOR_TOKENOV_S3).unwrap().is_none());
}

#[test]
fn s3_zla_adresa_a_spat() {
    let (t, _) = tajomstva();
    let mut v = vykonavac(&t, &FalosnyS3::default(), &FalosnaIptv::default());
    let mut app = Aplikacia::nova(t.clone(), 1920, 1080);
    k(&mut app, Kluc::Dole);
    k(&mut app, Kluc::Ok);
    k(&mut app, Kluc::Ok);
    pis(&mut app, "nie je adresa");
    k(&mut app, Kluc::Ok);
    dokonci_ulohy(&mut app, &mut v);
    // neplatná adresa: späť na zadanie s chybou, do trezora sa nič neuložilo
    assert!(matches!(&app.s3().stav, StavS3::Adresa(o) if o.ukazuje_chybu()), "{:?}", app.s3().stav);
    assert!(t.citaj(SUBOR_ADRESY_S3).unwrap().is_none());
    // Späť zo zadania: panel a menu
    k(&mut app, Kluc::Spat);
    assert!(matches!(app.s3().stav, StavS3::Nenastaveny) && app.v_menu());
}

#[test]
fn iptv_xtream_predvoleny_overenie_a_ulozenie() {
    let (t, u) = tajomstva();
    let (s3, iptv) = (FalosnyS3::default(), FalosnaIptv::default());
    let mut v = vykonavac(&t, &s3, &iptv);
    let mut app = Aplikacia::nova(t.clone(), 1920, 1080);
    k(&mut app, Kluc::Dole);
    k(&mut app, Kluc::Dole);
    k(&mut app, Kluc::Ok);
    assert_eq!(app.cast(), Cast::Iptv);
    assert!(matches!(app.iptv().stav, StavIptv::BezZdroja));
    k(&mut app, Kluc::Ok);
    // predvolene zameraný Xtream Codes (vlastník 22. 12.)
    let StavIptv::Pridanie(p) = &app.iptv().stav else { panic!() };
    assert_eq!(
        p.stav(),
        orchidea_tv::iptv::StavZdroja::Druh { zamerany: orchidea_tv::iptv::DruhZdroja::Xtream }
    );
    k(&mut app, Kluc::Ok);
    assert!(app.pise());
    // server, meno, heslo, názov (prázdny = meno servera)
    for pole in ["http://iptv.skuska:8080", "meno", "tajne", ""] {
        pis(&mut app, pole);
        k(&mut app, Kluc::Ok);
    }
    assert_eq!(dokonci_ulohy(&mut app, &mut v), 1);
    let StavIptv::Zdroj { menovka, stanic, .. } = &app.iptv().stav else { panic!("{:?}", app.iptv().stav) };
    assert_eq!((menovka.as_str(), *stanic), ("iptv.skuska", Some(3)));
    assert!(app.v_menu(), "po uložení zameranie do menu");
    // heslo v trezore, nie čitateľne; Debug aplikácie ho neukáže
    let surove = String::from_utf8_lossy(
        &orchidea_aplikacia::Ulozisko::citaj(&*u, SUBOR_ZDROJOV_IPTV).unwrap().unwrap(),
    )
    .to_string();
    assert!(!surove.contains("tajne") && !surove.contains("iptv.skuska"));
    assert!(!format!("{app:?}").contains("tajne"));
    assert!(iptv.0.lock().unwrap().iter().any(|c| c.ends_with("get_live_streams")));
    // nový štart: zdroj z trezora, stanice sa načítajú pri otvorení časti
    let mut app2 = Aplikacia::nova(t.clone(), 1920, 1080);
    assert!(matches!(&app2.iptv().stav, StavIptv::Zdroj { stanic: None, .. }));
    k(&mut app2, Kluc::Dole);
    k(&mut app2, Kluc::Dole);
    k(&mut app2, Kluc::Ok);
    dokonci_ulohy(&mut app2, &mut v);
    assert!(matches!(&app2.iptv().stav, StavIptv::Zdroj { stanic: Some(3), .. }));
    let mut p = Platno::nove(1, 1, 0);
    app2.vykresli(&mut p);
    assert!(farieb(&p) > 50);
}

#[test]
fn iptv_zle_heslo_vrati_na_meno() {
    let (t, _) = tajomstva();
    let mut v = vykonavac(&t, &FalosnyS3::default(), &FalosnaIptv::default());
    let mut app = Aplikacia::nova(t.clone(), 1920, 1080);
    for kl in [Kluc::Dole, Kluc::Dole, Kluc::Ok, Kluc::Ok, Kluc::Ok] {
        k(&mut app, kl);
    }
    for pole in ["http://iptv.skuska:8080", "meno", "zle", "Môj"] {
        pis(&mut app, pole);
        k(&mut app, Kluc::Ok);
    }
    dokonci_ulohy(&mut app, &mut v);
    let StavIptv::Pridanie(p) = &app.iptv().stav else { panic!("{:?}", app.iptv().stav) };
    assert_eq!(p.stav(), orchidea_tv::iptv::StavZdroja::Pole(orchidea_tv::iptv::PoleZdroja::Meno));
    assert!(t.citaj(SUBOR_ZDROJOV_IPTV).unwrap().is_none(), "zlý zdroj sa neuložil");
}

#[test]
fn nastavenia_jazyk_a_menu_ulozene() {
    let (t, u) = tajomstva();
    let mut app = Aplikacia::nova(t.clone(), 1920, 1080);
    let sirka = app.menu().sirka();
    for kl in [Kluc::Dole, Kluc::Dole, Kluc::Dole, Kluc::Ok, Kluc::Ok] {
        k(&mut app, kl);
    }
    assert_eq!(app.jazyk(), orchidea_lokalizacia::Jazyk::Sk);
    k(&mut app, Kluc::Dole);
    k(&mut app, Kluc::Ok);
    assert!(!app.nastavenia().menu_s_nazvami);
    assert!(app.menu().sirka() < sirka, "menu len s ikonami je užšie");
    let mut p = Platno::nove(1, 1, 0);
    app.vykresli(&mut p);
    let text = String::from_utf8(orchidea_aplikacia::Ulozisko::citaj(&*u, "aplikacia.txt").unwrap().unwrap())
        .unwrap();
    assert!(text.contains("jazyk=sk") && text.contains("menu_nazvy=0"), "{text}");
    let app2 = Aplikacia::nova(t, 1920, 1080);
    assert_eq!(app2.jazyk(), orchidea_lokalizacia::Jazyk::Sk);
    assert!(app2.titulok().contains("Orchidea"));
}

/// Kroky samotestov z CI (`orchidea-windows`, zostavenie.yml) prejdú aj tu – bez okna, pracovník synchrónne.
#[test]
fn samotest_kroky_ako_v_ci() {
    use orchidea_aplikacia::plocha::Plocha;
    use orchidea_aplikacia::samotest::{self, Dalej};
    let behy: [&[&str]; 4] = [
        &["cast:domov", "menu", "dole", "ok", "cast:s3", "obsah"],
        &["dole", "ok", "ok", "pise", "pis:http://127.0.0.1:9", "ok", "cast:s3", "ok", "cast:s3"],
        &["dole", "dole", "ok", "cast:iptv", "ok", "ok", "pise"],
        &["velkost:1280x720", "dole", "dole", "dole", "ok", "cast:nastavenia", "ok"],
    ];
    for kroky in behy {
        let (t, _) = tajomstva();
        let mut v = vykonavac(&t, &FalosnyS3::default(), &FalosnaIptv::default());
        let mut app = Aplikacia::nova(t, 1920, 1080);
        let a: Vec<String> =
            ["--samotest", "/nikam/snimka.png"].iter().chain(kroky).map(|s| s.to_string()).collect();
        let mut st = samotest::argumenty(&a).unwrap().unwrap();
        let mut n = 0;
        loop {
            n += 1;
            assert!(n < 500);
            match st.krok(&app, Plocha::nova(1920, 1080)) {
                Dalej::Cakaj => dokonci_ulohy(&mut app, &mut v),
                Dalej::Vstupy(vs) => {
                    for x in vs {
                        app.vstup(x);
                    }
                    dokonci_ulohy(&mut app, &mut v)
                }
                Dalej::Koniec => break,
            };
        }
        assert_eq!(st.chyba, None, "{kroky:?}");
        // snímka do neexistujúceho priečinka sa neuloží – kód 2 (kontroly prešli)
        let mut p = Platno::nove(1, 1, 0);
        assert_eq!(st.dokonci(&mut app, &mut p), 2);
    }
}
