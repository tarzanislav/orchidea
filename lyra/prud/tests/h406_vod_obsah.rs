//! **H406 – filmy a diely IPTV (Xtream VOD), ktorých server namiesto súboru pošle zoznam HLS** ([F] 24. 12., X96:
//! `FILM_ZDROJ prva_odpoved=200 dlzka=nie chunked=ano accept_ranges=- range=neoverene kontajner=?` →
//! `FILM_CHYBA … neznámy formát kontajnera` po 0,6 s, `paketov=0`; živé stanice toho poskytovateľa sú len HLS).
//!
//! Skutočné spojenie TCP s vlastným malým serverom HTTP/1.1 (trvalé spojenie, 302 ako Xtream, telo po kúskoch). Cesta
//! ako u hostiteľa (`tv_obrazovka::prehraj_vod_s_poistkou`): úloha bez servera S3 → priamy prúd; keď skončí chybou
//! [`lyra_prud::s3::NEZNAMY_KONTAJNER`], **najviac jeden** pokus navyše podľa [`lyra_prud::s3::poistka_vod`] – telo
//! `#EXTM3U` → tá istá adresa ako HLS, inak prípona `.m3u8` ako HLS. Pakety sa zhodujú so súborom z pamäte, server
//! nikdy nemá viac ako jedno spojenie naraz (Xtream často dovolí len jedno), do denníka ide najviac 8 B tela a nikdy
//! adresa, meno ani heslo.
//!
//! WebAssembly (WASI) nemá sokety ani vlákna – skúšky len mimo neho.
#![cfg(not(target_family = "wasm"))]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lyra_prud::s3::{NEZNAMY_KONTAJNER, PokusVod, poistka_vod};
use lyra_prud::{KontajnerVoVlakne, VolbyHls, VolbyVlakna};
use orchidea_media::kontajner::{self, Kontajner};
use orchidea_media::stopa::DruhStopy;
use orchidea_media::{Limity, Paket, PametovyZdroj};

#[allow(dead_code, clippy::too_many_arguments)]
#[path = "../../../media/tests/spolocne/ts.rs"]
mod ts;

const ZACIATOK: u64 = 900_000;
const SEGMENTOV: u64 = 3;

/// Segment obrazu `k` (1 s, 25 snímok H.264, prvá IDR) – samostatný MPEG-TS s PAT a PMT.
fn segment_obrazu(k: u64) -> Vec<u8> {
    let mut z = ts::Zapisovac::novy(188);
    z.pat(&[(1, 0x1000)]);
    z.pmt(0x1000, 1, &[], &[(0x1B, 0x100, vec![])]);
    for s in 0..25 {
        let t = ZACIATOK + (k * 25 + s) * 3600;
        z.pes(0x100, 0xE0, Some(t), Some(t), s == 0, &ts::h264(s == 0, 300 + s as usize, s as u8), false);
    }
    z.data
}

/// Segment zvuku `k`: rámce ADTS sekundy `k` (48 kHz, 1024 vzoriek), každý vo vlastnom PES.
fn segment_zvuku(k: u64) -> Vec<u8> {
    let mut z = ts::Zapisovac::novy(188);
    z.pat(&[(1, 0x1000)]);
    z.pmt(0x1000, 1, &[], &[(0x0F, 0x101, vec![])]);
    for f in (k * 48_000).div_ceil(1024)..((k + 1) * 48_000).div_ceil(1024) {
        z.pes(0x101, 0xC0, Some(ZACIATOK + f * 1920), None, true, &ts::adts(200, 0xC5), true);
    }
    z.data
}

/// Mediálny zoznam VOD (3 segmenty po 1 s, `EXT-X-ENDLIST`) s relatívnymi adresami `predpona<k>.ts`.
fn medialny(predpona: &str) -> String {
    let mut t = String::from(
        "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PLAYLIST-TYPE:VOD\n",
    );
    for k in 0..SEGMENTOV {
        t += &format!("#EXTINF:1.000,\n{predpona}{k}.ts\n");
    }
    t + "#EXT-X-ENDLIST\n"
}

/// Hlavný zoznam so zvukovým vydaním (`EXT-X-MEDIA:TYPE=AUDIO` s `URI`, RFC 8216 §4.3.4.1).
fn hlavny() -> String {
    "#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aac\",LANGUAGE=\"sk\",NAME=\"Slovensky\",DEFAULT=YES,\
     AUTOSELECT=YES,URI=\"zvuk/index.m3u8\"\n\
     #EXT-X-STREAM-INF:BANDWIDTH=1500000,CODECS=\"avc1.640028,mp4a.40.2\",AUDIO=\"aac\"\nobraz/index.m3u8\n"
        .into()
}

/// Odpoveď servera na cestu (bez query).
#[derive(Clone)]
enum Odpoved {
    /// 302 na cestu (ten istý server)
    Presmeruj(String),
    /// 200 po kúskoch (`Transfer-Encoding: chunked`) s typom obsahu
    Kusky(&'static str, Vec<u8>),
    /// 200 s `Content-Length`
    Cele(&'static str, Vec<u8>),
}

struct Server {
    port: u16,
    /// cesty požiadaviek (bez query)
    poziadavky: Arc<Mutex<Vec<String>>>,
    /// najviac otvorených spojení naraz
    najviac_naraz: Arc<AtomicUsize>,
}

fn citaj_poziadavku(r: &mut impl BufRead) -> Option<Vec<String>> {
    let mut riadky = Vec::new();
    loop {
        let mut riadok = String::new();
        if r.read_line(&mut riadok).unwrap_or(0) == 0 {
            return None;
        }
        let riadok = riadok.trim_end().to_string();
        if riadok.is_empty() {
            return Some(riadky);
        }
        riadky.push(riadok);
    }
}

fn po_kuskoch(w: &mut impl Write, telo: &[u8]) -> std::io::Result<()> {
    for kus in telo.chunks(97) {
        write!(w, "{:x}\r\n", kus.len())?;
        w.write_all(kus)?;
        w.write_all(b"\r\n")?;
    }
    w.write_all(b"0\r\n\r\n")?;
    w.flush()
}

fn obsluz(s: TcpStream, subory: &HashMap<String, Odpoved>, poziadavky: &Mutex<Vec<String>>) {
    let Ok(c) = s.try_clone() else { return };
    let mut r = BufReader::new(c);
    let mut s = std::io::BufWriter::new(s);
    while let Some(riadky) = citaj_poziadavku(&mut r) {
        let cesta = riadky.first().and_then(|r| r.split(' ').nth(1)).unwrap_or("/");
        let cesta = cesta.split('?').next().unwrap_or("/").to_string();
        poziadavky.lock().unwrap().push(cesta.clone());
        let ok = match subory.get(&cesta) {
            Some(Odpoved::Presmeruj(kam)) => write!(
                s,
                "HTTP/1.1 302 Found\r\nLocation: {kam}?token=tajny_token\r\nContent-Length: 0\r\n\r\n"
            )
            .and_then(|_| s.flush()),
            Some(Odpoved::Kusky(typ, telo)) => {
                write!(s, "HTTP/1.1 200 OK\r\nContent-Type: {typ}\r\nTransfer-Encoding: chunked\r\n\r\n")
                    .and_then(|_| po_kuskoch(&mut s, telo))
            }
            Some(Odpoved::Cele(typ, telo)) => {
                write!(s, "HTTP/1.1 200 OK\r\nContent-Type: {typ}\r\nContent-Length: {}\r\n\r\n", telo.len())
                    .and_then(|_| s.write_all(telo))
                    .and_then(|_| s.flush())
            }
            None => write!(s, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n").and_then(|_| s.flush()),
        };
        if ok.is_err() {
            return;
        }
    }
}

fn server(subory: HashMap<String, Odpoved>) -> Server {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let poziadavky = Arc::new(Mutex::new(Vec::new()));
    let najviac_naraz = Arc::new(AtomicUsize::new(0));
    let (p, n) = (poziadavky.clone(), najviac_naraz.clone());
    let subory = Arc::new(subory);
    let otvorene = Arc::new(AtomicUsize::new(0));
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let (sub, p, n, o) = (subory.clone(), p.clone(), n.clone(), otvorene.clone());
            let teraz = o.fetch_add(1, Ordering::SeqCst) + 1;
            n.fetch_max(teraz, Ordering::SeqCst);
            std::thread::spawn(move || {
                obsluz(s, &sub, &p);
                o.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
    Server { port, poziadavky, najviac_naraz }
}

/// Úloha ako z `VlaknoIptv::uloha_vod` (bez servera S3, priamy prúd podľa prípony).
fn uloha(adresa: String) -> lyra_prud::UlohaS3 {
    lyra_prud::UlohaS3 {
        hls: lyra_prud::s3::je_adresa_hls(&adresa),
        adresa,
        dlzka_ms: Some(3000),
        pokracovat_ms: None,
        posun_prudu_ms: None,
        useky: Vec::new(),
        dalsi_diel: false,
        popis: lyra_prud::PopisUlohy::default(),
        velkost_titulkov: 1,
        inteligentne_titulky: true,
        dalsi_automaticky: true,
        pozeras_este: false,
        adresa_suboru: None,
        bez_servera: true,
    }
}

fn hotove(o: &mut lyra_prud::OtvorenyPlan) -> orchidea_jadro::Vysledok<KontajnerVoVlakne> {
    let zaciatok = Instant::now();
    loop {
        if let Some(k) = o.otvaranie.hotove() {
            return k;
        }
        assert!(zaciatok.elapsed() < Duration::from_secs(60), "otváranie trvá");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Výsledok cesty hostiteľa: kontajner (alebo text `FILM_CHYBA`), riadky denníka, pokus navyše.
struct Beh {
    kontajner: Result<KontajnerVoVlakne, String>,
    riadky: Vec<String>,
    pokus: Option<PokusVod>,
}

/// Ako hostiteľ filmu IPTV: priamy prúd (alebo HLS podľa prípony); pri nerozpoznanom kontajneri najviac jeden pokus
/// navyše podľa poistky. Prvý prehrávač skončí (zahodí sa) pred druhým – ako dva procesy za sebou.
fn prehraj(u: &lyra_prud::UlohaS3) -> Beh {
    let mut riadky = Vec::new();
    let mut pokus = None;
    let mut u = u.clone();
    for kolo in 0..2 {
        let mut o = lyra_prud::otvor_ulohu(&u, None, VolbyVlakna::default(), VolbyHls::default()).unwrap();
        let r = hotove(&mut o);
        if let Some(z) = o.riadok_zdroja() {
            riadky.push(z);
        }
        match r {
            Ok(k) => return Beh { kontajner: Ok(k), riadky, pokus },
            Err(e) => {
                let chyba = format!("FILM_CHYBA S3: S3: {e}");
                riadky.push(chyba.clone());
                drop(o);
                match poistka_vod(&u, &chyba) {
                    Some((n, p)) if kolo == 0 => {
                        riadky.push(format!("FILM_POKUS pokus={} hls=ano", p.slovo()));
                        pokus = Some(p);
                        u = n;
                    }
                    _ => return Beh { kontajner: Err(chyba), riadky, pokus },
                }
            }
        }
    }
    unreachable!("najviac dva behy")
}

fn vsetky(k: &mut dyn Kontajner) -> Vec<Paket> {
    let mut v = Vec::new();
    let zaciatok = Instant::now();
    loop {
        match k.dalsi_paket().unwrap() {
            Some(p) => v.push(p),
            None if k.caka_na_udaje() => {
                assert!(zaciatok.elapsed() < Duration::from_secs(60), "čítanie sa zaseklo");
                std::thread::sleep(Duration::from_millis(1));
            }
            None => return v,
        }
    }
}

/// Čas zobrazenia, dekódovania, kľúčový a dáta (bez polohy v prúde a príznaku prerušenia – HLS ich má iné).
type Obsah = (Option<i64>, Option<i64>, bool, Vec<u8>);

fn obsah(v: &[Paket], stopa: usize) -> Vec<Obsah> {
    v.iter().filter(|p| p.stopa == stopa).map(|p| (p.pts, p.dts, p.klucovy, p.data.to_vec())).collect()
}

/// Pakety obrazu súboru z pamäte (všetky segmenty za sebou).
fn obraz_zo_suboru() -> Vec<Obsah> {
    let d: Vec<u8> = (0..SEGMENTOV).flat_map(segment_obrazu).collect();
    let mut k = kontajner::otvor(PametovyZdroj::novy(d), Limity::default()).unwrap();
    let i = k.stopy().iter().position(|s| s.druh == DruhStopy::Video).unwrap();
    obsah(&vsetky(k.as_mut()), i)
}

fn bez_tajomstiev(r: &str, port: u16) {
    for zakazane in
        ["tajne_meno", "tajne_heslo", "tajny_token", "127.0.0.1", "movie", "series", "cdn", &port.to_string()]
    {
        assert!(!r.contains(zakazane), "„{zakazane}“ v {r}");
    }
}

fn adresa(port: u16, druh: &str, meno: &str) -> String {
    format!("http://127.0.0.1:{port}/{druh}/tajne_meno/tajne_heslo/{meno}")
}

/// **H406 bod 2 (obsah HLS):** `/movie/…/1.mp4` → 302 → 200 po kúskoch so zoznamom HLS (BOM a prázdne riadky pred
/// `#EXTM3U`, 3 segmenty TS, `EXT-X-ENDLIST`). Prvý beh: `FILM_ZDROJ … kontajner=? pripona=mp4 typ=… presmerovane=ano`
/// a chyba `druh=hls`; pokus `obsah_hls` (tá istá adresa ako HLS) hrá – pakety ako súbor, segmenty z cesty po
/// presmerovaní, server nikdy viac ako jedno spojenie naraz.
#[test]
fn h406_zoznam_hls_v_tele_filmu() {
    let mut zoznam = vec![0xEF, 0xBB, 0xBF];
    zoznam.extend_from_slice(b"\r\n\n");
    zoznam.extend_from_slice(medialny("s").as_bytes());
    let mut m = HashMap::from([
        ("/movie/tajne_meno/tajne_heslo/1.mp4".to_string(), Odpoved::Presmeruj("/cdn/abc/1.mp4".into())),
        ("/cdn/abc/1.mp4".to_string(), Odpoved::Kusky("application/x-mpegURL; charset=utf-8", zoznam)),
    ]);
    for k in 0..SEGMENTOV {
        m.insert(format!("/cdn/abc/s{k}.ts"), Odpoved::Cele("video/mp2t", segment_obrazu(k)));
    }
    let s = server(m);
    let b = prehraj(&uloha(adresa(s.port, "movie", "1.mp4")));
    let r = &b.riadky;
    assert!(
        r[0].starts_with("FILM_ZDROJ prva_odpoved=200 dlzka=nie chunked=ano accept_ranges=- range="),
        "{r:?}"
    );
    assert!(r[0].ends_with(" kontajner=? pripona=mp4 typ=application/x-mpegurl presmerovane=ano"), "{r:?}");
    assert!(r[1].contains(NEZNAMY_KONTAJNER) && r[1].contains("druh=hls zaciatok=efbbbf0d0a0a2345"), "{r:?}");
    assert_eq!(r[2], "FILM_POKUS pokus=obsah_hls hls=ano");
    assert_eq!(r.len(), 3, "HLS bez riadka FILM_ZDROJ: {r:?}");
    for x in r {
        bez_tajomstiev(x, s.port);
    }
    assert_eq!(b.pokus, Some(PokusVod::ObsahHls));
    let mut k = b.kontajner.unwrap_or_else(|e| panic!("pokus HLS nehral: {e}"));
    let i = k.stopy().iter().position(|t| t.druh == DruhStopy::Video).expect("obraz");
    assert!(obsah(&vsetky(&mut k), i) == obraz_zo_suboru(), "pakety obrazu ako súbor");
    let p = s.poziadavky.lock().unwrap().clone();
    assert_eq!(p.iter().filter(|x| x.starts_with("/movie/")).count(), 2, "priamo a HLS: {p:?}");
    assert!(p.contains(&"/cdn/abc/s2.ts".to_string()), "segmenty z cesty po presmerovaní: {p:?}");
    assert!(!p.iter().any(|x| x.ends_with(".m3u8")), "pokus s príponou nebol treba: {p:?}");
    assert_eq!(s.najviac_naraz.load(Ordering::SeqCst), 1, "najviac jedno spojenie naraz: {p:?}");
}

/// **H406 bod 2:** telo je **hlavný zoznam** so zvukovým vydaním – pokus `obsah_hls` hrá obraz aj zvuk.
#[test]
fn h406_hlavny_zoznam_so_zvukom_v_tele() {
    let mut m = HashMap::from([
        ("/series/tajne_meno/tajne_heslo/77.mkv".to_string(), Odpoved::Kusky("text/plain", hlavny().into())),
        (
            "/series/tajne_meno/tajne_heslo/obraz/index.m3u8".to_string(),
            Odpoved::Cele("text/plain", medialny("o").into()),
        ),
        (
            "/series/tajne_meno/tajne_heslo/zvuk/index.m3u8".to_string(),
            Odpoved::Cele("text/plain", medialny("z").into()),
        ),
    ]);
    for k in 0..SEGMENTOV {
        m.insert(
            format!("/series/tajne_meno/tajne_heslo/obraz/o{k}.ts"),
            Odpoved::Cele("video/mp2t", segment_obrazu(k)),
        );
        m.insert(
            format!("/series/tajne_meno/tajne_heslo/zvuk/z{k}.ts"),
            Odpoved::Cele("video/mp2t", segment_zvuku(k)),
        );
    }
    let s = server(m);
    let b = prehraj(&uloha(adresa(s.port, "series", "77.mkv")));
    assert!(
        b.riadky[0].ends_with(" kontajner=? pripona=mkv typ=text/plain presmerovane=nie"),
        "{:?}",
        b.riadky
    );
    assert_eq!(b.pokus, Some(PokusVod::ObsahHls), "{:?}", b.riadky);
    let mut k = b.kontajner.unwrap_or_else(|e| panic!("hlavný zoznam nehral: {e}"));
    let v = k.stopy().iter().position(|t| t.druh == DruhStopy::Video).expect("obraz");
    let a = k.stopy().iter().position(|t| t.druh == DruhStopy::Zvuk).expect("zvuk zo zvukového vydania");
    let pakety = vsetky(&mut k);
    assert!(obsah(&pakety, v) == obraz_zo_suboru(), "pakety obrazu ako súbor");
    assert!(obsah(&pakety, a).len() >= 140, "rámce zvuku: {}", obsah(&pakety, a).len());
}

/// **H406 bod 2 (prípona `.m3u8`):** `/movie/…/1.mkv` pošle krátke telo (nie kontajner, nie zoznam) – pokus
/// `pripona_m3u8` (`/movie/…/1.m3u8`) hrá; presne dve adresy filmu, žiadny tretí pokus.
#[test]
fn h406_kratke_telo_potom_pripona_m3u8() {
    let mut m = HashMap::from([
        (
            "/movie/tajne_meno/tajne_heslo/1.mkv".to_string(),
            Odpoved::Kusky("text/html", b"Not here".to_vec()),
        ),
        (
            "/movie/tajne_meno/tajne_heslo/1.m3u8".to_string(),
            Odpoved::Kusky("application/vnd.apple.mpegurl", medialny("s").into()),
        ),
    ]);
    for k in 0..SEGMENTOV {
        m.insert(
            format!("/movie/tajne_meno/tajne_heslo/s{k}.ts"),
            Odpoved::Cele("video/mp2t", segment_obrazu(k)),
        );
    }
    let s = server(m);
    let b = prehraj(&uloha(adresa(s.port, "movie", "1.mkv")));
    assert!(b.riadky[1].contains("druh=text "), "{:?}", b.riadky);
    assert_eq!(b.riadky[2], "FILM_POKUS pokus=pripona_m3u8 hls=ano");
    assert_eq!(b.pokus, Some(PokusVod::PriponaM3u8));
    let mut k = b.kontajner.unwrap_or_else(|e| panic!("pokus .m3u8 nehral: {e}"));
    let i = k.stopy().iter().position(|t| t.druh == DruhStopy::Video).expect("obraz");
    assert!(obsah(&vsetky(&mut k), i) == obraz_zo_suboru(), "pakety obrazu ako súbor");
    let p = s.poziadavky.lock().unwrap().clone();
    let filmu: Vec<&String> = p.iter().filter(|x| x.contains("/1.")).collect();
    assert_eq!(
        filmu,
        ["/movie/tajne_meno/tajne_heslo/1.mkv", "/movie/tajne_meno/tajne_heslo/1.m3u8"],
        "{p:?}"
    );
    assert_eq!(s.najviac_naraz.load(Ordering::SeqCst), 1, "najviac jedno spojenie naraz: {p:?}");
}

/// **H406:** prázdne telo (`0\r\n\r\n`) → `druh=prazdne`; pokus `.m3u8` tiež nič (404) → jasná chyba po dvoch
/// adresách, bez tretieho pokusu.
#[test]
fn h406_prazdne_telo() {
    let s = server(HashMap::from([(
        "/movie/tajne_meno/tajne_heslo/5.mp4".to_string(),
        Odpoved::Kusky("video/mp4", Vec::new()),
    )]));
    let b = prehraj(&uloha(adresa(s.port, "movie", "5.mp4")));
    assert!(b.riadky[1].contains("druh=prazdne zaciatok=-"), "{:?}", b.riadky);
    assert_eq!(b.riadky[2], "FILM_POKUS pokus=pripona_m3u8 hls=ano");
    let Err(e) = b.kontajner else { panic!("prázdne telo hralo") };
    bez_tajomstiev(&e, s.port);
    let p = s.poziadavky.lock().unwrap().clone();
    assert_eq!(p, ["/movie/tajne_meno/tajne_heslo/5.mp4", "/movie/tajne_meno/tajne_heslo/5.m3u8"], "{p:?}");
}

/// **H406:** odpoveď JSON (odmietnutie s heslom v tele) a HTML – do denníka najviac 8 B tela (16 šestnástkových
/// číslic), nikdy meno, heslo ani adresa.
#[test]
fn h406_json_a_html_do_dennika_len_8_bajtov() {
    for (telo, druh) in [
        (br#"{"user_info":{"username":"tajne_meno","password":"tajne_heslo","auth":0}}"#.to_vec(), "json"),
        (b"<!DOCTYPE html><html><body>tajne_meno: Max connections reached</body></html>".to_vec(), "html"),
    ] {
        let s = server(HashMap::from([(
            "/movie/tajne_meno/tajne_heslo/9.mkv".to_string(),
            Odpoved::Cele("text/html", telo),
        )]));
        let b = prehraj(&uloha(adresa(s.port, "movie", "9.mkv")));
        let chyba = &b.riadky[1];
        assert!(chyba.contains(&format!("druh={druh} zaciatok=")), "{chyba}");
        let hex = chyba.split("zaciatok=").nth(1).and_then(|z| z.split_whitespace().next()).unwrap();
        assert_eq!(hex.len(), 16, "najviac 8 B: {chyba}");
        assert!(
            b.riadky[0].ends_with(" kontajner=? pripona=mkv typ=text/html presmerovane=nie"),
            "{:?}",
            b.riadky
        );
        for r in &b.riadky {
            bez_tajomstiev(r, s.port);
        }
        if let Err(e) = &b.kontajner {
            bez_tajomstiev(e, s.port);
        }
    }
}

/// **H406 bod 1:** adresa s príponou `.m3u8` sa otvorí ako HLS hneď (bez pokusu o priamy prúd a bez poistky).
#[test]
fn h406_pripona_m3u8_hned_hls() {
    let mut m = HashMap::from([(
        "/movie/tajne_meno/tajne_heslo/3.m3u8".to_string(),
        Odpoved::Cele("application/vnd.apple.mpegurl", medialny("s").into()),
    )]);
    for k in 0..SEGMENTOV {
        m.insert(
            format!("/movie/tajne_meno/tajne_heslo/s{k}.ts"),
            Odpoved::Cele("video/mp2t", segment_obrazu(k)),
        );
    }
    let s = server(m);
    let u = uloha(adresa(s.port, "movie", "3.m3u8"));
    assert!(u.hls, "prípona m3u8 → HLS");
    let b = prehraj(&u);
    assert!(b.riadky.is_empty(), "{:?}", b.riadky);
    assert_eq!(b.pokus, None);
    let mut k = b.kontajner.unwrap_or_else(|e| panic!("HLS nehral: {e}"));
    let i = k.stopy().iter().position(|t| t.druh == DruhStopy::Video).expect("obraz");
    assert!(obsah(&vsetky(&mut k), i) == obraz_zo_suboru());
    let p = s.poziadavky.lock().unwrap().clone();
    assert_eq!(p.iter().filter(|x| x.contains("/3.")).count(), 1, "{p:?}");
}
