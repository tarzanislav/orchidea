//! **H460:** uložená knižnica titulov vo vlákne – simulovaný server počíta požiadavky na `/items`: prvé načítanie
//! raz, potom index Moje zoznamy, párovanie verejných zoznamov, Novo pridané a nové vlákno (reštart) bez jedinej
//! strany zoznamu zo servera.

use super::*;

/// Simulovaný server: knižnica `n` titulov (najnovšie prvé, posun ako kurzor), párovanie kódom.
struct ServerKniznice {
    log: ZaznamH181,
    n: usize,
}

impl lyra_s3::Prenos for ServerKniznice {
    fn posli(
        &mut self,
        _: orchidea_siet::http::Metoda,
        url: &orchidea_siet::http::Url,
        _: &[(&str, &str)],
        _: Option<&[u8]>,
    ) -> Result<lyra_s3::Odpoved, lyra_s3::Chyba> {
        self.log.lock().unwrap().push((Instant::now(), url.cesta.clone()));
        let telo = match url.cesta.as_str() {
            "/api/v1/auth/pair/start" => r#"{"code":"KOD-460","expires_in":600,"interval":1}"#.to_string(),
            "/api/v1/auth/pair/poll" => {
                r#"{"access_token":"eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiJ1MSIsInJvbGUiOiJ1c2VyIn0.podpis","expires_in":900,"refresh_token":"r1","device_id":"zar-460","token_type":"Bearer"}"#
                    .to_string()
            }
            c if c.starts_with("/api/v1/items?") => {
                let par = |k: &str| c.split(['?', '&']).find_map(|p| p.strip_prefix(k)).map(String::from);
                let od: usize = par("cursor=").and_then(|x| x.parse().ok()).unwrap_or(0);
                let l: usize = par("limit=").and_then(|x| x.parse().ok()).unwrap_or(50);
                let polozky: Vec<String> = (0..self.n)
                    .rev()
                    .skip(od)
                    .take(l)
                    .map(|i| {
                        let (druh, nazov, rok) = match i {
                            0 => ("movie", "Sám doma".to_string(), 1990),
                            _ => (if i.is_multiple_of(4) { "series" } else { "movie" }, format!("Titul {i}"), 2000),
                        };
                        format!(r#"{{"id":"t{i}","kind":"{druh}","title":"{nazov}","year":{rok}}}"#)
                    })
                    .collect();
                let dalsi = if polozky.len() == l { format!(r#""{}""#, od + l) } else { "null".into() };
                format!(r#"{{"items":[{}],"next_cursor":{dalsi}}}"#, polozky.join(","))
            }
            _ => "{}".to_string(),
        };
        Ok(lyra_s3::Odpoved {
            hlavicka: orchidea_siet::http::Hlavicka {
                stav: 200,
                dovod: "OK".into(),
                polia: vec![("content-type".into(), "application/json".into())],
            },
            telo: Box::new(io::Cursor::new(telo.into_bytes())),
        })
    }
}

fn vlakno(m: &Priecinok, log: &ZaznamH181, spravy: &SpravyH181) -> VlaknoS3<Priecinok> {
    let (l, s2) = (log.clone(), spravy.clone());
    let vytvor: VytvorKlienta = Box::new(move |a, _, ulozenie| {
        lyra_s3::Klient::novy(a, Box::new(ServerKniznice { log: l.clone(), n: 1000 }), ulozenie)
    });
    let mut v = VlaknoS3::novy(
        m.clone(),
        Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove()),
        vytvor,
        Box::new(move |s| s2.lock().unwrap().push(s)),
        std::sync::Arc::new(|_: &str, _| {}),
        std::sync::Arc::new(|_| {}),
        Box::new(|| None),
        PamatDomovaS3::default(),
        PORADIE_JAZYKOV,
        crate::s3_pamat::PamatKniznicS3::default(),
    );
    v.kniznica_zapnuta = true;
    v
}

fn strany_zoznamu(log: &ZaznamH181) -> usize {
    log.lock().unwrap().iter().filter(|x| x.1.starts_with("/api/v1/items?")).count()
}

#[test]
fn h460_kniznica_raz_potom_bez_stran_zo_servera() {
    let d = docasny("h460-kniznica");
    let m = Priecinok(d.clone());
    uloz_adresu_servera(&m, "http://10.0.0.5:8096").unwrap();
    let (log, spravy): (ZaznamH181, SpravyH181) = Default::default();
    let mut v = vlakno(&m, &log, &spravy);
    // pred spárovaním: nič na server, ďalší pokus o minútu (žiadne točenie naprázdno)
    assert!(!v.kniznica_na_pozadi());
    assert_eq!(strany_zoznamu(&log), 0);
    assert!(v.budenie_kniznice().is_some_and(|d| d > Duration::from_secs(50)));
    let (_tx, rx) = std::sync::mpsc::channel::<PrikazS3>();
    let mut odlozeny = None;
    v.parovanie(MENO_ZARIADENIA, &rx, &mut odlozeny);
    // prvé načítanie: 1000 titulov = 5 plných strán a prázdna, raz
    for _ in 0..200 {
        v.kniznica.bez_odkladu();
        v.kniznica_na_pozadi();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(v.kniznica.pripravena());
    assert_eq!(v.kniznica.polozky().len(), 1000);
    assert_eq!(strany_zoznamu(&log), 6);
    // index Moje zoznamy, Novo pridané, Náhodný výber, párovanie verejných zoznamov – bez strany zo servera
    v.obnov_index();
    assert_eq!(v.index_kniznice.as_ref().map(|x| x.2.zname.len()), Some(1000));
    let novo = v.novo_pridane_z_kniznice(None, 10).unwrap();
    assert_eq!(novo.first().map(|p| p.id.as_str()), Some("t999"));
    v.verejne_dnes = || Some(orchidea_lokalizacia::kalendar::Den::novy(2026, 12, 23));
    v.parovanie_ciele = ciele_h214;
    v.parovanie_zapnute = true;
    v.parovanie.limit_detailov = crate::s3_parovanie::AUTOMATICKYCH_DETAILOV_ZA_DEN;
    v.posledny_prikaz = Some(Instant::now());
    let mut vysledok = None;
    for _ in 0..40 {
        v.parovanie_dalsi = None;
        v.parovanie_na_pozadi();
        if let Some(x) = spravy.lock().unwrap().iter().rev().find_map(|s| match s {
            SpravaS3::VerejneSparovane(x) if x.hlada.is_empty() => Some(x.clone()),
            _ => None,
        }) {
            vysledok = Some(x);
            break;
        }
    }
    assert_eq!(vysledok.unwrap().polozky("ZIMA").unwrap(), ["t0"], "podľa názvu a roku z pamäte");
    let cesty: Vec<String> = log.lock().unwrap().iter().map(|x| x.1.clone()).collect();
    assert_eq!(strany_zoznamu(&log), 6, "párovanie bez strán zo servera: {cesty:?}");
    assert!(!cesty.iter().any(|c| c.starts_with("/api/v1/items/")), "ani automatický detail: {cesty:?}");
    // ďalšie kroky v ten istý deň – nič; hľadanie z pamäte bez servera
    for _ in 0..50 {
        v.kniznica_na_pozadi();
    }
    let f =
        lyra_s3::FilterPoloziek { hladaj: Some("titul 99".into()), limit: Some(60), ..Default::default() };
    assert!(v.hladanie_z_kniznice(&f));
    let n = spravy.lock().unwrap().iter().rev().find_map(|s| match s {
        SpravaS3::Kniznica(orchidea_tv::s3::UdalostKniznice::Strana(_, st)) => Some(st.polozky.len()),
        _ => None,
    });
    assert_eq!(n, Some(11), "Titul 99, 990–999");
    assert_eq!(strany_zoznamu(&log), 6);
    // reštart procesu: nové vlákno – knižnica z karty, žiadna strana zoznamu
    let mut v2 = vlakno(&m, &log, &spravy);
    for _ in 0..200 {
        v2.kniznica.bez_odkladu();
        v2.kniznica_na_pozadi();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(v2.kniznica.pripravena());
    assert_eq!(v2.kniznica.polozky().len(), 1000);
    v2.obnov_index();
    assert_eq!(strany_zoznamu(&log), 6, "reštart nestiahol nič");
    let _ = std::fs::remove_dir_all(&d);
}

/// **H460 2. fáza:** dve krabičky toho istého účtu a simulovaný zberač (aj proces 1): prvá stiahne knižnicu zo
/// servera a nahrá ju zberaču, **druhá nepošle na server ani jednu stranu zoznamu**.
#[test]
fn h460_dve_krabicky_cez_zberac() {
    use crate::kniznica_zberaca as kz;
    let mut zb = kz::skusky::Zberac::default();
    let sol = Some([9u8; 32]);
    let krabicka = |meno: &str, zb: &mut kz::skusky::Zberac| {
        let d = docasny(meno);
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "http://10.0.0.5:8096").unwrap();
        let (log, spravy): (ZaznamH181, SpravyH181) = Default::default();
        let mut v = vlakno(&m, &log, &spravy);
        let run = d.join("run");
        v.kniznica.zberac_run = Some(run.clone());
        let (_tx, rx) = std::sync::mpsc::channel::<PrikazS3>();
        let mut odlozeny = None;
        v.parovanie(MENO_ZARIADENIA, &rx, &mut odlozeny);
        for _ in 0..600 {
            v.kniznica.bez_odkladu();
            v.kniznica_na_pozadi();
            // proces 1 (po odpovedi zberača)
            if kz::treba(&run) {
                kz::vybav(&mut |s| zb.poziadaj(s), sklenik_korene::zber::Sprava::nova(), sol, &run);
            }
            if v.kniznica.pripravena()
                && !kz::treba(&run)
                && v.kniznica.zapis.is_none()
                && !v.kniznica.poslat_zberacu
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let n = v.kniznica.polozky().len();
        let _ = std::fs::remove_dir_all(&d);
        (n, strany_zoznamu(&log), spravy)
    };
    let (n_a, strany_a, _) = krabicka("h460-zberac-a", &mut zb);
    assert_eq!((n_a, strany_a), (1000, 6), "prvá krabička zo servera (zberač nemal nič)");
    assert_eq!(zb.ulozene.len(), 1, "a nahrala ju zberaču");
    let (n_b, strany_b, spravy_b) = krabicka("h460-zberac-b", &mut zb);
    assert_eq!(n_b, 1000);
    assert_eq!(strany_b, 0, "druhá krabička nepošle na server ani jednu stranu zoznamu");
    assert!(zaznamy_h181(&spravy_b).iter().any(|z| z.contains("zo zberača")));
}
