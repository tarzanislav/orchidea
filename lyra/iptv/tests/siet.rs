//! Klient IPTV cez **skutočný prenos** ([`PrenosSiete`] – vlastné HTTP/1.1 z `orchidea-siet`) proti malému
//! skúšobnému serveru na 127.0.0.1 (len `std::net`): zoznam M3U po kúskoch „chunked“ za presmerovaním,
//! prihlásenie Xtream a program XMLTV zbalený gzip s `Content-Length`. `https://` bez overenia servera sa
//! nepošle. Skutočná sieť ani služba sa nevolá. WebAssembly nemá zásuvky ani vlákna – tam sa nezostaví.
#![cfg(not(target_family = "wasm"))]

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;

use lyra_iptv::{Chyba, FiltrProgramu, Klient, Zdroj, ZoznamZdrojov};

const XMLTV: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><tv><channel id=\"j.sk\"><display-name>J</display-name></channel>\
<programme start=\"20261204190000 +0000\" stop=\"20261204200000 +0000\" channel=\"j.sk\"><title>Správy</title></programme></tv>";

fn obsluz(s: TcpStream) -> std::io::Result<()> {
    let mut r = BufReader::new(s.try_clone()?);
    let mut riadok = String::new();
    r.read_line(&mut riadok)?;
    let ciel = riadok.split_whitespace().nth(1).unwrap_or("/").to_string();
    loop {
        let mut h = String::new();
        if r.read_line(&mut h)? <= 2 {
            break;
        }
    }
    let mut s = s;
    match ciel.as_str() {
        "/zoznam.m3u" => {
            s.write_all(b"HTTP/1.1 302 Found\r\nLocation: /z/zoznam.m3u\r\nContent-Length: 0\r\n\r\n")?
        }
        "/z/zoznam.m3u" => {
            let telo = "#EXTM3U\n#EXTINF:-1 tvg-id=\"j.sk\" group-title=\"Správy\",Jednotka\nlive/j.ts\n";
            s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n")?;
            for kus in telo.as_bytes().chunks(10) {
                s.write_all(format!("{:x}\r\n", kus.len()).as_bytes())?;
                s.write_all(kus)?;
                s.write_all(b"\r\n")?;
            }
            s.write_all(b"0\r\n\r\n")?;
        }
        "/epg.xml.gz" => {
            let d = XMLTV.as_bytes();
            let mut gz = vec![0x1F, 0x8B, 8, 0, 0, 0, 0, 0, 0, 3];
            gz.extend(orchidea_formaty::deflate::zbal(d, 9));
            gz.extend(orchidea_formaty::kontrola::crc32(d).to_le_bytes());
            gz.extend((d.len() as u32).to_le_bytes());
            s.write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/gzip\r\nContent-Length: {}\r\n\r\n",
                    gz.len()
                )
                .as_bytes(),
            )?;
            s.write_all(&gz)?;
        }
        c if c.starts_with("/player_api.php?username=m&password=Tajne%2F7") => {
            let telo = r#"{"user_info":{"auth":1,"status":"Active","allowed_output_formats":["m3u8"]},"server_info":{}}"#;
            s.write_all(
                format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{telo}", telo.len()).as_bytes(),
            )?;
        }
        _ => s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")?,
    }
    s.flush()
}

fn spusti() -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    thread::spawn(move || {
        for s in l.incoming().flatten() {
            thread::spawn(move || {
                let _ = obsluz(s);
            });
        }
    });
    format!("http://127.0.0.1:{port}")
}

#[test]
fn m3u_xtream_a_program_cez_vlastne_http() {
    let server = spusti();
    let mut k = Klient::cez_siet(None);
    let mut zdroje = ZoznamZdrojov::default();
    let z = zdroje
        .pridaj(
            "Domov",
            Zdroj::m3u(&format!("{server}/zoznam.m3u"), Some(&format!("{server}/epg.xml.gz"))).unwrap(),
        )
        .unwrap()
        .clone();
    let v = k.stanice(&z).unwrap();
    assert_eq!(v.stanice.len(), 1);
    assert_eq!(v.stanice[0].adresa.odkaz(), format!("{server}/z/live/j.ts"));
    let p = k.program_zdroja(&v, &FiltrProgramu::okolo(1_796_410_800 + 600)).unwrap();
    assert_eq!(p.teraz_a_dalej("j.sk", 1_796_410_800 + 600).0.unwrap().nazov, "Správy");
    let x = Zdroj::xtream(&server, "m", "Tajne/7").unwrap().prihlasenie().unwrap();
    assert_eq!(k.xtream_ucet(&x).unwrap().pripona(), "m3u8");
    assert!(matches!(k.otvor(&format!("{server}/nic")), Err(Chyba::Stav(404))));
    // https:// bez overenia servera sa nikdy nepošle – a chyba neprezradí heslo
    let e = k.otvor(&format!("{}/live/m/Tajne7/1.ts", server.replace("http://", "https://"))).unwrap_err();
    let t = format!("{e} {e:?}");
    assert!(matches!(e, Chyba::Siet(_)) && t.contains("HTTPS") && t.contains("/live/…/…/1.ts"), "{t}");
    assert!(!t.contains("Tajne7"), "{t}");
}
