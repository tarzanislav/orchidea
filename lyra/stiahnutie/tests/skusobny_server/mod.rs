//! Skúšobný server HTTP/1.1 na 127.0.0.1 (vlákno s `TcpListener`, každé spojenie vo vlastnom vlákne, aby sa
//! súbežné spojenia dali zistiť) a klient [`SietStiahnutia`] nad `TcpStream` s vlastnými hodinami (čakanie len
//! posunie hodiny – skúšky nečakajú naozaj, ale vidia, koľko by sa čakalo).
//!
//! Server po odoslaní odpovede **najprv** zníži počítadlo súbežných spojení a až potom spojenie zavrie; klient číta
//! telo až do konca spojenia – ďalšie spojenie preto nikdy nevidí staré ako otvorené.

#![allow(dead_code)]

use lyra_iptv::TajnaAdresa;
use lyra_stiahnutie::{HlavickyOdpovede, OdpovedSiete, Rozsah, SietStiahnutia};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Prijatá požiadavka.
#[derive(Debug, Clone)]
pub struct Poziadavka {
    pub cesta: String,
    pub range: Option<String>,
}

/// Odpoveď servera.
#[derive(Debug, Clone, Default)]
pub struct Odpoved {
    pub stav: u16,
    pub hlavicky: Vec<(String, String)>,
    pub telo: Vec<u8>,
    /// poslať len prvých n bajtov tela a spojenie zavrieť (prerušenie)
    pub odrezat_po: Option<usize>,
}

impl Odpoved {
    pub fn ok(telo: Vec<u8>) -> Odpoved {
        Odpoved { stav: 200, telo, ..Odpoved::default() }
    }

    pub fn stav(stav: u16) -> Odpoved {
        Odpoved { stav, ..Odpoved::default() }
    }

    pub fn s(mut self, k: &str, v: &str) -> Odpoved {
        self.hlavicky.push((k.into(), v.into()));
        self
    }

    /// Odpoveď na Range `bytes=N-` (206), bez Range celé (200).
    pub fn s_rozsahom(telo: &[u8], range: Option<&str>) -> Odpoved {
        match range.and_then(|r| r.strip_prefix("bytes=")).and_then(|r| r.strip_suffix('-')) {
            Some(od) => {
                let od: usize = od.parse().unwrap();
                if od >= telo.len() {
                    return Odpoved::stav(416).s("Content-Range", &format!("bytes */{}", telo.len()));
                }
                Odpoved { stav: 206, telo: telo[od..].to_vec(), ..Odpoved::default() }
                    .s("Content-Range", &format!("bytes {od}-{}/{}", telo.len() - 1, telo.len()))
            }
            None => Odpoved::ok(telo.to_vec()),
        }
    }
}

type Obsluha = dyn Fn(&Poziadavka, usize) -> Odpoved + Send + Sync;

/// Bežiaci server.
pub struct Server {
    pub port: u16,
    pub zaznam: Arc<Mutex<Vec<Poziadavka>>>,
    pub naraz: Arc<AtomicUsize>,
    pub naraz_najviac: Arc<AtomicUsize>,
}

impl Server {
    /// Spustí server; `obsluha(požiadavka, poradie od 0)`.
    pub fn spusti(obsluha: impl Fn(&Poziadavka, usize) -> Odpoved + Send + Sync + 'static) -> Server {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let zaznam = Arc::new(Mutex::new(Vec::new()));
        let naraz = Arc::new(AtomicUsize::new(0));
        let naraz_najviac = Arc::new(AtomicUsize::new(0));
        let obsluha: Arc<Obsluha> = Arc::new(obsluha);
        let (z, n, nn) = (zaznam.clone(), naraz.clone(), naraz_najviac.clone());
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(s) = s else { continue };
                let teraz = n.fetch_add(1, Ordering::SeqCst) + 1;
                nn.fetch_max(teraz, Ordering::SeqCst);
                let (z, n, o) = (z.clone(), n.clone(), obsluha.clone());
                std::thread::spawn(move || obsluz(s, &z, &n, &*o));
            }
        });
        Server { port, zaznam, naraz, naraz_najviac }
    }

    pub fn zaklad(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn adresa(&self, cesta: &str) -> TajnaAdresa {
        TajnaAdresa::nova(format!("{}{cesta}", self.zaklad()))
    }

    pub fn poziadavky(&self) -> Vec<Poziadavka> {
        self.zaznam.lock().unwrap().clone()
    }

    /// Počká, kým server nezavrie všetky spojenia (medzi dvoma behmi sťahovania).
    pub fn pockaj_ticho(&self) {
        let t = Instant::now();
        while self.naraz.load(Ordering::SeqCst) > 0 && t.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    pub fn najviac_naraz(&self) -> usize {
        self.naraz_najviac.load(Ordering::SeqCst)
    }
}

fn citaj_hlavu(s: &mut TcpStream) -> Option<String> {
    let mut v = Vec::new();
    let mut b = [0u8; 1];
    while !v.ends_with(b"\r\n\r\n") {
        if s.read(&mut b).ok()? == 0 {
            return None;
        }
        v.push(b[0]);
        if v.len() > 16 << 10 {
            return None;
        }
    }
    String::from_utf8(v).ok()
}

fn obsluz(mut s: TcpStream, zaznam: &Mutex<Vec<Poziadavka>>, naraz: &AtomicUsize, obsluha: &Obsluha) {
    let hlava = citaj_hlavu(&mut s);
    if let Some(hlava) = hlava {
        let mut riadky = hlava.split("\r\n");
        let cesta = riadky.next().unwrap_or("").split(' ').nth(1).unwrap_or("").to_string();
        let range = riadky
            .filter_map(|r| r.split_once(':'))
            .find(|(k, _)| k.eq_ignore_ascii_case("range"))
            .map(|(_, v)| v.trim().to_string());
        let p = Poziadavka { cesta, range };
        let poradie = {
            let mut z = zaznam.lock().unwrap();
            z.push(p.clone());
            z.len() - 1
        };
        let o = obsluha(&p, poradie);
        let mut h = format!("HTTP/1.1 {} X\r\nConnection: close\r\n", o.stav);
        if !o.hlavicky.iter().any(|(k, _)| k.eq_ignore_ascii_case("content-length")) {
            h.push_str(&format!("Content-Length: {}\r\n", o.telo.len()));
        }
        for (k, v) in &o.hlavicky {
            h.push_str(&format!("{k}: {v}\r\n"));
        }
        h.push_str("\r\n");
        let telo = &o.telo[..o.odrezat_po.unwrap_or(o.telo.len()).min(o.telo.len())];
        let _ = s.write_all(h.as_bytes()).and_then(|_| s.write_all(telo)).and_then(|_| s.flush());
    }
    // najprv počítadlo, potom zavretie – klient uvidí koniec spojenia až po znížení
    naraz.fetch_sub(1, Ordering::SeqCst);
    let _ = s.shutdown(std::net::Shutdown::Both);
}

// --------------------------------------------------------------------------------------------- klient

/// Telo odpovede; pri zavretí (aj predčasnom) dočíta spojenie do konca, takže server stihne znížiť počítadlo
/// skôr, ako klient otvorí ďalšie spojenie – počítadlo potom meria len skutočne súbežné spojenia.
struct Telo(TcpStream);

impl Read for Telo {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(b)
    }
}

impl Drop for Telo {
    fn drop(&mut self) {
        let _ = self.0.shutdown(std::net::Shutdown::Write);
        let mut b = [0u8; 16 << 10];
        while matches!(self.0.read(&mut b), Ok(n) if n > 0) {}
    }
}

/// Klient HTTP/1.1 nad `TcpStream` s vlastnými hodinami.
pub struct Klient {
    pub hodiny_ms: u64,
    pub cakane_ms: u64,
    /// (čas podľa hodín, cesta) každej požiadavky
    pub casy: Vec<(u64, String)>,
    /// po toľkých volaniach `cakaj` zruší pauzu (skúška pauzy)
    pub zrus_pauzu: Option<(Arc<AtomicBool>, u32)>,
}

impl Klient {
    pub fn novy() -> Klient {
        Klient { hodiny_ms: 1_000_000, cakane_ms: 0, casy: Vec::new(), zrus_pauzu: None }
    }
}

impl SietStiahnutia for Klient {
    fn ziskaj(&mut self, adresa: &TajnaAdresa, rozsah: Option<Rozsah>) -> Result<OdpovedSiete<'_>, String> {
        let a = adresa.odkaz().strip_prefix("http://").ok_or("schema")?;
        let (hostitel, cesta) =
            a.split_once('/').map(|(h, c)| (h, format!("/{c}"))).unwrap_or((a, "/".into()));
        self.casy.push((self.hodiny_ms, cesta.clone()));
        let mut s = TcpStream::connect(hostitel).map_err(|_| "spojenie odmietnuté".to_string())?;
        s.set_read_timeout(Some(Duration::from_secs(10))).ok();
        let mut z = format!("GET {cesta} HTTP/1.1\r\nHost: {hostitel}\r\nConnection: close\r\n");
        if let Some(r) = rozsah {
            z.push_str(&format!("Range: {}\r\n", r.hlavicka()));
        }
        z.push_str("\r\n");
        s.write_all(z.as_bytes()).map_err(|_| "zápis".to_string())?;
        let hlava = citaj_hlavu(&mut s).ok_or("hlavička")?;
        let mut riadky = hlava.split("\r\n");
        let stav: u16 =
            riadky.next().and_then(|r| r.split(' ').nth(1)).and_then(|x| x.parse().ok()).ok_or("stav")?;
        let mut h = HlavickyOdpovede { stav, ..HlavickyOdpovede::default() };
        for r in riadky {
            let Some((k, v)) = r.split_once(':') else { continue };
            let v = v.trim().to_string();
            match k.trim().to_ascii_lowercase().as_str() {
                "content-length" => h.dlzka = v.parse().ok(),
                "content-range" => h.rozsah = Some(v),
                "retry-after" => h.opakovat_po = Some(v),
                "content-type" => h.typ = Some(v),
                "location" => h.presmerovanie = Some(v),
                _ => {}
            }
        }
        // telo až do konca spojenia (server zavrie po odpovedi)
        Ok(OdpovedSiete { hlavicky: h, telo: Box::new(Telo(s)) })
    }

    fn cakaj(&mut self, ms: u64) {
        self.hodiny_ms += ms;
        self.cakane_ms += ms;
        if let Some((p, n)) = self.zrus_pauzu.as_mut() {
            if *n == 0 {
                p.store(false, Ordering::SeqCst);
            } else {
                *n -= 1;
            }
        }
    }

    fn teraz_ms(&mut self) -> u64 {
        self.hodiny_ms
    }

    fn teraz_unix_s(&mut self) -> i64 {
        1_800_000_000 + (self.hodiny_ms / 1000) as i64
    }
}
