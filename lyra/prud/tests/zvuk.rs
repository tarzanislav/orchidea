//! H75 – **zvuk v samostatnom vydaní HLS** (`EXT-X-MEDIA:TYPE=AUDIO` s `URI`, RFC 8216 §4.3.4.1, príklad §8.6):
//! hlavný zoznam s variantom len s obrazom (MPEG-TS, H.264) a dvoma zvukovými vydaniami (MPEG-TS, ADTS) v
//! samostatných zoznamoch. Výstup má stopu obrazu aj zvuku, pakety spojené podľa času (PTS) a zvuk vybratý podľa
//! poradia jazykov cs → sk → en → `DEFAULT=YES` → prvé. Skúšobný server v pamäti.

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lyra_prud::{Stahovac, VolbyHls, hls, vyber_zvuk};
use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::cas::na_ns;
use orchidea_media::hls::{DruhVydania, Vydanie};
use orchidea_media::kontajner::Kontajner;
use orchidea_media::stopa::DruhStopy;

#[allow(dead_code, clippy::too_many_arguments)]
#[path = "../../../media/tests/spolocne/ts.rs"]
mod ts;

const ZAKLAD: &str = "http://iptv.test/kanal/";
const SEGMENTOV: u64 = 3;
/// rámcov ADTS (1024 vzoriek pri 48 kHz) v `SEGMENTOV` sekundách
const RAMCOV: u64 = (SEGMENTOV * 48_000).div_ceil(1024);
const ZACIATOK: u64 = 900_000; // 10 s – časy ako v skutočnom vysielaní nezačínajú nulou

/// Segment obrazu `k` (1 s, 25 snímok H.264, PTS = DTS).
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

/// Segment zvuku `k`: rámce ADTS, ktoré začínajú v sekunde `k`, každý vo vlastnom PES; výplň `v` (jazyk). PID 0x100
/// ako obraz – samostatné vydanie mávajú rovnaké číslo stopy (PID, fMP4 `track_ID` 1), spojený prúd ho musí zmeniť.
fn segment_zvuku(k: u64, v: u8) -> Vec<u8> {
    let mut z = ts::Zapisovac::novy(188);
    z.pat(&[(1, 0x1000)]);
    z.pmt(0x1000, 1, &[], &[(0x0F, 0x100, vec![])]);
    let od = (k * 48_000).div_ceil(1024);
    let po = ((k + 1) * 48_000).div_ceil(1024).min(RAMCOV);
    for f in od..po {
        z.pes(0x100, 0xC0, Some(ZACIATOK + f * 1920), None, true, &ts::adts(200, v), true);
    }
    z.data
}

fn medialny(predpona: &str) -> String {
    let mut t = String::from("#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:0\n");
    for k in 0..SEGMENTOV {
        t += &format!("#EXTINF:1.000,\n{predpona}{k}.ts\n");
    }
    t + "#EXT-X-ENDLIST\n"
}

/// Hlavný zoznam podľa RFC 8216 §8.6 (zvuk v samostatných zoznamoch, variant bez zvuku).
const HLAVNY: &str = "#EXTM3U\n\
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aac\",LANGUAGE=\"en\",NAME=\"English\",DEFAULT=YES,AUTOSELECT=YES,URI=\"en/zvuk.m3u8\"\n\
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aac\",LANGUAGE=\"cs\",NAME=\"Cesky\",DEFAULT=NO,AUTOSELECT=YES,URI=\"cs/zvuk.m3u8\"\n\
#EXT-X-STREAM-INF:BANDWIDTH=2560000,CODECS=\"avc1.640028,mp4a.40.2\",RESOLUTION=1280x720,FRAME-RATE=50,AUDIO=\"aac\"\n\
obraz/index.m3u8\n";

struct Server {
    subory: HashMap<String, Vec<u8>>,
    poziadavky: Mutex<Vec<String>>,
}

impl Stahovac for Server {
    fn stiahni(&self, adresa: &str, _rozsah: Option<(u64, u64)>) -> Vysledok<Box<dyn Read + Send>> {
        self.poziadavky.lock().unwrap().push(adresa.to_string());
        let d = self.subory.get(adresa).cloned();
        let d = d.ok_or_else(|| Chyba::VstupVystup("sieť: server odpovedal 404".into()))?;
        Ok(Box::new(Cursor::new(d)))
    }
}

fn server() -> Arc<Server> {
    let mut m = HashMap::from([
        (format!("{ZAKLAD}hlavny.m3u8"), HLAVNY.as_bytes().to_vec()),
        (format!("{ZAKLAD}obraz/index.m3u8"), medialny("o").into_bytes()),
        (format!("{ZAKLAD}en/zvuk.m3u8"), medialny("z").into_bytes()),
        (format!("{ZAKLAD}cs/zvuk.m3u8"), medialny("z").into_bytes()),
    ]);
    for k in 0..SEGMENTOV {
        m.insert(format!("{ZAKLAD}obraz/o{k}.ts"), segment_obrazu(k));
        m.insert(format!("{ZAKLAD}en/z{k}.ts"), segment_zvuku(k, 0xE7));
        m.insert(format!("{ZAKLAD}cs/z{k}.ts"), segment_zvuku(k, 0xC5));
    }
    Arc::new(Server { subory: m, poziadavky: Mutex::new(Vec::new()) })
}

#[test]
fn rfc8216_8_6_samostatny_zvuk_spojeny_podla_pts() {
    let s = server();
    let riadky = Arc::new(Mutex::new(Vec::<String>::new()));
    let r = riadky.clone();
    let volby = VolbyHls {
        hlasenie: Some(Arc::new(move |t: &str| r.lock().unwrap().push(t.into()))),
        ..VolbyHls::default()
    };
    let mut k = hls::otvor(s.clone(), &format!("{ZAKLAD}hlavny.m3u8"), volby).unwrap();
    let stopy = k.stopy().to_vec();
    let obraz = stopy.iter().position(|t| t.druh == DruhStopy::Video).expect("stopa obrazu");
    let zvuk = stopy.iter().position(|t| t.druh == DruhStopy::Zvuk).expect("stopa zvuku navyše");
    let mut pakety = Vec::new();
    let zaciatok = Instant::now();
    loop {
        match k.dalsi_paket().unwrap() {
            Some(p) => pakety.push(p),
            None if k.caka_na_udaje() => {
                assert!(zaciatok.elapsed() < Duration::from_secs(20), "zaseklo sa");
                std::thread::sleep(Duration::from_millis(1));
            }
            None => break,
        }
    }
    assert_ne!(stopy[obraz].cislo, stopy[zvuk].cislo, "čísla stôp jedinečné");
    let obrazu: Vec<_> = pakety.iter().filter(|p| p.stopa == obraz).collect();
    let zvuku: Vec<_> = pakety.iter().filter(|p| p.stopa == zvuk).collect();
    assert_eq!(obrazu.len() as u64, 25 * SEGMENTOV);
    assert_eq!(zvuku.len() as u64, RAMCOV);
    // vybratá čeština (výplň 0xC5), nie predvolená angličtina
    assert!(zvuku.iter().all(|p| p.data.len() == 200 && p.data[199] == 0xC5));
    // časy zladené: spolu podľa PTS (neklesajú), oba prúdy od toho istého začiatku
    let casy: Vec<i64> =
        pakety.iter().map(|p| na_ns(p.pts.unwrap(), stopy[p.stopa].zakladna).unwrap()).collect();
    assert!(casy.windows(2).all(|w| w[0] <= w[1]), "pakety podľa času");
    assert_eq!(obrazu[0].pts, Some(ZACIATOK as i64));
    assert_eq!(zvuku[0].pts.map(|t| na_ns(t, stopy[zvuk].zakladna).unwrap()), Some(10_000_000_000));
    assert_eq!(*riadky.lock().unwrap(), ["HLS: zvukových vydaní 2 (jazyky en,cs), vybraté cs"]);
    // anglický zvuk sa nesťahuje
    assert!(!s.poziadavky.lock().unwrap().iter().any(|a| a.contains("/en/")));
}

fn vydanie(jazyk: Option<&str>, predvolene: bool, automaticky: bool, adresa: bool) -> Vydanie {
    Vydanie {
        druh: DruhVydania::Zvuk,
        skupina: "a".into(),
        meno: "x".into(),
        jazyk: jazyk.map(Into::into),
        predvolene,
        automaticky,
        adresa: adresa.then(|| "http://x/z.m3u8".to_string()),
        kanalov: Some(2),
        vynutene: false,
        charakteristiky: None,
    }
}

#[test]
fn poradie_jazykov_zvuku() {
    let v =
        |j: &[(Option<&str>, bool)]| j.iter().map(|&(j, d)| vydanie(j, d, true, true)).collect::<Vec<_>>();
    // cs → sk → en → DEFAULT=YES → prvé
    assert_eq!(vyber_zvuk(&v(&[(Some("en"), true), (Some("de"), false), (Some("cs"), false)]), "a"), Some(2));
    assert_eq!(vyber_zvuk(&v(&[(Some("en"), true), (Some("slk"), false)]), "a"), Some(1));
    assert_eq!(vyber_zvuk(&v(&[(Some("cs-CZ"), false), (Some("sk"), true)]), "a"), Some(0));
    assert_eq!(vyber_zvuk(&v(&[(Some("de"), false), (Some("ENG"), false)]), "a"), Some(1));
    assert_eq!(vyber_zvuk(&v(&[(Some("de"), false), (Some("fr"), true)]), "a"), Some(1));
    assert_eq!(vyber_zvuk(&v(&[(Some("de"), false), (None, false)]), "a"), Some(0));
    assert_eq!(vyber_zvuk(&v(&[(Some("cs"), false)]), "iná skupina"), None);
    // v rámci jazyka hlavný zvuk (DEFAULT, AUTOSELECT) pred komentárom
    let mut w = vec![vydanie(Some("en"), false, false, true), vydanie(Some("en"), true, true, true)];
    assert_eq!(vyber_zvuk(&w, "a"), Some(1));
    // titulky sa nepočítajú
    w[1].druh = DruhVydania::Titulky;
    assert_eq!(vyber_zvuk(&w, "a"), Some(0));
    assert_eq!(
        lyra_prud::riadok_zvuku(
            &[vydanie(Some("ces"), true, true, false), vydanie(None, false, false, true)],
            "a",
            Some(0)
        ),
        "HLS: zvukových vydaní 2 (jazyky cs,?), vybraté cs (vo variante)"
    );
}

/// Pakety do konca (VOD) alebo kým nie je `n` paketov obrazu (živý).
fn citaj_obraz(k: &mut dyn Kontajner, obraz: usize, n: usize) -> Vec<orchidea_media::Paket> {
    let mut v = Vec::new();
    let zaciatok = Instant::now();
    while v.iter().filter(|p: &&orchidea_media::Paket| p.stopa == obraz).count() < n {
        match k.dalsi_paket().unwrap() {
            Some(p) => v.push(p),
            None if k.caka_na_udaje() => {
                assert!(zaciatok.elapsed() < Duration::from_secs(20), "obraz čaká na zvuk – zaseklo sa");
                std::thread::sleep(Duration::from_millis(1));
            }
            None => break,
        }
    }
    v
}

/// Chyba zvukového zoznamu obraz nezastaví. **H408:** zoznam s koncom (VOD, film) – keď sa vybraté vydanie (cs)
/// neotvorí, hrá záložné (en, `DEFAULT=YES`); predtým len obraz. Keď sa neotvorí žiadne, len obraz ako doteraz.
#[test]
fn zvukovy_zoznam_chyba_obraz_hra() {
    for (chybaju, stop, riadok) in [
        (&["cs"][..], 2, "HLS: zvukové vydanie sa neotvorilo (1×) – hrá záložné vydanie"),
        (&["cs", "en"][..], 1, "HLS: zvukové vydanie sa neotvorilo – len obraz"),
    ] {
        let mut s = Arc::into_inner(server()).unwrap();
        for j in chybaju {
            s.subory.remove(&format!("{ZAKLAD}{j}/zvuk.m3u8"));
        }
        let s = Arc::new(s);
        let riadky = Arc::new(Mutex::new(Vec::<String>::new()));
        let r = riadky.clone();
        let volby = VolbyHls {
            hlasenie: Some(Arc::new(move |t: &str| r.lock().unwrap().push(t.into()))),
            ..VolbyHls::default()
        };
        let mut k = hls::otvor(s, &format!("{ZAKLAD}hlavny.m3u8"), volby).unwrap();
        assert_eq!(k.stopy().len(), stop, "{chybaju:?}");
        let p = citaj_obraz(&mut k, 0, usize::MAX);
        assert_eq!(p.iter().filter(|x| x.stopa == 0).count() as u64, 25 * SEGMENTOV, "celý obraz");
        assert_eq!(p.len() as u64 > 25 * SEGMENTOV, stop == 2, "pakety záložného zvuku");
        // H408b: pred súhrnným riadkom riadok o každom neotvorenom vydaní s dôvodom (bez adries)
        let riadky = riadky.lock().unwrap();
        assert!(riadky[1].starts_with("HLS: zvukové vydanie 1/2 sa neotvorilo (segmenty ?): "), "{riadky:?}");
        assert!(!riadky[1].contains("iptv.test"), "{riadky:?}");
        assert_eq!(riadky.last().map(String::as_str), Some(riadok));
    }
}

#[test]
fn zivy_zvuk_404_obraz_sa_nezastavi() {
    // živé zoznamy (bez ENDLIST); zvukový segment 1 server nemá (404) – zvuk sa obnoví skokom, obraz ide ďalej
    let mut s = Arc::into_inner(server()).unwrap();
    for z in ["obraz/index.m3u8", "cs/zvuk.m3u8"] {
        let t = String::from_utf8(s.subory[&format!("{ZAKLAD}{z}")].clone()).unwrap();
        s.subory.insert(format!("{ZAKLAD}{z}"), t.replace("#EXT-X-ENDLIST\n", "").into_bytes());
    }
    s.subory.remove(&format!("{ZAKLAD}cs/z1.ts"));
    let s = Arc::new(s);
    let volby = VolbyHls { prvy_odstup: Duration::from_millis(2), ..VolbyHls::default() };
    let mut k = hls::otvor(s, &format!("{ZAKLAD}hlavny.m3u8"), volby).unwrap();
    let obraz = k.stopy().iter().position(|t| t.druh == DruhStopy::Video).unwrap();
    let zvuk = k.stopy().iter().position(|t| t.druh == DruhStopy::Zvuk).unwrap();
    // živý zoznam: začiatok 3 cieľové trvania od konca = segment 0; posledná snímka príde až s ďalším segmentom
    let p = citaj_obraz(&mut k, obraz, 25 * SEGMENTOV as usize - 1);
    assert!(p.iter().any(|p| p.stopa == zvuk), "zvuk segmentu 0 prišiel");
    // po 404 v okne skok za chýbajúci segment – zvuk segmentu 2 tiež
    let zvuku = p.iter().filter(|p| p.stopa == zvuk).count() as u64;
    assert!(zvuku >= 47, "{zvuku}");
}

/// Segment „packed audio“ (RFC 8216 §3.4): značka ID3v2.4 s PRIV `com.apple.streaming.transportStreamTimestamp`
/// (čas 90 kHz) a rámce ADTS bez MPEG-TS.
fn segment_adts(k: u64, v: u8) -> Vec<u8> {
    let od = (k * 48_000).div_ceil(1024);
    let po = ((k + 1) * 48_000).div_ceil(1024).min(RAMCOV);
    let mut priv_ = b"com.apple.streaming.transportStreamTimestamp\0".to_vec();
    priv_.extend_from_slice(&(od * 1920).to_be_bytes());
    let synch =
        |n: usize| [(n >> 21) as u8 & 0x7F, (n >> 14) as u8 & 0x7F, (n >> 7) as u8 & 0x7F, n as u8 & 0x7F];
    let mut ramec = b"PRIV".to_vec();
    ramec.extend_from_slice(&synch(priv_.len()));
    ramec.extend_from_slice(&[0, 0]);
    ramec.extend_from_slice(&priv_);
    let mut d = b"ID3\x04\x00\x00".to_vec();
    d.extend_from_slice(&synch(ramec.len()));
    d.extend_from_slice(&ramec);
    for _ in od..po {
        d.extend_from_slice(&ts::adts(200, v));
    }
    d
}

#[test]
fn zvuk_adts_bez_casu_posunuty_na_obraz() {
    // obraz od 100 s (MPEG-TS), zvuk „packed audio“ ADTS – čítačka čas zo značky ID3 zatiaľ neberie (začína 0)
    let mut s = Arc::into_inner(server()).unwrap();
    for k in 0..SEGMENTOV {
        let mut z = ts::Zapisovac::novy(188);
        z.pat(&[(1, 0x1000)]);
        z.pmt(0x1000, 1, &[], &[(0x1B, 0x100, vec![])]);
        for f in 0..25 {
            let t = 9_000_000 + (k * 25 + f) * 3600;
            z.pes(0x100, 0xE0, Some(t), Some(t), f == 0, &ts::h264(f == 0, 300, f as u8), false);
        }
        s.subory.insert(format!("{ZAKLAD}obraz/o{k}.ts"), z.data);
        s.subory.insert(format!("{ZAKLAD}cs/z{k}.aac"), segment_adts(k, 0xC5));
    }
    let zoznam = medialny("z").replace(".ts", ".aac");
    s.subory.insert(format!("{ZAKLAD}cs/zvuk.m3u8"), zoznam.into_bytes());
    let riadky = Arc::new(Mutex::new(Vec::<String>::new()));
    let r = riadky.clone();
    let volby = VolbyHls {
        hlasenie: Some(Arc::new(move |t: &str| r.lock().unwrap().push(t.into()))),
        ..VolbyHls::default()
    };
    let mut k = hls::otvor(Arc::new(s), &format!("{ZAKLAD}hlavny.m3u8"), volby).unwrap();
    let stopy = k.stopy().to_vec();
    let zvuk = stopy.iter().position(|t| t.druh == DruhStopy::Zvuk).expect("stopa zvuku");
    let p = citaj_obraz(&mut k, 0, usize::MAX);
    let zvuku: Vec<_> = p.iter().filter(|p| p.stopa == zvuk).collect();
    assert_eq!(p.len() as u64 - zvuku.len() as u64, 25 * SEGMENTOV, "všetok obraz");
    assert_eq!(zvuku.len() as u64, RAMCOV, "všetok zvuk (ID3 na začiatku každého segmentu)");
    let prvy = na_ns(zvuku[0].pts.unwrap(), stopy[zvuk].zakladna).unwrap();
    assert!((prvy - 100_000_000_000).abs() < 50_000_000, "zvuk na začiatku obrazu: {prvy}");
    let casy: Vec<i64> = p.iter().map(|p| na_ns(p.pts.unwrap(), stopy[p.stopa].zakladna).unwrap()).collect();
    assert!(casy.windows(2).all(|w| w[0] <= w[1]), "pakety podľa času");
    assert_eq!(
        riadky.lock().unwrap()[1],
        "HLS: časy zvuku a obrazu sa líšia o 100 s – zvuk posunutý na začiatok obrazu"
    );
}

/// H83: poradie jazykov z nastavení Domova (H79) – HLS vydanie aj vydanie MPEG-TS; `povodny` = `DEFAULT=YES`.
#[test]
fn h83_poradie_jazykov_z_nastaveni() {
    use lyra_prud::volba_zvuku::{POVODNY, ZvukoveVydanie, poradie_z_nastaveni, predvolene_poradie};
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<String>>();
    assert_eq!(predvolene_poradie(), s(&["cs", "sk", "en", POVODNY]));
    assert_eq!(poradie_z_nastaveni(&[]), predvolene_poradie());
    assert_eq!(poradie_z_nastaveni(&s(&["eng", "ces", "en", "povodny"])), s(&["en", "cs", POVODNY]));
    let v =
        |j: &[(Option<&str>, bool)]| j.iter().map(|&(j, d)| vydanie(j, d, true, true)).collect::<Vec<_>>();
    let hls = v(&[(Some("de"), true), (Some("en"), false), (Some("cs"), false)]);
    // predvolené cs → sk → en
    assert_eq!(lyra_prud::vyber_zvuk_poradie(&hls, "a", None, &predvolene_poradie()), Some(2));
    // vlastník: en pred cs
    assert_eq!(lyra_prud::vyber_zvuk_poradie(&hls, "a", None, &s(&["en", "cs"])), Some(1));
    // pôvodný pred en = DEFAULT=YES (nemčina)
    assert_eq!(lyra_prud::vyber_zvuk_poradie(&hls, "a", None, &s(&["sk", POVODNY, "en"])), Some(0));
    // zapamätaný jazyk stanice má prednosť
    assert_eq!(lyra_prud::vyber_zvuk_poradie(&hls, "a", Some("deu"), &s(&["en"])), Some(0));
    // MPEG-TS (vydania kontajnera)
    let ts = |j: &[(&str, bool)]| {
        j.iter()
            .map(|&(j, d)| ZvukoveVydanie { jazyk: Some(j.into()), predvolene: d, ..Default::default() })
            .collect::<Vec<_>>()
    };
    let t = ts(&[("hu", true), ("en", false), ("sk", false)]);
    assert_eq!(lyra_prud::poradie_jazyka(&t, None), Some(2));
    assert_eq!(lyra_prud::poradie_jazyka_s(&t, None, &s(&["en", "sk"])), Some(1));
    assert_eq!(lyra_prud::poradie_jazyka_s(&t, None, &s(&[POVODNY, "en"])), Some(0));
    assert_eq!(lyra_prud::poradie_jazyka_s(&t, Some("sk"), &s(&["en"])), Some(2));
    let volba = lyra_prud::VolbaZvuku::s_poradim(None, &s(&["eng", "slk"]));
    assert_eq!(volba.poradie(), s(&["en", "sk"]));
    // úloha prehrávača nesie poradie (hostiteľ → prehrávač)
    let mut u = lyra_prud::UlohaPrudu::nova("http://iptv.test/kanal/hlavny.m3u8", Vec::new());
    u.poradie_jazykov = s(&["en", "povodny", "c-s"]);
    let mut w = Vec::new();
    u.zapis(&mut w).unwrap();
    let txt = String::from_utf8(w).unwrap();
    assert!(txt.contains("PRUD_PORADIE_JAZYKOV jazyky=en,povodny\n"), "{txt}");
    let n = lyra_prud::UlohaPrudu::citaj(&mut txt.as_bytes()).unwrap();
    assert_eq!(n.poradie_jazykov, s(&["en", POVODNY]));
}

// ------------------------------------------------------------------- H104: obraz nečaká na zvuk

/// Zoznamy obrazu a zvuku cs bez `EXT-X-ENDLIST` (živá stanica).
fn zivy(mut s: Server) -> Server {
    for z in ["obraz/index.m3u8", "cs/zvuk.m3u8"] {
        let t = String::from_utf8(s.subory[&format!("{ZAKLAD}{z}")].clone()).unwrap();
        s.subory.insert(format!("{ZAKLAD}{z}"), t.replace("#EXT-X-ENDLIST\n", "").into_bytes());
    }
    s
}

/// Číslo zvukového segmentu cs z adresy (`…/cs/z<k>.ts`).
fn segment_cs(adresa: &str) -> Option<u64> {
    adresa.rsplit_once("/cs/z")?.1.strip_suffix(".ts")?.parse().ok()
}

/// H104: server, ktorému od segmentu `od` zvuk cs trvalo zlyháva (503) – obraz ide.
struct ZvukZlyha {
    s: Arc<Server>,
    od: u64,
}

impl Stahovac for ZvukZlyha {
    fn stiahni(&self, adresa: &str, rozsah: Option<(u64, u64)>) -> Vysledok<Box<dyn Read + Send>> {
        if segment_cs(adresa).is_some_and(|k| k >= self.od) {
            self.s.poziadavky.lock().unwrap().push(adresa.to_string());
            return Err(Chyba::VstupVystup("sieť: server odpovedal 503".into()));
        }
        self.s.stiahni(adresa, rozsah)
    }
}

/// H103 nález 1 (VYSOKÁ): výpadok len samostatného zvuku nesmie spomaliť obraz. Predtým kontajner pri každom
/// pakete obrazu čítal zvuk v obnove a spal ≤ 250 ms – obraz išiel ~4 snímky/s namiesto 25.
#[test]
fn h104_vypadok_zvuku_obraz_nespomali() {
    let s = Arc::new(ZvukZlyha { s: Arc::new(zivy(Arc::into_inner(server()).unwrap())), od: 1 });
    let mut k = hls::otvor(s.clone(), &format!("{ZAKLAD}hlavny.m3u8"), VolbyHls::default()).unwrap();
    let obraz = k.stopy().iter().position(|t| t.druh == DruhStopy::Video).unwrap();
    let zvuk = k.stopy().iter().position(|t| t.druh == DruhStopy::Zvuk).unwrap();
    let zaciatok = Instant::now();
    // živý zoznam: začiatok segment 0; posledná snímka príde až s ďalším segmentom
    let p = citaj_obraz(&mut k, obraz, 25 * SEGMENTOV as usize - 1);
    let trvanie = zaciatok.elapsed();
    assert_eq!(p.iter().filter(|p| p.stopa == obraz).count() as u64, 25 * SEGMENTOV - 1);
    assert!(trvanie < Duration::from_secs(3), "obraz čakal na zvuk v obnove: {trvanie:?}");
    assert!(p.iter().any(|p| p.stopa == zvuk), "zvuk segmentu 0 prišiel");
}

#[cfg(not(target_family = "wasm"))]
mod tcp {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::{TcpListener, TcpStream};

    use lyra_prud::KlientHttp;

    /// Server HTTP/1.1 (každá odpoveď `Connection: close`): súbory podľa cesty, cesty so `zlyha` → 503. Vráti port
    /// a cesty požiadaviek.
    pub fn server_tcp(
        subory: HashMap<String, Vec<u8>>,
        zlyha: fn(&str) -> bool,
    ) -> (u16, Arc<Mutex<Vec<String>>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let cesty = Arc::new(Mutex::new(Vec::new()));
        let (subory, c) = (Arc::new(subory), cesty.clone());
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let (d, c) = (subory.clone(), c.clone());
                std::thread::spawn(move || obsluz(s, &d, &c, zlyha));
            }
        });
        (port, cesty)
    }

    fn obsluz(
        mut s: TcpStream,
        subory: &HashMap<String, Vec<u8>>,
        cesty: &Mutex<Vec<String>>,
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
        cesty.lock().unwrap().push(cesta.clone());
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

    /// H103 nález 1: živý samostatný zvuk sťahuje bez opakovania klienta HTTP – inak by každý pokus obnovy zvuku
    /// zastavil obraz na 0,5 + 1 + 2 + 4 s (tu 0,3 + 0,6 + 1,2 + 2,4 s) opakovaní klienta v spoločnom vlákne.
    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn h104_zivy_zvuk_503_bez_opakovania_klienta() {
        let subory: HashMap<String, Vec<u8>> = Arc::into_inner(server())
            .map(zivy)
            .unwrap()
            .subory
            .into_iter()
            .map(|(a, d)| (a.trim_start_matches("http://iptv.test").to_string(), d))
            .collect();
        let (port, cesty) = server_tcp(subory, |c| segment_cs(c).is_some_and(|k| k >= 1));
        let mut klient = KlientHttp::novy(None);
        klient.prvy_odstup = Duration::from_millis(300);
        let a = format!("http://127.0.0.1:{port}/kanal/hlavny.m3u8");
        let mut k = hls::otvor(Arc::new(klient), &a, VolbyHls::default()).unwrap();
        let obraz = k.stopy().iter().position(|t| t.druh == DruhStopy::Video).unwrap();
        assert_eq!(k.stopy().iter().filter(|t| t.druh == DruhStopy::Zvuk).count(), 1);
        let zaciatok = Instant::now();
        let p = citaj_obraz(&mut k, obraz, 25 * SEGMENTOV as usize - 1);
        let trvanie = zaciatok.elapsed();
        assert_eq!(p.iter().filter(|p| p.stopa == obraz).count() as u64, 25 * SEGMENTOV - 1);
        assert!(trvanie < Duration::from_secs(3), "obraz čakal na opakovania klienta pre zvuk: {trvanie:?}");
        // pokus o zvukový segment 1 = jedna požiadavka (opakovanie klienta by ich za 4,5 s poslalo 5); obnova
        // skúša znova o 0,5 s, potom o 1 s. H106: zvuk sa sťahuje vo vlastnom vlákne – prvý pokus môže prísť až po
        // obraze (obraz smie predbehnúť zvuk o 2 s)
        let n1 = || cesty.lock().unwrap().iter().filter(|c| segment_cs(c) == Some(1)).count();
        while n1() == 0 && zaciatok.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(2));
        }
        let n = n1();
        assert!((1..=2).contains(&n), "zvukový segment 1: {n} požiadaviek");
    }

    /// H103 nález 8: Stop (zahodenie kontajnera vo vlákne) počas opakovaní klienta HTTP – vlákno už nič nesťahuje
    /// (predtým dobehlo opakovania 0,5 + 1 + 2 + 4 s a ďalšie pokusy súbežne s novou stanicou).
    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn h104_stop_pocas_opakovani_klienta() {
        use lyra_prud::{Otvaranie, VolbyVlakna};
        let subory: HashMap<String, Vec<u8>> = Arc::into_inner(server())
            .map(zivy)
            .unwrap()
            .subory
            .into_iter()
            .map(|(a, d)| (a.trim_start_matches("http://iptv.test").to_string(), d))
            .collect();
        // obraz bez samostatného zvuku: segment 1 server trvalo nemá (503)
        let (port, cesty) = server_tcp(subory, |c| c.ends_with("/obraz/o1.ts"));
        let mut klient = KlientHttp::novy(None);
        klient.prvy_odstup = Duration::from_millis(300);
        let a = format!("http://127.0.0.1:{port}/kanal/obraz/index.m3u8");
        let k =
            Otvaranie::spusti(
                move || {
                    Ok(Box::new(hls::otvor(Arc::new(klient), &a, VolbyHls::default())?) as Box<dyn Kontajner>)
                },
                VolbyVlakna::default(),
            )
            .unwrap()
            .cakaj(Duration::from_secs(10))
            .unwrap();
        let o1 = || cesty.lock().unwrap().iter().filter(|c| c.ends_with("/obraz/o1.ts")).count();
        // klient opakuje (0,3 s, 0,6 s, 1,2 s, 2,4 s): po druhej požiadavke je v opakovaniach
        let zaciatok = Instant::now();
        while o1() < 2 {
            assert!(zaciatok.elapsed() < Duration::from_secs(10), "segment 1 sa nesťahuje");
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(k);
        let po_stope = o1();
        std::thread::sleep(Duration::from_millis(1500));
        assert_eq!(o1(), po_stope, "po Stop ďalšie opakovanie (predtým o 0,6 s a 1,2 s)");
    }
}

/// Segment obrazu `k` so zvukom vo variante (PID 0x101, rámce ADTS sekundy `k` s výplňou `v`) – zvuk bez `URI`.
fn segment_so_zvukom(k: u64, v: u8) -> Vec<u8> {
    let mut z = ts::Zapisovac::novy(188);
    z.pat(&[(1, 0x1000)]);
    z.pmt(0x1000, 1, &[], &[(0x1B, 0x100, vec![]), (0x0F, 0x101, vec![])]);
    let od = (k * 48_000).div_ceil(1024);
    let po = ((k + 1) * 48_000).div_ceil(1024).min(RAMCOV);
    for s in 0..25 {
        let t = ZACIATOK + (k * 25 + s) * 3600;
        z.pes(0x100, 0xE0, Some(t), Some(t), s == 0, &ts::h264(s == 0, 300, s as u8), false);
    }
    for f in od..po {
        z.pes(0x101, 0xC0, Some(ZACIATOK + f * 1920), None, true, &ts::adts(200, v), true);
    }
    z.data
}

/// H103 nález 2: zvuk vo variante (`EXT-X-MEDIA` bez `URI`, RFC 8216 §4.3.4.2.1) a samostatné vydanie, ktoré
/// vyberie poradie vlastníka (cs → sk → en → pôvodný). Predtým stopy [obraz, zvuk variantu, vydanie] a jadro
/// (prvý zvuk) hralo zvuk variantu – zlý jazyk – a vybraté vydanie sa sťahovalo zbytočne.
#[test]
fn h104_zvuk_vo_variante_hra_vybrate_vydanie() {
    // (jazyk vo variante a jeho výplň, vydania s URI (jazyk, DEFAULT), čo má hrať: jazyk, výplň, DEFAULT)
    type Pripad<'a> = (&'a str, u8, &'a [(&'a str, bool)], &'a str, u8, bool);
    let pripady: [Pripad; 3] = [
        // en vo variante je DEFAULT, cs má prednosť
        ("en", 0xE7, &[("cs", false)], "cs", 0xC5, false),
        // pôvodný (de, DEFAULT) až za en
        ("de", 0xDE, &[("en", false)], "en", 0xE7, false),
        // sk pred en
        ("en", 0xE7, &[("sk", true), ("de", false)], "sk", 0x5C, true),
    ];
    for (variant, vypln_variantu, vydania, jazyk, vypln, predvolene) in pripady {
        let mut s = Arc::into_inner(server()).unwrap();
        let mut h = format!(
            "#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aac\",LANGUAGE=\"{variant}\",NAME=\"V\",DEFAULT={},\
             AUTOSELECT=YES\n",
            if vydania.iter().any(|v| v.1) { "NO" } else { "YES" }
        );
        for (j, d) in vydania {
            h += &format!(
                "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aac\",LANGUAGE=\"{j}\",NAME=\"Z {j}\",DEFAULT={},\
                 AUTOSELECT=YES,URI=\"{j}/zvuk.m3u8\"\n",
                if *d { "YES" } else { "NO" }
            );
            s.subory.insert(format!("{ZAKLAD}{j}/zvuk.m3u8"), medialny("z").into_bytes());
            let v = match *j {
                "cs" => 0xC5,
                "en" => 0xE7,
                "sk" => 0x5C,
                _ => 0xDE,
            };
            for k in 0..SEGMENTOV {
                s.subory.insert(format!("{ZAKLAD}{j}/z{k}.ts"), segment_zvuku(k, v));
            }
        }
        h += "#EXT-X-STREAM-INF:BANDWIDTH=2560000,CODECS=\"avc1.640028,mp4a.40.2\",AUDIO=\"aac\"\nobraz/index.m3u8\n";
        s.subory.insert(format!("{ZAKLAD}hlavny.m3u8"), h.into_bytes());
        for k in 0..SEGMENTOV {
            s.subory.insert(format!("{ZAKLAD}obraz/o{k}.ts"), segment_so_zvukom(k, vypln_variantu));
        }
        let s = Arc::new(s);
        let riadky = Arc::new(Mutex::new(Vec::<String>::new()));
        let r = riadky.clone();
        let volby = VolbyHls {
            hlasenie: Some(Arc::new(move |t: &str| r.lock().unwrap().push(t.into()))),
            ..VolbyHls::default()
        };
        let mut k = hls::otvor(s.clone(), &format!("{ZAKLAD}hlavny.m3u8"), volby).unwrap();
        let stopy = k.stopy().to_vec();
        let zvukove: Vec<usize> = (0..stopy.len()).filter(|&i| stopy[i].druh == DruhStopy::Zvuk).collect();
        assert_eq!(
            zvukove.len(),
            1,
            "{variant} vo variante: len vybraté vydanie, nie zvuk variantu: {stopy:?}"
        );
        let zvuk = zvukove[0];
        assert_eq!(stopy[zvuk].jazyk.as_deref(), Some(jazyk), "jazyk stopy z LANGUAGE");
        assert_eq!(stopy[zvuk].predvolena, predvolene, "predvolená z DEFAULT");
        let obraz = stopy.iter().position(|t| t.druh == DruhStopy::Video).unwrap();
        let p = citaj_obraz(&mut k, obraz, usize::MAX);
        assert_eq!(p.iter().filter(|p| p.stopa == obraz).count() as u64, 25 * SEGMENTOV);
        assert!(p.iter().all(|p| p.stopa < stopy.len()), "pakety len známych stôp");
        let zvuku: Vec<_> = p.iter().filter(|p| p.stopa == zvuk).collect();
        assert_eq!(zvuku.len() as u64, RAMCOV, "celý zvuk vybratého vydania");
        assert!(zvuku.iter().all(|p| p.data[199] == vypln), "hrá {jazyk}, nie zvuk variantu");
        let casy: Vec<i64> =
            p.iter().map(|p| na_ns(p.pts.unwrap(), stopy[p.stopa].zakladna).unwrap()).collect();
        assert!(casy.windows(2).all(|w| w[0] <= w[1]), "pakety podľa času");
        let r = riadky.lock().unwrap();
        assert!(r[0].ends_with(&format!("vybraté {jazyk}")), "{r:?}");
        assert_eq!(r[1], "HLS: zvuk vo variante vynechaný (1) – hrá vybraté vydanie");
        // ostatné vydania sa nesťahujú
        let iny = vydania.iter().map(|v| v.0).filter(|j| *j != jazyk).collect::<Vec<_>>();
        assert!(
            !s.poziadavky.lock().unwrap().iter().any(|a| iny.iter().any(|j| a.contains(&format!("/{j}/"))))
        );
    }
}

/// H108 nález 2: samostatné vydanie (cs) skončí chybou (segment 1 server nemá, VOD) – zvuk vo variante (en), ktorý
/// sa pri vydaní vynechal (H104), sa vráti na stopu vydania (rovnaký kodek). Predtým po chybe ticho do konca.
#[test]
fn h106_chyba_vydania_hra_zvuk_vo_variante() {
    let mut s = Arc::into_inner(server()).unwrap();
    let h = "#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aac\",LANGUAGE=\"en\",NAME=\"V\",DEFAULT=YES,AUTOSELECT=YES\n\
             #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aac\",LANGUAGE=\"cs\",NAME=\"Z cs\",DEFAULT=NO,AUTOSELECT=YES,\
             URI=\"cs/zvuk.m3u8\"\n\
             #EXT-X-STREAM-INF:BANDWIDTH=2560000,CODECS=\"avc1.640028,mp4a.40.2\",AUDIO=\"aac\"\nobraz/index.m3u8\n";
    s.subory.insert(format!("{ZAKLAD}hlavny.m3u8"), h.as_bytes().to_vec());
    for k in 0..SEGMENTOV {
        s.subory.insert(format!("{ZAKLAD}obraz/o{k}.ts"), segment_so_zvukom(k, 0xE7));
    }
    s.subory.remove(&format!("{ZAKLAD}cs/z1.ts"));
    let riadky = Arc::new(Mutex::new(Vec::<String>::new()));
    let r = riadky.clone();
    let volby = VolbyHls {
        hlasenie: Some(Arc::new(move |t: &str| r.lock().unwrap().push(t.into()))),
        ..VolbyHls::default()
    };
    let mut k = hls::otvor(Arc::new(s), &format!("{ZAKLAD}hlavny.m3u8"), volby).unwrap();
    let stopy = k.stopy().to_vec();
    assert_eq!(stopy.iter().filter(|t| t.druh == DruhStopy::Zvuk).count(), 1);
    let zvuk = stopy.iter().position(|t| t.druh == DruhStopy::Zvuk).unwrap();
    let p = citaj_obraz(&mut k, 0, usize::MAX);
    assert_eq!(p.iter().filter(|x| x.stopa == 0).count() as u64, 25 * SEGMENTOV);
    let jazyky: Vec<u8> = p.iter().filter(|x| x.stopa == zvuk).map(|x| x.data[199]).collect();
    let cs = jazyky.iter().filter(|&&v| v == 0xC5).count();
    let en = jazyky.iter().filter(|&&v| v == 0xE7).count();
    assert!(cs >= 40 && en >= 60, "cs {cs}, en {en} – po chybe vydania hrá zvuk vo variante");
    let zmena = jazyky.iter().position(|&v| v == 0xE7).unwrap();
    assert!(jazyky[..zmena].iter().all(|&v| v == 0xC5) && jazyky[zmena..].iter().all(|&v| v == 0xE7));
    let r = riadky.lock().unwrap();
    assert!(r.iter().any(|x| x == "HLS: zvukové vydanie skončilo chybou – hrá zvuk vo variante"), "{r:?}");
}
