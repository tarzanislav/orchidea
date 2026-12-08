//! Živý prúd HTTP (I2): rádio s metaúdajmi ICY (`ICY 200 OK`), hlavičky stanice, výpadok spojenia a nové
//! pripojenie, koniec po vyčerpaní pokusov – proti malému serveru TCP (každé spojenie dostane pripravenú odpoveď).
#![cfg(not(target_family = "wasm"))]

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lyra_prud::{KlientHttp, VolbyZiveho, ZivyPrud};

/// Rámec ADTS (AAC LC, 48 kHz, stereo) dĺžky `n` s výplňou `v`.
fn adts(n: usize, v: u8) -> Vec<u8> {
    let mut r =
        vec![0xFF, 0xF1, 0x4C, 0x80 | (n >> 11) as u8, (n >> 3) as u8, ((n & 7) << 5) as u8 | 0x1F, 0xFC];
    r.resize(n, v);
    r
}

/// Zvuk s blokmi ICY po `interval` bajtoch: prvý blok s názvom skladby, ďalšie prázdne (L = 0).
fn s_icy(zvuk: &[u8], interval: usize, nazov: &str) -> Vec<u8> {
    let mut v = Vec::new();
    for (i, kus) in zvuk.chunks(interval).enumerate() {
        v.extend_from_slice(kus);
        if kus.len() == interval {
            if i == 0 {
                let t = format!("StreamTitle='{nazov}';");
                let l = t.len().div_ceil(16);
                v.push(l as u8);
                let mut b = t.into_bytes();
                b.resize(16 * l, 0);
                v.extend(b);
            } else {
                v.push(0);
            }
        }
    }
    v
}

/// Server: i-te spojenie dostane `odpovede[i]` a zatvorí sa; potom už nik nepočúva. Vráti port a hlavičky žiadostí.
fn server(odpovede: Vec<Vec<u8>>) -> (u16, Arc<Mutex<Vec<String>>>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let ziadosti = Arc::new(Mutex::new(Vec::new()));
    let z = ziadosti.clone();
    std::thread::spawn(move || {
        for odpoved in odpovede {
            let Ok((mut s, _)) = l.accept() else { return };
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut hlavicka = String::new();
            let mut riadok = String::new();
            while r.read_line(&mut riadok).is_ok_and(|n| n > 2) {
                hlavicka.push_str(&riadok);
                riadok.clear();
            }
            z.lock().unwrap().push(hlavicka);
            let _ = s.write_all(&odpoved);
        }
        // listener zanikne → ďalšie pripojenia zlyhajú
    });
    (port, ziadosti)
}

#[test]
fn radio_icy_vypadok_a_koniec() {
    let ramce: Vec<Vec<u8>> = (0..80u8).map(|k| adts(150 + k as usize, k)).collect();
    let (prva, druha) = (ramce[..40].concat(), ramce[40..].concat());
    let odpovede = vec![
        [
            b"ICY 200 OK\r\nicy-name: R\xE1dio\r\nicy-metaint: 1000\r\n\r\n".to_vec(),
            s_icy(&prva, 1000, "A - Prvá"),
        ]
        .concat(),
        [b"HTTP/1.1 200 OK\r\nicy-metaint: 1000\r\n\r\n".to_vec(), s_icy(&druha, 1000, "B - Druhá")].concat(),
    ];
    let (port, ziadosti) = server(odpovede);
    let klient = KlientHttp::novy(None).s_hlavickami(vec![
        ("User-Agent".into(), "Stanica/1.0".into()),
        ("Referer".into(), "http://zoznam/".into()),
    ]);
    let volby = VolbyZiveho {
        na_otvorenie: 1024,
        pokusov: 2,
        prestavka: Duration::from_millis(20),
        // H75: obmedzený počet pokusov aj po pripojení (predvolene živá stanica skúša donekonečna)
        bez_konca: false,
        ..VolbyZiveho::default()
    };
    let p = ZivyPrud::spusti(Arc::new(klient), &format!("http://127.0.0.1:{port}/radio?heslo=tajne"), &volby)
        .unwrap();
    let mut k = p.otvor_kontajner(&volby).unwrap();
    let zaciatok = Instant::now();
    let mut pakety = Vec::new();
    loop {
        match k.dalsi_paket().unwrap() {
            Some(paket) => pakety.push(paket),
            None if k.caka_na_udaje() => std::thread::sleep(Duration::from_millis(5)),
            None => break,
        }
        assert!(zaciatok.elapsed() < Duration::from_secs(20), "prúd neskončil");
    }
    // všetky rámce oboch spojení, metaúdaje ICY oddelené (čítačka ADTS hranicu nespojitosti nepotrebuje – čas je
    // z počtu vzoriek; MPEG-TS podľa nej nadviaže časovú os)
    assert_eq!(pakety.iter().map(|p| p.data.clone()).collect::<Vec<_>>(), ramce);
    assert_eq!(p.pripojeni(), 2);
    assert_eq!(p.nazov_skladby().as_deref(), Some("B - Druhá"));
    assert!(p.zmena_nazvu() && !p.zmena_nazvu());
    // koniec po vyčerpaní pokusov – dôvod bez adresy
    let chyba = p.chyba().unwrap();
    assert!(!chyba.contains("tajne") && !chyba.contains("127.0.0.1"), "{chyba}");
    // hlavičky stanice a ICY v oboch žiadostiach
    let z = ziadosti.lock().unwrap();
    assert_eq!(z.len(), 2);
    for h in z.iter() {
        assert!(
            h.contains("User-Agent: Stanica/1.0\r\n") && h.contains("Referer: http://zoznam/\r\n"),
            "{h}"
        );
        assert!(h.contains("Icy-MetaData: 1\r\n") && !h.contains("ORCHIDEA/"), "{h}");
    }
}

#[test]
fn nic_neprislo_je_chyba() {
    let (port, _) = server(vec![b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_vec()]);
    let volby =
        VolbyZiveho { pokusov: 0, cakanie_na_otvorenie: Duration::from_secs(5), ..VolbyZiveho::default() };
    let p = ZivyPrud::spusti(Arc::new(KlientHttp::novy(None)), &format!("http://127.0.0.1:{port}/x"), &volby)
        .unwrap();
    let e = p.otvor_kontajner(&volby).unwrap_err().to_string();
    assert!(e.contains("404") && !e.contains("127.0.0.1"), "{e}");
}

/// H75: server, ktorého i-te spojenie dostane `odpovede[i]` – `None` = zavrie bez odpovede (výpadok); potom už
/// nik nepočúva (spojenie odmietnuté).
fn server_s_vypadkom(odpovede: Vec<Option<Vec<u8>>>) -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for odpoved in odpovede {
            let Ok((mut s, _)) = l.accept() else { return };
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut riadok = String::new();
            while r.read_line(&mut riadok).is_ok_and(|n| n > 2) {
                riadok.clear();
            }
            if let Some(o) = odpoved {
                let _ = s.write_all(&o);
            }
        }
    });
    port
}

#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
fn h75_pripojena_stanica_neskonci_sama() {
    let ramce: Vec<Vec<u8>> = (0..60u8).map(|k| adts(150 + k as usize, k)).collect();
    let hlavicka = b"HTTP/1.1 200 OK\r\n\r\n".to_vec();
    // prvé spojenie, 6 spojení bez odpovede (výpadok), druhé spojenie; potom spojenia odmietnuté (trvalý výpadok)
    let mut odpovede = vec![Some([hlavicka.clone(), ramce[..30].concat()].concat())];
    odpovede.extend(std::iter::repeat_n(None, 6));
    odpovede.push(Some([hlavicka, ramce[30..].concat()].concat()));
    let port = server_s_vypadkom(odpovede);
    let hlasenia = Arc::new(Mutex::new(Vec::new()));
    let h = hlasenia.clone();
    let volby = VolbyZiveho {
        na_otvorenie: 1024,
        pokusov: 2,
        prestavka: Duration::from_millis(2),
        hlasenie_obnovy: Some(Arc::new(move |o: &lyra_prud::Obnova| h.lock().unwrap().push(*o))),
        ..VolbyZiveho::default()
    };
    let p =
        ZivyPrud::spusti(Arc::new(KlientHttp::novy(None)), &format!("http://127.0.0.1:{port}/tv"), &volby)
            .unwrap();
    let mut k = p.otvor_kontajner(&volby).unwrap();
    let zaciatok = Instant::now();
    let mut pakety = Vec::new();
    while pakety.len() < ramce.len() {
        match k.dalsi_paket().unwrap() {
            Some(paket) => pakety.push(paket.data),
            None if k.caka_na_udaje() => std::thread::sleep(Duration::from_millis(2)),
            None => panic!("stanica skončila sama po {} rámcoch: {:?}", pakety.len(), p.chyba()),
        }
        assert!(zaciatok.elapsed() < Duration::from_secs(20), "zaseklo sa");
    }
    assert_eq!(pakety, ramce, "po výpadku (viac pokusov ako `pokusov`) pokračuje");
    // trvalý výpadok: stále čaká a skúša (koniec len zvonka). H88: čaká sa na pokusy (udalosť), nie pevný čas –
    // odmietnuté spojenie na 127.0.0.1 trvá vo Windows ~1–2 s (jadro opakuje SYN), na Linuxe hneď; CI Windows
    // 8. 12.: za 300 ms len 8 hlásení (1. spojenie, 6 výpadkov, 2. spojenie – žiadne odmietnuté)
    let zaciatok = Instant::now();
    while hlasenia.lock().unwrap().len() <= 10 {
        assert!(
            zaciatok.elapsed() < Duration::from_secs(30),
            "neskúša ďalej: {}",
            hlasenia.lock().unwrap().len()
        );
        assert!(matches!(k.dalsi_paket(), Ok(None)) && k.caka_na_udaje(), "skončila sama: {:?}", p.chyba());
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(matches!(k.dalsi_paket(), Ok(None)) && k.caka_na_udaje(), "{:?}", p.chyba());
    assert!(p.chyba().is_none());
    {
        let h = hlasenia.lock().unwrap();
        assert!(h.len() > 10, "{}", h.len());
        assert!(h.iter().all(|o| o.cakanie_ms <= 16 && !o.skok_na_okraj), "{h:?}");
    }
    p.zastav();
    let zaciatok = Instant::now();
    loop {
        match k.dalsi_paket().unwrap() {
            None if !k.caka_na_udaje() => break,
            _ => std::thread::sleep(Duration::from_millis(5)),
        }
        assert!(zaciatok.elapsed() < Duration::from_secs(5), "Stop neukončil prúd");
    }
}
