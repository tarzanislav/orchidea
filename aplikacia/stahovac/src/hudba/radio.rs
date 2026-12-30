//! **Internetové rádio:** otvorenie prúdu pre prehrávač a overenie adresy, ktorú človek zadal. Pozná priamy prúd (MP3,
//! AAC, Ogg), HLS aj malý zoznam `.m3u` alebo `.pls` s adresou prúdu. Adresa sa nikdy nevracia ani nevypisuje.

use crate::prehravanie::{ChybaZdroja, Otvor, overenie};
use lyra_prud::hls::{self, VolbyHls};
use lyra_prud::s3::je_adresa_hls;
use lyra_prud::{HlasenieNazvu, KlientHttp, Otvaranie, VolbyVlakna, VolbyZiveho, ZivyPrud};
use orchidea_media::Kontajner;
use std::collections::HashMap;
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Ako dlho smie rádio mlčať, kým sa ozve.
const CAKANIE: Duration = Duration::from_secs(12);
const NAJVIAC_ZOZNAM: u64 = 64 << 10;
const NAJVIAC_ADRESA: usize = 512;

/// Adresa, ako ju človek napíše; chyba je veta pre neho.
pub fn uprav_adresu(a: &str) -> Result<String, String> {
    let a = a.trim();
    let zaciatok =
        ["http://", "https://"].iter().find(|s| a.len() > s.len() && a.to_ascii_lowercase().starts_with(**s));
    let Some(zaciatok) = zaciatok else {
        return Err("Adresa má začínať https:// alebo http://".into());
    };
    let pocitac = a[zaciatok.len()..].split(['/', '?', '#']).next().unwrap_or_default();
    if pocitac.is_empty() || a.len() > NAJVIAC_ADRESA || !a.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("Adresa nevyzerá správne. Skopíruj ju celú, bez medzier.".into());
    }
    Ok(a.to_string())
}

fn cesta(adresa: &str) -> String {
    adresa.split(['?', '#']).next().unwrap_or_default().to_ascii_lowercase()
}

/// Prvá adresa zo zoznamu `.m3u` (riadok) alebo `.pls` (`File1=…`).
fn zo_zoznamu(text: &str) -> Option<String> {
    let riadky = text.lines().map(str::trim).filter(|r| !r.starts_with('#'));
    riadky
        .map(|r| {
            r.split_once('=')
                .filter(|p| p.0.to_ascii_lowercase().starts_with("file"))
                .map_or(r, |p| p.1.trim())
        })
        .find_map(|r| uprav_adresu(r).ok())
}

/// Adresa prúdu; malý zoznam sa najprv prečíta.
fn vyries(klient: &KlientHttp, adresa: &str) -> Result<String, String> {
    let c = cesta(adresa);
    if !c.ends_with(".m3u") && !c.ends_with(".pls") {
        return Ok(adresa.into());
    }
    let (_, telo) = klient.otvor_prud(adresa, &[]).map_err(|e| e.to_string())?;
    let mut t = Vec::new();
    telo.take(NAJVIAC_ZOZNAM).read_to_end(&mut t).map_err(|_| "sieť: zoznam sa nedočítal")?;
    zo_zoznamu(&String::from_utf8_lossy(&t)).ok_or_else(|| "v zozname adresa nie je".into())
}

fn volby(nazov: Option<HlasenieNazvu>) -> VolbyZiveho {
    VolbyZiveho {
        // pri overovaní stačí jedno spojenie; hrajúce rádio sa po výpadku pripája znova, kým ho človek nezastaví
        bez_konca: nazov.is_some(),
        okno: 4 << 20,
        na_otvorenie: 128 << 10,
        cakanie_na_otvorenie: CAKANIE,
        pokusov: 0,
        hlasenie_nazvu: nazov,
        ..VolbyZiveho::default()
    }
}

/// Otvorí rádio vo vlákne čítania. Keď sa neozve, spojenie sa zavrie.
fn otvor_prud(
    adresa: &str,
    zrus: &AtomicBool,
    nazov: Option<HlasenieNazvu>,
) -> Result<Box<dyn Kontajner>, String> {
    let klient = Arc::new(KlientHttp::novy(overenie(adresa)));
    let adresa = vyries(&klient, adresa)?;
    // zoznam mohol viesť z http na https
    let klient = Arc::new(KlientHttp::novy(overenie(&adresa)));
    let mut prud = None;
    let otvaranie = if je_adresa_hls(&adresa) {
        Otvaranie::spusti(
            move || Ok(Box::new(hls::otvor(klient, &adresa, VolbyHls::default())?) as _),
            VolbyVlakna::default(),
        )
    } else {
        let v = volby(nazov);
        let p = ZivyPrud::spusti(klient, &adresa, &v).map_err(|e| e.to_string())?;
        prud = Some(p.clone());
        Otvaranie::spusti(move || p.otvor_kontajner(&v), VolbyVlakna::default())
    };
    let vysledok = otvaranie.map_err(|e| e.to_string()).and_then(|mut o| {
        let dokedy = Instant::now() + CAKANIE + Duration::from_secs(8);
        loop {
            if zrus.load(Ordering::SeqCst) {
                return Err("zrušené".into());
            }
            if let Some(k) = o.hotove() {
                return k.map(|k| Box::new(k) as Box<dyn Kontajner>).map_err(|e| e.to_string());
            }
            if Instant::now() >= dokedy {
                return Err("sieť: rádio sa neozvalo".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    if let (Err(_), Some(p)) = (&vysledok, prud) {
        p.zastav();
    }
    vysledok
}

/// Čo povedať človeku; vnútorný dôvod ani adresa sa neukážu.
fn veta(chyba: &str) -> ChybaZdroja {
    let ma = |t: &str| chyba.contains(t);
    let (text, znova) = if ma("odpovedal 404") || ma("odpovedal 410") {
        ("Rádio na tejto adrese už nie je.", false)
    } else if ma("odmietol") || ma("odpovedal 4") {
        ("Server rádia prehrávanie odmietol.", false)
    } else if ma("formát") || ma("v zozname adresa") {
        ("Na tejto adrese nie je zvuk, ktorý vieme prehrať.", false)
    } else {
        ("Rádio sa neozvalo. Skontroluj internet alebo to skús neskôr.", true)
    };
    ChybaZdroja { text: text.into(), znova }
}

/// Rádio pre prehrávač. `nazov` dostane názov skladby, keď ho rádio posiela.
pub fn otvor(adresa: String, zrus: Arc<AtomicBool>, nazov: HlasenieNazvu) -> Otvor {
    Box::new(move |_| otvor_prud(&adresa, &zrus, Some(nazov.clone())).map_err(|e| veta(&e)))
}

/// Ako dopadlo overenie adresy vlastného rádia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StavAdresy {
    /// v tomto spustení sa neoverovala
    Neznamy,
    Overuje,
    /// hrá; formát zvuku
    Dobra(String),
    /// prečo nehrá
    Zla(String),
}

/// Overovanie adries na pozadí, každá raz na požiadanie.
pub struct Overenie {
    stavy: Arc<Mutex<HashMap<u64, StavAdresy>>>,
    koniec: Arc<AtomicBool>,
    zobud: Arc<dyn Fn() + Send + Sync>,
}

impl std::fmt::Debug for Overenie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Overenie")
    }
}

fn zamok(s: &Mutex<HashMap<u64, StavAdresy>>) -> MutexGuard<'_, HashMap<u64, StavAdresy>> {
    s.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Overenie {
    /// `zobud` sa zavolá po každom výsledku.
    pub fn nove(zobud: Arc<dyn Fn() + Send + Sync>) -> Overenie {
        Overenie { stavy: Arc::default(), koniec: Arc::default(), zobud }
    }

    pub fn stav(&self, id: u64) -> StavAdresy {
        zamok(&self.stavy).get(&id).cloned().unwrap_or(StavAdresy::Neznamy)
    }

    pub fn over(&self, id: u64, adresa: String) {
        if zamok(&self.stavy).insert(id, StavAdresy::Overuje) == Some(StavAdresy::Overuje) {
            return;
        }
        let (stavy, koniec, zobud) = (self.stavy.clone(), self.koniec.clone(), self.zobud.clone());
        let vlakno = std::thread::Builder::new().name("overenie-radia".into()).spawn(move || {
            let stav = match otvor_prud(&adresa, &koniec, None) {
                Ok(k) => {
                    let zvuk = k.stopy().iter().find(|s| s.zvuk.is_some());
                    zvuk.map_or_else(
                        || StavAdresy::Zla(veta("formát").text),
                        |s| StavAdresy::Dobra(s.kodek.meno()),
                    )
                }
                Err(e) => StavAdresy::Zla(veta(&e).text),
            };
            zamok(&stavy).insert(id, stav);
            zobud();
        });
        if vlakno.is_err() {
            zamok(&self.stavy).remove(&id);
        }
    }

    pub fn zabudni(&self, id: u64) {
        zamok(&self.stavy).remove(&id);
    }
}

impl Drop for Overenie {
    fn drop(&mut self) {
        self.koniec.store(true, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    /// Server na 127.0.0.1: na cestu vráti telo, `/radio` posiela ramce MP3 s názvom skladby stále dookola.
    fn server(odpovede: Vec<(&'static str, String)>) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(mut s) = s else { return };
                let odpovede = odpovede.clone();
                std::thread::spawn(move || {
                    let mut r = BufReader::new(s.try_clone().unwrap());
                    let mut prvy = String::new();
                    let _ = r.read_line(&mut prvy);
                    let mut x = String::new();
                    while r.read_line(&mut x).is_ok_and(|n| n > 2) {
                        x.clear();
                    }
                    let cesta = prvy.split(' ').nth(1).unwrap_or_default().to_string();
                    if cesta == "/radio" {
                        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nicy-metaint: 4170\r\n\r\n");
                        let zvuk = crate::hudba::skusky::subory::mp3(&[], 10)[10..].to_vec();
                        let mut meta = b"\x02StreamTitle='Trio - Hmla';".to_vec();
                        meta.resize(33, 0);
                        while s.write_all(&zvuk).and_then(|()| s.write_all(&meta)).is_ok() {}
                        return;
                    }
                    let telo = odpovede.iter().find(|o| o.0 == cesta).map(|o| o.1.clone());
                    let _ = match telo {
                        Some(t) => write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{t}", t.len()),
                        None => write!(s, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n"),
                    };
                });
            }
        });
        port
    }

    #[test]
    fn adresa_od_cloveka() {
        assert_eq!(
            uprav_adresu(" https://radio.example/prud?a=1 ").unwrap(),
            "https://radio.example/prud?a=1"
        );
        assert!(uprav_adresu("HTTP://radio.example").is_ok());
        for zla in [
            "",
            "radio.example",
            "ftp://radio.example",
            "https://",
            "https:///a",
            "http://a b",
            "http://ž.sk",
        ] {
            assert!(uprav_adresu(zla).is_err(), "{zla}");
        }
        let pls = "[playlist]\nNumberOfEntries=1\nFile1=http://a.example/x\nTitle1=X";
        assert_eq!(zo_zoznamu(pls).unwrap(), "http://a.example/x");
        assert_eq!(
            zo_zoznamu("#EXTM3U\n#EXTINF:-1,X\n\nhttps://b.example/y\n").unwrap(),
            "https://b.example/y"
        );
        assert!(zo_zoznamu("<html>").is_none());
    }

    #[test]
    fn overenie_adresy_a_nazov_skladby() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let nikto = l.local_addr().unwrap().port();
        drop(l);
        let port = server(vec![("/text", "<html>nie je rádio</html>".repeat(100))]);
        let a = |c: &str| format!("http://127.0.0.1:{port}{c}");
        let port_zoznamu = server(vec![("/z.pls", format!("File1={}", a("/radio")))]);
        let o = Overenie::nove(Arc::new(|| {}));
        assert_eq!(o.stav(1), StavAdresy::Neznamy);
        o.over(1, a("/radio"));
        o.over(2, format!("http://127.0.0.1:{port_zoznamu}/z.pls"));
        o.over(3, a("/nie-je"));
        o.over(4, a("/text"));
        o.over(5, format!("http://127.0.0.1:{nikto}/"));
        assert_eq!(o.stav(1), StavAdresy::Overuje);
        let od = Instant::now();
        while (1..=5).any(|i| o.stav(i) == StavAdresy::Overuje) {
            assert!(od.elapsed() < Duration::from_secs(40));
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            [o.stav(1), o.stav(2)],
            [StavAdresy::Dobra("MP3".into()), StavAdresy::Dobra("MP3".into())]
        );
        for i in 3..=5 {
            let StavAdresy::Zla(t) = o.stav(i) else { panic!("{i}: {:?}", o.stav(i)) };
            assert!(!t.contains("127.0.0.1") && !t.contains("http"), "{t}");
        }
        // prehrávač dostane kontajner a názov skladby
        let nazov = Arc::new(Mutex::new(None));
        let n = nazov.clone();
        let hlas: HlasenieNazvu = Arc::new(move |t| *n.lock().unwrap() = t.map(String::from));
        let mut k = otvor(a("/radio"), Arc::default(), hlas)(None).unwrap();
        assert!(k.dalsi_paket().unwrap().is_some());
        assert_eq!(nazov.lock().unwrap().as_deref(), Some("Trio - Hmla"));
        let zrusene = otvor(a("/radio"), Arc::new(AtomicBool::new(true)), Arc::new(|_| {}))(None);
        assert!(zrusene.is_err());
    }
}
