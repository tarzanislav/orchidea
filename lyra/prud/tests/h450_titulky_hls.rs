//! **H450 – titulky filmu IPTV z vydaní HLS** (skúška vlastníka 25. 12., 02 X96: v 7 filmoch zo 4 zdrojov titulky
//! nikde, hoci server ich ponúka). Skúšobný server v pamäti: obraz MPEG-TS od 10 s (PTS 900000) a tri vydania
//! titulkov – čeština v segmentoch WebVTT s `X-TIMESTAMP-MAP` s posunom (LOCAL 5 s ↔ MPEG-2 15 s), vynútená
//! čeština v jednom segmente bez mapy (RFC 8216 §3.5: značka 0 = MPEG-2 0) a angličtina ako jeden súbor WebVTT
//! bez zoznamu (\[H\]: značka 0 = začiatok osi kontajnera).

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lyra_prud::{Stahovac, VolbaTitulkovHls, VolbyHls, hls};
use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::Kodek;
use orchidea_media::kontajner::Kontajner;
use orchidea_media::titulky::Titulok;

#[allow(dead_code, clippy::too_many_arguments)]
#[path = "../../../media/tests/spolocne/ts.rs"]
mod ts;

const ZAKLAD: &str = "http://iptv.test/movie/meno/heslo/";
const SEGMENTOV: u64 = 8;
const S: i64 = 1_000_000_000;

struct Server {
    subory: HashMap<String, Vec<u8>>,
    poziadavky: Mutex<Vec<String>>,
}

impl Stahovac for Server {
    fn stiahni(&self, adresa: &str, rozsah: Option<(u64, u64)>) -> Vysledok<Box<dyn Read + Send>> {
        self.poziadavky.lock().unwrap().push(adresa.to_string());
        let d = self.subory.get(adresa).cloned();
        let d = d.ok_or_else(|| Chyba::VstupVystup(format!("sieť: server odpovedal 404 ({adresa})")))?;
        let d = match rozsah {
            Some((dlzka, posun)) => d[posun as usize..(posun + dlzka) as usize].to_vec(),
            None => d,
        };
        Ok(Box::new(Cursor::new(d)))
    }
}

impl Server {
    fn titulkovych(&self) -> usize {
        self.poziadavky.lock().unwrap().iter().filter(|a| a.contains("/tit/")).count()
    }
}

/// Segment obrazu MPEG-TS `k` (1 s, 25 snímok H.264) od času 10 s.
fn obraz_ts(k: u64) -> Vec<u8> {
    let mut z = ts::Zapisovac::novy(188);
    z.pat(&[(1, 0x1000)]);
    z.pmt(0x1000, 1, &[], &[(0x1B, 0x100, vec![])]);
    for s in 0..25 {
        let t = 900_000 + (k * 25 + s) * 3600;
        z.pes(0x100, 0xE0, Some(t), Some(t), s == 0, &ts::h264(s == 0, 300, s as u8), false);
    }
    z.data
}

fn cas(ms: u64) -> String {
    format!("00:{:02}:{:02}.{:03}", ms / 60_000, ms / 1000 % 60, ms % 1000)
}

/// Film: obraz a titulky (`cs` segmenty s mapou, `csf` vynútené bez mapy, `en` jeden súbor); `bez` = adresy, ktoré
/// server nemá (404).
fn film(bez: &[&str]) -> Arc<Server> {
    let hlavny = "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-INDEPENDENT-SEGMENTS\n\
        #EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"t\",NAME=\"Čeština\",LANGUAGE=\"cze\",AUTOSELECT=YES,URI=\"tit/cs.m3u8\"\n\
        #EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"t\",NAME=\"Čeština (vynútené)\",LANGUAGE=\"cze\",FORCED=YES,\
        AUTOSELECT=YES,URI=\"tit/csf.m3u8\"\n\
        #EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"t\",NAME=\"English\",LANGUAGE=\"en\",URI=\"tit/en.vtt\"\n\
        #EXT-X-STREAM-INF:BANDWIDTH=2739000,RESOLUTION=1920x1080,CODECS=\"avc1.640028\",SUBTITLES=\"t\"\n\
        obraz/index.m3u8\n";
    let mut m = HashMap::from([(format!("{ZAKLAD}7.m3u8"), hlavny.as_bytes().to_vec())]);
    let mut o = String::from("#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXT-X-PLAYLIST-TYPE:VOD\n");
    for k in 0..SEGMENTOV {
        o += &format!("#EXTINF:1.000,\no{k}.ts\n");
        m.insert(format!("{ZAKLAD}obraz/o{k}.ts"), obraz_ts(k));
    }
    m.insert(format!("{ZAKLAD}obraz/index.m3u8"), (o + "#EXT-X-ENDLIST\n").into_bytes());
    // čeština: 4 segmenty po 2 s; LOCAL 5 s ↔ MPEG-2 15 s (posun 10 s); značka segmentu k v čase WebVTT 0,5 + 2k s
    // (os 10,5 + 2k s = film 0,5 + 2k s); značka cez hranicu segmentov 0 a 1 je v oboch (RFC 8216 §3.5)
    let mut z = String::from("#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXT-X-PLAYLIST-TYPE:VOD\n");
    for k in 0..4u64 {
        z += &format!("#EXTINF:2.000,\ncs{k}.vtt\n");
        let mut v = String::from("WEBVTT\nX-TIMESTAMP-MAP=LOCAL:00:00:05.000,MPEGTS:1350000\n\n");
        let od = 500 + 2000 * k;
        v += &format!("{} --> {}\nVeta {k}\n\n", cas(od), cas(od + 1000));
        if k <= 1 {
            v += &format!("{} --> {}\nCez hranicu\n\n", cas(1800), cas(2400));
        }
        m.insert(format!("{ZAKLAD}tit/cs{k}.vtt"), v.into_bytes());
    }
    m.insert(format!("{ZAKLAD}tit/cs.m3u8"), (z + "#EXT-X-ENDLIST\n").into_bytes());
    // vynútené: jeden segment bez mapy – značka 0 = MPEG-2 0, značka 12 s = os 12 s (film 2 s)
    m.insert(
        format!("{ZAKLAD}tit/csf.m3u8"),
        b"#EXTM3U\n#EXT-X-TARGETDURATION:8\n#EXTINF:8,\nf0.vtt\n#EXT-X-ENDLIST\n".to_vec(),
    );
    m.insert(format!("{ZAKLAD}tit/f0.vtt"), b"WEBVTT\n\n00:00:12.000 --> 00:00:13.000\nNapis\n".to_vec());
    // angličtina: jeden súbor bez zoznamu a bez mapy (BOM, CR LF) – značka 1 s = os 11 s
    m.insert(
        format!("{ZAKLAD}tit/en.vtt"),
        b"\xEF\xBB\xBFWEBVTT\r\n\r\n00:00:01.000 --> 00:00:02.000\r\nHello\r\n".to_vec(),
    );
    for b in bez {
        m.remove(&format!("{ZAKLAD}{b}"));
    }
    Arc::new(Server { subory: m, poziadavky: Mutex::new(Vec::new()) })
}

fn hranice() -> orchidea_media::hls::HraniceFilmu {
    orchidea_media::hls::HraniceFilmu {
        obraz: vec![orchidea_media::hls::HranicaObrazu {
            kodek: Kodek::H264,
            sirka: 1920,
            vyska: 1080,
            bitov: 8,
        }],
        zvuk: vec![Kodek::Aac],
        strop: (1920, 1080),
    }
}

fn otvor(s: Arc<Server>, t: &Arc<VolbaTitulkovHls>) -> (hls::KontajnerHls, Arc<Mutex<Vec<String>>>) {
    let riadky = Arc::new(Mutex::new(Vec::<String>::new()));
    let r = riadky.clone();
    let volby = VolbyHls {
        hlasenie: Some(Arc::new(move |x: &str| r.lock().unwrap().push(x.into()))),
        film: Some(hranice()),
        zivy_bez_konca: false,
        titulky: Some(t.clone()),
        ..VolbyHls::default()
    };
    (hls::otvor(s, &format!("{ZAKLAD}7.m3u8"), volby).unwrap(), riadky)
}

/// Čaká, kým vlákno titulkov nedodá aspoň `n` udalostí (najviac 5 s).
fn udalosti(t: &VolbaTitulkovHls, n: usize) -> Vec<Titulok> {
    let mut v = Vec::new();
    let od = Instant::now();
    while v.len() < n && od.elapsed() < Duration::from_secs(5) {
        v.extend(t.nove_udalosti());
        std::thread::sleep(Duration::from_millis(5));
    }
    v
}

#[test]
#[cfg_attr(target_family = "wasm", ignore = "WASI bez vlákien – titulky sa na pozadí nesťahujú")]
fn h450_ponuka_vyber_a_casovanie() {
    let s = film(&[]);
    let t = VolbaTitulkovHls::s_odkladom(Duration::from_millis(50));
    let (mut k, riadky) = otvor(s.clone(), &t);
    // ponuka: jazyk, meno, FORCED
    let v = t.vydania();
    assert_eq!(v.len(), 3);
    assert_eq!(
        v.iter().map(|x| (x.meno.as_str(), x.jazyk.as_deref(), x.vynutene)).collect::<Vec<_>>(),
        [
            ("Čeština", Some("cze"), false),
            ("Čeština (vynútené)", Some("cze"), true),
            ("English", Some("en"), false)
        ]
    );
    assert!(
        riadky.lock().unwrap().iter().any(|r| r == "HLS: titulkových vydaní 3 (jazyky cs,cs:vynutene,en)"),
        "{:?}",
        riadky.lock().unwrap()
    );
    // bez voľby sa titulky nesťahujú (štart filmu ich nečaká)
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(s.titulkovych(), 0);
    assert_eq!(t.nove_udalosti(), Vec::new());
    // os kontajnera: prvý paket obrazu 10 s
    let zaciatok = k.zaciatok_ns().unwrap();
    assert_eq!(zaciatok, 10 * S);
    let prvy = k.dalsi_paket().unwrap().unwrap();
    assert_eq!(orchidea_media::cas::na_ns(prvy.pts.unwrap(), k.stopy()[prvy.stopa].zakladna), Some(10 * S));

    // čeština (segmenty, mapa s posunom): značka k na osi 10,5 + 2k s; značka cez hranicu raz
    t.vyber(Some(0));
    t.poloha(zaciatok);
    let mut u = udalosti(&t, 5);
    u.sort_by_key(|x| x.od_ns);
    let casy: Vec<(i64, i64, String)> = u.iter().map(|x| (x.od_ns, x.do_ns, x.text())).collect();
    assert_eq!(
        casy,
        [
            (10_500_000_000, 11_500_000_000, "Veta 0".to_string()),
            (11_800_000_000, 12_400_000_000, "Cez hranicu".into()),
            (12_500_000_000, 13_500_000_000, "Veta 1".into()),
            (14_500_000_000, 15_500_000_000, "Veta 2".into()),
            (16_500_000_000, 17_500_000_000, "Veta 3".into()),
        ]
    );
    // vynútené (bez mapy – značka 0 = MPEG-2 0): 12 s
    t.vyber(Some(1));
    let u = udalosti(&t, 1);
    assert_eq!((u[0].od_ns, u[0].text().as_str()), (12 * S, "Napis"));
    // jeden súbor bez zoznamu: značka 1 s = začiatok osi + 1 s
    t.vyber(Some(2));
    let u = udalosti(&t, 1);
    assert_eq!((u[0].od_ns, u[0].text().as_str()), (11 * S, "Hello"));
    // vypnuté → nič; opätovné zapnutie toho istého vydania → všetko znova bez nového sťahovania
    t.vyber(None);
    assert!(t.nove_udalosti().is_empty());
    let pred = s.titulkovych();
    t.vyber(Some(2));
    assert_eq!(t.nove_udalosti().len(), 1);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(s.titulkovych(), pred, "opätovné zapnutie bez sťahovania");
    // film sa číta ďalej celý
    let mut n = 1;
    while k.dalsi_paket().unwrap().is_some() {
        n += 1;
    }
    assert_eq!(n, 25 * SEGMENTOV as usize);
    let st = t.statistika();
    assert_eq!((st.ponuknutych, st.vybrate, st.chyby, st.druh), (3, Some(2), 0, Some("subor")));
    assert_eq!(st.segmenty, 4 + 1 + 1);
    assert!(st.riadok().starts_with("FILM_TITULKY_HLS ponuknutych=3 vybrate=3 jazyk=en segmenty=6 chyby=0"));
    // adresy nikde v riadkoch
    assert!(riadky.lock().unwrap().iter().all(|r| !r.contains("iptv.test")));
}

/// Chyba titulkov je len riadok – film hrá ďalej.
#[test]
#[cfg_attr(target_family = "wasm", ignore = "WASI bez vlákien – titulky sa na pozadí nesťahujú")]
fn h450_chyba_titulkov_nezastavi_film() {
    let s = film(&["tit/cs.m3u8", "tit/f0.vtt"]);
    let t = VolbaTitulkovHls::s_odkladom(Duration::ZERO);
    let (mut k, riadky) = otvor(s, &t);
    t.vyber(Some(0));
    t.vyber(Some(1));
    let od = Instant::now();
    while t.statistika().chyby < 1 && od.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut n = 0;
    while k.dalsi_paket().unwrap().is_some() {
        n += 1;
    }
    assert_eq!(n, 25 * SEGMENTOV as usize, "film hrá celý");
    let st = t.statistika();
    assert!(st.chyby >= 1, "{st:?}");
    let r = riadky.lock().unwrap().clone();
    assert!(r.iter().any(|x| x.starts_with("HLS: titulky – segment sa nestiahol")), "{r:?}");
    assert!(r.iter().all(|x| !x.contains("iptv.test")), "{r:?}");
}

/// Film bez titulkov: nič sa neponúka, riadok s nulami.
#[test]
fn h450_bez_titulkov() {
    let mut s = Arc::try_unwrap(film(&[])).ok().unwrap();
    let h = String::from_utf8(s.subory[&format!("{ZAKLAD}7.m3u8")].clone()).unwrap();
    let h: String = h
        .lines()
        .filter(|l| !l.contains("SUBTITLES") && *l != "obraz/index.m3u8")
        .map(|l| format!("{l}\n"))
        .collect();
    let h = h
        + "#EXT-X-STREAM-INF:BANDWIDTH=2739000,RESOLUTION=1920x1080,CODECS=\"avc1.640028\"\nobraz/index.m3u8\n";
    s.subory.insert(format!("{ZAKLAD}7.m3u8"), h.into_bytes());
    let t = VolbaTitulkovHls::nova();
    let _ = otvor(Arc::new(s), &t);
    assert!(t.vydania().is_empty());
    assert_eq!(
        t.statistika().riadok(),
        "FILM_TITULKY_HLS ponuknutych=0 vybrate=- jazyk=- segmenty=0 chyby=0 vynutene=nie druh=- udalosti=0"
    );
}

/// H456: sťahovač, ktorý počíta súčasne otvorené spojenia (od požiadavky po koniec alebo zahodenie tela) – pomalá
/// odpoveď (20 ms) a pomalé telo (512 B za 4 ms) ako skutočný server.
struct Spojenia {
    s: Arc<Server>,
    aktivne: Arc<std::sync::atomic::AtomicUsize>,
    najviac: Arc<std::sync::atomic::AtomicUsize>,
}

struct PomaleTelo {
    d: Cursor<Vec<u8>>,
    aktivne: Option<Arc<std::sync::atomic::AtomicUsize>>,
}

impl PomaleTelo {
    fn zatvor(&mut self) {
        if let Some(a) = self.aktivne.take() {
            a.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        }
    }
}

impl Read for PomaleTelo {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        std::thread::sleep(Duration::from_millis(4));
        let n = buf.len().min(512);
        let n = self.d.read(&mut buf[..n])?;
        if n == 0 {
            self.zatvor();
        }
        Ok(n)
    }
}

impl Drop for PomaleTelo {
    fn drop(&mut self) {
        self.zatvor();
    }
}

impl Stahovac for Spojenia {
    fn stiahni(&self, adresa: &str, rozsah: Option<(u64, u64)>) -> Vysledok<Box<dyn Read + Send>> {
        use std::sync::atomic::Ordering::SeqCst;
        let n = self.aktivne.fetch_add(1, SeqCst) + 1;
        self.najviac.fetch_max(n, SeqCst);
        std::thread::sleep(Duration::from_millis(20));
        let r = self.s.stiahni(adresa, rozsah).and_then(|t| {
            let mut d = Vec::new();
            Box::new(t).read_to_end(&mut d).map_err(|e| Chyba::VstupVystup(e.to_string()))?;
            Ok(d)
        });
        match r {
            Ok(d) => Ok(Box::new(PomaleTelo { d: Cursor::new(d), aktivne: Some(self.aktivne.clone()) })),
            Err(e) => {
                self.aktivne.fetch_sub(1, SeqCst);
                Err(e)
            }
        }
    }
}

/// **H456 (posudok Fable N3):** titulky HLS idú z iného vlákna tým istým obalom „po jednom“ ako film – požiadavka na
/// titulky a na segment filmu nesmú bežať naraz (účet IPTV často dovolí jedno spojenie). Predtým medzi dočítaním
/// a obalením tela nebol spoločný zámok – dve spojenia naraz. Film sa pritom prečíta celý a titulky prídu všetky.
#[test]
#[cfg_attr(target_family = "wasm", ignore = "WASI bez vlákien – titulky sa na pozadí nesťahujú")]
fn h456_titulky_a_film_nikdy_dve_spojenia_naraz() {
    for _ in 0..2 {
        let s = film(&[]);
        let aktivne = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let najviac = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let st = Arc::new(Spojenia { s: s.clone(), aktivne: aktivne.clone(), najviac: najviac.clone() });
        let t = VolbaTitulkovHls::s_odkladom(Duration::ZERO);
        let volby = VolbyHls {
            film: Some(hranice()),
            zivy_bez_konca: false,
            titulky: Some(t.clone()),
            ..VolbyHls::default()
        };
        let mut k = hls::otvor(st, &format!("{ZAKLAD}7.m3u8"), volby).unwrap();
        // titulky od začiatku – sťahujú sa počas čítania filmu
        t.vyber(Some(0));
        t.poloha(k.zaciatok_ns().unwrap());
        let mut n = 0;
        while k.dalsi_paket().unwrap().is_some() {
            n += 1;
        }
        assert_eq!(n, 25 * SEGMENTOV as usize, "film hrá celý");
        let u = udalosti(&t, 5);
        assert_eq!(u.len(), 5, "titulky všetky");
        assert!(s.titulkovych() >= 5);
        assert_eq!(najviac.load(std::sync::atomic::Ordering::SeqCst), 1, "dve spojenia naraz");
    }
}

/// **H456:** bez zásoby vo fronte filmu ([`lyra_prud::titulky_hls::SmieSietovat`]) vlákno titulkov nič nesťahuje
/// (vlákno filmu nečaká na spojenie); keď zásoba príde, titulky sa stiahnu.
#[test]
#[cfg_attr(target_family = "wasm", ignore = "WASI bez vlákien – titulky sa na pozadí nesťahujú")]
fn h456_titulky_len_so_zasobou_fronty() {
    let s = film(&[]);
    let t = VolbaTitulkovHls::s_odkladom(Duration::ZERO);
    let (k, _) = otvor(s.clone(), &t);
    let zasoba = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let z = zasoba.clone();
    t.nastav_zasobu(Some(Arc::new(move || z.load(std::sync::atomic::Ordering::SeqCst))));
    t.vyber(Some(0));
    t.poloha(k.zaciatok_ns().unwrap());
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(s.titulkovych(), 0, "bez zásoby nič");
    zasoba.store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(udalosti(&t, 5).len(), 5);
}
