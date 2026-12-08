//! H113/H115: [`KlientHttp`] pri presmerovaní na iný pôvod (schéma, hostiteľ, port) neposiela ďalej polia
//! s prihlasovacími údajmi z volieb prehrávača (`http-header-fields`: Authorization, Proxy-Authorization, Cookie)
//! – RFC 9110 15.4. Na ten istý pôvod áno. Len lokálny skúšobný server.
//!
//! WebAssembly (WASI) nemá sokety ani vlákna – skúšky len mimo neho.
#![cfg(not(target_family = "wasm"))]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;

use lyra_prud::Stahovac;
use lyra_prud::http::KlientHttp;

/// Prijme `n` spojení (jedna požiadavka na každom – odpoveď s `Connection: close`) a vráti hlavičky požiadaviek.
fn server(n: usize) -> (u16, std::thread::JoinHandle<Vec<String>>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let h = std::thread::spawn(move || {
        let mut ziadosti = Vec::new();
        for s in l.incoming().take(n) {
            let mut s = s.unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let (mut v, mut l) = (String::new(), String::new());
            while r.read_line(&mut l).unwrap() > 2 {
                v += &l;
                l.clear();
            }
            let o = if v.starts_with("GET /inam ") {
                format!(
                    "HTTP/1.1 302 Found\r\nLocation: http://iny-hostitel.test:{port}/x\r\nContent-Length: 0\r\n\
                     Connection: close\r\n\r\n"
                )
            } else if v.starts_with("GET /sem ") {
                "HTTP/1.1 302 Found\r\nLocation: /y\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    .to_string()
            } else {
                "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".to_string()
            };
            ziadosti.push(v);
            s.write_all(o.as_bytes()).unwrap();
        }
        ziadosti
    });
    (port, h)
}

#[test]
fn presmerovanie_inam_bez_prihlasenia() {
    for (cesta, iny) in [("/inam", true), ("/sem", false)] {
        let (port, h) = server(2);
        let k = KlientHttp::novy(None)
            .s_hlavickami(vec![
                ("Authorization".into(), "Bearer SKUSOBNY-TOKEN".into()),
                ("Cookie".into(), "relacia=SKUSOBNA".into()),
                ("User-Agent".into(), "ORCHIDEA-skuska".into()),
            ])
            .s_prekladom(Box::new(|_| Ok(vec!["127.0.0.1".parse().unwrap()])));
        let mut t = Vec::new();
        k.stiahni(&format!("http://povodny.test:{port}{cesta}"), None).unwrap().read_to_end(&mut t).unwrap();
        assert_eq!(t, b"ok");
        let z = h.join().unwrap();
        assert!(z[0].contains("SKUSOBNY-TOKEN") && z[0].contains("SKUSOBNA"), "{cesta}: prvá požiadavka");
        for tajne in ["SKUSOBNY-TOKEN", "SKUSOBNA"] {
            assert_eq!(z[1].contains(tajne), !iny, "{cesta}: {tajne} po presmerovaní\n{}", z[1]);
        }
        assert!(z[1].contains("ORCHIDEA-skuska"), "{cesta}: ostatné polia ostanú");
    }
}
