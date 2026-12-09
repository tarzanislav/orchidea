//! **H148 – samostatný zvuk pred prvým paketom obrazu** (IPTV stanica 52, 02 X96, 8. 12. 21:12 a 21:15: 13,9 s bez
//! obrazu, zvuk hral). Zvukové vydanie (`EXT-X-MEDIA:TYPE=AUDIO` s `URI`, RFC 8216 §4.3.4.1) začína o 1,5 s skôr
//! ako obraz a jeho segmenty sú posunuté o 0,5 s – spájanie podľa času predtým púšťalo najprv ten zvuk (obraz
//! čakal, hodiny zo zvuku boli pred obrazom). Teraz prvý paket je obraz, zvuk pred ním sa zahodí (raz riadok
//! `HLS_ZVUK_PRED_OBRAZOM`) a zvuk nadviaže od času prvej snímky. Rovnako po posune. Skúšobný server v pamäti.

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lyra_prud::{Stahovac, VolbyHls, hls};
use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::cas::na_ns;
use orchidea_media::kontajner::{Kontajner, Posun};
use orchidea_media::stopa::DruhStopy;

#[allow(dead_code, clippy::too_many_arguments)]
#[path = "../../../media/tests/spolocne/ts.rs"]
mod ts;

const ZAKLAD: &str = "http://iptv.test/h148/";
const SEGMENTOV: u64 = 4;
/// obraz od 10 s (tiky 90 kHz)
const OBRAZ_OD: u64 = 900_000;
/// zvuk od 8,5 s – o 1,5 s skôr ako obraz, hranice segmentov o 0,5 s inde
const ZVUK_OD: u64 = 765_000;

/// Segment obrazu `k` (1 s, 25 snímok H.264, IDR na začiatku segmentu).
fn segment_obrazu(k: u64) -> Vec<u8> {
    let mut z = ts::Zapisovac::novy(188);
    z.pat(&[(1, 0x1000)]);
    z.pmt(0x1000, 1, &[], &[(0x1B, 0x100, vec![])]);
    for s in 0..25 {
        let t = OBRAZ_OD + (k * 25 + s) * 3600;
        z.pes(0x100, 0xE0, Some(t), Some(t), s == 0, &ts::h264(s == 0, 300, s as u8), false);
    }
    z.data
}

/// Segment zvuku `k` (1 s ADTS po 1920 tikoch = 1024 vzoriek pri 48 kHz), od `ZVUK_OD`.
fn segment_zvuku(k: u64) -> Vec<u8> {
    let mut z = ts::Zapisovac::novy(188);
    z.pat(&[(1, 0x1000)]);
    z.pmt(0x1000, 1, &[], &[(0x0F, 0x100, vec![])]);
    let (od, po) = ((k * 48_000).div_ceil(1024), ((k + 1) * 48_000).div_ceil(1024));
    for f in od..po {
        z.pes(0x100, 0xC0, Some(ZVUK_OD + f * 1920), None, true, &ts::adts(200, 0xC5), true);
    }
    z.data
}

fn medialny(predpona: &str, n: u64) -> String {
    let mut t = String::from("#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:0\n");
    for k in 0..n {
        t += &format!("#EXTINF:1.000,\n{predpona}{k}.ts\n");
    }
    t + "#EXT-X-ENDLIST\n"
}

const HLAVNY: &str = "#EXTM3U\n\
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aac\",LANGUAGE=\"cs\",NAME=\"Cesky\",DEFAULT=YES,AUTOSELECT=YES,URI=\"cs/zvuk.m3u8\"\n\
#EXT-X-STREAM-INF:BANDWIDTH=2560000,CODECS=\"avc1.640028,mp4a.40.2\",RESOLUTION=1280x720,AUDIO=\"aac\"\n\
obraz/index.m3u8\n";

struct Server(HashMap<String, Vec<u8>>);

impl Stahovac for Server {
    fn stiahni(&self, adresa: &str, _rozsah: Option<(u64, u64)>) -> Vysledok<Box<dyn Read + Send>> {
        let d = self.0.get(adresa).cloned();
        let d = d.ok_or_else(|| Chyba::VstupVystup("sieť: server odpovedal 404".into()))?;
        Ok(Box::new(Cursor::new(d)))
    }
}

fn server() -> Arc<Server> {
    // zvuk má o 2 segmenty viac (začína o 2 s skôr a končí s obrazom)
    let mut m = HashMap::from([
        (format!("{ZAKLAD}hlavny.m3u8"), HLAVNY.as_bytes().to_vec()),
        (format!("{ZAKLAD}obraz/index.m3u8"), medialny("o", SEGMENTOV).into_bytes()),
        (format!("{ZAKLAD}cs/zvuk.m3u8"), medialny("z", SEGMENTOV + 2).into_bytes()),
    ]);
    for k in 0..SEGMENTOV {
        m.insert(format!("{ZAKLAD}obraz/o{k}.ts"), segment_obrazu(k));
    }
    for k in 0..SEGMENTOV + 2 {
        m.insert(format!("{ZAKLAD}cs/z{k}.ts"), segment_zvuku(k));
    }
    Arc::new(Server(m))
}

/// Pakety (stopa, čas v ns) do konca.
fn vsetky(k: &mut dyn Kontajner) -> Vec<(usize, i64)> {
    let stopy = k.stopy().to_vec();
    let mut v = Vec::new();
    let zaciatok = Instant::now();
    loop {
        match k.dalsi_paket().unwrap() {
            Some(p) => v.push((p.stopa, na_ns(p.pts.unwrap(), stopy[p.stopa].zakladna).unwrap())),
            None if k.caka_na_udaje() => {
                assert!(zaciatok.elapsed() < Duration::from_secs(20), "zaseklo sa");
                std::thread::sleep(Duration::from_millis(1));
            }
            None => return v,
        }
    }
}

#[test]
fn h148_zvuk_pred_obrazom_sa_zahodi_obraz_ide_prvy() {
    let riadky = Arc::new(Mutex::new(Vec::<String>::new()));
    let r = riadky.clone();
    let volby = VolbyHls {
        hlasenie: Some(Arc::new(move |t: &str| r.lock().unwrap().push(t.into()))),
        ..VolbyHls::default()
    };
    let mut k = hls::otvor(server(), &format!("{ZAKLAD}hlavny.m3u8"), volby).unwrap();
    let stopy = k.stopy().to_vec();
    let obraz = stopy.iter().position(|t| t.druh == DruhStopy::Video).unwrap();
    let zvuk = stopy.iter().position(|t| t.druh == DruhStopy::Zvuk).unwrap();
    let p = vsetky(&mut k);
    // obraz hneď (10 s; pred ním najviac rámec zvuku v tolerancii 25 ms), zvuk až od času prvej snímky – nie
    // 1,5 s zvuku bez obrazu
    let prvy_obraz = p.iter().position(|(s, _)| *s == obraz).unwrap();
    assert!(prvy_obraz <= 2 && p[prvy_obraz].1 == 10_000_000_000, "{:?}", &p[..3]);
    assert!(p.iter().all(|(_, t)| *t >= 10_000_000_000 - 25_000_000), "nič zvuku pred obrazom");
    let prvy_zvuk = p.iter().find(|(s, _)| *s == zvuk).unwrap().1;
    assert!((10_000_000_000 - 25_000_000..10_030_000_000).contains(&prvy_zvuk), "{prvy_zvuk}");
    assert_eq!(p.iter().filter(|(s, _)| *s == obraz).count() as u64, 25 * SEGMENTOV);
    // 1,5 s zvuku (70 rámcov po 21,33 ms – posledný 9,9627 s) zahodených, raz do záznamu
    let r = riadky.lock().unwrap().clone();
    let h: Vec<_> = r.iter().filter(|t| t.starts_with("HLS_ZVUK_PRED_OBRAZOM ")).collect();
    assert_eq!(h.len(), 1, "{r:?}");
    assert!(
        h[0].starts_with("HLS_ZVUK_PRED_OBRAZOM zahodenych=70 zvuk_ms=8500 obraz_ms=10000 rozdiel_ms=1500"),
        "{h:?}"
    );
}

#[test]
fn h148_po_posune_tiez_obraz_prvy() {
    let mut k = hls::otvor(server(), &format!("{ZAKLAD}hlavny.m3u8"), VolbyHls::default()).unwrap();
    let stopy = k.stopy().to_vec();
    let obraz = stopy.iter().position(|t| t.druh == DruhStopy::Video).unwrap();
    // posun na 11,5 s: obraz od segmentu 1 (11 s), zvuk od svojho segmentu s cieľom (10,5 s) – 0,5 s zvuku pred
    // obrazom von; rovnako 12,2 s (obraz od 12 s, zvuk od 11,5 s)
    for ciel in [11_500_000_000i64, 12_200_000_000] {
        k.posun(ciel, Posun::Presny).unwrap();
        let p = vsetky(&mut k);
        let i = p.iter().position(|(s, _)| *s == obraz).unwrap();
        let prvy_obraz = p[i].1;
        assert!(i <= 2, "po posune na {ciel} obraz hneď: {:?}", &p[..3]);
        assert!(
            p.iter().all(|(_, t)| *t >= prvy_obraz - 25_000_000),
            "po posune na {ciel} žiadny skorší zvuk"
        );
    }
}
