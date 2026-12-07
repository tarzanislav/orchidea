//! **H59 – trvalé spojenia** klienta doplnkov ([`PrenosSiete`] cez bazén `orchidea_siet::bazen`) proti malému
//! skúšobnému doplnku HTTP/1.1 na 127.0.0.1 (len `std::net`), ktorý na jednom spojení číta požiadavky za sebou
//! a počíta spojenia: manifest za presmerovaním, 20 strán katalógu, neznámy titul (404 s telom), podrobnosti
//! a prúdy na jednom spojení; server zavrie nečinné spojenie → strana znova a uspeje; veľká strana katalógu nad
//! strop spojenie nevráti. Skutočný doplnok sa nevolá. Vo WASI (bez soketov TCP a vlákien) sa skúšky nespúšťajú.

use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Instant;

use lyra_doplnky::{Chyba, Klient, PrenosSiete, Zbierka, ZiadostKatalogu};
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

fn odpoved(stav: &str, polia: &str, telo: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 {stav}\r\n{polia}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{telo}",
        telo.len()
    )
    .into_bytes()
}

const MANIFEST: &str = r#"{"id":"skuska.bazen","version":"1.0.0","name":"Bazén","description":"skúška H59",
  "resources":["catalog","meta","stream"],"types":["movie"],"idPrefixes":["dp:"],
  "catalogs":[{"type":"movie","id":"top","name":"Top","extra":[{"name":"skip"}]}]}"#;

/// Strana katalógu: 100 položiek od `od` (≈ 15 KiB ako skutočná strana s plagátmi).
fn strana(od: usize) -> String {
    strana_s(od, 100)
}

/// Strana `pocet` položiek od 0.
fn strany_spolu(pocet: usize) -> String {
    strana_s(0, pocet)
}

fn strana_s(od: usize, pocet: usize) -> String {
    let m: Vec<String> = (od..od + pocet)
        .map(|i| {
            format!(
                r#"{{"id":"dp:film{i}","type":"movie","name":"Film {i}","poster":"https://obrazky.doplnok.example/{i}.jpg","releaseInfo":"20{:02}"}}"#,
                i % 30
            )
        })
        .collect();
    format!(r#"{{"metas":[{}],"cacheMaxAge":600}}"#, m.join(","))
}

/// Odpoveď skúšobného doplnku `/d/…` podľa popisu protokolu.
fn doplnok(ciel: &str) -> Vec<u8> {
    let c = ciel.strip_prefix("/d").unwrap_or(ciel);
    match c {
        "/manifest.json" => odpoved("302 Found", "Location: /d/v1/manifest.json\r\n", "presunute"),
        "/v1/manifest.json" => odpoved("200 OK", "", MANIFEST),
        "/catalog/movie/top.json" => odpoved("200 OK", "", &strana(0)),
        "/meta/movie/dp:film1.json" => odpoved(
            "200 OK",
            "",
            r#"{"meta":{"id":"dp:film1","type":"movie","name":"Film 1","runtime":"95 min"}}"#,
        ),
        "/stream/movie/dp:film1.json" => odpoved(
            "200 OK",
            "",
            r#"{"streams":[{"name":"1080p","url":"https://cdn.doplnok.example/f/1.mkv"}]}"#,
        ),
        c => match c.strip_prefix("/catalog/movie/top/skip=").and_then(|x| x.strip_suffix(".json")) {
            Some(od) => odpoved("200 OK", "", &strana(od.parse().unwrap())),
            None => odpoved("404 Not Found", "", r#"{"err":"not found"}"#),
        },
    }
}

fn bazen() -> &'static Bazen {
    Box::leak(Box::new(Bazen::novy(NA_HOSTITELA, SPOLU, NECINNOST)))
}

fn klient(b: &'static Bazen) -> Klient {
    Klient::novy(Box::new(PrenosSiete::novy(None).s_bazenom(b)))
}

/// Strany katalógu `top` od prvej po `n`-tú (ďalšia strana podľa [`ZiadostKatalogu::dalsia`]).
fn strany(k: &mut Klient, z: &Zbierka, n: usize) {
    let d = &z.doplnky()[0];
    let kat = d.manifest.katalog("movie", "top").unwrap();
    let mut ziadost = ZiadostKatalogu::prehlad(kat);
    for i in 0..n {
        let s = k.katalog(d, &ziadost).unwrap();
        assert_eq!(s.polozky[0].id, format!("dp:film{}", i * 100));
        ziadost = ziadost.dalsia(kat, &s).unwrap();
    }
}

#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
fn doplnok_na_jednom_spojeni() {
    let s = server(Arc::new(|_, c: &str| Some((doplnok(c), false))));
    let b = bazen();
    let mut k = klient(b);
    let mut z = Zbierka::nova();
    // manifest za presmerovaním s telom – presmerovanie spojenie nezavrie
    k.pridaj(&mut z, &format!("{}/d/manifest.json", s.adresa)).unwrap();
    assert_eq!(k.spojenia(), (1, 1));
    strany(&mut k, &z, 20);
    assert_eq!(k.spojenia(), (0, 20), "20 strán katalógu na tom istom spojení");
    // neznámy titul (404 s telom) a potom podrobnosti a prúdy
    for _ in 0..2 {
        assert!(k.meta_zo_zbierky(&z, "movie", "dp:nic").polozky.is_empty());
    }
    assert_eq!(k.meta_zo_zbierky(&z, "movie", "dp:film1").polozky.len(), 1);
    assert_eq!(k.prudy_zo_zbierky(&z, "movie", "dp:film1").polozky.len(), 1);
    assert_eq!(k.spojenia(), (0, 4));
    assert_eq!((s.spojeni(), s.poziadaviek()), (1, 26), "26 požiadaviek = 1 spojenie");
    assert_eq!(b.necinnych(), 1);
}

#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
fn server_zavrel_necinne_strana_znova_uspeje() {
    // server po 3 odpovediach na spojení ďalšiu požiadavku prečíta a spojenie zavrie bez odpovede
    let s = server(Arc::new(|i, c: &str| (i < 3).then(|| (doplnok(c), false))));
    let b = bazen();
    let mut k = klient(b);
    let mut z = Zbierka::nova();
    k.pridaj(&mut z, &format!("{}/d/manifest.json", s.adresa)).unwrap();
    strany(&mut k, &z, 10);
    // 12 odpovedí po 3 na spojenie = 4 spojenia; 3 zavreté požiadavky sa raz zopakovali
    assert_eq!((s.spojeni(), s.poziadaviek()), (4, 15));
    assert_eq!(k.spojenia(), (4, 8));
}

#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
fn strana_nad_strop_spojenie_nevrati() {
    // prvá strana ≈ 100 KiB (nad 64 KiB – ide prúdom, nie celá do pamäte)
    let velka = strany_spolu(1000);
    let s = server(Arc::new(move |_, c: &str| {
        Some(match c {
            "/d/catalog/movie/top.json" => (odpoved("200 OK", "", &velka), false),
            c => (doplnok(c), false),
        })
    }));
    let b = bazen();
    let mut k = klient(b);
    let mut z = Zbierka::nova();
    k.pridaj(&mut z, &format!("{}/d/manifest.json", s.adresa)).unwrap();
    k.limity.katalog = 4096;
    let d = &z.doplnky()[0];
    let kat = d.manifest.katalog("movie", "top").unwrap();
    let e = k.katalog(d, &ZiadostKatalogu::prehlad(kat)).unwrap_err();
    assert!(matches!(e, Chyba::Odpoved(_)), "{e}");
    assert_eq!(b.necinnych(), 0, "neprečítaný zvyšok strany by sa čítal ako ďalšia odpoveď");
    k.limity.katalog = 8 << 20;
    assert_eq!(k.katalog(d, &ZiadostKatalogu::prehlad(kat)).unwrap().polozky.len(), 1000);
    assert_eq!((s.spojeni(), b.necinnych()), (2, 1), "celá prečítaná strana spojenie vráti");
}

/// Meranie (len informatívne, x86): 20 strán katalógu (≈ 15 KiB) na miestny doplnok – nové spojenie pre každú
/// (bazén s limitom 0, ako pred H59) a cez bazén.
/// `cargo test -p lyra-doplnky --release --test bazen -- --ignored --nocapture meranie`
#[test]
#[ignore = "meranie – spúšťa sa ručne"]
fn meranie_20_stran_katalogu_http() {
    let s = server(Arc::new(|_, c: &str| Some((doplnok(c), false))));
    let mut z = Zbierka::nova();
    klient(bazen()).pridaj(&mut z, &format!("{}/d/manifest.json", s.adresa)).unwrap();
    let cas = |b: &'static Bazen| {
        let mut k = klient(b);
        let t = Instant::now();
        strany(&mut k, &z, 20);
        (t.elapsed(), k.spojenia())
    };
    let (pred, sp_pred) = cas(Box::leak(Box::new(Bazen::novy(0, 0, NECINNOST))));
    let (po, sp_po) = cas(bazen());
    println!(
        "H59 meranie Doplnky HTTP 20 strán katalógu (≈ 15 KiB): pred {:.2} ms {sp_pred:?}, bazén {:.2} ms {sp_po:?}",
        pred.as_secs_f64() * 1e3,
        po.as_secs_f64() * 1e3
    );
}
