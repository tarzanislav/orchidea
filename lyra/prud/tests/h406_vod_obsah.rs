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
//! **H408 – film IPTV cez HLS bez zvuku a v nízkej kvalite** ([F] 24. 12., X96: film s príponou `m3u8` hral obraz
//! 1280 × 720 bez zvuku, prehrávač neponúkal žiadnu voľbu zvuku, čierna skrinka o zvuku nič). Tá istá cesta ako
//! prehrávač filmu bez servera (`otvor_ulohu_so_zvukom` s voľbou zvuku a hranicami filmu): zvukové vydanie
//! hlavného zoznamu podľa jazykov krabičky, `DEFAULT=YES`, poradia; záložné vydanie, keď sa vybraté neotvorí;
//! variant bez skupiny zvuku; zvuk v tom istom MPEG-TS (stopa podľa jazyka len z hrateľných); zvuk až za prvým
//! mebibajtom segmentu; najvyšší variant, ktorý krabička dekóduje, v strope voľby „Kvalita filmov“.
//!
//! WebAssembly (WASI) nemá sokety ani vlákna – skúšky len mimo neho.
#![cfg(not(target_family = "wasm"))]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lyra_prud::s3::{
    NEZNAMY_KONTAJNER, PokusVod, ZmenaCestyVod, poistka_vod, prva_uloha_vod, spatna_cesta_vod,
};
use lyra_prud::{DruhVyberu, KontajnerVoVlakne, VolbaZvuku, VolbyHls, VolbyVlakna, VyberZvuku};
use orchidea_media::hls::{HranicaObrazu, HraniceFilmu};
use orchidea_media::kontajner::{self, Kontajner};
use orchidea_media::stopa::DruhStopy;
use orchidea_media::{Kodek, Limity, Paket, PametovyZdroj};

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
    segment_zvuku_s(k, 0xC5)
}

/// Ako [`segment_zvuku`] s výplňou rámcov `v` (podľa nej sa pozná jazyk vydania).
fn segment_zvuku_s(k: u64, v: u8) -> Vec<u8> {
    let mut z = ts::Zapisovac::novy(188);
    z.pat(&[(1, 0x1000)]);
    z.pmt(0x1000, 1, &[], &[(0x0F, 0x101, vec![])]);
    for f in (k * 48_000).div_ceil(1024)..((k + 1) * 48_000).div_ceil(1024) {
        z.pes(0x101, 0xC0, Some(ZACIATOK + f * 1920), None, true, &ts::adts(200, v), true);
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
        predosly_diel: false,
        adresa_suboru: None,
        bez_servera: true,
        vyber: lyra_prud::s3::VyberBezServera::default(),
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

// ------------------------------------------------------------------ H413: spätná cesta zapamätanej poistky

/// Ako hostiteľ (`tv_obrazovka::prehraj_vod_s_poistkou`) so zapamätanou cestou servera: prvý beh ňou; keď skončí
/// chybou, **jeden** priamy beh (bez poistky) a cesta sa zabudne. Bez zapamätanej cesty ako [`prehraj`].
fn prehraj_so_zapamatanou(
    priama: &lyra_prud::UlohaS3,
    cesta: Option<PokusVod>,
) -> (Beh, Option<ZmenaCestyVod>) {
    let (prva, cesta) = prva_uloha_vod(priama, cesta);
    let Some(c) = cesta else {
        let b = prehraj(priama);
        let z = b.pokus.filter(|_| b.kontajner.is_ok()).map(ZmenaCestyVod::Zapamataj);
        return (b, z);
    };
    let mut riadky = vec![format!("FILM_POKUS pokus={} zapamatana=ano hls=ano", c.slovo())];
    let mut o = lyra_prud::otvor_ulohu(&prva, None, VolbyVlakna::default(), VolbyHls::default()).unwrap();
    let r = hotove(&mut o);
    riadky.extend(o.riadok_zdroja());
    let chyba = match r {
        Ok(k) => return (Beh { kontajner: Ok(k), riadky, pokus: None }, None),
        Err(e) => format!("FILM_CHYBA S3: S3: {e}"),
    };
    riadky.push(chyba.clone());
    drop(o);
    let u = spatna_cesta_vod(priama, Some(c), &chyba).expect("spätná cesta po chybe zapamätanej cesty");
    riadky.push(format!("FILM_POKUS pokus=priamo zapamatana={} hls=nie", c.slovo()));
    let mut o = lyra_prud::otvor_ulohu(&u, None, VolbyVlakna::default(), VolbyHls::default()).unwrap();
    let r = hotove(&mut o);
    riadky.extend(o.riadok_zdroja());
    let kontajner = r.map_err(|e| format!("FILM_CHYBA S3: S3: {e}"));
    if let Err(e) = &kontajner {
        riadky.push(e.clone());
        // priamy beh už poistku ani spätnú cestu nedostane (najviac dva behy na film)
        assert_eq!(spatna_cesta_vod(&u, None, e), None);
    }
    riadky.push(format!(
        "FILM_POKUS pokus=priamo vysledok={} cesta={}=zabudnuta",
        if kontajner.is_ok() { "hra" } else { "chyba" },
        c.slovo()
    ));
    (Beh { kontajner, riadky, pokus: None }, Some(ZmenaCestyVod::Zabudni))
}

/// **H413 (kontrola Fable 24. 12., nález 3):** server si zapamätal cestu `pripona_m3u8`, poskytovateľ ju potom zrušil
/// (`.m3u8` → 404) a súbor posiela priamo (MPEG-TS). Zapamätaná cesta zlyhá → jeden priamy beh hrá → cesta
/// zabudnutá; ďalší film už ide priamo (žiadna zapamätaná cesta, žiadny pokus navyše). Presne dve adresy na prvý
/// film (nikdy viac ako jedno spojenie naraz), jedna na druhý; v denníku nič tajné.
#[test]
fn h413_zapamatana_cesta_zlyha_priamy_pokus_zabudne() {
    let subor: Vec<u8> = (0..SEGMENTOV).flat_map(segment_obrazu).collect();
    let s = server(HashMap::from([(
        "/movie/tajne_meno/tajne_heslo/1.ts".to_string(),
        Odpoved::Cele("video/mp2t", subor.clone()),
    )]));
    let mut zapamatana = Some(PokusVod::PriponaM3u8);
    let (b, z) = prehraj_so_zapamatanou(&uloha(adresa(s.port, "movie", "1.ts")), zapamatana);
    assert_eq!(z, Some(ZmenaCestyVod::Zabudni), "{:?}", b.riadky);
    let r = &b.riadky;
    assert_eq!(r[0], "FILM_POKUS pokus=pripona_m3u8 zapamatana=ano hls=ano");
    assert!(r.iter().any(|x| x.starts_with("FILM_CHYBA") && x.contains("404")), "{r:?}");
    assert!(r.contains(&"FILM_POKUS pokus=priamo zapamatana=pripona_m3u8 hls=nie".to_string()), "{r:?}");
    assert_eq!(r.last().unwrap(), "FILM_POKUS pokus=priamo vysledok=hra cesta=pripona_m3u8=zabudnuta");
    for x in r {
        bez_tajomstiev(x, s.port);
    }
    let mut k = b.kontajner.unwrap_or_else(|e| panic!("priamy beh nehral: {e}"));
    let i = k.stopy().iter().position(|t| t.druh == DruhStopy::Video).expect("obraz");
    assert!(obsah(&vsetky(&mut k), i) == obraz_zo_suboru(), "pakety obrazu ako súbor");
    drop(k);
    let p = s.poziadavky.lock().unwrap().clone();
    assert_eq!(p, ["/movie/tajne_meno/tajne_heslo/1.m3u8", "/movie/tajne_meno/tajne_heslo/1.ts"], "{p:?}");
    assert_eq!(s.najviac_naraz.load(Ordering::SeqCst), 1, "najviac jedno spojenie naraz: {p:?}");
    // vlákno IPTV cestu zabudne – ďalší film priamo, bez pokusu navyše (vlastný server: u hostiteľa je prvý
    // prehrávač samostatný proces, ktorého spojenia sa zavrú s ním)
    if z == Some(ZmenaCestyVod::Zabudni) {
        zapamatana = None;
    }
    let s2 = server(HashMap::from([(
        "/movie/tajne_meno/tajne_heslo/2.ts".to_string(),
        Odpoved::Cele("video/mp2t", subor),
    )]));
    let (b2, z2) = prehraj_so_zapamatanou(&uloha(adresa(s2.port, "movie", "2.ts")), zapamatana);
    assert!(b2.kontajner.is_ok(), "{:?}", b2.riadky);
    assert_eq!((b2.pokus, z2), (None, None));
    assert!(b2.riadky.iter().all(|x| !x.starts_with("FILM_POKUS")), "{:?}", b2.riadky);
    let p = s2.poziadavky.lock().unwrap().clone();
    assert_eq!(p, ["/movie/tajne_meno/tajne_heslo/2.ts"], "{p:?}");
}

/// **H413:** zapamätaná cesta zlyhá aj priamy beh zlyhá (poskytovateľ nič nepošle) – po dvoch adresách jasná chyba,
/// žiadny tretí pokus (ani poistka priameho behu), cesta zabudnutá.
#[test]
fn h413_zapamatana_aj_priama_zlyhaju_bez_tretieho_pokusu() {
    let s = server(HashMap::from([(
        "/series/tajne_meno/tajne_heslo/7.mkv".to_string(),
        Odpoved::Kusky("text/html", b"Not here".to_vec()),
    )]));
    let zaciatok = Instant::now();
    let (b, z) = prehraj_so_zapamatanou(&uloha(adresa(s.port, "series", "7.mkv")), Some(PokusVod::ObsahHls));
    assert_eq!(z, Some(ZmenaCestyVod::Zabudni));
    let Err(e) = &b.kontajner else { panic!("nemalo hrať") };
    bez_tajomstiev(e, s.port);
    assert_eq!(b.riadky.last().unwrap(), "FILM_POKUS pokus=priamo vysledok=chyba cesta=obsah_hls=zabudnuta");
    let p = s.poziadavky.lock().unwrap().clone();
    assert_eq!(p, ["/series/tajne_meno/tajne_heslo/7.mkv", "/series/tajne_meno/tajne_heslo/7.mkv"], "{p:?}");
    assert!(
        zaciatok.elapsed() < Duration::from_secs(5),
        "spätná cesta bez zdržania: {:?}",
        zaciatok.elapsed()
    );
}

// ------------------------------------------------------------------ H408: zvuk a variant filmu bez servera

/// Výplň rámcov zvuku podľa jazyka vydania alebo stopy.
const CS: u8 = 0xC5;
const HU: u8 = 0x48;
const EN: u8 = 0xE7;

/// Televízor so stereo LPCM (ako 02 X96) – jadro prehrávania otvorí zvuk vlastným dekodérom.
fn tv_stereo() -> orchidea_media::r5::SchopnostiHdmi {
    use orchidea_media::r5::FormatVzoriekHdmi;
    orchidea_media::r5::SchopnostiHdmi {
        formaty: vec![FormatVzoriekHdmi::S32Le, FormatVzoriekHdmi::S16Le],
        max_kanalov: 2,
        frekvencie: vec![44_100, 48_000],
        max_bitov: 24,
        priechod_ac3: false,
        priechod_eac3: false,
        oneskorenie_tv_ns: None,
    }
}

/// Hranice krabičky ako X96: H.264 do 1080p 8 b, HEVC do 4K 10 b; strop podľa voľby „Kvalita filmov“.
fn hranice(kvalita_4k: bool) -> HraniceFilmu {
    HraniceFilmu {
        obraz: vec![
            HranicaObrazu { kodek: Kodek::H264, sirka: 1920, vyska: 1080, bitov: 8 },
            HranicaObrazu { kodek: Kodek::Hevc, sirka: 3840, vyska: 2160, bitov: 10 },
        ],
        zvuk: vec![Kodek::Aac, Kodek::Ac3],
        strop: if kvalita_4k { (3840, 2160) } else { (1920, 1080) },
    }
}

/// Film otvorený ako v prehrávači filmu IPTV: kontajner, voľba zvuku (čo sa vybralo) a riadky záznamu HLS.
struct Film {
    k: KontajnerVoVlakne,
    volba: Arc<VolbaZvuku>,
    riadky: Vec<String>,
}

/// Ako prehrávač filmu bez servera (`FilmS3::otvor`): úloha HLS s poradím jazykov krabičky, voľba zvuku aj pri HLS
/// a (ak sú) hranice filmu pre výber variantu.
fn otvor_film(adresa: String, poradie: &[&str], film: Option<HraniceFilmu>) -> Film {
    let mut u = uloha(adresa);
    assert!(u.hls && u.bez_servera, "film IPTV s príponou m3u8");
    u.vyber.poradie_jazykov = poradie.iter().map(|j| j.to_string()).collect();
    let volba = VolbaZvuku::s_poradim(None, &u.vyber.poradie_jazykov);
    let riadky = Arc::new(Mutex::new(Vec::<String>::new()));
    let r = riadky.clone();
    let volby = VolbyHls {
        hlasenie: Some(Arc::new(move |t: &str| r.lock().unwrap().push(t.into()))),
        film,
        ..VolbyHls::default()
    };
    let mut o =
        lyra_prud::s3::otvor_ulohu_so_zvukom(&u, None, VolbyVlakna::default(), volby, Some(volba.clone()))
            .unwrap();
    let k = hotove(&mut o).unwrap_or_else(|e| panic!("film sa neotvoril: {e}"));
    let riadky = riadky.lock().unwrap().clone();
    Film { k, volba, riadky }
}

/// Hlavný zoznam filmu: zvukové vydania skupiny `aac` (jazyk, `DEFAULT`, cesta zoznamu – `None` = zvuk vo variante)
/// a jeden variant 720p so skupinou `skupina_variantu` (`None` = variant skupinu neuvádza).
fn hlavny_s_vydaniami(vydania: &[(&str, bool, Option<&str>)], skupina_variantu: Option<&str>) -> String {
    let mut t = String::from("#EXTM3U\n#EXT-X-VERSION:4\n");
    for (jazyk, predvolene, cesta) in vydania {
        t += &format!(
            "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aac\",LANGUAGE=\"{jazyk}\",NAME=\"Zvuk {jazyk}\",DEFAULT={},\
             AUTOSELECT=YES{}\n",
            if *predvolene { "YES" } else { "NO" },
            cesta.map_or(String::new(), |c| format!(",URI=\"{c}\""))
        );
    }
    let skupina = skupina_variantu.map_or(String::new(), |g| format!(",AUDIO=\"{g}\""));
    t + &format!(
        "#EXT-X-STREAM-INF:BANDWIDTH=2500000,RESOLUTION=1280x720,CODECS=\"avc1.64001f,mp4a.40.2\"{skupina}\n\
         obraz/index.m3u8\n"
    )
}

const KOREN: &str = "/movie/tajne_meno/tajne_heslo/";
const TYP_ZOZNAMU: &str = "application/vnd.apple.mpegurl";

/// Súbory filmu `/movie/…/7.m3u8`: hlavný zoznam, obraz v `obraz/` (segmenty `obraz`) a zvukové vydania v priečinku
/// jazyka (výplň rámcov podľa jazyka). Vydanie, ktoré tu nie je, server nemá (404).
fn film_s_vydaniami(
    hlavny: String,
    obraz: &dyn Fn(u64) -> Vec<u8>,
    vydania: &[(&str, u8)],
) -> HashMap<String, Odpoved> {
    let mut m = HashMap::from([
        (format!("{KOREN}7.m3u8"), Odpoved::Cele(TYP_ZOZNAMU, hlavny.into())),
        (format!("{KOREN}obraz/index.m3u8"), Odpoved::Cele(TYP_ZOZNAMU, medialny("o").into())),
    ]);
    for k in 0..SEGMENTOV {
        m.insert(format!("{KOREN}obraz/o{k}.ts"), Odpoved::Cele("video/mp2t", obraz(k)));
    }
    for (jazyk, v) in vydania {
        m.insert(format!("{KOREN}{jazyk}/index.m3u8"), Odpoved::Cele(TYP_ZOZNAMU, medialny("z").into()));
        for k in 0..SEGMENTOV {
            m.insert(format!("{KOREN}{jazyk}/z{k}.ts"), Odpoved::Cele("video/mp2t", segment_zvuku_s(k, *v)));
        }
    }
    m
}

/// Segment `k` s obrazom aj zvukom v tom istom MPEG-TS: stopy zvuku (typ toku, PID, jazyk ISO 639-2, výplň) –
/// typ 0x0F = AAC (ADTS), 0x82 = DTS (prehrávač naň dekodér nemá; ľubovoľné bajty).
fn segment_spolocny(k: u64, zvuky: &[(u8, u16, &str, u8)]) -> Vec<u8> {
    let mut z = ts::Zapisovac::novy(188);
    z.pat(&[(1, 0x1000)]);
    let mut toky: Vec<(u8, u16, Vec<u8>)> = vec![(0x1B, 0x100, vec![])];
    for (typ, pid, jazyk, _) in zvuky {
        let j = jazyk.as_bytes();
        toky.push((*typ, *pid, vec![0x0A, 4, j[0], j[1], j[2], 0]));
    }
    z.pmt(0x1000, 1, &[], &toky);
    let mut ramce = ((k * 48_000).div_ceil(1024)..((k + 1) * 48_000).div_ceil(1024)).peekable();
    for s in 0..25 {
        let t = ZACIATOK + (k * 25 + s) * 3600;
        z.pes(0x100, 0xE0, Some(t), Some(t), s == 0, &ts::h264(s == 0, 300 + s as usize, s as u8), false);
        // rámce zvuku, ktoré začínajú pred ďalšou snímkou
        while let Some(&r) = ramce.peek().filter(|&&r| ZACIATOK + r * 1920 < t + 3600) {
            for (typ, pid, _, v) in zvuky {
                let data = if *typ == 0x0F { ts::adts(200, *v) } else { vec![*v; 200] };
                z.pes(*pid, 0xC0, Some(ZACIATOK + r * 1920), None, true, &data, true);
            }
            ramce.next();
        }
    }
    z.data
}

/// Výplne rámcov zvuku, ktoré prehrávač dostal (bez opakovania), a ich počet; pakety obrazu ako súbor.
fn zvuk_filmu(k: &mut KontajnerVoVlakne) -> (Vec<u8>, usize) {
    let stopy = k.stopy().to_vec();
    let v = stopy.iter().position(|t| t.druh == DruhStopy::Video).expect("obraz");
    let a = stopy.iter().position(|t| t.druh == DruhStopy::Zvuk).expect("film má zvukovú stopu");
    assert_eq!(stopy.iter().filter(|t| t.druh == DruhStopy::Zvuk).count(), 1, "jadro dostane jeden zvuk");
    let pakety = vsetky(k);
    assert!(obsah(&pakety, v) == obraz_zo_suboru(), "pakety obrazu ako súbor");
    let mut vyplne: Vec<u8> =
        pakety.iter().filter(|p| p.stopa == a).map(|p| p.data[p.data.len() - 1]).collect();
    let n = vyplne.len();
    vyplne.dedup();
    (vyplne, n)
}

/// Jadro prehrávania film otvorí so zvukom (dekodér AAC a výstup stereo) – nie „stopa nemá parametre zvuku“.
fn jadro_hra_zvuk(k: KontajnerVoVlakne) {
    use orchidea_media::prehravanie::{Prehravanie, VolbyPrehravania};
    let p = Prehravanie::otvor(Box::new(k), &tv_stereo(), &VolbyPrehravania::default()).unwrap();
    let z = p.info().zvuk.as_ref().unwrap_or_else(|| panic!("bez zvuku: {:?}", p.info().chyba_zvuku));
    assert_eq!(z.kodek, Kodek::Aac);
}

fn vyber(
    druh: DruhVyberu,
    ponuknutych: usize,
    poradie: usize,
    jazyk: &str,
    dovod: &'static str,
) -> VyberZvuku {
    VyberZvuku {
        druh,
        ponuknutych,
        poradie: Some(poradie),
        jazyk: Some(jazyk.into()),
        dovod,
        neotvorenych: 0,
    }
}

/// **H408 bod 1 (film IPTV s príponou `m3u8`, hlavný zoznam so zvukovými vydaniami en/hu/cs, variant len s obrazom):**
/// prehrávač dostane pakety zvuku vydania vybratého podľa jazykov krabičky (cs), bez jazyka z poradia podľa
/// `DEFAULT=YES` (hu), bez neho prvé (en). Ostatné vydania sa nesťahujú; čo sa vybralo, drží voľba zvuku (riadok
/// `FILM_ZVUK`) a vydania sú na výber v prehrávači.
#[test]
fn h408_zvukove_vydanie_podla_jazyka_predvolene_prve() {
    /// Poradie jazykov krabičky a či má hu `DEFAULT=YES`; čo má hrať (výplň rámcov, poradie vydania, jazyk) a prečo.
    struct Pripad {
        poradie: &'static [&'static str],
        predvolene: bool,
        vypln: u8,
        index: usize,
        jazyk: &'static str,
        dovod: &'static str,
    }
    let pripad = |poradie, predvolene, vypln, index, jazyk, dovod| Pripad {
        poradie,
        predvolene,
        vypln,
        index,
        jazyk,
        dovod,
    };
    let pripady = [
        pripad(&["cs", "sk", "en", "povodny"], true, CS, 2, "cs", "jazyk"),
        pripad(&["de", "povodny"], true, HU, 1, "hu", "predvolene"),
        pripad(&["de", "povodny"], false, EN, 0, "en", "prve"),
    ];
    for Pripad { poradie, predvolene, vypln, index, jazyk, dovod } in pripady {
        let hlavny = hlavny_s_vydaniami(
            &[
                ("en", false, Some("en/index.m3u8")),
                ("hu", predvolene, Some("hu/index.m3u8")),
                ("cs", false, Some("cs/index.m3u8")),
            ],
            Some("aac"),
        );
        let s = server(film_s_vydaniami(hlavny, &segment_obrazu, &[("en", EN), ("hu", HU), ("cs", CS)]));
        let mut f = otvor_film(adresa(s.port, "movie", "7.m3u8"), poradie, None);
        let (vyplne, n) = zvuk_filmu(&mut f.k);
        assert_eq!(vyplne, [vypln], "zvuk vydania {jazyk}");
        assert!(n >= 140, "rámce zvuku: {n}");
        assert_eq!(f.volba.vyber(), Some(vyber(DruhVyberu::Vydanie, 3, index, jazyk, dovod)));
        assert_eq!(
            f.riadky,
            [format!("HLS: zvukových vydaní 3 (jazyky en,hu,cs), vybraté {jazyk}")],
            "záznam bez adries"
        );
        // voľba zvuku v prehrávači: tri vydania, hrá vybraté
        let v = f.volba.vydania();
        assert_eq!(
            v.iter().map(|x| x.jazyk.as_deref()).collect::<Vec<_>>(),
            [Some("en"), Some("hu"), Some("cs")]
        );
        assert_eq!(f.volba.aktualne(), Some(index));
        // iné vydania sa nesťahujú
        let p = s.poziadavky.lock().unwrap().clone();
        for ine in ["en", "hu", "cs"].iter().filter(|j| **j != jazyk) {
            assert!(!p.iter().any(|x| x.contains(&format!("/{ine}/"))), "{ine} sa nesťahuje: {p:?}");
        }
        jadro_hra_zvuk(f.k);
    }
}

/// **H408:** vybraté vydanie (cs) server nemá (404) → hrá záložné – najprv `DEFAULT=YES` (hu); do voľby ide dôvod
/// `zaloha` a počet neotvorených. Predtým film hral len obraz. Keď sa neotvorí žiadne, film hrá obraz a voľba to
/// hovorí (`neotvorene`).
#[test]
fn h408_vydanie_sa_neotvori_hra_zalozne() {
    let hlavny = || {
        hlavny_s_vydaniami(
            &[
                ("en", false, Some("en/index.m3u8")),
                ("hu", true, Some("hu/index.m3u8")),
                ("cs", false, Some("cs/index.m3u8")),
            ],
            Some("aac"),
        )
    };
    let s = server(film_s_vydaniami(hlavny(), &segment_obrazu, &[("en", EN), ("hu", HU)]));
    let mut f = otvor_film(adresa(s.port, "movie", "7.m3u8"), &["cs", "sk"], None);
    let (vyplne, n) = zvuk_filmu(&mut f.k);
    assert_eq!((vyplne, n >= 140), (vec![HU], true), "záložné vydanie hu");
    assert_eq!(
        f.volba.vyber(),
        Some(VyberZvuku { dovod: "zaloha", neotvorenych: 1, ..vyber(DruhVyberu::Vydanie, 3, 1, "hu", "") })
    );
    assert!(
        f.riadky.contains(&"HLS: zvukové vydanie sa neotvorilo (1×) – hrá záložné vydanie".to_string()),
        "{:?}",
        f.riadky
    );
    assert_eq!(f.volba.aktualne(), Some(1), "v prehrávači je označené vydanie, ktoré hrá");
    for r in &f.riadky {
        bez_tajomstiev(r, s.port);
    }
    // žiadne vydanie sa neotvorí: obraz hrá, zvuk nie – voľba hovorí prečo
    let s = server(film_s_vydaniami(hlavny(), &segment_obrazu, &[]));
    let mut f = otvor_film(adresa(s.port, "movie", "7.m3u8"), &["cs", "sk"], None);
    assert!(!f.k.stopy().iter().any(|t| t.druh == DruhStopy::Zvuk));
    let v = f.k.stopy().iter().position(|t| t.druh == DruhStopy::Video).unwrap();
    assert!(obsah(&vsetky(&mut f.k), v) == obraz_zo_suboru());
    assert_eq!(
        f.volba.vyber(),
        Some(VyberZvuku {
            druh: DruhVyberu::Vydanie,
            ponuknutych: 3,
            poradie: None,
            jazyk: None,
            dovod: "neotvorene",
            neotvorenych: 3
        })
    );
    assert_eq!(f.riadky.last().map(String::as_str), Some("HLS: zvukové vydanie sa neotvorilo – len obraz"));
}

/// **H408:** variant skupinu zvuku neuvádza (`EXT-X-STREAM-INF` bez `AUDIO=`), zoznam ale zvukové vydania má a
/// variant je len obraz → vydanie zo zoznamu podľa jazykov krabičky (predtým film bez zvuku). Variant, ktorý zvuk
/// sám má, vydania nepotrebuje – nesťahujú sa.
#[test]
fn h408_variant_bez_skupiny_zvuku() {
    let hlavny = || {
        hlavny_s_vydaniami(&[("hu", true, Some("hu/index.m3u8")), ("cs", false, Some("cs/index.m3u8"))], None)
    };
    let s = server(film_s_vydaniami(hlavny(), &segment_obrazu, &[("hu", HU), ("cs", CS)]));
    let mut f = otvor_film(adresa(s.port, "movie", "7.m3u8"), &["cs", "sk", "en", "povodny"], None);
    let (vyplne, n) = zvuk_filmu(&mut f.k);
    assert_eq!((vyplne, n >= 140), (vec![CS], true));
    assert_eq!(f.volba.vyber(), Some(vyber(DruhVyberu::Vydanie, 2, 1, "cs", "skupina_zoznamu")));
    assert_eq!(
        f.riadky,
        [
            "HLS: variant neuvádza skupinu zvuku a zvuk nemá – vydanie zo zoznamu (H408)",
            "HLS: zvukových vydaní 2 (jazyky hu,cs), vybraté cs"
        ]
    );
    // variant so zvukom vnútri: vydania zoznamu sa nepoužijú
    let obraz_so_zvukom = |k: u64| segment_spolocny(k, &[(0x0F, 0x101, "eng", EN)]);
    let s = server(film_s_vydaniami(hlavny(), &obraz_so_zvukom, &[("hu", HU), ("cs", CS)]));
    let mut f = otvor_film(adresa(s.port, "movie", "7.m3u8"), &["cs", "sk", "en", "povodny"], None);
    let (vyplne, n) = zvuk_filmu(&mut f.k);
    assert_eq!((vyplne, n >= 140), (vec![EN], true));
    assert_eq!(f.volba.vyber(), Some(vyber(DruhVyberu::Stopa, 1, 0, "en", "jazyk")));
    assert!(f.riadky.is_empty(), "{:?}", f.riadky);
    let p = s.poziadavky.lock().unwrap().clone();
    assert!(!p.iter().any(|x| x.contains("/hu/") || x.contains("/cs/")), "{p:?}");
}

/// **H408 bod 1 (zvuk v tom istom MPEG-TS ako obraz, mediálny zoznam bez hlavného):** zvuk ide; pri viacerých
/// stopách jazyk podľa nastavení krabičky **len zo stôp, ktoré prehrávač zahrá** – prvá česká stopa DTS (bez
/// dekodéra) sa preskočí (`zaloha`), jadro dostane jednu zvukovú stopu a ostatné sú na výber v prehrávači.
#[test]
fn h408_zvuk_v_tom_istom_ts() {
    let film = |zvuky: &'static [(u8, u16, &'static str, u8)]| {
        let mut m =
            HashMap::from([(format!("{KOREN}7.m3u8"), Odpoved::Cele(TYP_ZOZNAMU, medialny("s").into()))]);
        for k in 0..SEGMENTOV {
            m.insert(format!("{KOREN}s{k}.ts"), Odpoved::Cele("video/mp2t", segment_spolocny(k, zvuky)));
        }
        server(m)
    };
    // jedna stopa AAC
    let s = film(&[(0x0F, 0x101, "slk", CS)]);
    let mut f = otvor_film(adresa(s.port, "movie", "7.m3u8"), &["cs", "sk", "en", "povodny"], None);
    let (vyplne, n) = zvuk_filmu(&mut f.k);
    assert_eq!((vyplne, n >= 140), (vec![CS], true));
    assert_eq!(f.volba.vyber(), Some(vyber(DruhVyberu::Stopa, 1, 0, "sk", "jazyk")));
    assert!(f.volba.vydania().is_empty(), "jeden zvuk – nie je čo voliť");
    jadro_hra_zvuk(f.k);
    // DTS česky (prvá), AAC anglicky, AAC maďarsky
    const TRI: [(u8, u16, &str, u8); 3] =
        [(0x82, 0x101, "cze", 0x11), (0x0F, 0x102, "eng", EN), (0x0F, 0x103, "hun", HU)];
    let s = film(&TRI);
    let mut f = otvor_film(adresa(s.port, "movie", "7.m3u8"), &["cs", "sk", "en", "povodny"], None);
    let (vyplne, n) = zvuk_filmu(&mut f.k);
    assert_eq!((vyplne, n >= 140), (vec![EN], true), "česká DTS sa nedá zahrať – angličtina");
    assert_eq!(f.volba.vyber(), Some(vyber(DruhVyberu::Stopa, 3, 1, "en", "zaloha")));
    let v = f.volba.vydania();
    assert_eq!(
        v.iter().map(|x| x.jazyk.as_deref()).collect::<Vec<_>>(),
        [Some("cs"), Some("en"), Some("hu")]
    );
    assert_eq!(f.volba.aktualne(), Some(1));
    jadro_hra_zvuk(f.k);
    // poradie krabičky s maďarčinou na začiatku
    let s = film(&TRI);
    let mut f = otvor_film(adresa(s.port, "movie", "7.m3u8"), &["hu", "povodny"], None);
    assert_eq!(zvuk_filmu(&mut f.k).0, [HU]);
    assert_eq!(f.volba.vyber(), Some(vyber(DruhVyberu::Stopa, 3, 2, "hu", "jazyk")));
}

/// **H408:** prehrávač otvára film druhý raz s tou istou voľbou zvuku (poistka cesty zvuku H229 – po odmietnutom
/// priechode či výstupe sa kontajner otvorí znova): film s viacerými zvukovými stopami je obalený aj druhý raz –
/// jadro dostane jednu, tú istú vybratú stopu, a voľba v prehrávači platí ďalej. Bez vynulovania stavu voľby by
/// druhé otvorenie ostalo neobalené (jadro by hralo prvú stopu súboru).
#[test]
fn h408_druhe_otvorenie_s_tou_istou_volbou() {
    const DVA: [(u8, u16, &str, u8); 2] = [(0x0F, 0x101, "eng", EN), (0x0F, 0x102, "cze", CS)];
    let mut m = HashMap::from([(format!("{KOREN}7.m3u8"), Odpoved::Cele(TYP_ZOZNAMU, medialny("s").into()))]);
    for k in 0..SEGMENTOV {
        m.insert(format!("{KOREN}s{k}.ts"), Odpoved::Cele("video/mp2t", segment_spolocny(k, &DVA)));
    }
    let s = server(m);
    let mut u = uloha(adresa(s.port, "movie", "7.m3u8"));
    u.vyber.poradie_jazykov = vec!["cs".into(), "povodny".into()];
    let volba = VolbaZvuku::s_poradim(None, &u.vyber.poradie_jazykov);
    for otvorenie in 1..=2 {
        let mut o = lyra_prud::s3::otvor_ulohu_so_zvukom(
            &u,
            None,
            VolbyVlakna::default(),
            VolbyHls::default(),
            Some(volba.clone()),
        )
        .unwrap();
        let mut k = hotove(&mut o).unwrap_or_else(|e| panic!("film sa neotvoril: {e}"));
        let zvukovych = k.stopy().iter().filter(|s| s.druh == DruhStopy::Zvuk).count();
        assert_eq!(zvukovych, 1, "otvorenie {otvorenie}: jadro dostane jednu zvukovú stopu");
        assert_eq!(zvuk_filmu(&mut k).0, [CS], "otvorenie {otvorenie}: hrá čeština");
        assert_eq!(volba.vyber(), Some(vyber(DruhVyberu::Stopa, 2, 1, "cs", "jazyk")));
        assert_eq!((volba.vydania().len(), volba.aktualne()), (2, Some(1)), "otvorenie {otvorenie}");
    }
}

/// Jeden segment 2 s: najprv celý obraz (50 snímok po 30 kB ≈ 1,5 MiB), až potom zvuk – v prvom mebibajte nie je
/// ani jeden rámec zvuku.
fn segment_zvuk_za_obrazom() -> Vec<u8> {
    let mut z = ts::Zapisovac::novy(188);
    z.pat(&[(1, 0x1000)]);
    z.pmt(0x1000, 1, &[], &[(0x1B, 0x100, vec![]), (0x0F, 0x101, vec![])]);
    for s in 0..50u64 {
        let t = ZACIATOK + s * 3600;
        z.pes(0x100, 0xE0, Some(t), Some(t), s == 0, &ts::h264(s == 0, 30_000, s as u8), false);
    }
    for f in 0..(2 * 48_000u64).div_ceil(1024) {
        z.pes(0x101, 0xC0, Some(ZACIATOK + f * 1920), None, true, &ts::adts(200, CS), true);
    }
    z.data
}

/// **H408 (jedna z ciest k filmu bez zvuku v kóde):** MPEG-TS, v ktorého prvom mebibajte nie je ani jeden rámec
/// zvuku. Predtým sa čítačka otvorila z prvého 1 MiB, zvuková stopa ostala bez parametrov a jadro dekodér
/// nevytvorilo (`stopa nemá parametre zvuku`) – film hral celý bez zvuku. Teraz sa podá viac z prvého segmentu
/// a čítačka sa otvorí znova: stopa má parametre a jadro zvuk hrá.
#[test]
fn h408_zvuk_az_za_prvym_mebibajtom() {
    let segment = segment_zvuk_za_obrazom();
    assert!(segment.len() > (1 << 20) + (1 << 18), "obraz presahuje prvý mebibajt: {}", segment.len());
    let zoznam = "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n\
                  #EXT-X-PLAYLIST-TYPE:VOD\n#EXTINF:2.000,\ns0.ts\n#EXT-X-ENDLIST\n";
    let s = server(HashMap::from([
        (format!("{KOREN}7.m3u8"), Odpoved::Cele(TYP_ZOZNAMU, zoznam.into())),
        (format!("{KOREN}s0.ts"), Odpoved::Cele("video/mp2t", segment)),
    ]));
    let mut f = otvor_film(adresa(s.port, "movie", "7.m3u8"), &["cs"], None);
    let a = f.k.stopy().iter().position(|t| t.druh == DruhStopy::Zvuk).expect("zvuková stopa");
    assert!(f.k.stopy()[a].zvuk.is_some(), "zvuková stopa má parametre už pri otvorení");
    let zvuku = vsetky(&mut f.k).iter().filter(|p| p.stopa == a).count();
    assert_eq!(zvuku as u64, (2 * 48_000u64).div_ceil(1024));
    assert_eq!(
        s.poziadavky.lock().unwrap().iter().filter(|x| x.ends_with("s0.ts")).count(),
        1,
        "nič dvakrát"
    );
    // jadro: zvuk sa hrá (nový film – pakety prvého sú prečítané)
    let s = server(HashMap::from([
        (format!("{KOREN}7.m3u8"), Odpoved::Cele(TYP_ZOZNAMU, zoznam.into())),
        (format!("{KOREN}s0.ts"), Odpoved::Cele("video/mp2t", segment_zvuk_za_obrazom())),
    ]));
    jadro_hra_zvuk(otvor_film(adresa(s.port, "movie", "7.m3u8"), &["cs"], None).k);
}

/// **H408 (X96 24. 12.: film IPTV hral 1280 × 720, poskytovateľ dáva vyššiu kvalitu):** hlavný zoznam so 480p,
/// 720p, 1080p a 2160p. Prehrávač filmu bez servera vyberie najvyšší variant, ktorý krabička dekóduje, v strope
/// voľby „Kvalita filmov“ – predvolene Full HD (1080p), so zapnutým 4K 2160p – a zvukové vydanie zo skupiny
/// vybraného variantu; riadok `FILM_VARIANT` bez adries. Doterajší výber (bez hraníc – živé stanice) ostáva:
/// najnižší tok.
#[test]
fn h408_najvyssi_variant_filmu() {
    let hlavny = "#EXTM3U\n#EXT-X-VERSION:4\n\
        #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aac\",LANGUAGE=\"cs\",NAME=\"Cesky\",DEFAULT=YES,URI=\"cs/index.m3u8\"\n\
        #EXT-X-STREAM-INF:BANDWIDTH=2800000,RESOLUTION=1280x720,CODECS=\"avc1.64001f,mp4a.40.2\",AUDIO=\"aac\"\n\
        720/index.m3u8\n\
        #EXT-X-STREAM-INF:BANDWIDTH=1200000,RESOLUTION=854x480,CODECS=\"avc1.4d401e,mp4a.40.2\",AUDIO=\"aac\"\n\
        480/index.m3u8\n\
        #EXT-X-STREAM-INF:BANDWIDTH=5500000,RESOLUTION=1920x1080,CODECS=\"avc1.640028,mp4a.40.2\",AUDIO=\"aac\"\n\
        1080/index.m3u8\n\
        #EXT-X-STREAM-INF:BANDWIDTH=16000000,RESOLUTION=3840x2160,CODECS=\"hvc1.2.4.L150.B0,mp4a.40.2\",AUDIO=\"aac\"\n\
        2160/index.m3u8\n";
    let subory = || {
        let mut m = HashMap::from([(format!("{KOREN}7.m3u8"), Odpoved::Cele(TYP_ZOZNAMU, hlavny.into()))]);
        for v in ["480", "720", "1080", "2160", "cs"] {
            let (predpona, segment): (&str, &dyn Fn(u64) -> Vec<u8>) =
                if v == "cs" { ("z", &|k| segment_zvuku_s(k, CS)) } else { ("o", &segment_obrazu) };
            m.insert(format!("{KOREN}{v}/index.m3u8"), Odpoved::Cele(TYP_ZOZNAMU, medialny(predpona).into()));
            for k in 0..SEGMENTOV {
                m.insert(format!("{KOREN}{v}/{predpona}{k}.ts"), Odpoved::Cele("video/mp2t", segment(k)));
            }
        }
        m
    };
    // (hranice filmu, priečinok vybraného variantu, riadok FILM_VARIANT)
    let pripady = [
        (
            Some(hranice(false)),
            "1080",
            Some(
                "FILM_VARIANT variantov=4 vybraty=3 rozlisenie=1920x1080 tok_kbs=5500 \
                 kodeky=avc1.640028,mp4a.40.2 strop=1920x1080 dovod=v_hraniciach zvuk_skupina=ano (H408)",
            ),
        ),
        (
            Some(hranice(true)),
            "2160",
            Some(
                "FILM_VARIANT variantov=4 vybraty=4 rozlisenie=3840x2160 tok_kbs=16000 \
                 kodeky=hvc1.2.4.L150.B0,mp4a.40.2 strop=3840x2160 dovod=v_hraniciach zvuk_skupina=ano (H408)",
            ),
        ),
        (None, "480", None),
    ];
    for (film, variant, riadok) in pripady {
        let s = server(subory());
        let mut f = otvor_film(adresa(s.port, "movie", "7.m3u8"), &["cs", "sk"], film);
        let (vyplne, n) = zvuk_filmu(&mut f.k);
        assert_eq!((vyplne, n >= 140), (vec![CS], true), "zvuk zo skupiny variantu {variant}");
        let p = s.poziadavky.lock().unwrap().clone();
        for v in ["480", "720", "1080", "2160"] {
            assert_eq!(p.iter().any(|x| x.contains(&format!("/{v}/"))), v == variant, "variant {v}: {p:?}");
        }
        assert_eq!(f.riadky.iter().find(|r| r.starts_with("FILM_VARIANT")).map(String::as_str), riadok);
        for r in &f.riadky {
            bez_tajomstiev(r, s.port);
        }
    }
}
