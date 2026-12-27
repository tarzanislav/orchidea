//! Celá cesta cez skutočné spojenie TCP: vlastný malý server HTTP/1.1 (std `TcpListener`, `Range`, `If-Range`,
//! `ETag`, prerušené spojenia) → [`OtvaracHttp`] → [`ZdrojRozsahu`] → kontajner vo vlákne. Pakety a posun sa
//! musia zhodovať s tým istým súborom čítaným z pamäte.
//!
//! WebAssembly (WASI) nemá sokety ani vlákna – skúšky len mimo neho.
#![cfg(not(target_family = "wasm"))]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lyra_prud::{
    KontajnerVoVlakne, OtvaracHttp, Otvaranie, Otvorenie, Ovladanie, VolbyRozsahu, VolbyVlakna, ZdrojRozsahu,
};
use orchidea_media::kontajner::{self, FormatKontajnera, Kontajner, Posun};
use orchidea_media::{Limity, Paket, PametovyZdroj};

#[path = "../../../media/tests/spolocne/mp4.rs"]
mod mp4;

struct Lcg(u64);

impl Lcg {
    fn dalsi(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }
}

/// Surový prúd AAC (ADTS, LC, 44,1 kHz, 2 kanály) s náhodným obsahom rámcov.
fn adts(ramcov: usize) -> Vec<u8> {
    let mut r = Lcg(5);
    let mut d = Vec::new();
    for _ in 0..ramcov {
        let dlzka = 120 + r.dalsi(500) as usize;
        let mut v: Vec<u8> = (0..dlzka).map(|_| r.dalsi(256) as u8).collect();
        v[0] = 0xFF;
        v[1] = 0xF1;
        v[2] = (1 << 6) | (4 << 2);
        v[3] = (2 << 6) | ((dlzka >> 11) as u8 & 3);
        v[4] = (dlzka >> 3) as u8;
        v[5] = ((dlzka as u8 & 7) << 5) | 0x1F;
        v[6] = 0xFC;
        d.extend_from_slice(&v);
    }
    d
}

/// Skúšobný server: jeden súbor so značkou verzie; každé spojenie sa voliteľne preruší po `prerusit_po` bajtoch tela.
struct Server {
    port: u16,
    poziadavky: Arc<Mutex<Vec<String>>>,
    prerusit_po: Arc<AtomicUsize>,
}

/// Súbory servera podľa cesty (bez otázky); `*` = každá iná cesta.
type Subory = HashMap<String, Vec<u8>>;

fn obsluz(s: TcpStream, subory: &Subory, etag: &str, poziadavky: &Mutex<Vec<String>>, prerusit_po: usize) {
    let mut r = BufReader::new(match s.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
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
    let pole = |m: &str| {
        riadky.iter().find_map(|r| {
            let (k, v) = r.split_once(':')?;
            k.trim().eq_ignore_ascii_case(m).then(|| v.trim().to_string())
        })
    };
    poziadavky.lock().unwrap().push(format!(
        "{} | {} | {}",
        riadky.first().cloned().unwrap_or_default(),
        pole("range").unwrap_or_default(),
        pole("if-range").unwrap_or_default()
    ));
    let cesta = riadky.first().and_then(|r| r.split(' ').nth(1)).unwrap_or("/");
    let cesta = cesta.split('?').next().unwrap_or(cesta);
    let mut s = s;
    let Some(data) = subory.get(cesta).or_else(|| subory.get("*")) else {
        let _ = s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    };
    // `bytes=od-` alebo (H169) úsek `bytes=od-po`
    let rozsah: Option<(usize, Option<usize>)> = pole("range").and_then(|r| {
        let (a, b) = r.strip_prefix("bytes=")?.split_once('-')?;
        Some((a.parse().ok()?, if b.is_empty() { None } else { Some(b.parse().ok()?) }))
    });
    let od = rozsah.map(|r| r.0);
    let cele = od.is_none() || pole("if-range").is_some_and(|z| z != etag);
    let (hlavicka, telo) = match od {
        Some(od) if !cele && od >= data.len() => (
            format!(
                "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{}\r\nContent-Length: 0\r\n",
                data.len()
            ),
            &data[..0],
        ),
        Some(od) if !cele => {
            let po = rozsah.and_then(|r| r.1).map_or(data.len() - 1, |p| p.min(data.len() - 1));
            (
                format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {od}-{po}/{}\r\nContent-Length: {}\r\nETag: {etag}\r\n",
                    data.len(),
                    po + 1 - od
                ),
                &data[od..=po],
            )
        }
        _ => (format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nETag: {etag}\r\n", data.len()), &data[..]),
    };
    let _ = s.write_all(format!("{hlavicka}Accept-Ranges: bytes\r\nConnection: close\r\n\r\n").as_bytes());
    let telo = if prerusit_po > 0 { &telo[..telo.len().min(prerusit_po)] } else { telo };
    for kus in telo.chunks(16 * 1024) {
        if s.write_all(kus).is_err() {
            return;
        }
    }
    let _ = s.shutdown(std::net::Shutdown::Both);
}

fn server(data: Arc<Vec<u8>>) -> Server {
    server_subory(HashMap::from([("*".to_string(), data.to_vec())]))
}

fn server_subory(subory: Subory) -> Server {
    let subory = Arc::new(subory);
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let poziadavky = Arc::new(Mutex::new(Vec::new()));
    let prerusit_po = Arc::new(AtomicUsize::new(0));
    let (p, pp) = (poziadavky.clone(), prerusit_po.clone());
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let (d, p, n) = (subory.clone(), p.clone(), pp.load(Ordering::Acquire));
            std::thread::spawn(move || obsluz(s, &d, "\"verzia-1\"", &p, n));
        }
    });
    Server { port, poziadavky, prerusit_po }
}

fn otvor_cez_siet(port: u16, blok: u64) -> (KontajnerVoVlakne, Ovladanie) {
    let o =
        OtvaracHttp::novy(&format!("http://127.0.0.1:{port}/kniznica/film.aac?sig=podpis77"), None).unwrap();
    let volby =
        VolbyRozsahu { blok, blokov: 4, prestavka: Duration::from_millis(5), ..VolbyRozsahu::default() };
    let z = match ZdrojRozsahu::otvor(Arc::new(o), volby).unwrap() {
        Otvorenie::Rozsah(z) => z,
        Otvorenie::BezRozsahu(o) => panic!("server číta od pozície, prišlo {o:?}"),
    };
    let ovl = z.ovladanie();
    let k = Otvaranie::spusti(
        move || kontajner::otvor(z, Limity::default()),
        VolbyVlakna {
            najviac_bajtov: 256 << 10,
            cakanie_posunu: Duration::from_secs(10),
            ..VolbyVlakna::default()
        },
    )
    .unwrap()
    .cakaj(Duration::from_secs(30))
    .unwrap();
    (k, ovl)
}

/// Porovná pakety bez výpisu obsahu (pri chybe len poloha, čas a príznaky).
fn rovnake(a: &[Paket], b: &[Paket], co: &str) {
    let opis = |p: &Paket| (p.pts, p.pozicia, p.data.len(), p.klucovy, p.prerusenie);
    assert_eq!(
        a.len(),
        b.len(),
        "{co}: počet paketov; prvé {:?} / {:?}",
        a.first().map(opis),
        b.first().map(opis)
    );
    if let Some(i) = (0..a.len()).find(|&i| a[i] != b[i]) {
        panic!("{co}: paket {i} sa líši: sieť {:?}, pamäť {:?}", opis(&a[i]), opis(&b[i]));
    }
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

#[test]
fn subor_zo_siete_rovnako_ako_z_pamate() {
    // väčší ako dávka čítačky kontajnera (4 MiB) – posun ide na sieť
    let data = Arc::new(adts(14_000));
    assert!(data.len() > (9 << 20) / 2);
    let s = server(data.clone());
    let mut pamat = kontajner::otvor(PametovyZdroj::novy(data.to_vec()), Limity::default()).unwrap();
    let (mut siet, ovl) = otvor_cez_siet(s.port, 64 << 10);
    assert_eq!(siet.format(), FormatKontajnera::Adts);
    assert_eq!(siet.stopy(), pamat.stopy());
    assert_eq!(siet.trvanie_ns(), pamat.trvanie_ns());
    let a = vsetky(&mut siet);
    let b = vsetky(pamat.as_mut());
    assert_eq!(a.len(), 14_000);
    rovnake(&a, &b, "celý súbor");
    let st = ovl.statistika();
    assert_eq!(st.bajtov, data.len() as u64, "súbor sa stiahol raz: {st:?}");
    // posun: rovnaký čas a rovnaké pakety ako z pamäte
    for ciel in [200_000_000_000, 2_500_000_000, 300_000_000_000, 0] {
        let ts = siet.posun(ciel, Posun::Presny).unwrap();
        let tp = pamat.posun(ciel, Posun::Presny).unwrap();
        assert_eq!(ts, tp, "posun na {ciel}");
        let a = vsetky(&mut siet);
        let b = vsetky(pamat.as_mut());
        rovnake(&a, &b, &format!("po posune na {ciel}"));
    }
    // posuny išli na sieť; každá požiadavka nesie rozsah a po prvej aj značku verzie
    let p = s.poziadavky.lock().unwrap();
    assert!(p.len() >= 3, "{p:?}");
    assert!(p[0].ends_with("| bytes=0- | "), "{}", p[0]);
    assert!(p[1..].iter().all(|r| r.contains("| bytes=") && r.ends_with("| \"verzia-1\"")), "{p:?}");
}

#[test]
fn prerusene_spojenia_sa_obnovia() {
    let data = Arc::new(adts(2000));
    let s = server(data.clone());
    s.prerusit_po.store(37_000, Ordering::Release);
    let pamat = kontajner::otvor(PametovyZdroj::novy(data.to_vec()), Limity::default()).unwrap();
    let mut pamat = pamat;
    let (mut siet, ovl) = otvor_cez_siet(s.port, 16 << 10);
    let a = vsetky(&mut siet);
    let b = vsetky(pamat.as_mut());
    rovnake(&a, &b, "prerušené spojenia");
    let st = ovl.statistika();
    // celé telo po 37 000 B → každé spojenie sa raz preruší
    assert!(st.opakovani as usize >= data.len() / 37_000 - 1, "{st:?}");
    assert_eq!(st.bajtov, data.len() as u64, "{st:?}");
}

#[test]
fn adresa_sa_nikde_nevypise() {
    let data = Arc::new(adts(200));
    let s = server(data);
    let o = OtvaracHttp::novy(&format!("http://127.0.0.1:{}/kniznica/film.aac?sig=podpis77", s.port), None)
        .unwrap();
    let (k, ovl) = otvor_cez_siet(s.port, 64 << 10);
    let t = format!("{o:?} {k:?} {ovl:?}");
    for zakazane in ["127.0.0.1", "kniznica", "film", "podpis77", &s.port.to_string()] {
        assert!(!t.contains(zakazane), "„{zakazane}“ v {t}");
    }
    // chyba siete tiež bez adresy
    let zla = OtvaracHttp::novy("https://127.0.0.1:1/podpis77", None).unwrap();
    let e = ZdrojRozsahu::otvor(Arc::new(zla), VolbyRozsahu { pokusov: 1, ..VolbyRozsahu::default() })
        .unwrap_err();
    assert!(!e.to_string().contains("podpis77") && !e.to_string().contains("127.0.0.1"), "{e}");
}

/// Plán S3 `direct` (S3-2e): otvorenie vo vlákne cez skutočné TCP, ovládanie adresy po prvej odpovedi.
#[test]
fn plan_s3_priamo() {
    let data = Arc::new(adts(3000));
    let s = server(data.clone());
    let plan = lyra_s3::typy::rozober_plan(
        br#"{"method":"direct","url":"/api/v1/stream/7?sig=x","duration_ms":69000}"#,
    )
    .unwrap();
    let adresa = format!("http://127.0.0.1:{}/api/v1/stream/7?sig=x", s.port);
    let mut o =
        lyra_prud::otvor_plan(&plan, &adresa, None, VolbyVlakna::default(), lyra_prud::VolbyHls::default())
            .unwrap();
    assert!(!o.hls);
    let zaciatok = Instant::now();
    let mut k = loop {
        if let Some(k) = o.otvaranie.hotove() {
            break k.unwrap();
        }
        assert!(zaciatok.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(2));
    };
    let ovl = o.ovladanie().expect("ovládanie po prvej odpovedi").clone();
    let mut pamat = kontajner::otvor(PametovyZdroj::novy(data.to_vec()), Limity::default()).unwrap();
    rovnake(&vsetky(&mut k), &vsetky(pamat.as_mut()), "plán direct");
    assert_eq!(ovl.statistika().bajtov, data.len() as u64);
    // nepodporovaný plán: chyba s dôvodom servera, nič sa neotvorí
    let zly =
        lyra_s3::typy::rozober_plan(br#"{"method":"unsupported","url":null,"reasons":["video_codec"]}"#)
            .unwrap();
    let e =
        lyra_prud::otvor_plan(&zly, &adresa, None, VolbyVlakna::default(), lyra_prud::VolbyHls::default());
    assert!(e.is_err());
}

/// Plán S3 `remux` (S3-2e, kritérium S3-2 „film z plánu remux v CI“): HLS fMP4 – hlavný zoznam, mediálny zoznam,
/// `init.mp4` a 8 segmentov po 1 s – cez skutočné TCP; pakety ako súbor, posun cez vlákno na segment s cieľom.
#[test]
fn plan_s3_hls() {
    let d = mp4::fragmentovany_s(40, 300);
    // rozdelenie: ftyp + moov = init, potom dvojice moof + mdat po 5 fragmentov = segment
    let mut krabice = Vec::new();
    let mut i = 0;
    while i + 8 <= d.len() {
        let n = u32::from_be_bytes(d[i..i + 4].try_into().unwrap()) as usize;
        krabice.push(i..i + n);
        i += n;
    }
    let init = d[..krabice[1].end].to_vec();
    let fragmenty: Vec<&[u8]> = krabice[2..].chunks(2).map(|p| &d[p[0].start..p[1].end]).collect();
    let mut index =
        String::from("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:1\n#EXT-X-PLAYLIST-TYPE:VOD\n");
    index.push_str("#EXT-X-MAP:URI=\"init.mp4?sig=x\"\n");
    let mut subory = Subory::new();
    for (k, seg) in fragmenty.chunks(5).enumerate() {
        index.push_str(&format!("#EXTINF:1.000,\nseg_{k:05}.m4s?sig=x\n"));
        subory.insert(format!("/api/v1/hls/r1/seg_{k:05}.m4s"), seg.concat());
    }
    index.push_str("#EXT-X-ENDLIST\n");
    subory.insert("/api/v1/hls/r1/index.m3u8".into(), index.into_bytes());
    subory.insert(
        "/api/v1/hls/r1/master.m3u8".into(),
        b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=900000,CODECS=\"avc1.640028\"\nindex.m3u8?sig=x\n".to_vec(),
    );
    subory.insert("/api/v1/hls/r1/init.mp4".into(), init);
    let s = server_subory(subory);
    let plan = lyra_s3::typy::rozober_plan(
        br#"{"method":"remux","url":"/api/v1/hls/r1/master.m3u8?sig=x","session_id":"r1","duration_ms":8000,"stream_offset_ms":0}"#,
    )
    .unwrap();
    let adresa = format!("http://127.0.0.1:{}/api/v1/hls/r1/master.m3u8?sig=x", s.port);
    let mut o = lyra_prud::otvor_plan(
        &plan,
        &adresa,
        None,
        VolbyVlakna { cakanie_posunu: Duration::from_secs(10), ..VolbyVlakna::default() },
        lyra_prud::VolbyHls::default(),
    )
    .unwrap();
    assert!(o.hls);
    assert!(o.ovladanie().is_none(), "HLS nemá ovládanie priameho prúdu");
    let zaciatok = Instant::now();
    let mut k = loop {
        if let Some(k) = o.otvaranie.hotove() {
            break k.unwrap();
        }
        assert!(zaciatok.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(2));
    };
    assert_eq!(k.trvanie_ns(), Some(8_000_000_000), "trvanie z plánu");
    let mut pamat = kontajner::otvor(PametovyZdroj::novy(d.clone()), Limity::default()).unwrap();
    let subor = vsetky(pamat.as_mut());
    assert_eq!(subor.len(), 200);
    rovnake(&vsetky(&mut k), &subor, "plán remux (HLS)");
    // posun cez vlákno: začne segmentom 5 (5,0 s), pakety ako súbor od 125. (bez polohy v prúde)
    assert_eq!(k.posun(5_300_000_000, Posun::Presny).unwrap(), 5_000_000_000);
    let v = vsetky(&mut k);
    let obsah = |x: &[Paket]| x.iter().map(|p| (p.pts, p.dts, p.klucovy, p.data.clone())).collect::<Vec<_>>();
    assert!(obsah(&v) == obsah(&subor[125..]), "pakety po posune: {} / {}", v.len(), subor.len() - 125);
    let p = s.poziadavky.lock().unwrap();
    assert!(p.iter().all(|r| r.contains("sig=x")), "každá adresa s podpisom zo zoznamu");
}

/// **H169 (bod 15 vlastníka 9. 12. – film S3 sa neotvoril za 60 s: 57 požiadaviek = 57 nových spojení TLS, 0 znova):**
/// server s trvalými spojeniami (HTTP/1.1 keep-alive). Skoky po súbore idú úsekmi `bytes=od-po`, telo sa prečíta celé
/// a ďalšia požiadavka ide **tým istým spojením**; súvislé čítanie zväčšuje úsek. Pred opravou každý skok = nové
/// spojenie (`bytes=od-` na celý zvyšok súboru sa nedá dočítať).
#[test]
fn h169_skoky_tym_istym_spojenim() {
    use lyra_prud::KlientHttp;
    use orchidea_media::ZdrojBajtov;
    let data: Arc<Vec<u8>> =
        Arc::new((0..(40usize << 20)).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect());
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let spojeni = Arc::new(AtomicUsize::new(0));
    let rozsahy = Arc::new(Mutex::new(Vec::<String>::new()));
    let (d, sp, rz) = (data.clone(), spojeni.clone(), rozsahy.clone());
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            sp.fetch_add(1, Ordering::SeqCst);
            let (d, rz) = (d.clone(), rz.clone());
            std::thread::spawn(move || {
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut s = s;
                loop {
                    let mut rozsah = None;
                    loop {
                        let mut riadok = String::new();
                        if r.read_line(&mut riadok).unwrap_or(0) == 0 {
                            return;
                        }
                        let riadok = riadok.trim_end();
                        if riadok.is_empty() {
                            break;
                        }
                        if let Some(v) =
                            riadok.strip_prefix("Range: ").or_else(|| riadok.strip_prefix("range: "))
                        {
                            rozsah = Some(v.to_string());
                        }
                    }
                    let r0 = rozsah.unwrap_or_default();
                    rz.lock().unwrap().push(r0.clone());
                    let (a, b) = r0.strip_prefix("bytes=").and_then(|x| x.split_once('-')).unwrap();
                    let od: usize = a.parse().unwrap();
                    let po: usize =
                        if b.is_empty() { d.len() - 1 } else { b.parse::<usize>().unwrap().min(d.len() - 1) };
                    let h = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {od}-{po}/{}\r\nContent-Length: {}\r\n\r\n",
                        d.len(),
                        po + 1 - od
                    );
                    if s.write_all(h.as_bytes()).is_err() || s.write_all(&d[od..=po]).is_err() {
                        return;
                    }
                }
            });
        }
    });
    let bazen: &'static orchidea_siet::bazen::Bazen =
        Box::leak(Box::new(orchidea_siet::bazen::Bazen::novy(4, 8, Duration::from_secs(30))));
    let o = OtvaracHttp::s_klientom(
        KlientHttp::novy(None).s_bazenom(bazen),
        &format!("http://127.0.0.1:{port}/film.mp4?sig=x"),
    )
    .unwrap();
    let volby = VolbyRozsahu { blok: 1 << 20, blokov: 4, ..VolbyRozsahu::default() };
    let z = match ZdrojRozsahu::otvor(Arc::new(o), volby).unwrap() {
        Otvorenie::Rozsah(z) => z,
        Otvorenie::BezRozsahu(o) => panic!("{o:?}"),
    };
    // čítanie ako pri otváraní kontajnera: začiatok, skoky ďalej (fragmenty, Cues na konci), späť, súvislé čítanie
    let mut b = vec![0u8; 4096];
    for p in [0u64, 9 << 20, 17 << 20, 30 << 20, (40 << 20) - 5000, 2 << 20] {
        z.citaj_presne(p, &mut b).unwrap();
        assert_eq!(b[..], data[p as usize..p as usize + 4096]);
    }
    let mut v = vec![0u8; 20 << 20];
    z.citaj_presne(3 << 20, &mut v).unwrap();
    assert!(v[..] == data[3 << 20..23 << 20]);
    let r = rozsahy.lock().unwrap().clone();
    assert_eq!(r[0], "bytes=0-", "prvá požiadavka celý súbor (dĺžka)");
    assert!(r[1..].iter().all(|x| !x.ends_with('-')), "po skoku úseky: {r:?}");
    // súvislé čítanie 20 MiB: úseky rastú (4, 8, 16 MiB) – nie 20 požiadaviek po 1 MiB
    assert!(r.len() <= 10, "{r:?}");
    let n = spojeni.load(Ordering::SeqCst);
    assert!(n <= 2, "skoky majú ísť tým istým spojením: spojení {n}, požiadaviek {}: {r:?}", r.len());
    let st = bazen.stav();
    assert!(st.znova as usize >= r.len() - 2, "{st:?}");
}

/// **H169:** opis otvárania priameho prúdu S3 (pre `FILM_CHYBA … otvorenie trvá dlhšie ako 60 s`) – kontajner
/// z prvých bajtov, požiadavky a MB; adresa nikde.
#[test]
fn h169_opis_otvarania_s3() {
    let data = Arc::new(adts(2000));
    let s = server(data);
    let u = lyra_prud::UlohaS3 {
        adresa: format!("http://127.0.0.1:{}/film?sig=podpis77", s.port),
        hls: false,
        dlzka_ms: None,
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
        bez_servera: false,
        vyber: lyra_prud::s3::VyberBezServera::default(),
    };
    let mut o =
        lyra_prud::otvor_ulohu(&u, None, VolbyVlakna::default(), lyra_prud::VolbyHls::default()).unwrap();
    let zaciatok = Instant::now();
    while o.otvaranie.hotove().is_none() {
        assert!(zaciatok.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(5));
    }
    let t = o.opis_otvarania();
    assert!(
        t.starts_with("kontajner ") && !t.starts_with("kontajner ?") && t.contains("požiadaviek 1,"),
        "{t}"
    );
    assert!(!t.contains("podpis77") && !t.contains("127.0.0.1"), "{t}");
}
