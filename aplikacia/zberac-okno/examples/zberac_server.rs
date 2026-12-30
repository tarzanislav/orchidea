//! Stránka okna zberača v obyčajnom prehliadači, bez Windows – na skúšanie a porovnanie s návrhom.
//!
//! `zberac_server <priečinok stránky> [port]` – vymyslené údaje; adresa `?scena=bezny|pokoj|prazdne|bezspojenia|nebezi`.
//! `zberac_server <priečinok stránky> <port> <priečinok meraní>` – skutočný priečinok (len sa číta), hodiny počítača;
//! s `ORCHIDEA_CAS=<s od 1970>` stoja v danej chvíli.

use orchidea_zberac_okno::Most;
use orchidea_zberac_okno::system::{System, Zberac};
use orchidea_zberac_okno::ukazka::{Scena, TERAZ, vytvor};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Bez okien: úkony sa len vypíšu.
struct Nahrada {
    bezi: bool,
}

impl System for Nahrada {
    fn ukaz(&self, _co: &Path) {
        println!("ukáž");
    }
    fn poznamky(&self, _subor: &Path) {
        println!("poznámky");
    }
    fn uloz_ako(&self, _meno: &str, _druh: &str, _pripona: &str) -> Option<PathBuf> {
        None
    }
    fn vyber_priecinok(&self, _zaciatok: &Path) -> Option<PathBuf> {
        None
    }
    fn volne_miesto(&self, _kde: &Path) -> Option<u64> {
        Some(212 << 30)
    }
    fn zberac(&self) -> Box<dyn Zberac> {
        Box::new(NahradaZberaca(self.bezi))
    }
}

struct NahradaZberaca(bool);

impl Zberac for NahradaZberaca {
    fn bezi(&self) -> bool {
        self.0
    }
    fn rozumie(&self) -> bool {
        self.0
    }
    fn nainstaluj(&self) -> bool {
        self.0
    }
    fn ukonci(&self) -> bool {
        self.0
    }
    fn ukonci_hned(&self) -> bool {
        false
    }
    fn program(&self) -> Option<PathBuf> {
        Some("zberac-ukazka".into())
    }
}

fn main() -> std::io::Result<()> {
    let arg: Vec<String> = std::env::args().skip(1).collect();
    let stranka = PathBuf::from(arg.first().map_or("pc/okno/stranka", String::as_str));
    let port = arg.get(1).and_then(|p| p.parse().ok()).unwrap_or(8792u16);
    let docasny = std::env::temp_dir().join(format!("orchidea-zberac-ukazka-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&docasny);
    let mut mosty: HashMap<String, Arc<Most>> = HashMap::new();
    if let Some(merania) = arg.get(2) {
        let n = docasny.join("skutocne");
        std::fs::create_dir_all(&n)?;
        std::fs::write(n.join("zberac.txt"), format!("priecinok={merania}\n"))?;
        let cas = std::env::var("ORCHIDEA_CAS").ok().and_then(|t| t.parse::<u64>().ok());
        let hodiny = move || cas.unwrap_or_else(sklenik_merania::cas::unix_s);
        let m = Most::novy(n, Box::new(hodiny), Arc::new(Nahrada { bezi: true }));
        mosty.insert(String::new(), Arc::new(m));
    } else {
        for s in ["bezny", "pokoj", "prazdne", "bezspojenia", "nebezi"] {
            let u = vytvor(&docasny.join(s), Scena::z_textu(s).unwrap_or(Scena::Bezny))?;
            let system = Arc::new(Nahrada { bezi: s != "nebezi" });
            mosty.insert(s.into(), Arc::new(Most::novy(u.nastavenia, Box::new(|| TERAZ), system)));
        }
        if let Some(m) = mosty.get("bezny").cloned() {
            mosty.insert(String::new(), m);
        }
    }
    let l = TcpListener::bind(("127.0.0.1", port))?;
    println!("http://127.0.0.1:{port}/zberac.html");
    let mosty = Arc::new(Mutex::new(mosty));
    for s in l.incoming().flatten() {
        let (stranka, mosty) = (stranka.clone(), mosty.clone());
        std::thread::spawn(move || obsluz(s, &stranka, &mosty));
    }
    Ok(())
}

fn obsluz(mut s: TcpStream, stranka: &Path, mosty: &Mutex<HashMap<String, Arc<Most>>>) -> Option<()> {
    let mut d = Vec::new();
    let mut b = [0u8; 8192];
    let (hlava, telo_od) = loop {
        let n = s.read(&mut b).ok().filter(|n| *n > 0)?;
        d.extend_from_slice(&b[..n]);
        if let Some(i) = d.windows(4).position(|w| w == b"\r\n\r\n") {
            break (String::from_utf8_lossy(&d[..i]).into_owned(), i + 4);
        }
    };
    let dlzka = hlava
        .lines()
        .find_map(|r| {
            r.to_lowercase().strip_prefix("content-length: ").and_then(|x| x.trim().parse::<usize>().ok())
        })
        .unwrap_or(0);
    while d.len() < telo_od + dlzka {
        let n = s.read(&mut b).ok().filter(|n| *n > 0)?;
        d.extend_from_slice(&b[..n]);
    }
    let cesta = hlava.split_whitespace().nth(1)?;
    let (cesta, otazka) = cesta.split_once('?').unwrap_or((cesta, ""));
    let (typ, telo) = if cesta == "/zberac" {
        let scena = otazka.split('&').find_map(|x| x.strip_prefix("scena=")).unwrap_or("");
        let m = mosty.lock().ok()?.get(scena).cloned()?;
        ("application/json", m.prikaz(&String::from_utf8_lossy(&d[telo_od..])).into_bytes())
    } else {
        let p = cesta.trim_start_matches('/');
        let p = if p.is_empty() { "zberac.html" } else { p };
        if p.contains("..") {
            return None;
        }
        let typ = match p.rsplit('.').next() {
            Some("html") => "text/html; charset=utf-8",
            Some("js") => "text/javascript",
            Some("css") => "text/css",
            Some("png") => "image/png",
            _ => "application/octet-stream",
        };
        (typ, std::fs::read(stranka.join(p)).ok()?)
    };
    write!(
        s,
        "HTTP/1.1 200 OK\r\nContent-Type: {typ}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        telo.len()
    )
    .ok()?;
    s.write_all(&telo).ok()
}
