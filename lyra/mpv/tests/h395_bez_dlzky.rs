//! **H395 – súbor zo servera, ktorý na `bytes=0-` pošle 200 po kúskoch bez dĺžky** (filmy IPTV Xtream, [F] 23. 12.):
//! Matroska bez dĺžky predtým išla ako živý prúd („živý prúd vo formáte Matroska zatiaľ nie je podporovaný“). Teraz
//! súbor neznámej dĺžky postupným čítaním (`lyra_prud::ZdrojRozsahu` s `bez_dlzky`); MPEG-TS bez dĺžky ostáva živý prúd.
#![cfg(not(target_family = "wasm"))]

#[path = "../../../media/tests/spolocne/mod.rs"]
mod spolocne;

use std::io::{BufRead, BufReader, Write};
use std::sync::Arc;

use mpv::zdroj::{VolbySiete, otvor};

/// Server: každá požiadavka (aj s `Range`) dostane 200 po kúskoch bez dĺžky a bez `Accept-Ranges`.
fn server(data: Arc<Vec<u8>>) -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let d = data.clone();
            std::thread::spawn(move || {
                let mut r = BufReader::new(s.try_clone().unwrap());
                loop {
                    let mut riadok = String::new();
                    if r.read_line(&mut riadok).unwrap_or(0) == 0 || riadok.trim().is_empty() {
                        break;
                    }
                }
                let mut s = s;
                if s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n")
                    .is_err()
                {
                    return;
                }
                for kus in d.chunks(50_000) {
                    if write!(s, "{:x}\r\n", kus.len()).is_err() || s.write_all(kus).is_err() {
                        return;
                    }
                    if s.write_all(b"\r\n").is_err() {
                        return;
                    }
                }
                let _ = s.write_all(b"0\r\n\r\n");
            });
        }
    });
    port
}

/// Matroska H.264 25 snímok/s, `zhlukov` zhlukov po 1 s, snímky po `velkost` B, `Duration` v hlavičke.
fn mkv(zhlukov: u64, velkost: usize) -> Vec<u8> {
    use spolocne::{info, prvok, simple, spoj, stopa, stopy, uint, video, zhluk};
    let avcc = vec![1u8, 0x64, 0, 0x28, 0xFF, 0xE1, 0, 4, 0x67, 0x64, 0, 0x28, 1, 0, 3, 0x68, 0xEE, 0x3C];
    let hlavicka = spoj(&[
        info(1_000_000, zhlukov as f64 * 1000.0),
        stopy(&[stopa(
            1,
            1,
            "V_MPEG4/ISO/AVC",
            &[uint(0x23E383, 40_000_000), prvok(0x63A2, &avcc), video(320, 240)],
        )]),
    ]);
    let zhluky: Vec<Vec<u8>> = (0..zhlukov)
        .map(|z| {
            let bloky: Vec<Vec<u8>> = (0..25u64)
                .map(|k| simple(1, (k * 40) as i16, k == 0, &vec![(z * 25 + k) as u8; velkost]))
                .collect();
            zhluk(z * 1000, &bloky)
        })
        .collect();
    spoj(&[spolocne::ebml("matroska"), spolocne::segment(&spoj(&[hlavicka, spoj(&zhluky)]))])
}

#[test]
fn matroska_po_kuskoch_bez_dlzky_hra() {
    let data = Arc::new(mkv(60, 4000));
    assert!(data.len() > 4 << 20, "väčšie ako okno čítačky");
    let port = server(data.clone());
    let mut o = otvor(&format!("http://127.0.0.1:{port}/movie/m/h/1.mkv"), &VolbySiete::default()).unwrap();
    assert_eq!(o.velkost, None, "dĺžka neznáma");
    assert!(!o.ziva, "súbor, nie živý prúd");
    assert_eq!(o.kontajner.trvanie_ns(), Some(60_000_000_000), "trvanie z hlavičky Matroska");
    let mut n = 0;
    while let Some(p) = o.kontajner.dalsi_paket().unwrap() {
        assert_eq!(p.data.len(), 4000);
        n += 1;
    }
    assert_eq!(n, 60 * 25, "všetky snímky do konca");
}

#[test]
fn mpeg_ts_bez_dlzky_ostava_zivy_prud() {
    let (ts, _) = spolocne::ts::typicky(188, 20, 900_000);
    let port = server(Arc::new(ts));
    let o = otvor(&format!("http://127.0.0.1:{port}/live/m/h/1.ts"), &VolbySiete::default()).unwrap();
    assert!(o.ziva, "MPEG-TS bez dĺžky – živý prúd ako doteraz");
    assert_eq!(o.velkost, None);
}
