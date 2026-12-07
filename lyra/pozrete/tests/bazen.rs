//! **H59 – trvalé spojenia** klienta služby sledovania ([`PrenosSiete`] cez bazén `orchidea_siet::bazen`) proti
//! malému skúšobnému serveru HTTP/1.1 na 127.0.0.1 (len `std::net`), ktorý na jednom spojení číta požiadavky za
//! sebou a počíta spojenia: čítanie (zoznamy, stav služby, 404 s chybou v tele) na jednom spojení; POST ide vždy
//! na nové spojenie (údaj `odoslane` ostáva pravdivý), po úplnej odpovedi sa vráti; server zavrie nečinné
//! spojenie → GET znova a uspeje. Skutočná služba sa nevolá. Vo WASI (bez soketov TCP a vlákien) sa nespúšťa.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use lyra_pozrete::{Chyba, Ciel, Identifikatory, Klient, PrenosSiete};
use orchidea_siet::bazen::{Bazen, NA_HOSTITELA, NECINNOST, SPOLU};

/// Odpoveď servera na požiadavku (poradie na spojení, „METÓDA cieľ“): bajty; `None` = spojenie zavrie bez
/// odpovede (server ho „medzitým“ zavrel).
type Obsluha = dyn Fn(usize, &str) -> Option<Vec<u8>> + Send + Sync;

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

/// Server HTTP/1.1 s trvalými spojeniami (každé spojenie vo vlastnom vlákne; telo požiadavky podľa dĺžky).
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
        let mut dlzka = 0;
        loop {
            let mut h = String::new();
            if r.read_line(&mut h).unwrap_or(0) == 0 {
                return;
            }
            let h = h.trim_end().to_ascii_lowercase();
            if h.is_empty() {
                break;
            }
            if let Some(d) = h.strip_prefix("content-length:") {
                dlzka = d.trim().parse().unwrap();
            }
        }
        if r.read_exact(&mut vec![0u8; dlzka]).is_err() {
            return;
        }
        poziadaviek.fetch_add(1, Ordering::SeqCst);
        let mut c = prvy.split_whitespace();
        let ziadost = format!("{} {}", c.next().unwrap_or(""), c.next().unwrap_or(""));
        match obsluha(i, &ziadost) {
            Some(o) if s.write_all(&o).is_ok() => {}
            _ => {
                let _ = s.shutdown(Shutdown::Both);
                return;
            }
        }
    }
}

fn odpoved(stav: &str, telo: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 {stav}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{telo}",
        telo.len()
    )
    .into_bytes()
}

/// Odpoveď služby podľa „METÓDA cieľ“.
fn sluzba(z: &str) -> Vec<u8> {
    match z.split('?').next().unwrap_or("") {
        "GET /health" => odpoved("200 OK", r#"{"status":"ok"}"#),
        "GET /api/v1/lists" => odpoved(
            "200 OK",
            r#"[{"id":"a","name":"Na víkend","description":"","visibility":"private","item_count":3},
                {"id":"b","name":"Klasika","description":"","visibility":"public","item_count":12}]"#,
        ),
        "POST /api/v1/favorites" => odpoved("201 Created", r#"{"added":{"movies":1}}"#),
        _ => odpoved("404 Not Found", r#"{"error":{"code":"not_found","message":"Not Found"}}"#),
    }
}

fn bazen() -> &'static Bazen {
    Box::leak(Box::new(Bazen::novy(NA_HOSTITELA, SPOLU, NECINNOST)))
}

fn klient(s: &Server, b: &'static Bazen) -> Klient {
    let p = PrenosSiete::novy(None).s_bazenom(b);
    Klient::novy(&s.adresa, Some("TOKEN-SKUSKA-H59"), Box::new(p)).unwrap().s_cakanim(Box::new(|_| {}))
}

#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
fn citanie_na_jednom_spojeni_post_na_novom() {
    let s = server(Arc::new(|_, z: &str| Some(sluzba(z))));
    let b = bazen();
    let mut k = klient(&s, b);
    assert!(k.zdravie().unwrap());
    for _ in 0..5 {
        assert_eq!(k.zoznamy().unwrap().len(), 2);
    }
    // 404 s chybou v tele (klient ju prečíta) spojenie nezavrie
    let e = k.film("nic").unwrap_err();
    assert!(matches!(&e, Chyba::Server(p) if p.stav == 404), "{e}");
    assert_eq!(k.spojenia(), (1, 6));
    assert_eq!((s.spojeni(), b.necinnych()), (1, 1), "7 požiadaviek čítania = 1 spojenie");
    // POST nečinné spojenie neberie (nové spojenie), po úplnej odpovedi sa vráti – ďalšie čítanie ho použije
    k.oblubene_pridaj(&Ciel::Film(Identifikatory::tmdb(603))).unwrap();
    assert_eq!((k.spojenia(), s.spojeni(), b.necinnych()), ((1, 0), 2, 2));
    assert_eq!(k.zoznamy().unwrap().len(), 2);
    assert_eq!((k.spojenia(), s.spojeni(), s.poziadaviek()), ((0, 1), 2, 9));
}

#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
fn server_zavrel_necinne_get_znova_uspeje() {
    // druhá požiadavka na spojení: server ju prečíta a spojenie zavrie bez odpovede
    let s = server(Arc::new(|i, z: &str| (i == 0).then(|| sluzba(z))));
    let b = bazen();
    let mut k = klient(&s, b);
    for _ in 0..4 {
        assert_eq!(k.zoznamy().unwrap().len(), 2);
    }
    // každé znovu použité spojenie server zavrel – GET raz znova na novom; klient sám nič neopakoval (bez čakania)
    assert_eq!((s.spojeni(), s.poziadaviek()), (4, 7));
    assert_eq!(k.spojenia(), (4, 0));
}
