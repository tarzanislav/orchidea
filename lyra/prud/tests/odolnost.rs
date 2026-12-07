//! H52 – odolnosť HLS voči krátkemu výpadku siete: zoznam alebo segment, ktorý zlyhá (spojenie zavreté bez
//! odpovede, stav 503, telo prerušené v polovici), sa stiahne znova a prúd pokračuje **bez straty paketov**;
//! falošný prekladač mien, ktorý prvý raz zlyhá dočasne, a trvalá chyba prekladu bez opakovania.
//!
//! Skúšky so sieťou (miestny server TCP na 127.0.0.1) a vláknami vo WebAssembly (WASI) nejdú (`ignore`); skúšky
//! v pamäti áno.

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lyra_prud::{Stahovac, VolbyHls, hls};
use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::kontajner::{self, Kontajner};
use orchidea_media::{Limity, Paket, PametovyZdroj};

#[path = "../../../media/tests/spolocne/mp4.rs"]
mod mp4;

const SEGMENTOV: usize = 8;

/// fMP4: 40 fragmentov po 5 vzoriek (0,2 s); segment = 5 fragmentov = 1 s. Vráti (celý súbor, dĺžka init,
/// segmenty ako (posun, dĺžka) v súbore).
fn fmp4() -> (Vec<u8>, usize, Vec<(usize, usize)>) {
    let d = mp4::fragmentovany_s(40, 300);
    let mut krabice = Vec::new();
    let mut i = 0;
    while i + 8 <= d.len() {
        let n = u32::from_be_bytes(d[i..i + 4].try_into().unwrap()) as usize;
        krabice.push((d[i + 4..i + 8].to_vec(), i..i + n));
        i += n;
    }
    assert_eq!(&krabice[1].0, b"moov");
    let init = krabice[1].1.end;
    let fragmenty: Vec<std::ops::Range<usize>> =
        krabice[2..].chunks(2).map(|p| p[0].1.start..p[1].1.end).collect();
    assert_eq!(fragmenty.len(), 40);
    let segmenty: Vec<(usize, usize)> =
        fragmenty.chunks(5).map(|f| (f[0].start, f[4].end - f[0].start)).collect();
    assert_eq!(segmenty.len(), SEGMENTOV);
    (d, init, segmenty)
}

fn zo_suboru(d: &[u8]) -> Vec<Paket> {
    let mut k = kontajner::otvor(PametovyZdroj::novy(d.to_vec()), Limity::default()).unwrap();
    std::iter::from_fn(|| k.dalsi_paket().unwrap()).collect()
}

/// Pakety do konca (pri čakaní krátko spí).
fn vsetky(k: &mut dyn Kontajner) -> Vec<Paket> {
    let mut v = Vec::new();
    let zaciatok = Instant::now();
    loop {
        match k.dalsi_paket().unwrap() {
            Some(p) => v.push(p),
            None if k.caka_na_udaje() => {
                assert!(zaciatok.elapsed() < Duration::from_secs(60), "zaseklo sa");
                std::thread::sleep(Duration::from_millis(5));
            }
            None => return v,
        }
    }
}

/// Zoznam VOD: init a segmenty ako samostatné súbory, alebo (`byterange`) úseky jedného súboru `film.mp4`.
fn zoznam(init: usize, segmenty: &[(usize, usize)], byterange: bool) -> String {
    let mut t =
        String::from("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:1\n#EXT-X-PLAYLIST-TYPE:VOD\n");
    if byterange {
        t += &format!("#EXT-X-MAP:URI=\"film.mp4\",BYTERANGE=\"{init}@0\"\n");
    } else {
        t += "#EXT-X-MAP:URI=\"init.mp4\"\n";
    }
    for (k, (od, n)) in segmenty.iter().enumerate() {
        if byterange {
            t += &format!("#EXTINF:1.000,\n#EXT-X-BYTERANGE:{n}@{od}\nfilm.mp4\n");
        } else {
            t += &format!("#EXTINF:1.000,\nseg_{k:05}.m4s\n");
        }
    }
    t + "#EXT-X-ENDLIST\n"
}

/// Rýchle opakovanie pre skúšky (odstupy 2, 4, 8, 16 ms).
fn volby() -> VolbyHls {
    VolbyHls { prvy_odstup: Duration::from_millis(2), ..VolbyHls::default() }
}

// ---------------------------------------------------------------------------------------------- v pamäti

/// Server v pamäti: prvé stiahnutie vybraných adries dá polovicu tela a potom chybu „spojenie prerušené“.
struct Pamat {
    subory: HashMap<String, Vec<u8>>,
    prerusit: Mutex<Vec<String>>,
    poziadavky: Mutex<Vec<String>>,
}

/// Čítačka, ktorá po `n` bajtoch vráti chybu (prerušené spojenie).
struct Prerusena(Cursor<Vec<u8>>, usize);

impl Read for Prerusena {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.0.position() as usize >= self.1 {
            return Err(std::io::Error::from(std::io::ErrorKind::ConnectionReset));
        }
        let n = buf.len().min(self.1 - self.0.position() as usize);
        self.0.read(&mut buf[..n])
    }
}

impl Stahovac for Pamat {
    fn stiahni(&self, adresa: &str, rozsah: Option<(u64, u64)>) -> Vysledok<Box<dyn Read + Send>> {
        self.poziadavky.lock().unwrap().push(adresa.to_string());
        let d = self.subory.get(adresa).cloned();
        let d = d.ok_or_else(|| Chyba::VstupVystup("sieť: server odpovedal 404".into()))?;
        let d = match rozsah {
            Some((n, od)) => d[od as usize..(od + n) as usize].to_vec(),
            None => d,
        };
        let mut p = self.prerusit.lock().unwrap();
        if let Some(i) = p.iter().position(|a| a == adresa) {
            p.remove(i);
            let n = d.len() / 2;
            return Ok(Box::new(Prerusena(Cursor::new(d), n)));
        }
        Ok(Box::new(Cursor::new(d)))
    }
}

#[test]
fn prerusene_telo_zoznamu_a_segmentu_v_pamati() {
    let (d, init, segmenty) = fmp4();
    let z = "https://s3.test/hls/1/";
    let mut subory = HashMap::from([
        (format!("{z}index.m3u8"), zoznam(init, &segmenty, false).into_bytes()),
        (format!("{z}init.mp4"), d[..init].to_vec()),
    ]);
    for (k, (od, n)) in segmenty.iter().enumerate() {
        subory.insert(format!("{z}seg_{k:05}.m4s"), d[*od..od + n].to_vec());
    }
    let s = Arc::new(Pamat {
        subory,
        // zoznam, inicializácia a dva segmenty sa prvý raz prerušia v polovici
        prerusit: Mutex::new(
            ["index.m3u8", "init.mp4", "seg_00002.m4s", "seg_00007.m4s"].map(|a| format!("{z}{a}")).to_vec(),
        ),
        poziadavky: Mutex::new(Vec::new()),
    });
    let mut k = hls::otvor(s.clone(), &format!("{z}index.m3u8"), volby()).unwrap();
    assert_eq!(vsetky(&mut k), zo_suboru(&d), "pakety zhodné so súborom aj s polohou – nič sa nestratilo");
    let p = s.poziadavky.lock().unwrap();
    let pocet = |a: &str| p.iter().filter(|x| x.ends_with(a)).count();
    assert_eq!((pocet("index.m3u8"), pocet("init.mp4"), pocet("seg_00002.m4s")), (2, 2, 2));
    assert_eq!((pocet("seg_00001.m4s"), pocet("seg_00007.m4s")), (1, 2));
    assert!(s.prerusit.lock().unwrap().is_empty());
}

#[test]
fn trvale_prerusenie_je_chyba_po_pokusoch() {
    let (d, init, segmenty) = fmp4();
    let z = "https://s3.test/hls/2/";
    let mut subory = HashMap::from([
        (format!("{z}index.m3u8"), zoznam(init, &segmenty, false).into_bytes()),
        (format!("{z}init.mp4"), d[..init].to_vec()),
    ]);
    for (k, (od, n)) in segmenty.iter().enumerate() {
        subory.insert(format!("{z}seg_{k:05}.m4s"), d[*od..od + n].to_vec());
    }
    // segment 3 sa preruší pri každom stiahnutí (1 + 4 opakovania)
    let s = Arc::new(Pamat {
        subory,
        prerusit: Mutex::new(vec![format!("{z}seg_00003.m4s"); 10]),
        poziadavky: Mutex::new(Vec::new()),
    });
    let mut k = hls::otvor(s.clone(), &format!("{z}index.m3u8"), volby()).unwrap();
    let mut chyba = None;
    let zaciatok = Instant::now();
    while zaciatok.elapsed() < Duration::from_secs(30) {
        match k.dalsi_paket() {
            Ok(Some(_)) => {}
            Ok(None) if k.caka_na_udaje() => std::thread::sleep(Duration::from_millis(5)),
            Ok(None) => break,
            Err(e) => {
                chyba = Some(e);
                break;
            }
        }
    }
    assert!(chyba.is_some(), "po minutí pokusov chyba, nie ticho koniec");
    let p = s.poziadavky.lock().unwrap();
    assert_eq!(
        p.iter().filter(|x| x.ends_with("seg_00003.m4s")).count(),
        5,
        "prvé stiahnutie a 4 opakovania"
    );
}

// ---------------------------------------------------------------------------------------------- cez TCP

mod tcp {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream};

    use lyra_prud::KlientHttp;
    use orchidea_siet::http;

    /// Čo server urobí s požiadavkou namiesto riadnej odpovede.
    #[derive(Debug, Clone, Copy)]
    pub enum Porucha {
        /// riadna odpoveď (poradie porúch po požiadavkách)
        Ziadna,
        /// zavrie spojenie bez odpovede
        Zavri,
        /// odpovie stavom bez tela
        Stav(u16),
        /// pošle hlavičku s celou dĺžkou, polovicu tela a zavrie
        Polovica,
    }

    pub struct Server {
        pub port: u16,
        /// (cesta, pole Range)
        pub poziadavky: Arc<Mutex<Vec<(String, String)>>>,
    }

    impl Server {
        pub fn pocet(&self, cesta: &str) -> usize {
            self.poziadavky.lock().unwrap().iter().filter(|(c, _)| c == cesta).count()
        }
    }

    type Poruchy = Arc<Mutex<HashMap<String, Vec<Porucha>>>>;

    fn obsluz(
        mut s: TcpStream,
        subory: &HashMap<String, Vec<u8>>,
        poruchy: &Poruchy,
        z: &Mutex<Vec<(String, String)>>,
    ) {
        let mut r = BufReader::new(s.try_clone().unwrap());
        let mut riadky = Vec::new();
        loop {
            let mut riadok = String::new();
            if r.read_line(&mut riadok).unwrap_or(0) == 0 {
                return;
            }
            let riadok = riadok.trim_end().to_string();
            if riadok.is_empty() {
                break;
            }
            riadky.push(riadok);
        }
        let cesta = riadky[0].split(' ').nth(1).unwrap_or("/").split('?').next().unwrap_or("/").to_string();
        let range = riadky
            .iter()
            .find_map(|r| r.strip_prefix("Range: bytes="))
            .map(str::to_string)
            .unwrap_or_default();
        z.lock().unwrap().push((cesta.clone(), range.clone()));
        let porucha =
            poruchy.lock().unwrap().get_mut(&cesta).and_then(|v| (!v.is_empty()).then(|| v.remove(0)));
        let Some(data) = subory.get(&cesta) else {
            let _ = s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            return;
        };
        match porucha {
            Some(Porucha::Zavri) => return,
            Some(Porucha::Ziadna | Porucha::Polovica) | None => {}
            Some(Porucha::Stav(k)) => {
                let _ = s.write_all(
                    format!("HTTP/1.1 {k} Chyba\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .as_bytes(),
                );
                return;
            }
        }
        // Range: bytes=a-b alebo bytes=a-
        let (stav, telo) = match range.split_once('-') {
            Some((a, b)) => {
                let a: usize = a.parse().unwrap();
                let b: usize = if b.is_empty() {
                    data.len() - 1
                } else {
                    b.parse::<usize>().unwrap().min(data.len() - 1)
                };
                (format!("206 Partial Content\r\nContent-Range: bytes {a}-{b}/{}", data.len()), &data[a..=b])
            }
            None => ("200 OK".to_string(), &data[..]),
        };
        let _ = s.write_all(
            format!("HTTP/1.1 {stav}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", telo.len())
                .as_bytes(),
        );
        let telo = if matches!(porucha, Some(Porucha::Polovica)) { &telo[..telo.len() / 2] } else { telo };
        let _ = s.write_all(telo);
        let _ = s.flush();
    }

    pub fn server(subory: HashMap<String, Vec<u8>>, poruchy: HashMap<String, Vec<Porucha>>) -> Server {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let poziadavky = Arc::new(Mutex::new(Vec::new()));
        let (subory, poruchy, z) = (Arc::new(subory), Arc::new(Mutex::new(poruchy)), poziadavky.clone());
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let (d, p, z) = (subory.clone(), poruchy.clone(), z.clone());
                std::thread::spawn(move || obsluz(s, &d, &p, &z));
            }
        });
        Server { port, poziadavky }
    }

    /// Klient s rýchlym opakovaním (odstupy 5, 10, 20, 40 ms).
    fn klient() -> KlientHttp {
        let mut k = KlientHttp::novy(None);
        k.prvy_odstup = Duration::from_millis(5);
        k
    }

    fn subory_segmentov() -> (Vec<u8>, HashMap<String, Vec<u8>>) {
        let (d, init, segmenty) = fmp4();
        let mut m = HashMap::from([
            ("/hls/index.m3u8".to_string(), zoznam(init, &segmenty, false).into_bytes()),
            ("/hls/init.mp4".to_string(), d[..init].to_vec()),
        ]);
        for (k, (od, n)) in segmenty.iter().enumerate() {
            m.insert(format!("/hls/seg_{k:05}.m4s"), d[*od..od + n].to_vec());
        }
        (d, m)
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn segment_dvakrat_zlyha_prud_pokracuje_bez_straty() {
        let (d, subory) = subory_segmentov();
        let s = server(
            subory,
            HashMap::from([
                ("/hls/index.m3u8".to_string(), vec![Porucha::Zavri]),
                ("/hls/seg_00002.m4s".to_string(), vec![Porucha::Zavri, Porucha::Stav(503)]),
                ("/hls/seg_00005.m4s".to_string(), vec![Porucha::Polovica]),
            ]),
        );
        let pred = orchidea_siet::odolnost::pocitadla();
        let mut k =
            hls::otvor(Arc::new(klient()), &format!("http://127.0.0.1:{}/hls/index.m3u8", s.port), volby())
                .unwrap();
        assert_eq!(vsetky(&mut k), zo_suboru(&d), "pakety zhodné so súborom aj s polohou");
        assert_eq!(s.pocet("/hls/index.m3u8"), 2, "zoznam: zavreté spojenie a nový pokus");
        assert_eq!(s.pocet("/hls/seg_00002.m4s"), 3, "segment 2: zavreté, 503, potom celý");
        assert_eq!(s.pocet("/hls/seg_00005.m4s"), 2, "segment 5: polovica, potom znova");
        assert_eq!(s.pocet("/hls/seg_00001.m4s"), 1);
        // počítadlo procesu (skúšky bežia súbežne – najmenej 4 opakovania z tejto)
        assert!(orchidea_siet::odolnost::pocitadla().od(&pred).opakovani >= 4);
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn byterange_prerusene_telo_pokracuje_od_posledneho_bajtu() {
        let (d, init, segmenty) = fmp4();
        let s = server(
            HashMap::from([
                ("/b/index.m3u8".to_string(), zoznam(init, &segmenty, true).into_bytes()),
                ("/b/film.mp4".to_string(), d.clone()),
            ]),
            // druhá požiadavka na súbor (po inicializácii segment 0) dostane polovicu úseku
            HashMap::from([("/b/film.mp4".to_string(), vec![Porucha::Ziadna, Porucha::Polovica])]),
        );
        let mut k =
            hls::otvor(Arc::new(klient()), &format!("http://127.0.0.1:{}/b/index.m3u8", s.port), volby())
                .unwrap();
        assert_eq!(vsetky(&mut k), zo_suboru(&d));
        let p = s.poziadavky.lock().unwrap();
        let (od, n) = segmenty[0];
        // segment 0 prerušený v polovici → ďalšia požiadavka od posledného prijatého bajtu po koniec úseku
        let polovica = n / 2;
        let ocakavany = format!("{}-{}", od + polovica, od + n - 1);
        assert!(
            p.iter().any(|(c, r)| c == "/b/film.mp4" && *r == ocakavany),
            "pokračovanie od bajtu {ocakavany}: {p:?}"
        );
        assert_eq!(p.len(), 1 + 1 + SEGMENTOV + 1, "zoznam, init, segmenty a jedno pokračovanie");
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn falosny_prekladac_prvy_raz_docasne_zlyha() {
        let (d, subory) = subory_segmentov();
        let s = server(subory, HashMap::new());
        let pokusy = Arc::new(Mutex::new(0u32));
        let p = pokusy.clone();
        let preloz: lyra_prud::http::Prekladac = Box::new(move |_: &str| {
            let mut n = p.lock().unwrap();
            *n += 1;
            if *n == 1 {
                // ako knižnica C musl: server DNS do 5 s neodpovedal (EAI_AGAIN)
                Err(http::Chyba::Spojenie(std::io::Error::other(
                    "failed to lookup address information: Try again",
                )))
            } else {
                Ok(vec![IpAddr::V4(Ipv4Addr::LOCALHOST)])
            }
        });
        let k = klient().s_prekladom(preloz);
        let mut h =
            hls::otvor(Arc::new(k), &format!("http://tv.h52.test:{}/hls/index.m3u8", s.port), volby())
                .unwrap();
        assert_eq!(vsetky(&mut h), zo_suboru(&d));
        assert!(*pokusy.lock().unwrap() >= 2, "prvý preklad zlyhal, ďalší prešiel");
        assert_eq!(s.pocet("/hls/index.m3u8"), 1, "na server prišla len úspešná požiadavka");
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn neexistujuce_meno_bez_opakovania() {
        let pokusy = Arc::new(Mutex::new(0u32));
        let p = pokusy.clone();
        let preloz: lyra_prud::http::Prekladac = Box::new(move |_: &str| {
            *p.lock().unwrap() += 1;
            Err(http::Chyba::Spojenie(std::io::Error::other(
                "failed to lookup address information: Name does not resolve",
            )))
        });
        let zaciatok = Instant::now();
        let e =
            hls::otvor(Arc::new(klient().s_prekladom(preloz)), "http://nie.h52.test/hls/index.m3u8", volby())
                .expect_err("chyba");
        assert!(e.to_string().contains("Name does not resolve"), "{e}");
        assert_eq!(*pokusy.lock().unwrap(), 1, "trvalá chyba (NXDOMAIN) hneď, bez opakovania");
        assert!(zaciatok.elapsed() < Duration::from_secs(2));
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn stav_404_bez_opakovania() {
        let (_, subory) = subory_segmentov();
        let s = server(subory, HashMap::new());
        let e = hls::otvor(Arc::new(klient()), &format!("http://127.0.0.1:{}/hls/nie.m3u8", s.port), volby());
        assert!(e.is_err());
        assert_eq!(s.pocet("/hls/nie.m3u8"), 1, "4xx je trvalá chyba");
    }

    // ------------------------------------------------------------------ H54: trvalé spojenia (bazén)

    /// H54: server s trvalými spojeniami – požiadavky za sebou na jednom spojení (`Content-Length`, bez
    /// `Connection: close`); po `zavriet_po` odpovediach spojenie zavrie bez ohlásenia (ako po čase nečinnosti).
    /// Vráti port, počet spojení a cesty požiadaviek.
    fn server_trvaly(
        subory: HashMap<String, Vec<u8>>,
        zavriet_po: usize,
    ) -> (u16, Arc<std::sync::atomic::AtomicUsize>, Arc<Mutex<Vec<String>>>) {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let (spojeni, cesty) = (Arc::new(AtomicUsize::new(0)), Arc::new(Mutex::new(Vec::new())));
        let (sp, ce, subory) = (spojeni.clone(), cesty.clone(), Arc::new(subory));
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                sp.fetch_add(1, Ordering::SeqCst);
                let (ce, subory) = (ce.clone(), subory.clone());
                std::thread::spawn(move || {
                    let mut r = BufReader::new(s.try_clone().unwrap());
                    let mut s = s;
                    for _ in 0..zavriet_po {
                        let mut prvy = String::new();
                        loop {
                            let mut riadok = String::new();
                            if r.read_line(&mut riadok).unwrap_or(0) == 0 {
                                return;
                            }
                            if riadok.trim_end().is_empty() {
                                break;
                            }
                            if prvy.is_empty() {
                                prvy = riadok;
                            }
                        }
                        let cesta = prvy.split(' ').nth(1).unwrap_or("/").to_string();
                        ce.lock().unwrap().push(cesta.clone());
                        let d = subory.get(&cesta).cloned().unwrap_or_default();
                        let h = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", d.len());
                        if s.write_all(&[h.as_bytes(), &d].concat()).is_err() {
                            return;
                        }
                    }
                });
            }
        });
        (port, spojeni, cesty)
    }

    fn bazen() -> &'static orchidea_siet::bazen::Bazen {
        use orchidea_siet::bazen::{Bazen, NA_HOSTITELA, NECINNOST, SPOLU};
        Box::leak(Box::new(Bazen::novy(NA_HOSTITELA, SPOLU, NECINNOST)))
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn h54_hls_zoznam_a_segmenty_po_jednom_spojeni() {
        let (d, subory) = subory_segmentov();
        let (port, spojeni, cesty) = server_trvaly(subory, usize::MAX);
        let b = bazen();
        let k = klient().s_bazenom(b);
        let mut h =
            hls::otvor(Arc::new(k), &format!("http://127.0.0.1:{port}/hls/index.m3u8"), volby()).unwrap();
        assert_eq!(vsetky(&mut h), zo_suboru(&d));
        assert_eq!(cesty.lock().unwrap().len(), 1 + 1 + SEGMENTOV, "zoznam, init a segmenty");
        assert_eq!(spojeni.load(std::sync::atomic::Ordering::SeqCst), 1, "všetko po jednom spojení");
        assert_eq!((b.stav().nove, b.stav().znova), (1, 1 + SEGMENTOV as u64));
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn h54_obnova_ziveho_zoznamu_na_tom_istom_spojeni() {
        let (_, subory) = subory_segmentov();
        let (port, spojeni, _) = server_trvaly(subory, usize::MAX);
        let k = klient().s_bazenom(bazen());
        let a = format!("http://127.0.0.1:{port}/hls/index.m3u8");
        // obnova zoznamu (živý prúd: po cieľovom trvaní znova) – každé stiahnutie celé
        for _ in 0..5 {
            let mut v = Vec::new();
            Stahovac::stiahni(&k, &a, None).unwrap().read_to_end(&mut v).unwrap();
            assert!(v.starts_with(b"#EXTM3U"));
        }
        assert_eq!(spojeni.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn h54_server_zavrie_necinne_prud_pokracuje() {
        // server zavrie spojenie po každých 3 odpovediach bez ohlásenia – ďalší GET ide na nové (skúška živosti
        // alebo jedno opakovanie), prúd bez straty
        let (d, subory) = subory_segmentov();
        let (port, spojeni, cesty) = server_trvaly(subory, 3);
        let b = bazen();
        let mut h = hls::otvor(
            Arc::new(klient().s_bazenom(b)),
            &format!("http://127.0.0.1:{port}/hls/index.m3u8"),
            volby(),
        )
        .unwrap();
        assert_eq!(vsetky(&mut h), zo_suboru(&d));
        let n = 1 + 1 + SEGMENTOV;
        assert_eq!(cesty.lock().unwrap().len(), n, "žiadna požiadavka dvakrát na server");
        assert_eq!(spojeni.load(std::sync::atomic::Ordering::SeqCst), n.div_ceil(3));
        assert_eq!(b.stav().nove as usize, n.div_ceil(3));
    }
}
