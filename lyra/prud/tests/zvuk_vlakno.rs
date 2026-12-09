//! H106 – **samostatný zvuk živého HLS vo vlastnom vlákne** (`EXT-X-MEDIA:TYPE=AUDIO` s `URI`, RFC 8216 §4.3.4.1):
//! zvukový server prijme spojenie a nič nepošle (TCP visí) → obraz ide ďalej, Stop zastaví vlákno zvuku bez ďalšej
//! požiadavky, zmena jazyka počas visiaceho spojenia, zvuk neodpovedá pri otvorení, ohraničená fronta zvuku, VOD
//! ako doteraz. Len lokálne skúšobné servery (v pamäti a TCP na 127.0.0.1).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Cursor, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lyra_prud::{KlientHttp, Otvaranie, Stahovac, VolbaZvuku, VolbyHls, VolbyVlakna, hls};
use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::Paket;
use orchidea_media::kontajner::Kontajner;
use orchidea_media::stopa::DruhStopy;

#[allow(dead_code, clippy::too_many_arguments)]
#[path = "../../../media/tests/spolocne/ts.rs"]
mod ts;

const ZACIATOK: u64 = 900_000; // 10 s
/// rámec ADTS (1024 vzoriek pri 48 kHz) v tikoch 90 kHz
const RAMEC: u64 = 1920;
/// jazyky vydaní a výplň ich rámcov ADTS
const JAZYKY: [(&str, u8); 2] = [("cs", 0xC5), ("de", 0xDE)];

/// Segment obrazu `k` (1 s, 25 snímok H.264).
fn segment_obrazu(k: u64) -> Vec<u8> {
    let mut z = ts::Zapisovac::novy(188);
    z.pat(&[(1, 0x1000)]);
    z.pmt(0x1000, 1, &[], &[(0x1B, 0x100, vec![])]);
    for s in 0..25 {
        let t = ZACIATOK + (k * 25 + s) * 3600;
        z.pes(0x100, 0xE0, Some(t), Some(t), s == 0, &ts::h264(s == 0, 300, s as u8), false);
    }
    z.data
}

/// Rámce ADTS sekundy `k`.
fn ramce(k: u64) -> std::ops::Range<u64> {
    (k * 48_000).div_ceil(1024)..((k + 1) * 48_000).div_ceil(1024)
}

/// Segment zvuku `k`: rámce ADTS sekundy `k` s výplňou `v` (jazyk), každý vo vlastnom PES.
fn segment_zvuku(k: u64, v: u8) -> Vec<u8> {
    let mut z = ts::Zapisovac::novy(188);
    z.pat(&[(1, 0x1000)]);
    z.pmt(0x1000, 1, &[], &[(0x0F, 0x100, vec![])]);
    for f in ramce(k) {
        z.pes(0x100, 0xC0, Some(ZACIATOK + f * RAMEC), None, true, &ts::adts(200, v), true);
    }
    z.data
}

/// Mediálny zoznam s `n` segmentmi po 1 s; živý (bez `EXT-X-ENDLIST`) začína od prvého (`EXT-X-START`).
fn medialny(predpona: &str, n: u64, zivy: bool) -> String {
    let mut t = String::from(
        "#EXTM3U\n#EXT-X-VERSION:6\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:0\n\
         #EXT-X-START:TIME-OFFSET=0\n",
    );
    for k in 0..n {
        t += &format!("#EXTINF:1.000,\n{predpona}{k}.ts\n");
    }
    if !zivy {
        t += "#EXT-X-ENDLIST\n";
    }
    t
}

fn hlavny() -> String {
    let mut t = String::from("#EXTM3U\n");
    for (j, _) in JAZYKY {
        t += &format!(
            "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aac\",LANGUAGE=\"{j}\",NAME=\"Zvuk {j}\",DEFAULT=NO,\
             AUTOSELECT=YES,URI=\"{j}/zvuk.m3u8\"\n"
        );
    }
    t + "#EXT-X-STREAM-INF:BANDWIDTH=2560000,CODECS=\"avc1.640028,mp4a.40.2\",AUDIO=\"aac\"\nobraz/index.m3u8\n"
}

/// Súbory stanice (cesta → obsah): `n` segmentov obrazu aj každého jazyka.
fn subory(n: u64, zivy: bool) -> HashMap<String, Vec<u8>> {
    let mut m = HashMap::from([
        ("/kanal/hlavny.m3u8".to_string(), hlavny().into_bytes()),
        ("/kanal/obraz/index.m3u8".to_string(), medialny("o", n, zivy).into_bytes()),
    ]);
    for (j, v) in JAZYKY {
        m.insert(format!("/kanal/{j}/zvuk.m3u8"), medialny("z", n, zivy).into_bytes());
        for k in 0..n {
            m.insert(format!("/kanal/{j}/z{k}.ts"), segment_zvuku(k, v));
        }
    }
    for k in 0..n {
        m.insert(format!("/kanal/obraz/o{k}.ts"), segment_obrazu(k));
    }
    m
}

/// Číslo zvukového segmentu jazyka `j` z cesty (`/kanal/<j>/z<k>.ts`).
fn segment_jazyka(cesta: &str, j: &str) -> Option<u64> {
    cesta.rsplit_once(&format!("/{j}/z"))?.1.strip_suffix(".ts")?.parse().ok()
}

// ------------------------------------------------------------------------------------------- server TCP

/// Požiadavka na server: cesta a čas príchodu.
type Poziadavky = Arc<Mutex<Vec<(String, Instant)>>>;

/// Server HTTP/1.1 (každá odpoveď `Connection: close`). Cesta, pre ktorú `visi` vráti `true`, prijme spojenie aj
/// požiadavku a **nič nepošle** (spojenie drží otvorené 60 s).
fn server_tcp(subory: HashMap<String, Vec<u8>>, visi: fn(&str) -> bool) -> (u16, Poziadavky) {
    server_tcp_s(subory, visi, |_| false)
}

/// Server: cesty `visi` nič nepošlú, cesty `zlyha` dostanú 503, ostatné súbor alebo 404.
fn server_tcp_s(
    subory: HashMap<String, Vec<u8>>,
    visi: fn(&str) -> bool,
    zlyha: fn(&str) -> bool,
) -> (u16, Poziadavky) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let poz: Poziadavky = Arc::new(Mutex::new(Vec::new()));
    let (subory, p) = (Arc::new(subory), poz.clone());
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let (d, p) = (subory.clone(), p.clone());
            std::thread::spawn(move || obsluz(s, &d, &p, visi, zlyha));
        }
    });
    (port, poz)
}

fn obsluz(
    mut s: TcpStream,
    subory: &HashMap<String, Vec<u8>>,
    poz: &Mutex<Vec<(String, Instant)>>,
    visi: fn(&str) -> bool,
    zlyha: fn(&str) -> bool,
) {
    let mut r = BufReader::new(s.try_clone().unwrap());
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
    poz.lock().unwrap().push((cesta.clone(), Instant::now()));
    if visi(&cesta) {
        // TCP prijaté, odpoveď nepríde
        std::thread::sleep(Duration::from_secs(60));
        return;
    }
    let odpoved = match subory.get(&cesta) {
        _ if zlyha(&cesta) => {
            b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec()
        }
        Some(d) => {
            let mut o =
                format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", d.len())
                    .into_bytes();
            o.extend_from_slice(d);
            o
        }
        None => b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
    };
    let _ = s.write_all(&odpoved);
    let _ = s.flush();
}

/// Ako [`server_tcp`], ale cesta, pre ktorú `zlyha` vráti `true`, dostane 503 (dočasná chyba servera).
fn server_tcp_503(subory: HashMap<String, Vec<u8>>, zlyha: fn(&str) -> bool) -> (u16, Poziadavky) {
    server_tcp_s(subory, |_| false, zlyha)
}

fn pocet(poz: &Poziadavky, f: impl Fn(&str) -> bool) -> usize {
    poz.lock().unwrap().iter().filter(|(c, _)| f(c)).count()
}

/// Otvorí stanicu vo vlákne „lyra-prud“ (ako prehrávač).
fn otvor_vo_vlakne(st: Arc<dyn Stahovac>, a: String, volby: VolbyHls) -> lyra_prud::KontajnerVoVlakne {
    Otvaranie::spusti(
        move || Ok(Box::new(hls::otvor(st, &a, volby)?) as Box<dyn Kontajner>),
        VolbyVlakna::default(),
    )
    .unwrap()
    .cakaj(Duration::from_secs(10))
    .unwrap()
}

/// Pakety, kým nie je `n` paketov obrazu alebo kým neuplynie `najdlhsie`.
fn citaj(k: &mut dyn Kontajner, obraz: usize, n: usize, najdlhsie: Duration, v: &mut Vec<Paket>) {
    let zaciatok = Instant::now();
    while v.iter().filter(|p| p.stopa == obraz).count() < n && zaciatok.elapsed() < najdlhsie {
        match k.dalsi_paket().unwrap() {
            Some(p) => v.push(p),
            None if k.caka_na_udaje() => std::thread::sleep(Duration::from_millis(2)),
            None => break,
        }
    }
}

/// Voľby s riadkami záznamu (`HLS: …`).
fn s_riadkami(v: VolbyHls) -> (VolbyHls, Arc<Mutex<Vec<String>>>) {
    let riadky = Arc::new(Mutex::new(Vec::<String>::new()));
    let r = riadky.clone();
    (VolbyHls { hlasenie: Some(Arc::new(move |t: &str| r.lock().unwrap().push(t.into()))), ..v }, riadky)
}

fn obrazu(p: &[Paket], obraz: usize) -> usize {
    p.iter().filter(|x| x.stopa == obraz).count()
}

/// Zvukový server prijme spojenie na segment 1 a nič nepošle (čakanie klienta 20 s): obraz ide ďalej plynulo –
/// všetkých 8 s obrazu (199 snímok; posledná čaká na ďalší segment) za menej ako 3 s, nie ≈ 75 snímok a potom
/// 20 s nič (predtým vlákno „lyra-prud“ viselo v sťahovaní zvuku). Po Stop už žiadna požiadavka.
#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
fn h106_zvuk_visi_obraz_ide_plynulo() {
    let (port, poz) = server_tcp(subory(8, true), |c| segment_jazyka(c, "cs").is_some_and(|k| k >= 1));
    let klient = Arc::new(KlientHttp::novy(None));
    let a = format!("http://127.0.0.1:{port}/kanal/hlavny.m3u8");
    let (volby, riadky) = s_riadkami(VolbyHls::default());
    let mut k = otvor_vo_vlakne(klient.clone(), a, volby);
    let stopy = k.stopy().to_vec();
    let obraz = stopy.iter().position(|t| t.druh == DruhStopy::Video).unwrap();
    let zvuk = stopy.iter().position(|t| t.druh == DruhStopy::Zvuk).expect("stopa zvuku");
    let zaciatok = Instant::now();
    let mut p = Vec::new();
    citaj(&mut k, obraz, 199, Duration::from_secs(3), &mut p);
    let trvanie = zaciatok.elapsed();
    assert_eq!(obrazu(&p, obraz), 199, "obraz za {trvanie:?}");
    assert!(trvanie < Duration::from_secs(3), "{trvanie:?}");
    // zvuk segmentu 0 prišiel (posledný rámec čaká na ďalší segment – čítačka TS)
    let zvuku = p.iter().filter(|x| x.stopa == zvuk).count();
    assert!(zvuku >= 46, "{zvuku}");
    // obraz išiel ďalej, kým zvuk visí v sťahovaní segmentu 1 (jedna požiadavka – nič sa neopakuje)
    assert_eq!(pocet(&poz, |c| segment_jazyka(c, "cs") == Some(1)), 1);
    let r = riadky.lock().unwrap().clone();
    assert_eq!(r.iter().filter(|x| *x == "HLS: zvuk nejde 1000 ms – obraz ide sám").count(), 1, "{r:?}");
    // Stop: vlákno zvuku (visí v čítaní) už nepošle nič
    drop(k);
    let stop = Instant::now();
    std::thread::sleep(Duration::from_millis(1500));
    let po = poz.lock().unwrap().iter().filter(|(_, t)| *t > stop + Duration::from_millis(50)).count();
    assert_eq!(po, 0, "po Stop požiadavky: {:?}", poz.lock().unwrap());
}

/// Prvé spojenie na zvukový segment 1 visí; po nečinnosti (1,5 s) obnova stiahne segment znova – obraz medzitým
/// ide sám a zvuk sa pripojí bez straty (rámec za rámcom).
#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
fn h106_zvuk_sa_pripoji_ked_pride() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static POKUSOV: AtomicUsize = AtomicUsize::new(0);
    let (port, _) = server_tcp(subory(8, true), |c| {
        segment_jazyka(c, "cs") == Some(1) && POKUSOV.fetch_add(1, Ordering::Relaxed) == 0
    });
    let mut klient = KlientHttp::novy(None);
    klient.necinnost = Duration::from_millis(1500);
    let a = format!("http://127.0.0.1:{port}/kanal/hlavny.m3u8");
    let (volby, riadky) = s_riadkami(VolbyHls::default());
    let mut k = otvor_vo_vlakne(Arc::new(klient), a, volby);
    let stopy = k.stopy().to_vec();
    let obraz = stopy.iter().position(|t| t.druh == DruhStopy::Video).unwrap();
    let zvuk = stopy.iter().position(|t| t.druh == DruhStopy::Zvuk).unwrap();
    let mut p = Vec::new();
    let zaciatok = Instant::now();
    // všetok obraz skôr, ako zvuk po nečinnosti a obnove príde (≈ 2 s)
    citaj(&mut k, obraz, 199, Duration::from_secs(5), &mut p);
    assert_eq!(obrazu(&p, obraz), 199);
    assert!(zaciatok.elapsed() < Duration::from_millis(1900), "{:?}", zaciatok.elapsed());
    // zvuk do konca (374 rámcov; posledný čaká na ďalší segment)
    let celkom = ramce(7).end as usize - 1;
    while p.iter().filter(|x| x.stopa == zvuk).count() < celkom {
        citaj(&mut k, obraz, usize::MAX, Duration::from_millis(20), &mut p);
        assert!(
            zaciatok.elapsed() < Duration::from_secs(8),
            "zvuk sa nepripojil: {:?}",
            riadky.lock().unwrap()
        );
    }
    let casy: Vec<i64> = p.iter().filter(|x| x.stopa == zvuk).map(|x| x.pts.unwrap()).collect();
    assert!(casy.windows(2).all(|w| w[1] - w[0] == RAMEC as i64), "zvuk bez medzery");
    let r = riadky.lock().unwrap().clone();
    assert!(r.iter().any(|x| x == "HLS: zvuk nejde 1000 ms – obraz ide sám"), "{r:?}");
    assert!(r.iter().any(|x| x.starts_with("HLS: zvuk sa pripojil po ")), "{r:?}");
}

/// Stop počas visiaceho spojenia zvuku a medzi pokusmi obnovy: vlákno zvuku sa ukončí (visiace čítanie skončí
/// nečinnosťou – tu 0,6 s) a nepošle ďalšiu požiadavku; obe vlákna pustia klienta HTTP.
#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
fn h106_stop_ukonci_vlakno_zvuku() {
    let (port, poz) = server_tcp(subory(8, true), |c| segment_jazyka(c, "cs").is_some_and(|k| k >= 1));
    let mut klient = KlientHttp::novy(None);
    klient.necinnost = Duration::from_millis(600);
    let klient = Arc::new(klient);
    let a = format!("http://127.0.0.1:{port}/kanal/hlavny.m3u8");
    let mut k = otvor_vo_vlakne(klient.clone(), a, VolbyHls::default());
    let obraz = k.stopy().iter().position(|t| t.druh == DruhStopy::Video).unwrap();
    let mut p = Vec::new();
    citaj(&mut k, obraz, 199, Duration::from_secs(3), &mut p);
    assert_eq!(obrazu(&p, obraz), 199);
    // nečinnosť 0,6 s → obnova o 0,5 s → zoznam → segment 1 znova (visí): aspoň dva pokusy
    let zaciatok = Instant::now();
    while pocet(&poz, |c| segment_jazyka(c, "cs") == Some(1)) < 2 {
        assert!(zaciatok.elapsed() < Duration::from_secs(5), "obnova zvuku neskúša znova");
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(k);
    let stop = Instant::now();
    // vlákna „lyra-prud“ aj „lyra-zvuk“ skončili (pustili klienta) do nečinnosti + rezerva
    while Arc::strong_count(&klient) > 1 {
        assert!(stop.elapsed() < Duration::from_millis(1500), "vlákno zvuku sa po Stop neukončilo");
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(700));
    let po: Vec<String> = poz
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, t)| *t > stop + Duration::from_millis(50))
        .map(|(c, _)| c.clone())
        .collect();
    assert!(po.is_empty(), "po Stop požiadavky: {po:?}");
}

/// **H114 (H112 nález 2):** pokusy obnovy samostatného zvuku idú do záznamu ako `prud=zvuk` (obraz sa
/// neobnovuje) – zberač aj riedenie ich počítajú zvlášť od obrazu (predtým rovnaký riadok ako obraz).
#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
fn h114_obnova_zvuku_sa_hlasi_ako_zvuk() {
    let (port, _) = server_tcp(subory(8, true), |c| segment_jazyka(c, "cs").is_some_and(|k| k >= 1));
    let mut klient = KlientHttp::novy(None);
    klient.necinnost = Duration::from_millis(600);
    let obnovy = Arc::new(Mutex::new(Vec::<lyra_prud::Obnova>::new()));
    let o2 = obnovy.clone();
    let volby = VolbyHls {
        hlasenie_obnovy: Some(Arc::new(move |o: &lyra_prud::Obnova| o2.lock().unwrap().push(*o))),
        ..VolbyHls::default()
    };
    let a = format!("http://127.0.0.1:{port}/kanal/hlavny.m3u8");
    let mut k = otvor_vo_vlakne(Arc::new(klient), a, volby);
    let mut p = Vec::new();
    let zaciatok = Instant::now();
    while obnovy.lock().unwrap().len() < 2 {
        citaj(&mut k, 0, usize::MAX, Duration::from_millis(20), &mut p);
        assert!(zaciatok.elapsed() < Duration::from_secs(8), "zvuk sa neobnovuje");
    }
    let o = obnovy.lock().unwrap().clone();
    assert!(o.iter().all(|x| x.zvuk), "{o:?}");
    assert_eq!(o[0].riadok().split(' ').next_back(), Some("prud=zvuk"));
    assert_eq!((o[0].pokus, o[1].pokus), (1, 2));
}

/// Stop, keď vlákno „lyra-prud“ samo visí v sťahovaní obrazu (segment 2 – TCP prijme a nič nepošle): vlákno
/// zvuku (na živom okraji obnovuje zoznam každých 0,5 s) sa zastaví hneď s ním – nečaká, kým „lyra-prud“ dovisí.
#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
fn h106_stop_zastavi_zvuk_aj_ked_obraz_visi() {
    let (port, poz) = server_tcp(subory(4, true), |c| c.ends_with("/obraz/o2.ts"));
    let a = format!("http://127.0.0.1:{port}/kanal/hlavny.m3u8");
    let k = otvor_vo_vlakne(Arc::new(KlientHttp::novy(None)), a, VolbyHls::default());
    let zoznamov = || pocet(&poz, |c| c.ends_with("/cs/zvuk.m3u8"));
    let zaciatok = Instant::now();
    // obraz visí v segmente 2; zvuk dočítal a obnovuje zoznam (otvorenie + aspoň 2 obnovy)
    while zoznamov() < 3 || pocet(&poz, |c| c.ends_with("/obraz/o2.ts")) == 0 {
        assert!(
            zaciatok.elapsed() < Duration::from_secs(10),
            "zvuk neobnovuje zoznam: {:?}",
            poz.lock().unwrap()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(k);
    let stop = Instant::now();
    std::thread::sleep(Duration::from_millis(1500));
    let po: Vec<String> = poz
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, t)| *t > stop + Duration::from_millis(50))
        .map(|(c, _)| c.clone())
        .collect();
    assert!(po.is_empty(), "po Stop požiadavky (vlákno zvuku nezastavené): {po:?}");
}

/// Zmena jazyka zvuku, keď spojenie doterajšieho zvuku visí: nové vydanie sa otvorí vo vlastnom vlákne a vymení
/// sa – obraz ide ďalej, nový zvuk príde, starý jazyk sa už nesťahuje.
#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
fn h106_zmena_jazyka_pocas_visiaceho_spojenia() {
    let (port, poz) = server_tcp(subory(8, true), |c| segment_jazyka(c, "cs").is_some_and(|k| k >= 1));
    let klient: Arc<dyn Stahovac> = Arc::new(KlientHttp::novy(None));
    let volba = VolbaZvuku::nova(None);
    let volby = VolbyHls { volba_zvuku: Some(volba.clone()), ..VolbyHls::default() };
    let a = format!("http://127.0.0.1:{port}/kanal/hlavny.m3u8");
    let mut k = otvor_vo_vlakne(klient, a, volby);
    volba.nastav_frontu(Arc::new(k.zasah_fronty()));
    assert_eq!(volba.aktualne(), Some(0), "čeština");
    let stopy = k.stopy().to_vec();
    let obraz = stopy.iter().position(|t| t.druh == DruhStopy::Video).unwrap();
    let zvuk = stopy.iter().position(|t| t.druh == DruhStopy::Zvuk).unwrap();
    let mut p = Vec::new();
    // zvuk cs segmentu 0 a obraz do 1,6 s; potom zvuk visí
    citaj(&mut k, obraz, 40, Duration::from_secs(3), &mut p);
    let zaciatok = Instant::now();
    while pocet(&poz, |c| segment_jazyka(c, "cs") == Some(1)) == 0 {
        assert!(zaciatok.elapsed() < Duration::from_secs(5), "zvuk cs segment 1 sa nesťahuje");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(volba.prepni(1), "nemčina");
    let ziadost = Instant::now();
    while volba.aktualne() != Some(1) {
        citaj(&mut k, obraz, usize::MAX, Duration::from_millis(20), &mut p);
        assert!(ziadost.elapsed() < Duration::from_secs(3), "prepnutie neprebehlo: {:?}", volba.hlasenia());
    }
    let prepnute = Instant::now();
    citaj(&mut k, obraz, 199, Duration::from_secs(3), &mut p);
    assert_eq!(obrazu(&p, obraz), 199, "obraz ide ďalej");
    let jazyky: Vec<u8> = p.iter().filter(|x| x.stopa == zvuk).map(|x| x.data[199]).collect();
    let zmena = jazyky.iter().position(|&v| v == 0xDE).expect("nemecký zvuk prišiel");
    assert!(jazyky[..zmena].iter().all(|&v| v == 0xC5) && jazyky[zmena..].iter().all(|&v| v == 0xDE));
    let h = volba.hlasenia();
    assert!(h.iter().any(|r| r.starts_with("HLS: zvuk prepnutý na de")), "{h:?}");
    assert_eq!(volba.neuspech(), None);
    // starý jazyk sa po výmene už nesťahuje (jeho vlákno visí v čítaní a potom skončí)
    std::thread::sleep(Duration::from_millis(500));
    let cs_po = poz
        .lock()
        .unwrap()
        .iter()
        .filter(|(c, t)| c.contains("/cs/") && *t > prepnute + Duration::from_millis(50))
        .count();
    assert_eq!(cs_po, 0);
}

/// **H114 (H112 nález 1):** cs hrá, ▶ (de sa otvára – zoznam de neodpovedá), do sekundy ◀: ◀ ide od de (kam sa
/// ide) späť na cs a otváranie de sa zruší – predtým ◀ vrátilo znova de (žiadosť rovná hrajúcemu sa zahodila),
/// de sa otváralo ďalej a po `cakanie_na_zvuk` skončilo neúspechom. cs hrá ďalej bez prerušenia, de sa už nesťahuje.
#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
fn h114_spat_pocas_otvarania_zrusi_prepnutie() {
    let (port, poz) = server_tcp(subory(8, true), |c| c.contains("/de/"));
    let klient: Arc<dyn Stahovac> = Arc::new(KlientHttp::novy(None));
    let volba = VolbaZvuku::nova(None);
    let volby = VolbyHls {
        volba_zvuku: Some(volba.clone()),
        cakanie_na_zvuk: Duration::from_millis(1500),
        ..VolbyHls::default()
    };
    let a = format!("http://127.0.0.1:{port}/kanal/hlavny.m3u8");
    let mut k = otvor_vo_vlakne(klient, a, volby);
    volba.nastav_frontu(Arc::new(k.zasah_fronty()));
    assert_eq!(volba.aktualne(), Some(0), "čeština");
    let stopy = k.stopy().to_vec();
    let obraz = stopy.iter().position(|t| t.druh == DruhStopy::Video).unwrap();
    let zvuk = stopy.iter().position(|t| t.druh == DruhStopy::Zvuk).unwrap();
    let mut p = Vec::new();
    citaj(&mut k, obraz, 25, Duration::from_secs(3), &mut p);
    // ▶: de sa začne otvárať (zoznam de visí)
    assert_eq!(volba.dalsie(1), Some(1));
    let ziadost = Instant::now();
    while volba.prebieha() != Some(1) {
        citaj(&mut k, obraz, usize::MAX, Duration::from_millis(20), &mut p);
        assert!(ziadost.elapsed() < Duration::from_secs(2), "otváranie de nezačalo");
    }
    while pocet(&poz, |c| c.contains("/de/")) == 0 {
        assert!(ziadost.elapsed() < Duration::from_secs(2), "zoznam de sa nesťahuje");
        std::thread::sleep(Duration::from_millis(5));
    }
    // ◀ do sekundy: od de späť na cs (predtým znova de)
    assert_eq!(volba.dalsie(-1), Some(0), "◀ od de (kam sa ide), nie od cs");
    // vlákno „lyra-prud“ zoberie žiadosť pri najbližšom pakete (obraz môže byť celý vo fronte)
    let spat = Instant::now();
    while volba.prebieha().is_some() {
        citaj(&mut k, obraz, usize::MAX, Duration::from_millis(20), &mut p);
        assert!(spat.elapsed() < Duration::from_secs(1), "zrušenie neprišlo: {:?}", volba.hlasenia());
    }
    // a po `cakanie_na_zvuk` (1,5 s) nič – otváranie de je preč
    citaj(&mut k, obraz, 199, Duration::from_secs(4), &mut p);
    while spat.elapsed() < Duration::from_millis(1700) {
        citaj(&mut k, obraz, usize::MAX, Duration::from_millis(20), &mut p);
    }
    assert_eq!(obrazu(&p, obraz), 199, "obraz ide ďalej");
    assert_eq!((volba.aktualne(), volba.prebieha()), (Some(0), None));
    let h = volba.hlasenia();
    assert!(h.iter().any(|r| r == "Zvuk: späť na cs (1/2) – otváranie de (2/2) zrušené"), "{h:?}");
    assert!(!h.iter().any(|r| r.contains("neotvoril") || r.contains("prepnutý")), "{h:?}");
    assert_eq!(volba.neuspech(), None, "otváranie de neskončilo neúspechom – bolo zrušené");
    // celý čas len cs a bez medzery
    let z: Vec<&Paket> = p.iter().filter(|x| x.stopa == zvuk).collect();
    assert!(z.iter().all(|x| x.data[199] == 0xC5), "len cs");
    assert!(z.windows(2).all(|w| w[1].pts.unwrap() - w[0].pts.unwrap() == RAMEC as i64), "cs bez medzery");
    assert_eq!(pocet(&poz, |c| c.contains("/de/")), 1, "de sa po zrušení už nesťahuje");
}

/// H108 nález 1: jedna 503 na prvý segment živého zvuku pri otvorení – otvorenie zopakuje klient (0,05 s), stanica
/// má zvuk (predtým jeden pokus a celá relácia len s obrazom). Ďalšie segmenty potom jeden pokus (obnova).
#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
fn h106_prvy_segment_zvuku_503_pri_otvoreni_sa_zopakuje() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static POKUSOV: AtomicUsize = AtomicUsize::new(0);
    let (port, poz) = server_tcp_503(subory(4, true), |c| {
        segment_jazyka(c, "cs") == Some(0) && POKUSOV.fetch_add(1, Ordering::Relaxed) == 0
    });
    let mut klient = KlientHttp::novy(None);
    klient.prvy_odstup = Duration::from_millis(50);
    let a = format!("http://127.0.0.1:{port}/kanal/hlavny.m3u8");
    let (volby, riadky) = s_riadkami(VolbyHls::default());
    let mut k = otvor_vo_vlakne(Arc::new(klient), a, volby);
    let druhy: Vec<DruhStopy> = k.stopy().iter().map(|t| t.druh).collect();
    assert_eq!(druhy, [DruhStopy::Video, DruhStopy::Zvuk], "{:?}", riadky.lock().unwrap());
    assert_eq!(pocet(&poz, |c| segment_jazyka(c, "cs") == Some(0)), 2, "503 a opakovanie");
    let mut p = Vec::new();
    citaj(&mut k, 0, 99, Duration::from_secs(3), &mut p);
    // H122: obraz smie predbehnúť zvuk z vlákna o 2 s (spájanie) – zvuk dočítať (vyťažený stroj)
    let od = Instant::now();
    while p.iter().filter(|x| x.stopa == 1).count() < 3 * 47 && od.elapsed() < Duration::from_secs(3) {
        citaj(&mut k, 0, usize::MAX, Duration::from_millis(20), &mut p);
    }
    assert!(p.iter().filter(|x| x.stopa == 1).count() >= 3 * 47, "zvuk hrá");
}

/// Zvukový zoznam neodpovedá už pri otvorení: stanica sa otvorí len s obrazom po [`VolbyHls::cakanie_na_zvuk`]
/// (predtým otvorenie viselo do času spojenia klienta a jeho opakovaní).
#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
fn h106_zvuk_neodpoveda_pri_otvoreni() {
    let (port, _) = server_tcp(subory(4, true), |c| c.ends_with("/cs/zvuk.m3u8"));
    let riadky = Arc::new(Mutex::new(Vec::<String>::new()));
    let r = riadky.clone();
    let volby = VolbyHls {
        cakanie_na_zvuk: Duration::from_millis(400),
        hlasenie: Some(Arc::new(move |t: &str| r.lock().unwrap().push(t.into()))),
        ..VolbyHls::default()
    };
    let a = format!("http://127.0.0.1:{port}/kanal/hlavny.m3u8");
    let zaciatok = Instant::now();
    let mut k = otvor_vo_vlakne(Arc::new(KlientHttp::novy(None)), a, volby);
    assert!(zaciatok.elapsed() < Duration::from_secs(3), "{:?}", zaciatok.elapsed());
    assert_eq!(k.stopy().len(), 1, "len obraz");
    let mut p = Vec::new();
    citaj(&mut k, 0, 99, Duration::from_secs(3), &mut p);
    assert_eq!(obrazu(&p, 0), 99);
    let r = riadky.lock().unwrap();
    assert!(r.iter().any(|x| x == "HLS: zvukové vydanie neodpovedá (400 ms po obraze) – len obraz"), "{r:?}");
}

// --------------------------------------------------------------------------------------- server v pamäti

struct Server {
    subory: HashMap<String, Vec<u8>>,
    poziadavky: Mutex<Vec<String>>,
}

impl Stahovac for Server {
    fn stiahni(&self, adresa: &str, _rozsah: Option<(u64, u64)>) -> Vysledok<Box<dyn Read + Send>> {
        let cesta = adresa.trim_start_matches("http://iptv.test").to_string();
        self.poziadavky.lock().unwrap().push(cesta.clone());
        let d = self.subory.get(&cesta).cloned();
        let d = d.ok_or_else(|| Chyba::VstupVystup("sieť: server odpovedal 404".into()))?;
        Ok(Box::new(Cursor::new(d)))
    }
}

/// Fronta zvuku je ohraničená: keď spájanie nečíta, vlákno zvuku naplní frontu po rozpočet a ďalej nesťahuje
/// (okno živého zdroja 64 kB); potom zvuk nadviaže rámec za rámcom bez straty.
#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá vlákna")]
fn h106_fronta_zvuku_ohranicena() {
    let s = Arc::new(Server { subory: subory(30, true), poziadavky: Mutex::new(Vec::new()) });
    let volby = VolbyHls { fronta_zvuku: 8 << 10, okno: 64 << 10, ..VolbyHls::default() };
    let mut k = hls::otvor(s.clone(), "http://iptv.test/kanal/hlavny.m3u8", volby).unwrap();
    let stopy = k.stopy().to_vec();
    let (obraz, zvuk) = (0, 1);
    assert_eq!(stopy[zvuk].druh, DruhStopy::Zvuk);
    let mut p = Vec::new();
    citaj(&mut k, obraz, 10, Duration::from_secs(3), &mut p);
    // spájanie nečíta: vlákno zvuku naplní frontu a zastaví sa
    let zvukovych =
        || s.poziadavky.lock().unwrap().iter().filter(|c| segment_jazyka(c, "cs").is_some()).count();
    std::thread::sleep(Duration::from_millis(300));
    let (bajtov, paketov) = k.naplnenie_zvuku().expect("živý zvuk vo vlákne");
    // rozpočet + jeden paket (rámec ADTS 200 B)
    assert!((6 << 10..=(8 << 10) + 200).contains(&bajtov), "{bajtov} B, {paketov} paketov");
    let n = zvukovych();
    assert!(n < 10, "zvukových segmentov stiahnutých bez čítania: {n} z 30");
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(zvukovych(), n, "plná fronta – vlákno nesťahuje");
    // zvyšok: všetok obraz a zvuk bez medzery (posledné snímka a rámec čakajú na ďalší segment)
    citaj(&mut k, obraz, 30 * 25 - 1, Duration::from_secs(10), &mut p);
    assert_eq!(obrazu(&p, obraz), 30 * 25 - 1);
    // H132: obraz smie predbehnúť zvuk z vlákna o 2 s (PREDSTIH_NS) – zvuk dočítať ako v skúške 503 (H122); macOS
    // ARM64 v CI (3e5f636, optimalizovaný preklad): 1326 rámcov namiesto 1360 pri poslednej snímke
    let od = Instant::now();
    while (p.iter().filter(|x| x.stopa == zvuk).count() as u64) < ramce(28).end
        && od.elapsed() < Duration::from_secs(5)
    {
        citaj(&mut k, obraz, usize::MAX, Duration::from_millis(20), &mut p);
    }
    let casy: Vec<i64> = p.iter().filter(|x| x.stopa == zvuk).map(|x| x.pts.unwrap()).collect();
    assert_eq!(casy[0], ZACIATOK as i64);
    assert!(casy.windows(2).all(|w| w[1] - w[0] == RAMEC as i64), "zvuk bez medzery");
    assert!(casy.len() as u64 >= ramce(28).end, "zvuk do 29. sekundy: {}", casy.len());
}

/// VOD (zoznam s `EXT-X-ENDLIST`) má zvuk v tom istom vlákne ako doteraz; živý vo vlastnom.
#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá vlákna")]
fn h106_vod_bez_vlakna_zivy_vo_vlakne() {
    for zivy in [false, true] {
        let s = Arc::new(Server { subory: subory(3, zivy), poziadavky: Mutex::new(Vec::new()) });
        let mut k = hls::otvor(s, "http://iptv.test/kanal/hlavny.m3u8", VolbyHls::default()).unwrap();
        assert_eq!(k.naplnenie_zvuku().is_some(), zivy, "živý {zivy}");
        let mut p = Vec::new();
        citaj(&mut k, 0, if zivy { 74 } else { usize::MAX }, Duration::from_secs(5), &mut p);
        assert_eq!(obrazu(&p, 0), if zivy { 74 } else { 75 });
        // VOD: spolu podľa času, všetok zvuk
        if !zivy {
            let casy: Vec<i64> = p
                .iter()
                .map(|x| orchidea_media::cas::na_ns(x.pts.unwrap(), k.stopy()[x.stopa].zakladna).unwrap())
                .collect();
            assert!(casy.windows(2).all(|w| w[0] <= w[1]), "pakety podľa času");
            assert_eq!(p.iter().filter(|x| x.stopa == 1).count() as u64, ramce(2).end);
        }
    }
}
