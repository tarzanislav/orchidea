//! Skúšobný server Xtream na 127.0.0.1 s **vymyslenými** odpoveďami (žiadny skutočný poskytovateľ, stanica ani
//! relácia). Každé spojenie vo vlastnom vlákne, aby sa dali zistiť súbežné spojenia (pravidlo účtu: najviac
//! jedno); spojenie sa ráta ako otvorené, kým ho klient nezavrie.

#![allow(dead_code)]

pub mod hudba;
pub mod karta;
pub mod kinovna;
#[path = "../../../../media/tests/spolocne/ts.rs"]
#[allow(clippy::too_many_arguments)]
pub mod ts;
pub mod vysielanie;

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const MENO: &str = "skusobny";
pub const HESLO: &str = "TajneHeslo9";
/// Pevný čas skúšok: 26. 12. 2026 15:46:40 UTC.
pub const T: i64 = 1_798_300_000;

/// Požiadavka: cesta, parametre otázky, hlavičky, ktoré skúšky potrebujú, a telo.
#[derive(Debug, Clone)]
pub struct Poziadavka {
    pub metoda: String,
    pub cesta: String,
    pub otazka: HashMap<String, String>,
    pub range: Option<String>,
    pub autorizacia: Option<String>,
    pub etag: Option<String>,
    pub telo: Vec<u8>,
}

impl Poziadavka {
    pub fn akcia(&self) -> Option<&str> {
        self.otazka.get("action").map(String::as_str)
    }
}

/// Odpoveď: stav, hlavičky, telo; `odrezat_po` = poslať len prvých n bajtov tela a zavrieť.
#[derive(Debug, Clone, Default)]
pub struct Odpoved {
    pub stav: u16,
    pub hlavicky: Vec<(String, String)>,
    pub telo: Vec<u8>,
    pub odrezat_po: Option<usize>,
}

impl Odpoved {
    pub fn json(t: &str) -> Odpoved {
        Odpoved { stav: 200, telo: t.as_bytes().to_vec(), ..Odpoved::default() }
            .s("Content-Type", "application/json")
    }

    pub fn s(mut self, k: &str, v: &str) -> Odpoved {
        self.hlavicky.push((k.into(), v.into()));
        self
    }
}

/// Súbor od pozície podľa poľa `Range`.
pub fn po_castiach(p: &Poziadavka, d: &[u8]) -> Odpoved {
    let Some(r) = p.range.as_deref().and_then(|r| r.strip_prefix("bytes=")) else {
        return Odpoved { stav: 200, telo: d.to_vec(), ..Odpoved::default() };
    };
    let (od, po) = r.split_once('-').unwrap();
    let od: usize = od.parse().unwrap();
    let po = po.parse().unwrap_or(d.len() - 1).min(d.len() - 1);
    usek(d, od, po)
}

/// Odpoveď s bajtmi `od` až `po` vrátane.
pub fn usek(d: &[u8], od: usize, po: usize) -> Odpoved {
    Odpoved { stav: 206, telo: d[od..=po].to_vec(), ..Odpoved::default() }
        .s("Content-Range", &format!("bytes {od}-{po}/{}", d.len()))
}

/// Prvý bajt, ktorý si požiadavka pýta.
pub fn zaciatok_rozsahu(p: &Poziadavka) -> usize {
    let r = p.range.as_deref().and_then(|r| r.strip_prefix("bytes="));
    r.and_then(|r| r.split_once('-')?.0.parse().ok()).unwrap_or(0)
}

type Obsluha = dyn Fn(&Poziadavka, usize) -> Odpoved + Send + Sync;

pub struct Server {
    pub port: u16,
    pub zaznam: Arc<Mutex<Vec<Poziadavka>>>,
    pub naraz_najviac: Arc<AtomicUsize>,
    /// to isté len pre prúdy (filmy, archív), bez otázok na zoznamy
    pub prudov_najviac: Arc<AtomicUsize>,
}

fn dekoduj(t: &str) -> String {
    let b = t.as_bytes();
    let mut v = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(x) = u8::from_str_radix(&t[i + 1..i + 3], 16)
        {
            v.push(x);
            i += 3;
            continue;
        }
        v.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&v).into_owned()
}

impl Server {
    pub fn spusti(obsluha: impl Fn(&Poziadavka, usize) -> Odpoved + Send + Sync + 'static) -> Server {
        Server::novy(obsluha, 50)
    }

    /// Server, pri ktorom na počte súbežných spojení nezáleží; na koniec predošlého nečaká.
    pub fn viac_spojeni(obsluha: impl Fn(&Poziadavka, usize) -> Odpoved + Send + Sync + 'static) -> Server {
        Server::novy(obsluha, 0)
    }

    fn novy(
        obsluha: impl Fn(&Poziadavka, usize) -> Odpoved + Send + Sync + 'static,
        cakanie: usize,
    ) -> Server {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let zaznam = Arc::new(Mutex::new(Vec::new()));
        let naraz = Arc::new(AtomicUsize::new(0));
        let naraz_najviac = Arc::new(AtomicUsize::new(0));
        let obsluha: Arc<Obsluha> = Arc::new(obsluha);
        let (z, n, nn) = (zaznam.clone(), naraz.clone(), naraz_najviac.clone());
        let prudov_najviac = Arc::new(AtomicUsize::new(0));
        let prudy = Prudy { teraz: Arc::default(), najviac: prudov_najviac.clone(), cakanie };
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(s) = s else { continue };
                let (z, n, nn, o) = (z.clone(), n.clone(), nn.clone(), obsluha.clone());
                // predošlé spojenie, ktoré klient práve zavrel, chvíľu počká na koniec (inak by sa rátalo
                // ako súbežné); spojenie, ktoré klient drží otvorené, ostane otvorené aj po čakaní
                for _ in 0..cakanie {
                    if n.load(Ordering::SeqCst) == 0 {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                let teraz = n.fetch_add(1, Ordering::SeqCst) + 1;
                nn.fetch_max(teraz, Ordering::SeqCst);
                let prudy = prudy.clone();
                std::thread::spawn(move || obsluz(s, &z, &n, &prudy, &*o));
            }
        });
        Server { port, zaznam, naraz_najviac, prudov_najviac }
    }

    pub fn adresa(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn poziadavky(&self) -> Vec<Poziadavka> {
        self.zaznam.lock().unwrap().clone()
    }
}

#[derive(Clone)]
struct Prudy {
    teraz: Arc<AtomicUsize>,
    najviac: Arc<AtomicUsize>,
    cakanie: usize,
}

impl Prudy {
    fn zacni(&self) {
        // ako pri spojeniach: predošlý prúd, ktorý klient práve zavrel, má chvíľu na koniec
        for _ in 0..self.cakanie {
            if self.teraz.load(Ordering::SeqCst) == 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        self.najviac.fetch_max(self.teraz.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
    }
}

fn obsluz(mut s: TcpStream, z: &Mutex<Vec<Poziadavka>>, n: &AtomicUsize, prudy: &Prudy, o: &Obsluha) {
    s.set_read_timeout(Some(Duration::from_secs(10))).ok();
    let mut hlava = Vec::new();
    let mut b = [0u8; 1];
    while !hlava.ends_with(b"\r\n\r\n") {
        match s.read(&mut b) {
            Ok(1) => hlava.push(b[0]),
            _ => {
                n.fetch_sub(1, Ordering::SeqCst);
                return;
            }
        }
    }
    let hlava = String::from_utf8_lossy(&hlava).into_owned();
    let mut prvy = hlava.split("\r\n").next().unwrap_or_default().split(' ');
    let metoda = prvy.next().unwrap_or_default().to_string();
    let ciel = prvy.next().unwrap_or("/").to_string();
    let pole = |meno: &str| {
        let mut polia = hlava.split("\r\n").skip(1).filter_map(|r| r.split_once(':'));
        polia.find(|(k, _)| k.trim().eq_ignore_ascii_case(meno)).map(|(_, v)| v.trim().to_string())
    };
    let mut telo = vec![0; pole("content-length").and_then(|d| d.parse().ok()).unwrap_or(0)];
    let _ = s.read_exact(&mut telo);
    let (cesta, otazka) = ciel.split_once('?').unwrap_or((&ciel, ""));
    let otazka =
        otazka.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (dekoduj(k), dekoduj(v))).collect();
    let p = Poziadavka {
        metoda,
        cesta: cesta.to_string(),
        otazka,
        range: pole("range"),
        autorizacia: pole("authorization"),
        etag: pole("if-none-match"),
        telo,
    };
    let prud = p.cesta != "/player_api.php";
    if prud {
        prudy.zacni();
    }
    let poradie = {
        let mut z = z.lock().unwrap();
        z.push(p.clone());
        z.len() - 1
    };
    let odp = o(&p, poradie);
    let mut t =
        format!("HTTP/1.1 {} X\r\nConnection: close\r\nContent-Length: {}\r\n", odp.stav, odp.telo.len());
    for (k, v) in &odp.hlavicky {
        t.push_str(&format!("{k}: {v}\r\n"));
    }
    t.push_str("\r\n");
    let telo = match odp.odrezat_po {
        Some(k) => &odp.telo[..k.min(odp.telo.len())],
        None => &odp.telo[..],
    };
    let _ = s.write_all(t.as_bytes()).and_then(|_| s.write_all(telo)).and_then(|_| s.flush());
    if odp.odrezat_po.is_none() {
        // spojenie je otvorené, kým ho klient nezavrie
        let _ = s.shutdown(std::net::Shutdown::Write);
        let mut b = [0u8; 256];
        while matches!(s.read(&mut b), Ok(n) if n > 0) {}
    }
    let _ = s.shutdown(std::net::Shutdown::Both);
    if prud {
        prudy.teraz.fetch_sub(1, Ordering::SeqCst);
    }
    n.fetch_sub(1, Ordering::SeqCst);
}

/// **H476:** zašifrované účty na sťahovanie v skúške – len v pamäti (DPAPI je len vo Windows), heslo nikdy
/// v súbore.
static UCTY: Mutex<Vec<(std::path::PathBuf, orchidea_stahovac::Ucet)>> = Mutex::new(Vec::new());

fn uloz_ucet_s(c: &std::path::Path, u: &orchidea_stahovac::Ucet) -> std::io::Result<()> {
    let mut v = UCTY.lock().unwrap();
    v.retain(|x| x.0 != c);
    v.push((c.to_path_buf(), u.clone()));
    Ok(())
}

fn nacitaj_ucet_s(c: &std::path::Path) -> std::io::Result<Option<orchidea_stahovac::Ucet>> {
    Ok(UCTY.lock().unwrap().iter().find(|x| x.0 == c).map(|x| x.1.clone()))
}

fn zmaz_ucet_s(c: &std::path::Path) -> std::io::Result<()> {
    UCTY.lock().unwrap().retain(|x| x.0 != c);
    Ok(())
}

/// Úložisko účtov na sťahovanie v pamäti skúšky.
pub fn ulozisko_uctov() -> orchidea_stahovac::ucty_stahovania::UloziskoUctov {
    orchidea_stahovac::ucty_stahovania::UloziskoUctov {
        uloz: uloz_ucet_s,
        nacitaj: nacitaj_ucet_s,
        zmaz: zmaz_ucet_s,
    }
}

/// Program, ktorý sa do testovacieho režimu neprepína.
#[allow(dead_code)]
pub fn bez_prepnutia() -> orchidea_stahovac::hostitel::Prepni {
    Box::new(|_| Err("v skúške nie".into()))
}

/// Verejné stránky staníc sa v skúškach nikdy nesťahujú.
pub fn bez_stranok() -> orchidea_stahovac::verejny_program::Stiahni {
    Box::new(|_| Err("v skúške nie".into()))
}

/// Začiatok dňa (UTC) pre dátum.
pub fn den(r: i64, m: u32, d: u32) -> i64 {
    orchidea_pomocky::datum::dni_z_datumu(r, m, d) * 86_400
}

/// Vymyslená služba Xtream (prihlásenie, kategórie, filmy, seriály, stanice s archívom, program).
pub fn sluzba(p: &Poziadavka, _poradie: usize) -> Odpoved {
    if p.cesta != "/player_api.php" {
        return Odpoved { stav: 404, ..Odpoved::default() };
    }
    if p.otazka.get("username").map(String::as_str) != Some(MENO)
        || p.otazka.get("password").map(String::as_str) != Some(HESLO)
    {
        return Odpoved::json(r#"{"user_info":{"auth":0}}"#);
    }
    let vcera = den(2026, 12, 25);
    match p.akcia() {
        // účet: služba vracia aj meno a heslo – nesmú sa nikam uložiť
        None => Odpoved::json(&format!(
            r#"{{"user_info":{{"username":"{MENO}","password":"{HESLO}","auth":1,"status":"Active","exp_date":"1830211200","max_connections":"1","active_cons":"0","allowed_output_formats":["m3u8","ts"]}},"server_info":{{"timezone":"Europe/Bratislava","timestamp_now":{T},"time_now":"2026-12-26 16:46:40"}}}}"#
        )),
        Some("get_vod_categories") => Odpoved::json(
            r#"[{"category_id":"10","category_name":"Vymyslené filmy"},{"category_id":"11","category_name":"Druhá"}]"#,
        ),
        Some("get_vod_streams") => Odpoved::json(&format!(
            r#"[{{"stream_id":501,"name":"Prvý film","year":"2001","container_extension":"ts","category_id":"10","direct_source":"http://127.0.0.1/movie/{MENO}/{HESLO}/501.ts"}},
               {{"stream_id":502,"name":"Druhý film","container_extension":"avi","category_id":"10"}}]"#
        )),
        Some("get_vod_info") if p.otazka.get("vod_id").map(String::as_str) == Some("502") => Odpoved::json(
            r#"{"info":[],"movie_data":{"stream_id":502,"name":"Druhý film","container_extension":"avi"}}"#,
        ),
        Some("get_vod_info") => Odpoved::json(
            r#"{"info":{"duration_secs":5400,"genre":"Skúška","audio":{"tags":{"language":"slo"}}},"movie_data":{"stream_id":501,"name":"Prvý film","year":"2001","container_extension":"ts"}}"#,
        ),
        Some("get_series_categories") => {
            Odpoved::json(r#"[{"category_id":"20","category_name":"Vymyslené seriály"}]"#)
        }
        Some("get_series") => {
            Odpoved::json(r#"[{"series_id":77,"name":"Skúšobný seriál","releaseDate":"2020-01-01"}]"#)
        }
        Some("get_series_info") => Odpoved::json(
            r#"{"info":{"name":"Skúšobný seriál"},"episodes":{"1":[{"id":"9001","episode_num":1,"title":"Pilot","container_extension":"mkv","season":1},{"id":"9002","episode_num":2,"title":"Druhý","container_extension":"mkv","season":1}],"2":[{"id":"9003","episode_num":1,"title":"Návrat","container_extension":"mkv","season":2}]}}"#,
        ),
        Some("get_live_streams") => Odpoved::json(
            r#"[{"stream_id":42,"name":"Stanica s archívom","tv_archive":1,"tv_archive_duration":3,"epg_channel_id":"st.a"},{"stream_id":43,"name":"Bez archívu","tv_archive":0}]"#,
        ),
        Some("get_simple_data_table") => {
            // včera 20:00–21:00 a 21:00–22:30 miestneho času (UTC+1), dnes 10:00–11:00
            let r = |z: i64, k: i64, n: &str| {
                format!(r#"{{"title":"{n}","start_timestamp":"{z}","stop_timestamp":"{k}","has_archive":1}}"#)
            };
            let v = [
                r(vcera + 19 * 3600, vcera + 20 * 3600, "VmXEjWVybsOhIHJlbMOhY2lh"),
                r(vcera + 20 * 3600, vcera + 21 * 3600 + 1800, "Neskorá relácia"),
                r(vcera + 86_400 + 9 * 3600, vcera + 86_400 + 10 * 3600, "Ranná relácia"),
            ];
            Odpoved::json(&format!(r#"{{"epg_listings":[{}]}}"#, v.join(",")))
        }
        _ => Odpoved::json("[]"),
    }
}
