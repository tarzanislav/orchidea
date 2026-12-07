//! **H59 – trvalé spojenia** klienta IPTV ([`PrenosSiete`] cez bazén `orchidea_siet::bazen`) proti malému
//! skúšobnému serveru HTTP/1.1 na 127.0.0.1 (len `std::net`), ktorý na jednom spojení číta požiadavky za sebou
//! a počíta spojenia: požiadavky Xtream (účet, kategórie, stanice, krátky program) na jednom spojení – aj cez
//! viac klientov (vlákno IPTV vytvára klienta pre každú prácu); server zavrie nečinné spojenie → GET znova
//! a uspeje; veľký zoznam ide prúdom a spojenie sa vráti až po dočítaní; presmerovanie a 404 spojenie nezavrú.
//! Skutočná sieť ani služba sa nevolá. Vo WASI (bez soketov TCP a vlákien) sa skúšky nespúšťajú.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use lyra_iptv::{Chyba, DruhObsahu, Klient, PrenosSiete, PrihlasenieXtream};
use orchidea_siet::bazen::{Bazen, NA_HOSTITELA, NECINNOST, SPOLU};

/// Odpoveď servera na požiadavku (poradie na spojení, cieľ): bajty a či potom spojenie zavrieť; `None` = spojenie
/// zavrie bez odpovede (server ho „medzitým“ zavrel).
type Obsluha = dyn Fn(usize, &str) -> Option<(Vec<u8>, bool)> + Send + Sync;

struct Server {
    adresa: String,
    spojeni: Arc<AtomicUsize>,
    poziadaviek: Arc<AtomicUsize>,
}

impl Server {
    fn spojeni(&self) -> usize {
        self.spojeni.load(Ordering::SeqCst)
    }
    fn poziadaviek(&self) -> usize {
        self.poziadaviek.load(Ordering::SeqCst)
    }
}

/// Server HTTP/1.1 s trvalými spojeniami (každé spojenie vo vlastnom vlákne).
fn server(obsluha: Arc<Obsluha>) -> Server {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let (spojeni, poziadaviek) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (sp, po) = (spojeni.clone(), poziadaviek.clone());
    thread::spawn(move || {
        for s in l.incoming().flatten() {
            sp.fetch_add(1, Ordering::SeqCst);
            let (o, po) = (obsluha.clone(), po.clone());
            thread::spawn(move || obsluz(s, &*o, &po));
        }
    });
    Server { adresa: format!("http://127.0.0.1:{port}"), spojeni, poziadaviek }
}

fn obsluz(s: TcpStream, obsluha: &Obsluha, poziadaviek: &AtomicUsize) {
    let mut r = BufReader::new(s.try_clone().unwrap());
    let mut s = s;
    for i in 0.. {
        let mut prvy = String::new();
        if r.read_line(&mut prvy).unwrap_or(0) == 0 {
            return;
        }
        loop {
            let mut h = String::new();
            if r.read_line(&mut h).unwrap_or(0) == 0 {
                return;
            }
            if h.trim_end().is_empty() {
                break;
            }
        }
        poziadaviek.fetch_add(1, Ordering::SeqCst);
        let ciel = prvy.split_whitespace().nth(1).unwrap_or("/").to_string();
        match obsluha(i, &ciel) {
            Some((o, zavri)) => {
                if s.write_all(&o).is_err() {
                    return;
                }
                if zavri {
                    let _ = s.shutdown(Shutdown::Both);
                    return;
                }
            }
            None => {
                let _ = s.shutdown(Shutdown::Both);
                return;
            }
        }
    }
}

fn ok(telo: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{telo}",
        telo.len()
    )
    .into_bytes()
}

/// Odpoveď `player_api.php` podľa akcie (malé telá ako skutočné kategórie a krátky program).
fn xtream(ciel: &str) -> Vec<u8> {
    let akcia = ciel.split('&').find_map(|c| c.strip_prefix("action=")).unwrap_or("");
    ok(match akcia {
        "" => {
            r#"{"user_info":{"auth":1,"status":"Active","allowed_output_formats":["m3u8"]},"server_info":{}}"#
        }
        "get_live_categories" | "get_vod_categories" | "get_series_categories" => {
            r#"[{"category_id":"1","category_name":"Správy","parent_id":0}]"#
        }
        "get_live_streams" => {
            r#"[{"num":1,"name":"Jednotka","stream_type":"live","stream_id":101,"category_id":"1"},
               {"num":2,"name":"Dvojka","stream_type":"live","stream_id":102,"category_id":"1"}]"#
        }
        "get_short_epg" => r#"{"epg_listings":[]}"#,
        _ => "[]",
    })
}

/// Vlastný bazén skúšky (počty nezávislé od iných skúšok v tom istom procese).
fn bazen() -> &'static Bazen {
    Box::leak(Box::new(Bazen::novy(NA_HOSTITELA, SPOLU, NECINNOST)))
}

fn klient(b: &'static Bazen) -> Klient {
    Klient::novy(Box::new(PrenosSiete::novy(None).s_bazenom(b)))
}

fn prihlasenie(s: &Server) -> PrihlasenieXtream {
    PrihlasenieXtream { server: s.adresa.clone(), meno: "m".into(), heslo: "Tajne7".into() }
}

#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
fn xtream_poziadavky_na_jednom_spojeni() {
    let s = server(Arc::new(|_, c: &str| Some((xtream(c), false))));
    let b = bazen();
    let p = prihlasenie(&s);
    // načítanie staníc: účet, kategórie, stanice
    let mut k = klient(b);
    assert_eq!(k.xtream_ucet(&p).unwrap().pripona(), "m3u8");
    assert_eq!(k.xtream_kategorie(&p, DruhObsahu::Zive).unwrap().len(), 1);
    assert_eq!(k.xtream_zive(&p, None).unwrap().len(), 2);
    assert_eq!(k.spojenia(), (1, 2), "3 požiadavky = 1 spojenie");
    assert_eq!(k.spojenia(), (0, 0), "počty od posledného volania");
    // ďalšia práca vlákna IPTV – nový klient, ten istý bazén procesu: VOD kategórie a krátky program 10 staníc
    let mut k = klient(b);
    k.xtream_kategorie(&p, DruhObsahu::Filmy).unwrap();
    k.xtream_kategorie(&p, DruhObsahu::Serialy).unwrap();
    for id in 0..10 {
        assert!(k.xtream_kratke_epg(&p, 100 + id, Some(4)).unwrap().is_empty());
    }
    assert_eq!(k.spojenia(), (0, 12));
    assert_eq!((s.spojeni(), s.poziadaviek()), (1, 15), "15 požiadaviek = 1 spojenie");
    assert_eq!(b.necinnych(), 1);
    // bez bazéna (limit 0 – ako pred H59): každá požiadavka nové spojenie
    let nic: &'static Bazen = Box::leak(Box::new(Bazen::novy(0, 0, NECINNOST)));
    let mut k = klient(nic);
    for _ in 0..3 {
        k.xtream_ucet(&p).unwrap();
    }
    assert_eq!((k.spojenia(), s.spojeni()), ((3, 0), 4));
}

#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
fn server_zavrel_necinne_get_znova_uspeje() {
    // tretia požiadavka na spojení: server ju prečíta a spojenie zavrie bez odpovede (vypršal mu čas nečinnosti)
    let s = server(Arc::new(|i, c: &str| (i < 2).then(|| (xtream(c), false))));
    let b = bazen();
    let p = prihlasenie(&s);
    let mut k = klient(b);
    for _ in 0..6 {
        assert_eq!(k.xtream_kategorie(&p, DruhObsahu::Zive).unwrap()[0].meno, "Správy");
    }
    // spojenie 1: 2 odpovede + zavreté; spojenie 2 (opakovanie): 2 + zavreté; spojenie 3: 2 odpovede
    assert_eq!((s.spojeni(), s.poziadaviek()), (3, 8), "každé zavreté GET raz znova na novom spojení");
    assert_eq!(k.spojenia(), (3, 3));
    // server zavrie spojenie hneď po odpovedi (bez „Connection: close“) – skúška živosti ho pozná, nič sa nestratí
    let z = server(Arc::new(|_, c: &str| Some((xtream(c), true))));
    let p = prihlasenie(&z);
    for _ in 0..3 {
        k.xtream_ucet(&p).unwrap();
        thread::sleep(Duration::from_millis(30));
    }
    assert_eq!((z.spojeni(), z.poziadaviek()), (3, 3));
}

#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
fn velky_zoznam_prudom_spojenie_az_po_docitani() {
    // zoznam M3U ≈ 1,9 MB (20 000 staníc) – ide prúdom; kým sa číta, spojenie v bazéne nie je
    let mut m3u = String::from("#EXTM3U\n");
    for i in 0..20_000 {
        m3u += &format!(
            "#EXTINF:-1 group-title=\"Skupina {}\",Stanica {i}\nhttp://iptv.test/live/{i}.ts\n",
            i % 40
        );
    }
    let dlzka = m3u.len();
    let telo = Arc::new(m3u);
    let t = telo.clone();
    let s = server(Arc::new(move |_, c: &str| {
        Some(if c == "/zoznam.m3u" {
            (format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{t}", t.len()).into_bytes(), false)
        } else {
            (ok("{}"), false)
        })
    }));
    let b = bazen();
    let mut k = klient(b);
    let mut o = k.otvor(&format!("{}/zoznam.m3u", s.adresa)).unwrap();
    let mut zaciatok = vec![0u8; 1000];
    o.telo.read_exact(&mut zaciatok).unwrap();
    assert_eq!(b.necinnych(), 0, "neprečítané telo – spojenie nie je v bazéne");
    // iná požiadavka počas čítania dostane nové spojenie (nie to, z ktorého sa ešte číta)
    let mut k2 = klient(b);
    assert_eq!(k2.otvor(&format!("{}/x", s.adresa)).unwrap().cele(100).unwrap(), b"{}");
    assert_eq!((s.spojeni(), b.necinnych()), (2, 1));
    let mut zvysok = Vec::new();
    o.telo.read_to_end(&mut zvysok).unwrap();
    assert_eq!(zaciatok.len() + zvysok.len(), dlzka);
    zaciatok.extend(zvysok);
    assert!(zaciatok == telo.as_bytes(), "obsah celý a v poradí");
    drop(o);
    assert_eq!(b.necinnych(), 2, "po dočítaní sa spojenie vráti");
    // rozbor zoznamu (prúdom do limitu) – spojenie sa znova použije a po ňom vráti
    let z = k.nacitaj_m3u(&format!("{}/zoznam.m3u", s.adresa)).unwrap();
    assert_eq!(z.stanice.len(), 20_000);
    assert_eq!((s.spojeni(), b.necinnych()), (2, 2));
    // neúplne prečítaný zoznam (zahodený) sa nevráti – zvyšok tela by sa čítal ako ďalšia odpoveď
    let mut o = k.otvor(&format!("{}/zoznam.m3u", s.adresa)).unwrap();
    o.telo.read_exact(&mut [0u8; 10]).unwrap();
    drop(o);
    assert_eq!(b.necinnych(), 1);
    assert_eq!(k.otvor(&format!("{}/x", s.adresa)).unwrap().cele(100).unwrap(), b"{}");
    assert_eq!(s.spojeni(), 2, "ďalšia požiadavka na zvyšnom nečinnom spojení");
}

#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
fn presmerovanie_a_chyba_spojenie_nezavru() {
    let s = server(Arc::new(|_, c: &str| {
        Some((
            match c {
                "/stary.m3u" => {
                    b"HTTP/1.1 302 Found\r\nLocation: /novy.m3u\r\nContent-Length: 13\r\n\r\npresunute sem"
                        .to_vec()
                }
                "/novy.m3u" => {
                    let t = "#EXTM3U\n#EXTINF:-1,J\nhttp://iptv.test/j.ts\n";
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{t}", t.len()).into_bytes()
                }
                _ => {
                    b"HTTP/1.1 404 Not Found\r\nContent-Type: text/html\r\nContent-Length: 9\r\n\r\nnenajdene"
                        .to_vec()
                }
            },
            false,
        ))
    }));
    let b = bazen();
    let mut k = klient(b);
    for _ in 0..3 {
        assert_eq!(k.nacitaj_m3u(&format!("{}/stary.m3u", s.adresa)).unwrap().stanice.len(), 1);
        assert!(matches!(k.otvor(&format!("{}/nic", s.adresa)), Err(Chyba::Stav(404))));
    }
    assert_eq!((s.spojeni(), s.poziadaviek()), (1, 9), "presmerovanie a 404 s telom na tom istom spojení");
    assert_eq!(k.spojenia(), (1, 8));
}

/// Meranie (len informatívne, x86): 20 požiadaviek kategórií a krátkeho programu Xtream (≈ 2 KiB JSON) na miestny
/// server – nové spojenie pre každú (bazén s limitom 0, ako pred H59) a cez bazén.
/// `cargo test -p lyra-iptv --release --test bazen -- --ignored --nocapture meranie`
#[test]
#[ignore = "meranie – spúšťa sa ručne"]
fn meranie_20_poziadaviek_xtream_http() {
    let telo =
        format!("[{}]", vec![r#"{"category_id":"1","category_name":"Správy","parent_id":0}"#; 36].join(","));
    let s = server(Arc::new(move |_, _: &str| Some((ok(&telo), false))));
    let p = prihlasenie(&s);
    let cas = |b: &'static Bazen| {
        let mut k = klient(b);
        let t = Instant::now();
        for _ in 0..20 {
            assert_eq!(k.xtream_kategorie(&p, DruhObsahu::Filmy).unwrap().len(), 36);
        }
        (t.elapsed(), k.spojenia())
    };
    let (pred, sp_pred) = cas(Box::leak(Box::new(Bazen::novy(0, 0, NECINNOST))));
    let (po, sp_po) = cas(bazen());
    println!(
        "H59 meranie IPTV HTTP 20× kategórie (2 KiB): pred {:.2} ms {sp_pred:?}, bazén {:.2} ms {sp_po:?}",
        pred.as_secs_f64() * 1e3,
        po.as_secs_f64() * 1e3
    );
}
