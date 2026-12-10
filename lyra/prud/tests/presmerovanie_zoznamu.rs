//! **H171 (skúška 9. 12., IPTV stanica 23 [F denník]):** `FILM_CHYBA prúd: … sieť: server odpovedal 400` 4× za
//! sebou, vždy do 1 s. Server IPTV (Xtream) presmeruje živý zoznam `…/live/<meno>/<heslo>/<n>.m3u8` (302) na inú
//! cestu – často iný server s dočasným tokenom v ceste – a zoznam má segmenty **relatívne**. Základ relatívnych
//! adries je adresa, z ktorej zoznam naozaj prišiel (RFC 8216 §4.1 → RFC 3986 §5.1.3); predtým sa skladali
//! k pôvodnej adrese → segment na zlej ceste a server odpovedal 400. Len lokálny skúšobný server (bez skutočného
//! IPTV, adresy ani tokeny nikam nejdú).
//!
//! WebAssembly (WASI) nemá sokety ani vlákna – skúšky len mimo neho.
#![cfg(not(target_family = "wasm"))]

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use lyra_prud::http::KlientHttp;
use lyra_prud::{Stahovac, VolbyHls, hls};
use orchidea_media::kontajner::Kontajner;
use orchidea_media::stopa::DruhStopy;

#[allow(dead_code, clippy::too_many_arguments)]
#[path = "../../../media/tests/spolocne/ts.rs"]
mod ts;

/// Segment obrazu: 5 snímok H.264 (prvá IDR) v MPEG-TS.
fn segment(k: u64) -> Vec<u8> {
    let mut z = ts::Zapisovac::novy(188);
    z.pat(&[(1, 0x1000)]);
    z.pmt(0x1000, 1, &[], &[(0x1B, 0x100, vec![])]);
    for s in 0..5u64 {
        let t = 900_000 + (k * 5 + s) * 3600;
        z.pes(0x100, 0xE0, Some(t), Some(t), s == 0, &ts::h264(s == 0, 2000, s as u8), false);
    }
    z.data
}

/// Server ako Xtream s presmerovaním: pôvodná adresa zoznamu → 302 na `/hls/TOKEN/23.m3u8` iného „servera“
/// (`iny.test` – ten istý lokálny port); zoznam so segmentmi relatívne. Segment na pôvodnej ceste → 400 (ako server
/// stanice 23). Vráti port a cesty všetkých požiadaviek (s hostiteľom z poľa `Host`).
fn server() -> (u16, Arc<Mutex<Vec<String>>>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let ziadosti = Arc::new(Mutex::new(Vec::new()));
    let z2 = ziadosti.clone();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let Ok(mut s) = s else { return };
            let mut r = BufReader::new(s.try_clone().unwrap());
            let (mut v, mut riadok) = (String::new(), String::new());
            while r.read_line(&mut riadok).unwrap_or(0) > 2 {
                v += &riadok;
                riadok.clear();
            }
            let cesta = v.split(' ').nth(1).unwrap_or("").to_string();
            let host = v
                .lines()
                .find_map(|x| x.strip_prefix("Host: "))
                .and_then(|h| h.split(':').next())
                .unwrap_or("")
                .to_string();
            z2.lock().unwrap().push(format!("{host}{cesta}"));
            let (stav, typ, telo, navyse): (&str, &str, Vec<u8>, String) =
                match (host.as_str(), cesta.as_str()) {
                    ("povodny.test", "/live/meno/heslo/23.m3u8") => (
                        "302 Found",
                        "text/plain",
                        Vec::new(),
                        format!("Location: http://iny.test:{port}/hls/TOKEN123/23.m3u8\r\n"),
                    ),
                    ("iny.test", "/hls/TOKEN123/23.m3u8") => (
                        "200 OK",
                        "application/vnd.apple.mpegurl",
                        "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:7\n\
                     #EXTINF:0.200,\n23_7.ts\n#EXTINF:0.200,\n23_8.ts\n#EXT-X-ENDLIST\n"
                            .as_bytes()
                            .to_vec(),
                        String::new(),
                    ),
                    ("iny.test", c) if c.starts_with("/hls/TOKEN123/23_") => {
                        let k: u64 = c
                            .trim_start_matches("/hls/TOKEN123/23_")
                            .trim_end_matches(".ts")
                            .parse()
                            .unwrap();
                        ("200 OK", "video/mp2t", segment(k), String::new())
                    }
                    _ => ("400 Bad Request", "text/plain", b"bad request".to_vec(), String::new()),
                };
            let h = format!(
                "HTTP/1.1 {stav}\r\nContent-Type: {typ}\r\nContent-Length: {}\r\n{navyse}Connection: close\r\n\r\n",
                telo.len()
            );
            let _ = s.write_all(h.as_bytes());
            let _ = s.write_all(&telo);
        }
    });
    (port, ziadosti)
}

fn klient() -> Arc<dyn Stahovac> {
    Arc::new(KlientHttp::novy(None).s_prekladom(Box::new(|_| Ok(vec!["127.0.0.1".parse().unwrap()]))))
}

/// Sťahovač povie adresu po presmerovaní (základ relatívnych adries); bez presmerovania `None`.
#[test]
fn h171_adresa_po_presmerovani() {
    let (port, _) = server();
    let k = klient();
    let (_, kde) = k
        .stiahni_s_adresou(&format!("http://povodny.test:{port}/live/meno/heslo/23.m3u8"), None, false)
        .unwrap();
    assert_eq!(kde.as_deref(), Some(format!("http://iny.test:{port}/hls/TOKEN123/23.m3u8").as_str()));
    let (_, kde) =
        k.stiahni_s_adresou(&format!("http://iny.test:{port}/hls/TOKEN123/23.m3u8"), None, true).unwrap();
    assert_eq!(kde, None, "bez presmerovania");
}

/// Stanica s presmerovaným zoznamom a relatívnymi segmentmi sa otvorí a číta – segmenty z cesty presmerovania.
#[test]
fn h171_relativne_segmenty_po_presmerovani() {
    let (port, ziadosti) = server();
    let mut k = hls::otvor(
        klient(),
        &format!("http://povodny.test:{port}/live/meno/heslo/23.m3u8"),
        VolbyHls::default(),
    )
    .unwrap_or_else(|e| panic!("stanica sa neotvorila: {e}; požiadavky {:?}", ziadosti.lock().unwrap()));
    let obraz = k.stopy().iter().position(|t| t.druh == DruhStopy::Video).expect("stopa obrazu");
    let mut snimok = 0;
    while let Some(p) = k.dalsi_paket().unwrap() {
        if p.stopa == obraz {
            snimok += 1;
        }
    }
    assert!(snimok >= 9, "snímok {snimok}");
    let z = ziadosti.lock().unwrap().clone();
    assert!(z.contains(&"iny.test/hls/TOKEN123/23_7.ts".to_string()), "{z:?}");
    assert!(
        !z.iter().any(|x| x.starts_with("povodny.test/live/meno/heslo/23_")),
        "segment na pôvodnej ceste: {z:?}"
    );
}
