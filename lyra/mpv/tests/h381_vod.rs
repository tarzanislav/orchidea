//! **H381 – veľký súbor zo servera, ktorý na `bytes=0-` pošle celý súbor (200)** (filmy IPTV Xtream, [F] 23. 12.):
//! predtým `server nepodporuje čítanie od pozície (Range) a súbor je veľký` (nad 64 MiB). Teraz telo prvej odpovede
//! je prúd od 0 a index MP4 na konci súboru sa prečíta rozsahom od nenulovej pozície (206).
#![cfg(not(target_family = "wasm"))]

#[path = "../../../media/tests/spolocne/mp4.rs"]
mod mp4;

use std::io::{BufRead, BufReader, Write};
use std::sync::{Arc, Mutex};

use mpv::zdroj::{VolbySiete, otvor};

#[test]
fn velky_subor_200_od_nuly_206_inak() {
    // MP4 s `moov` na konci, 66 MiB (nad hranicou 64 MiB „do pamäte“)
    let v = (0..66u32).map(|k| (vec![(k % 251) as u8; 1 << 20], 512, 0, k % 10 == 0)).collect();
    let data = Arc::new(mp4::subor(
        &[mp4::StopaMp4 {
            id: 1,
            video: true,
            mierka: 12800,
            vzorky: v,
            vzoriek_v_kusku: 1,
            uprava: None,
            zaznam: mp4::avc1(),
        }],
        true,
        false,
        false,
    ));
    assert!(data.len() > 64 << 20);
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let rozsahy = Arc::new(Mutex::new(Vec::<String>::new()));
    let (d, rz) = (data.clone(), rozsahy.clone());
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let (d, rz) = (d.clone(), rz.clone());
            std::thread::spawn(move || {
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut rozsah = String::new();
                loop {
                    let mut riadok = String::new();
                    if r.read_line(&mut riadok).unwrap_or(0) == 0 || riadok.trim().is_empty() {
                        break;
                    }
                    if let Some(v) = riadok.to_ascii_lowercase().strip_prefix("range: bytes=") {
                        rozsah = v.trim().to_string();
                    }
                }
                rz.lock().unwrap().push(rozsah.clone());
                let (a, b) = rozsah.split_once('-').unwrap_or(("0", ""));
                let od: usize = a.parse().unwrap_or(0);
                let po: usize = b.parse().map_or(d.len() - 1, |p: usize| p.min(d.len() - 1));
                let mut s = s;
                let h = if od == 0 {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        d.len()
                    )
                } else {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {od}-{po}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        d.len(),
                        po + 1 - od
                    )
                };
                let telo = if od == 0 { &d[..] } else { &d[od..=po] };
                if s.write_all(h.as_bytes()).is_ok() {
                    for kus in telo.chunks(64 << 10) {
                        if s.write_all(kus).is_err() {
                            return;
                        }
                    }
                }
            });
        }
    });
    let mut o = otvor(&format!("http://127.0.0.1:{port}/movie/m/h/1.mp4"), &VolbySiete::default()).unwrap();
    assert_eq!(o.velkost, Some(data.len() as u64));
    assert!(!o.ziva);
    let p = loop {
        if let Some(p) = o.kontajner.dalsi_paket().unwrap() {
            break p;
        }
    };
    assert_eq!(p.data.len(), 1 << 20);
    assert!(p.data.iter().all(|&b| b == 0), "prvá vzorka");
    let r = rozsahy.lock().unwrap().clone();
    assert_eq!(r[0], "0-", "prvá požiadavka celý súbor");
    assert!(r.len() <= 6 && r[1..].iter().any(|x| !x.starts_with("0-")), "index z konca rozsahom: {r:?}");
}
