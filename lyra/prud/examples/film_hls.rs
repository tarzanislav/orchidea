//! **Film IPTV cez HLS zo skutočných súborov** – skúšobný program pre nezávislého rozhodcu
//! (`lyra/prud/nastroje/over_film_hls.py`): priečinok so zoznamami a segmentmi (napr. z FFmpeg) podá malým vlastným
//! serverom HTTP/1.1 na `127.0.0.1` pod cestou ako Xtream (`/movie/<meno>/<heslo>/…`, voliteľne s presmerovaním 302
//! na cestu s tokenom) a otvorí ho **tou istou cestou ako prehrávač filmu bez servera**
//! (`otvor_ulohu_so_zvukom` s voľbou zvuku a hranicami filmu, skutočný klient HTTP). Potom:
//!
//! 1. jadro prehrávania povie, či zvuk hrá (`hra=ano|nie` – ako riadok `FILM_ZVUK vyber=…`),
//! 2. všetky pakety zvuku sa dekódujú vlastným dekodérom stopy (počet rámcov, chýb, najväčšia vzorka).
//!
//! Výstup: riadky záznamu HLS a jeden riadok `VYSLEDOK …` (len čísla a slová – bez adries).
//!
//! Použitie: `film_hls <priečinok> <hlavný zoznam> [--presmeruj] [--jazyky cs,sk,en] [--206 <režim>[:<čo>]]`
//!
//! **A Fable 206 (H446, X96 25. 12.: `HLS: zvukové vydanie i/4 sa neotvorilo (segmenty fmp4): … server odpovedal
//! 206`):** `--206` – server na GET **bez poľa `Range`** odpovie stavom 206 Partial Content (RFC 9110 §15.3.7), ako
//! server poskytovateľa IPTV. Režimy: `cele` (`Content-Range: bytes 0-(n−1)/n`, celé telo), `bez` (bez
//! `Content-Range`), `hviezda` (`bytes 0-(n−1)/*`), `velke` (jednotka `Bytes`), `cast<k>` (len prvých `k` bajtov,
//! `bytes 0-(k−1)/n` – zvyšok dá až na požiadavky s `Range`, zakaždým najviac `k` bajtov), `od` (úsek „odinakiaľ“
//! `bytes 1000-(999+n)/(2000+n)` s celým telom – server skladá odpoveď z väčšieho súboru a hlási jeho rozsah).
//! **H448** (X96 25. 12., obraz 95cba41): `virtualny` – „virtuálny súbor“: `bytes 0-(n−1)/(n+1000000)` s celým telom
//! a **aj na požiadavku s `Range` to isté** (server `Range` ignoruje; telo je celý zdroj adresy, celok patrí väčšiemu
//! súboru).
//! `<čo>`: `zvuk` (predvolené – inicializácia a segmenty zvukových vydaní), `segmenty` (aj obraz), `vsetko` (aj
//! zoznamy).

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lyra_prud::{KontajnerVoVlakne, VolbaZvuku, VolbyHls, VolbyVlakna};
use orchidea_media::hls::{HranicaObrazu, HraniceFilmu};
use orchidea_media::kontajner::Kontajner;
use orchidea_media::prehravanie::{Prehravanie, VolbyPrehravania, vystup_zvuku};
use orchidea_media::r5::{FormatVzoriekHdmi, SchopnostiHdmi};
use orchidea_media::stopa::DruhStopy;
use orchidea_media::{BlokZvuku, Kodek, RozlozenieKanalov, VolbyZvuku, VzorkyZvuku};

const KOREN: &str = "/movie/meno/heslo/";
const PO_PRESMEROVANI: &str = "/cdn/token123/";

/// A Fable 206: ako server odpovie na GET bez poľa `Range`.
#[derive(Clone, Copy, PartialEq)]
enum Rezim206 {
    Nie,
    Cele,
    Bez,
    Hviezda,
    Velke,
    Cast(usize),
    Od,
    Virtualny,
}

/// A Fable 206: ktorým súborom platí [`Rezim206`].
#[derive(Clone, Copy, PartialEq)]
enum Co206 {
    Zvuk,
    Segmenty,
    Vsetko,
}

#[derive(Clone, Copy)]
struct Server {
    presmeruj: bool,
    rezim: Rezim206,
    co: Co206,
}

impl Server {
    /// Platí režim 206 pre súbor `meno` (posledná časť cesty)? Zvukové vydania rozhodcu sú `i<n>.mp4`, `s<n>_….*`
    /// a `p<n>.m4s|.ts` (jeden súbor s úsekmi) s `n` ≥ 1; obraz má `n` = 0.
    fn plati(&self, meno: &str) -> bool {
        let meno = meno.rsplit('/').next().unwrap_or(meno);
        let zoznam = meno.ends_with(".m3u8");
        let zvuk = !zoznam
            && meno.len() > 1
            && matches!(meno.as_bytes()[0], b'i' | b's' | b'p')
            && matches!(meno.as_bytes()[1], b'1'..=b'9');
        match self.co {
            Co206::Zvuk => zvuk,
            Co206::Segmenty => !zoznam,
            Co206::Vsetko => true,
        }
    }
}

fn odpovedz(mut s: TcpStream, priecinok: &Path, srv: Server, pocty: &Mutex<[u64; 3]>) {
    // hlavička a telo idú dvoma zápismi – bez čakania na potvrdenie prvého (inak 40 ms na odpoveď)
    let _ = s.set_nodelay(true);
    let Ok(c) = s.try_clone() else { return };
    let mut r = BufReader::new(c);
    loop {
        let mut prvy = String::new();
        if r.read_line(&mut prvy).unwrap_or(0) == 0 {
            return;
        }
        let mut rozsah = None;
        loop {
            let mut h = String::new();
            if r.read_line(&mut h).unwrap_or(0) == 0 {
                return;
            }
            let h = h.trim_end();
            if h.is_empty() {
                break;
            }
            if let Some(v) = h.to_ascii_lowercase().strip_prefix("range: bytes=") {
                let (a, b) = v.split_once('-').unwrap_or((v, ""));
                rozsah = Some((a.parse::<usize>().unwrap_or(0), b.parse::<usize>().ok()));
            }
        }
        let cesta = prvy.split(' ').nth(1).unwrap_or("/").split('?').next().unwrap_or("/").to_string();
        let ok = if srv.presmeruj && cesta.starts_with(KOREN) && cesta.ends_with(".m3u8") {
            let kam = format!("{PO_PRESMEROVANI}{}?token=tajny", &cesta[KOREN.len()..]);
            write!(s, "HTTP/1.1 302 Found\r\nLocation: {kam}\r\nContent-Length: 0\r\n\r\n")
        } else {
            let meno = cesta.strip_prefix(KOREN).or_else(|| cesta.strip_prefix(PO_PRESMEROVANI));
            let subor = meno
                .filter(|m| !m.split('/').any(|c| c == ".."))
                .and_then(|m| std::fs::read(priecinok.join(m)).ok());
            let rezim = if meno.is_some_and(|m| srv.plati(m)) { srv.rezim } else { Rezim206::Nie };
            // `cast<k>`: aj na požiadavku s `Range` najviac `k` bajtov
            let strop = match rezim {
                Rezim206::Cast(k) => k.max(1),
                _ => usize::MAX,
            };
            match (subor, rozsah) {
                // H448: virtuálny súbor – na `Range` aj bez neho ten istý úsek od 0 s väčším celkom
                (Some(d), r) if rezim == Rezim206::Virtualny && !d.is_empty() => {
                    let n = d.len();
                    pocty.lock().expect("počty")[if r.is_some() { 2 } else { 1 }] += 1;
                    write!(
                        s,
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-{}/{}\r\nContent-Length: {n}\r\n\r\n",
                        n - 1,
                        n + 1_000_000
                    )
                    .and_then(|_| s.write_all(&d))
                }
                (Some(d), Some((od, po))) if od < d.len() => {
                    let po = po.unwrap_or(d.len() - 1).min(d.len() - 1).min(od.saturating_add(strop - 1));
                    pocty.lock().expect("počty")[2] += 1;
                    write!(
                        s,
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {od}-{po}/{}\r\nContent-Length: {}\r\n\r\n",
                        d.len(),
                        po + 1 - od
                    )
                    .and_then(|_| s.write_all(&d[od..=po]))
                }
                (Some(d), None) if rezim != Rezim206::Nie && !d.is_empty() => {
                    let n = d.len();
                    let (pole, telo) = match rezim {
                        Rezim206::Cele => (format!("Content-Range: bytes 0-{}/{n}\r\n", n - 1), &d[..]),
                        Rezim206::Hviezda => (format!("Content-Range: bytes 0-{}/*\r\n", n - 1), &d[..]),
                        Rezim206::Velke => (format!("Content-Range: Bytes 0-{}/{n}\r\n", n - 1), &d[..]),
                        Rezim206::Cast(_) => {
                            let k = strop.min(n);
                            (format!("Content-Range: bytes 0-{}/{n}\r\n", k - 1), &d[..k])
                        }
                        Rezim206::Od => {
                            (format!("Content-Range: bytes 1000-{}/{}\r\n", 999 + n, 2000 + n), &d[..])
                        }
                        Rezim206::Bez | Rezim206::Nie | Rezim206::Virtualny => (String::new(), &d[..]),
                    };
                    pocty.lock().expect("počty")[1] += 1;
                    write!(s, "HTTP/1.1 206 Partial Content\r\n{pole}Content-Length: {}\r\n\r\n", telo.len())
                        .and_then(|_| s.write_all(telo))
                }
                (Some(d), _) => {
                    pocty.lock().expect("počty")[0] += 1;
                    write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", d.len())
                        .and_then(|_| s.write_all(&d))
                }
                (None, _) => write!(s, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n"),
            }
        };
        if ok.and_then(|_| s.flush()).is_err() {
            return;
        }
    }
}

/// Spustí server; vráti port a počty odpovedí [200, 206 bez `Range`, 206 s `Range`].
fn server(priecinok: PathBuf, srv: Server) -> (u16, Arc<Mutex<[u64; 3]>>) {
    let l = TcpListener::bind("127.0.0.1:0").expect("server");
    let port = l.local_addr().expect("port").port();
    let pocty = Arc::new(Mutex::new([0u64; 3]));
    let p2 = pocty.clone();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let (p, c) = (priecinok.clone(), p2.clone());
            std::thread::spawn(move || odpovedz(s, &p, srv, &c));
        }
    });
    (port, pocty)
}

fn tv_stereo() -> SchopnostiHdmi {
    SchopnostiHdmi {
        formaty: vec![FormatVzoriekHdmi::S32Le, FormatVzoriekHdmi::S16Le],
        max_kanalov: 2,
        frekvencie: vec![44_100, 48_000],
        max_bitov: 24,
        priechod_ac3: false,
        priechod_eac3: false,
        oneskorenie_tv_ns: None,
    }
}

struct Otvoreny {
    k: KontajnerVoVlakne,
    volba: Arc<VolbaZvuku>,
    riadky: Vec<String>,
}

fn otvor(adresa: &str, jazyky: &[String]) -> Result<Otvoreny, String> {
    let mut u = lyra_prud::UlohaS3 {
        hls: true,
        adresa: adresa.to_string(),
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
        adresa_suboru: None,
        bez_servera: true,
        vyber: lyra_prud::s3::VyberBezServera::default(),
    };
    u.vyber.poradie_jazykov = jazyky.to_vec();
    let volba = VolbaZvuku::s_poradim(None, &u.vyber.poradie_jazykov);
    let riadky = Arc::new(Mutex::new(Vec::<String>::new()));
    let r = riadky.clone();
    let volby = VolbyHls {
        hlasenie: Some(Arc::new(move |t: &str| r.lock().expect("riadky").push(t.into()))),
        film: Some(HraniceFilmu {
            obraz: vec![
                HranicaObrazu { kodek: Kodek::H264, sirka: 1920, vyska: 1080, bitov: 8 },
                HranicaObrazu { kodek: Kodek::Hevc, sirka: 3840, vyska: 2160, bitov: 10 },
            ],
            zvuk: vec![Kodek::Aac, Kodek::Ac3, Kodek::Eac3],
            strop: (1920, 1080),
        }),
        ..VolbyHls::default()
    };
    let mut o =
        lyra_prud::s3::otvor_ulohu_so_zvukom(&u, None, VolbyVlakna::default(), volby, Some(volba.clone()))
            .map_err(|e| e.to_string())?;
    let od = Instant::now();
    let k = loop {
        if let Some(k) = o.otvaranie.hotove() {
            break k.map_err(|e| e.to_string())?;
        }
        if od.elapsed() > Duration::from_secs(120) {
            return Err("otváranie trvá".into());
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let riadky = riadky.lock().expect("riadky").clone();
    Ok(Otvoreny { k, volba, riadky })
}

fn main() {
    let mut a = std::env::args().skip(1);
    let (Some(priecinok), Some(hlavny)) = (a.next(), a.next()) else {
        eprintln!(
            "použitie: film_hls <priečinok> <hlavný zoznam> [--presmeruj] [--jazyky cs,sk,en] [--206 <režim>[:<čo>]]"
        );
        std::process::exit(2);
    };
    let mut jazyky = vec!["cs".to_string(), "sk".into(), "en".into(), "povodny".into()];
    let mut srv = Server { presmeruj: false, rezim: Rezim206::Nie, co: Co206::Zvuk };
    while let Some(x) = a.next() {
        match x.as_str() {
            "--presmeruj" => srv.presmeruj = true,
            "--jazyky" => {
                jazyky = a.next().unwrap_or_default().split(',').map(str::to_string).collect();
            }
            "--206" => {
                let h = a.next().unwrap_or_default();
                let (rezim, co) = h.split_once(':').unwrap_or((&h, "zvuk"));
                srv.rezim = match rezim {
                    "cele" => Rezim206::Cele,
                    "bez" => Rezim206::Bez,
                    "hviezda" => Rezim206::Hviezda,
                    "velke" => Rezim206::Velke,
                    "od" => Rezim206::Od,
                    "virtualny" => Rezim206::Virtualny,
                    r => match r.strip_prefix("cast").and_then(|k| k.parse().ok()) {
                        Some(k) => Rezim206::Cast(k),
                        None => {
                            eprintln!("--206: neznámy režim {r}");
                            std::process::exit(2);
                        }
                    },
                };
                srv.co = match co {
                    "segmenty" => Co206::Segmenty,
                    "vsetko" => Co206::Vsetko,
                    _ => Co206::Zvuk,
                };
            }
            _ => {}
        }
    }
    let (port, pocty) = server(PathBuf::from(priecinok), srv);
    let adresa = format!("http://127.0.0.1:{port}{KOREN}{hlavny}");

    // 1. jadro prehrávania: hrá zvuk?
    let (hra, chyba_jadra) = match otvor(&adresa, &jazyky) {
        Ok(o) => match Prehravanie::otvor(Box::new(o.k), &tv_stereo(), &VolbyPrehravania::default()) {
            Ok(p) => (p.info().zvuk.is_some(), p.info().chyba_zvuku.clone()),
            Err(e) => (false, Some(e.to_string())),
        },
        Err(e) => (false, Some(e)),
    };

    // 2. všetky pakety a dekódovanie zvuku
    let mut o = match otvor(&adresa, &jazyky) {
        Ok(o) => o,
        Err(e) => {
            println!("VYSLEDOK otvorene=nie hra=nie chyba={}", e.replace(' ', "_"));
            return;
        }
    };
    for r in &o.riadky {
        println!("{r}");
    }
    let stopy = o.k.stopy().to_vec();
    let zvuk = stopy.iter().position(|s| s.druh == DruhStopy::Zvuk);
    let obraz = stopy.iter().position(|s| s.druh == DruhStopy::Video);
    let mut dekoder =
        zvuk.and_then(|i| vystup_zvuku(&stopy[i], &tv_stereo(), VolbyZvuku::default(), None).ok());
    let mut blok = BlokZvuku::f32(48_000, RozlozenieKanalov::STEREO);
    let (mut paketov_zvuku, mut paketov_obrazu, mut ramcov, mut chyb, mut spicka) =
        (0u64, 0u64, 0u64, 0u64, 0f32);
    let (mut prvy_zvuk, mut prvy_obraz) = (None, None);
    let mut prva_chyba = None;
    let od = Instant::now();
    loop {
        match o.k.dalsi_paket() {
            Ok(Some(p)) => {
                let cas = p
                    .pts
                    .and_then(|t| orchidea_media::cas::na_ns(t, stopy[p.stopa].zakladna))
                    .map(|t| t / 1_000_000);
                if Some(p.stopa) == obraz {
                    paketov_obrazu += 1;
                    prvy_obraz = prvy_obraz.or(cas);
                } else if Some(p.stopa) == zvuk {
                    paketov_zvuku += 1;
                    prvy_zvuk = prvy_zvuk.or(cas);
                    if let Some((_, Some(d))) = dekoder.as_mut() {
                        match d.dekoduj(&p, &mut blok) {
                            Ok(()) => {
                                ramcov += blok.ramcov as u64;
                                if let VzorkyZvuku::F32(v) = &blok.vzorky {
                                    spicka = v.iter().fold(spicka, |m, x| m.max(x.abs()));
                                }
                            }
                            Err(e) => {
                                chyb += 1;
                                prva_chyba.get_or_insert(e.to_string());
                            }
                        }
                    }
                }
            }
            Ok(None) if o.k.caka_na_udaje() => {
                if od.elapsed() > Duration::from_secs(120) {
                    prva_chyba.get_or_insert("čítanie sa zaseklo".into());
                    break;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            Ok(None) => break,
            Err(e) => {
                prva_chyba.get_or_insert(format!("kontajner: {e}"));
                break;
            }
        }
    }
    let z = zvuk.map(|i| &stopy[i]);
    let pocty = *pocty.lock().expect("počty");
    let vyber = o.volba.vyber();
    let neotvorene = o.volba.neotvorene();
    let slovo = |t: Option<String>| t.map_or("-".to_string(), |t| t.replace(' ', "_"));
    println!(
        "VYSLEDOK otvorene=ano hra={} vyber={} vybrate={} jazyk={} dovod={} neotvorenych={} segmenty={} kodek={} \
         frekvencia={} kanalov={} dekoder={} paketov_obrazu={paketov_obrazu} paketov_zvuku={paketov_zvuku} \
         ramcov={ramcov} chyb={chyb} spicka={spicka:.3} prvy_obraz_ms={} prvy_zvuk_ms={} chyba_jadra={} \
         chyba_vydania={} chyba={} odpovedi_200={} odpovedi_206_bez_range={} odpovedi_206_s_range={}",
        if hra { "ano" } else { "nie" },
        vyber.as_ref().map_or("-", |v| v.druh.slovo()),
        vyber.as_ref().and_then(|v| v.poradie).map_or("-".to_string(), |i| (i + 1).to_string()),
        z.and_then(|s| s.jazyk.clone()).unwrap_or_else(|| "-".into()),
        vyber.as_ref().map_or("-", |v| v.dovod),
        vyber.as_ref().map_or(0, |v| v.neotvorenych),
        o.volba.segmenty().unwrap_or("-"),
        z.map_or("-".to_string(), |s| s.kodek.meno().replace(' ', "_")),
        z.and_then(|s| s.zvuk).map_or(0, |p| p.frekvencia),
        z.and_then(|s| s.zvuk).map_or(0, |p| p.kanalov),
        match &dekoder {
            Some((_, Some(d))) => format!("{}Hz/{}k", d.parametre().frekvencia, d.parametre().kanalov),
            Some((_, None)) => "priechod".into(),
            None => "-".into(),
        },
        prvy_obraz.map_or("-".to_string(), |t| t.to_string()),
        prvy_zvuk.map_or("-".to_string(), |t| t.to_string()),
        slovo(chyba_jadra),
        slovo(neotvorene.map(|x| x.0)),
        slovo(prva_chyba),
        pocty[0],
        pocty[1],
        pocty[2],
    );
}
