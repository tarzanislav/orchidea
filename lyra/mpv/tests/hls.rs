//! HLS v knižnici LÝRA (F8): `zdroj::otvor` s adresou `.m3u8` → `lyra_prud::hls` vo vlákne – proti malému serveru.
#![cfg(not(target_family = "wasm"))]

#[path = "../../../media/tests/spolocne/mp4.rs"]
mod mp4;

use std::io::BufReader;
use std::time::Duration;

use mpv::zdroj::{VolbySiete, otvor};

/// Malý server HTTP/1.1: súbory podľa cesty (bez otázky), každé spojenie jedna odpoveď.
fn server(subory: std::collections::HashMap<String, Vec<u8>>) -> u16 {
    use std::io::{BufRead, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for spojenie in l.incoming() {
            let Ok(mut s) = spojenie else { continue };
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut prvy = String::new();
            if r.read_line(&mut prvy).is_err() {
                continue;
            }
            let mut riadok = String::new();
            while r.read_line(&mut riadok).is_ok_and(|n| n > 2) {
                riadok.clear();
            }
            let cesta = prvy.split_whitespace().nth(1).unwrap_or("/").split('?').next().unwrap_or("/");
            let _ = match subory.get(cesta) {
                Some(d) => {
                    let h = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        d.len()
                    );
                    s.write_all(h.as_bytes()).and_then(|_| s.write_all(d))
                }
                None => {
                    s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                }
            };
        }
    });
    port
}

#[test]
fn hls_vod_cez_lyra_prud() {
    // fMP4: ftyp + moov = inicializácia, dvojice moof + mdat po 4 fragmenty = segment
    let d = mp4::fragmentovany_s(24, 200);
    let mut krabice = Vec::new();
    let mut i = 0;
    while i + 8 <= d.len() {
        let n = u32::from_be_bytes(d[i..i + 4].try_into().unwrap()) as usize;
        krabice.push(i..i + n);
        i += n;
    }
    let init = d[..krabice[1].end].to_vec();
    let fragmenty: Vec<&[u8]> = krabice[2..].chunks(2).map(|p| &d[p[0].start..p[1].end]).collect();
    let mut zoznam =
        String::from("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:1\n#EXT-X-PLAYLIST-TYPE:VOD\n");
    zoznam.push_str("#EXT-X-MAP:URI=\"init.mp4\"\n");
    let mut subory = std::collections::HashMap::new();
    for (k, seg) in fragmenty.chunks(4).enumerate() {
        zoznam.push_str(&format!("#EXTINF:1.000,\nseg{k}.m4s\n"));
        subory.insert(format!("/tv/seg{k}.m4s"), seg.concat());
    }
    zoznam.push_str("#EXT-X-ENDLIST\n");
    subory.insert("/tv/zoznam.m3u8".into(), zoznam.into_bytes());
    subory.insert("/tv/init.mp4".into(), init);
    let port = server(subory);
    let mut o =
        otvor(&format!("http://127.0.0.1:{port}/tv/zoznam.m3u8?t=1"), &VolbySiete::default()).unwrap();
    assert!(!o.ziva, "zoznam VOD má koniec");
    assert!(!o.kontajner.stopy().is_empty());
    let zaciatok = std::time::Instant::now();
    let mut z_hls = Vec::new();
    loop {
        match o.kontajner.dalsi_paket().unwrap() {
            Some(p) => z_hls.push((p.pts, p.data)),
            None if o.kontajner.caka_na_udaje() => std::thread::sleep(Duration::from_millis(5)),
            None => break,
        }
        assert!(zaciatok.elapsed() < Duration::from_secs(20), "HLS neskončil");
    }
    // rovnaké pakety ako z celého súboru naraz (24 fragmentov × 5 vzoriek)
    let mut priamo = orchidea_media::kontajner::otvor(
        orchidea_media::zdroj::PametovyZdroj::novy(d),
        orchidea_media::limity::Limity::default(),
    )
    .unwrap();
    let subor: Vec<_> =
        std::iter::from_fn(|| priamo.dalsi_paket().unwrap()).map(|p| (p.pts, p.data)).collect();
    assert_eq!(subor.len(), 120);
    assert!(z_hls == subor, "HLS {} paketov, súbor {}", z_hls.len(), subor.len());
}
