//! **H408b – zvukové vydania filmu IPTV v tvaroch, ktoré dávajú baliče CMAF** (X96 24. 12., obraz f74be4d5:
//! `FILM_VARIANT … kodeky=avc1.640028,mp4a.40.5,ec-3`, `FILM_ZVUK vyber=vydanie ponuknutych=4 … dovod=neotvorene
//! neotvorenych=4` – žiadne zo štyroch vydaní HE-AAC a E-AC-3 sa neotvorilo). Skúšobný server v pamäti: obraz fMP4
//! alebo MPEG-TS, zvukové vydania ako fMP4 (`EXT-X-MAP`, AAC a E-AC-3) a ako balený zvuk (RFC 8216 §3.4 – ADTS
//! a E-AC-3 so značkou ID3 s časom).

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::sync::{Arc, Mutex};

use lyra_prud::{Stahovac, VolbaZvuku, VolbyHls, hls};
use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::Kodek;
use orchidea_media::kontajner::Kontajner;
use orchidea_media::stopa::DruhStopy;

#[path = "../../../media/tests/spolocne/mp4.rs"]
mod mp4;
#[allow(dead_code, clippy::too_many_arguments)]
#[path = "../../../media/tests/spolocne/ts.rs"]
mod ts;

use mp4::{bx, plny, u32s};

const ZAKLAD: &str = "http://iptv.test/movie/meno/heslo/";
const SEGMENTOV: usize = 3;

struct Server {
    subory: HashMap<String, Vec<u8>>,
    poziadavky: Mutex<Vec<String>>,
    /// adresa → koľkokrát ju server ešte odmietne stavom 458 (obmedzenie účtu panela IPTV)
    odmietne: Mutex<HashMap<String, u32>>,
}

impl Stahovac for Server {
    fn stiahni(&self, adresa: &str, rozsah: Option<(u64, u64)>) -> Vysledok<Box<dyn Read + Send>> {
        self.poziadavky.lock().unwrap().push(adresa.to_string());
        if let Some(n) = self.odmietne.lock().unwrap().get_mut(adresa).filter(|n| **n > 0) {
            *n -= 1;
            return Err(Chyba::VstupVystup("sieť: server odpovedal 458".into()));
        }
        let d = self.subory.get(adresa).cloned();
        let d = d.ok_or_else(|| Chyba::VstupVystup(format!("sieť: server odpovedal 404 ({adresa})")))?;
        let d = match rozsah {
            Some((dlzka, posun)) => d[posun as usize..(posun + dlzka) as usize].to_vec(),
            None => d,
        };
        Ok(Box::new(Cursor::new(d)))
    }
}

/// Rozdelí fragmentované MP4 na inicializáciu (ftyp + moov) a fragmenty (moof + mdat).
fn rozdel(d: &[u8]) -> (Vec<u8>, Vec<Vec<u8>>) {
    let mut krabice = Vec::new();
    let mut i = 0;
    while i + 8 <= d.len() {
        let n = u32::from_be_bytes(d[i..i + 4].try_into().unwrap()) as usize;
        krabice.push((d[i + 4..i + 8].to_vec(), i..i + n));
        i += n;
    }
    assert_eq!(&krabice[1].0, b"moov");
    let init = d[..krabice[1].1.end].to_vec();
    let fragmenty = krabice[2..].chunks(2).map(|p| d[p[0].1.start..p[1].1.end].to_vec()).collect();
    (init, fragmenty)
}

/// Záznam `mp4a` s `esds` (AudioSpecificConfig `asc`).
fn mp4a(asc: &[u8]) -> ([u8; 4], Vec<u8>) {
    let mut dsi = vec![0x05, asc.len() as u8];
    dsi.extend_from_slice(asc);
    let mut dcd = vec![0x04, 13 + dsi.len() as u8, 0x40, 0x15, 0, 0, 0, 0, 1, 0xF4, 0, 0, 1, 0xF4, 0];
    dcd.extend(dsi);
    let mut es = vec![0x03, 3 + dcd.len() as u8 + 3, 0, 1, 0];
    es.extend(dcd);
    es.extend([0x06, 1, 2]);
    mp4::zvuk(b"mp4a", 2, 16, 48_000, &plny(b"esds", 0, 0, &es))
}

/// Záznam `ec-3` s `dec3` (48 kHz, stereo, 192 kb/s, jeden nezávislý podtok).
fn ec3() -> ([u8; 4], Vec<u8>) {
    mp4::zvuk(b"ec-3", 2, 16, 48_000, &bx(b"dec3", &[0x06, 0x00, 0x20, 0x08, 0x00]))
}

/// Zvukové fMP4 ako z baliča CMAF: inicializácia (ftyp, moov so zvukovou stopou a `mvex`) a `segmentov` segmentov
/// `styp` + `moof` + `mdat` po `v_segmente` vzoriek s trvaním `trvanie` (mierka 48 000), vzorky dáva `vzorka`.
fn fmp4_zvuk(
    zaznam: ([u8; 4], Vec<u8>),
    trvanie: u32,
    v_segmente: u32,
    vzorka: &dyn Fn(u32) -> Vec<u8>,
) -> (Vec<u8>, Vec<Vec<u8>>) {
    let prazdne = |t: &[u8; 4], extra: &[u32]| plny(t, 0, 0, &u32s(extra));
    let stbl = bx(
        b"stbl",
        &[
            plny(b"stsd", 0, 0, &[u32s(&[1]), bx(&zaznam.0, &zaznam.1)].concat()),
            prazdne(b"stts", &[0]),
            prazdne(b"stsc", &[0]),
            prazdne(b"stsz", &[0, 0]),
            prazdne(b"stco", &[0]),
        ]
        .concat(),
    );
    let mdia = bx(
        b"mdia",
        &[
            plny(b"mdhd", 0, 0, &[u32s(&[0, 0, 48_000, 0]), vec![0x55, 0xC4, 0, 0]].concat()),
            plny(b"hdlr", 0, 0, &[u32s(&[0]), b"soun".to_vec(), vec![0; 13]].concat()),
            bx(b"minf", &[plny(b"smhd", 0, 0, &[0; 4]), stbl].concat()),
        ]
        .concat(),
    );
    let trak =
        bx(b"trak", &[plny(b"tkhd", 0, 3, &[u32s(&[0, 0, 1, 0, 0]), vec![0; 60]].concat()), mdia].concat());
    let mvex = bx(b"mvex", &plny(b"trex", 0, 0, &u32s(&[1, 1, trvanie, 0, 0])));
    let moov = bx(
        b"moov",
        &[plny(b"mvhd", 0, 0, &[u32s(&[0, 0, 1000, 0]), vec![0; 80]].concat()), trak, mvex].concat(),
    );
    let init = [bx(b"ftyp", b"iso6\0\0\0\0iso6cmfa"), moov].concat();
    let mut segmenty = Vec::new();
    for s in 0..SEGMENTOV as u32 {
        let vzorky: Vec<Vec<u8>> = (0..v_segmente).map(|k| vzorka(s * v_segmente + k)).collect();
        let traf = |offset: u32| {
            let mut t = u32s(&[v_segmente, offset]);
            t.extend(u32s(&vzorky.iter().map(|v| v.len() as u32).collect::<Vec<_>>()));
            bx(
                b"traf",
                &[
                    // default-base-is-moof, default-sample-duration
                    plny(b"tfhd", 0, 0x2_0008, &u32s(&[1, trvanie])),
                    plny(b"tfdt", 1, 0, &(u64::from(s * v_segmente) * u64::from(trvanie)).to_be_bytes()),
                    // data-offset, sample-size
                    plny(b"trun", 0, 0x201, &t),
                ]
                .concat(),
            )
        };
        let mfhd = plny(b"mfhd", 0, 0, &u32s(&[s + 1]));
        let dlzka = bx(b"moof", &[mfhd.clone(), traf(0)].concat()).len() as u32;
        let moof = bx(b"moof", &[mfhd, traf(dlzka + 8)].concat());
        segmenty.push([bx(b"styp", b"msdh\0\0\0\0msdhmsix"), moof, bx(b"mdat", &vzorky.concat())].concat());
    }
    (init, segmenty)
}

/// Značka ID3v2.4 s rámcom PRIV času baleného zvuku (RFC 8216 §3.4): 33-bitový čas MPEG-2 prvej vzorky segmentu.
fn id3(t: u64) -> Vec<u8> {
    let mut u = b"com.apple.streaming.transportStreamTimestamp\0".to_vec();
    u.extend_from_slice(&t.to_be_bytes());
    let syn =
        |n: usize| [(n >> 21) as u8 & 0x7F, (n >> 14) as u8 & 0x7F, (n >> 7) as u8 & 0x7F, n as u8 & 0x7F];
    let mut r = b"PRIV".to_vec();
    r.extend(syn(u.len()));
    r.extend([0, 0]);
    r.extend(u);
    let mut z = vec![b'I', b'D', b'3', 4, 0, 0];
    z.extend(syn(r.len()));
    z.extend(r);
    z
}

fn medialny(mapa: Option<&str>, segment: &dyn Fn(usize) -> String, trvanie: &str) -> Vec<u8> {
    let mut t =
        String::from("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:2\n#EXT-X-PLAYLIST-TYPE:VOD\n");
    if let Some(m) = mapa {
        t += &format!("#EXT-X-MAP:URI=\"{m}\"\n");
    }
    for k in 0..SEGMENTOV {
        t += &format!("#EXTINF:{trvanie},\n{}\n", segment(k));
    }
    (t + "#EXT-X-ENDLIST\n").into_bytes()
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

/// Druh zvukového vydania na skúšku.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Tvar {
    Fmp4Aac,
    Fmp4HeAac,
    Fmp4Eac3,
    BalenyAac,
    BalenyEac3,
    Fmp4Rozsahy,
    TsEac3,
    TsEac3Dvb,
    TsAc3,
    TsHeAac,
    TsAacId3,
    TsAacPoSiestich,
}

/// Rámec ADTS HE-AAC (jadro AAC LC 24 kHz, stereo) dĺžky `n`.
fn adts24(n: usize, v: u8) -> Vec<u8> {
    let mut r =
        vec![0xFF, 0xF1, 0x58, 0x80 | (n >> 11) as u8, (n >> 3) as u8, ((n & 7) << 5) as u8 | 0x1F, 0xFC];
    r.resize(n, v);
    r
}

/// Segment zvuku MPEG-TS `k` (≈ 1 s): typ toku, deskriptory, rámec, tikov 90 kHz na rámec, rámcov v PES.
#[allow(clippy::too_many_arguments)]
fn zvuk_ts(
    k: u64,
    typ: u8,
    desk: Vec<u8>,
    id: u8,
    ramec: &dyn Fn(u64) -> Vec<u8>,
    tikov: u64,
    v_pes: u64,
    s_id3: bool,
) -> Vec<u8> {
    let mut z = ts::Zapisovac::novy(188);
    z.pat(&[(1, 0x1000)]);
    let mut toky = vec![(typ, 0x101u16, desk)];
    if s_id3 {
        // časované metadáta ID3 (typ toku 0x15) pred zvukom, ako z baličov HLS
        toky.insert(
            0,
            (
                0x15,
                0x102,
                vec![0x26, 0x0D, 0xFF, 0xFF, b'I', b'D', b'3', b' ', 0xFF, b'I', b'D', b'3', b' ', 0, 0x0F],
            ),
        );
    }
    z.pmt(0x1000, 1, &[], &toky);
    let v_segmente = 90_000 / tikov;
    let mut f = k * v_segmente;
    if s_id3 {
        z.pes(0x102, 0xBD, Some(900_000 + f * tikov), None, true, &id3(900_000 + f * tikov), true);
    }
    while f < (k + 1) * v_segmente {
        let mut d = Vec::new();
        for i in 0..v_pes {
            d.extend(ramec(f + i));
        }
        z.pes(0x101, id, Some(900_000 + f * tikov), None, true, &d, true);
        f += v_pes;
    }
    z.data
}

/// Súbory vydania v priečinku `p`.
fn vydanie(m: &mut HashMap<String, Vec<u8>>, p: &str, tvar: Tvar) {
    let aac = |i: u32| vec![0x21 ^ (i as u8 & 1); 180];
    match tvar {
        Tvar::Fmp4Aac | Tvar::Fmp4HeAac | Tvar::Fmp4Eac3 => {
            let (init, segmenty) = match tvar {
                // AAC LC 48 kHz stereo
                Tvar::Fmp4Aac => fmp4_zvuk(mp4a(&[0x11, 0x90]), 1024, 48, &aac),
                // HE-AAC: jadro 24 kHz, SBR na 48 kHz (výslovná signalizácia AOT 5); rámec = 2048 vzoriek výstupu
                Tvar::Fmp4HeAac => fmp4_zvuk(mp4a(&[0x2B, 0x11, 0x88]), 2048, 24, &aac),
                _ => fmp4_zvuk(ec3(), 1536, 32, &|i| ts::eac3(768, false, i as u8)),
            };
            m.insert(
                format!("{ZAKLAD}{p}/zvuk.m3u8"),
                medialny(Some("init.mp4"), &|k| format!("s{k}.m4s"), "1.024"),
            );
            m.insert(format!("{ZAKLAD}{p}/init.mp4"), init);
            for (k, s) in segmenty.into_iter().enumerate() {
                m.insert(format!("{ZAKLAD}{p}/s{k}.m4s"), s);
            }
        }
        Tvar::TsEac3
        | Tvar::TsEac3Dvb
        | Tvar::TsAc3
        | Tvar::TsHeAac
        | Tvar::TsAacId3
        | Tvar::TsAacPoSiestich => {
            m.insert(format!("{ZAKLAD}{p}/zvuk.m3u8"), medialny(None, &|k| format!("s{k}.ts"), "1.000"));
            for k in 0..SEGMENTOV as u64 {
                let d = match tvar {
                    Tvar::TsEac3 => {
                        zvuk_ts(k, 0x87, vec![], 0xBD, &|f| ts::eac3(768, false, f as u8), 2880, 1, false)
                    }
                    Tvar::TsEac3Dvb => zvuk_ts(
                        k,
                        0x06,
                        vec![0x7A, 1, 0],
                        0xBD,
                        &|f| ts::eac3(768, false, f as u8),
                        2880,
                        1,
                        false,
                    ),
                    Tvar::TsAc3 => zvuk_ts(k, 0x81, vec![], 0xBD, &|f| ts::ac3(f as u8), 2880, 1, false),
                    Tvar::TsHeAac => {
                        zvuk_ts(k, 0x0F, vec![], 0xC0, &|f| adts24(200, f as u8), 3840, 1, false)
                    }
                    Tvar::TsAacId3 => {
                        zvuk_ts(k, 0x0F, vec![], 0xC0, &|f| ts::adts(200, f as u8), 1920, 1, true)
                    }
                    _ => zvuk_ts(k, 0x0F, vec![], 0xC0, &|f| ts::adts(200, f as u8), 1920, 6, false),
                };
                m.insert(format!("{ZAKLAD}{p}/s{k}.ts"), d);
            }
        }
        Tvar::Fmp4Rozsahy => {
            // jeden súbor: inicializácia a segmenty ako úseky (`EXT-X-MAP … BYTERANGE`, `EXT-X-BYTERANGE`)
            let (init, segmenty) = fmp4_zvuk(mp4a(&[0x11, 0x90]), 1024, 48, &aac);
            let mut t = String::from(
                "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:2\n#EXT-X-PLAYLIST-TYPE:VOD\n",
            );
            t += &format!("#EXT-X-MAP:URI=\"zvuk.mp4\",BYTERANGE=\"{}@0\"\n", init.len());
            let mut subor = init;
            for seg in segmenty {
                t += &format!("#EXTINF:1.02400,\n#EXT-X-BYTERANGE:{}@{}\nzvuk.mp4\n", seg.len(), subor.len());
                subor.extend(seg);
            }
            m.insert(format!("{ZAKLAD}{p}/zvuk.m3u8"), (t + "#EXT-X-ENDLIST\n").into_bytes());
            m.insert(format!("{ZAKLAD}{p}/zvuk.mp4"), subor);
        }
        Tvar::BalenyAac | Tvar::BalenyEac3 => {
            let (pripona, v_segmente, tikov): (&str, u64, u64) =
                if tvar == Tvar::BalenyAac { ("aac", 48, 1920) } else { ("ec3", 32, 2880) };
            m.insert(
                format!("{ZAKLAD}{p}/zvuk.m3u8"),
                medialny(None, &|k| format!("s{k}.{pripona}"), "1.024"),
            );
            for k in 0..SEGMENTOV as u64 {
                let mut s = id3(900_000 + k * v_segmente * tikov);
                for f in 0..v_segmente {
                    s.extend(if tvar == Tvar::BalenyAac {
                        ts::adts(200, f as u8)
                    } else {
                        ts::eac3(768, false, f as u8)
                    });
                }
                m.insert(format!("{ZAKLAD}{p}/s{k}.{pripona}"), s);
            }
        }
    }
}

/// Film: obraz (`fmp4` = CMAF, inak MPEG-TS) a zvukové vydania cs (`tvar`) a en (to isté).
fn film(obraz_fmp4: bool, tvar: Tvar) -> Arc<Server> {
    let hlavny = "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-INDEPENDENT-SEGMENTS\n\
        #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",LANGUAGE=\"en\",NAME=\"English\",DEFAULT=YES,AUTOSELECT=YES,\
        CHANNELS=\"2\",URI=\"en/zvuk.m3u8\"\n\
        #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",LANGUAGE=\"cs\",NAME=\"Cesky\",AUTOSELECT=YES,CHANNELS=\"2\",\
        URI=\"cs/zvuk.m3u8\"\n\
        #EXT-X-STREAM-INF:BANDWIDTH=2739000,RESOLUTION=1920x1080,CODECS=\"avc1.640028,mp4a.40.5,ec-3\",AUDIO=\"a\"\n\
        obraz/index.m3u8\n";
    let mut m = HashMap::from([(format!("{ZAKLAD}7.m3u8"), hlavny.as_bytes().to_vec())]);
    if obraz_fmp4 {
        let (init, fragmenty) = rozdel(&mp4::fragmentovany_s(5 * SEGMENTOV as u32, 300));
        m.insert(
            format!("{ZAKLAD}obraz/index.m3u8"),
            medialny(Some("init.mp4"), &|k| format!("o{k}.m4s"), "1.000"),
        );
        m.insert(format!("{ZAKLAD}obraz/init.mp4"), init);
        for (k, f) in fragmenty.chunks(5).enumerate() {
            m.insert(format!("{ZAKLAD}obraz/o{k}.m4s"), f.concat());
        }
    } else {
        m.insert(format!("{ZAKLAD}obraz/index.m3u8"), medialny(None, &|k| format!("o{k}.ts"), "1.000"));
        for k in 0..SEGMENTOV {
            m.insert(format!("{ZAKLAD}obraz/o{k}.ts"), obraz_ts(k as u64));
        }
    }
    vydanie(&mut m, "cs", tvar);
    vydanie(&mut m, "en", tvar);
    Arc::new(Server { subory: m, poziadavky: Mutex::new(Vec::new()), odmietne: Mutex::default() })
}

/// Otvorí film ako prehrávač filmu bez servera a prečíta ho celý: (stopy, počet paketov zvuku, riadky, voľba).
fn prehraj(s: Arc<Server>) -> (Vec<orchidea_media::Stopa>, usize, Vec<String>, Arc<VolbaZvuku>) {
    let volba = VolbaZvuku::s_poradim(None, &["cs".to_string(), "povodny".to_string()]);
    let riadky = Arc::new(Mutex::new(Vec::<String>::new()));
    let r = riadky.clone();
    let volby = VolbyHls {
        hlasenie: Some(Arc::new(move |t: &str| r.lock().unwrap().push(t.into()))),
        volba_zvuku: Some(volba.clone()),
        ..VolbyHls::default()
    };
    let mut k = hls::otvor(s, &format!("{ZAKLAD}7.m3u8"), volby).unwrap();
    let stopy = k.stopy().to_vec();
    let zvuk = stopy.iter().position(|t| t.druh == DruhStopy::Zvuk);
    let mut n = 0;
    while let Some(p) = k.dalsi_paket().unwrap() {
        n += usize::from(Some(p.stopa) == zvuk);
    }
    let riadky = riadky.lock().unwrap().clone();
    (stopy, n, riadky, volba)
}

/// **H408b:** zvukové vydania filmu vo všetkých tvaroch, ktoré baliče HLS dávajú, sa otvoria a prehrávač dostane
/// všetky pakety zvuku vydania vybratého podľa jazyka: fMP4 s `EXT-X-MAP` (AAC LC, HE-AAC, E-AC-3; aj jeden súbor
/// s úsekmi `EXT-X-BYTERANGE`) pri obraze fMP4, balený zvuk (ADTS a – **nové** – E-AC-3 so značkou ID3) a MPEG-TS
/// (E-AC-3 typom toku 0x87 aj deskriptorom DVB, AC-3, HE-AAC, AAC s tokom metadát ID3, viac rámcov v PES) pri obraze
/// MPEG-TS. Do voľby zvuku ide typ segmentov (riadok `FILM_ZVUK … segmenty=`).
#[test]
fn h408b_vydania_vo_vsetkych_tvaroch() {
    use Tvar::*;
    let pripady: [(bool, Tvar, Kodek, usize, &str); 12] = [
        (true, Fmp4Aac, Kodek::Aac, 144, "fmp4"),
        (true, Fmp4HeAac, Kodek::Aac, 72, "fmp4"),
        (true, Fmp4Eac3, Kodek::Eac3, 96, "fmp4"),
        (true, Fmp4Rozsahy, Kodek::Aac, 144, "fmp4"),
        (false, BalenyAac, Kodek::Aac, 144, "aac"),
        (false, BalenyEac3, Kodek::Eac3, 96, "ec3"),
        (false, TsEac3, Kodek::Eac3, 93, "ts"),
        (false, TsEac3Dvb, Kodek::Eac3, 93, "ts"),
        (false, TsAc3, Kodek::Ac3, 93, "ts"),
        (false, TsHeAac, Kodek::Aac, 69, "ts"),
        (false, TsAacId3, Kodek::Aac, 138, "ts"),
        (false, TsAacPoSiestich, Kodek::Aac, 144, "ts"),
    ];
    for (obraz_fmp4, tvar, kodek, paketov, segmenty) in pripady {
        let s = film(obraz_fmp4, tvar);
        let (stopy, n, riadky, volba) = prehraj(s.clone());
        let zvuk: Vec<_> = stopy.iter().filter(|t| t.druh == DruhStopy::Zvuk).collect();
        assert_eq!(zvuk.len(), 1, "{tvar:?}: {riadky:?}");
        assert_eq!(zvuk[0].kodek, kodek, "{tvar:?}");
        assert!(zvuk[0].zvuk.is_some(), "{tvar:?}: stopa má parametre (jadro vytvorí dekodér)");
        assert_eq!(zvuk[0].jazyk.as_deref(), Some("cs"), "{tvar:?}");
        assert_eq!(n, paketov, "{tvar:?}: všetky pakety zvuku");
        assert_eq!((volba.segmenty(), volba.neotvorene()), (Some(segmenty), None), "{tvar:?}");
        assert_eq!(riadky, ["HLS: zvukových vydaní 2 (jazyky en,cs), vybraté cs"], "{tvar:?}");
        assert_eq!(volba.vyber().map(|v| (v.poradie, v.dovod, v.neotvorenych)), Some((Some(1), "jazyk", 0)));
        // anglické vydanie sa nesťahovalo
        assert!(!s.poziadavky.lock().unwrap().iter().any(|a| a.contains("/en/")), "{tvar:?}");
    }
}

/// **H408b (X96 24. 12.: `FILM_ZVUK … dovod=neotvorene neotvorenych=4` bez dôvodu):** keď sa vydanie neotvorí, do
/// záznamu aj do voľby zvuku ide dôvod prvého neotvoreného a typ jeho segmentov – bez adries (chyba siete ju nesie
/// aj s menom a heslom poskytovateľa).
#[test]
fn h408b_dovod_neotvoreneho_vydania() {
    // české vydanie: zoznam server nemá (chyba s adresou) → hrá anglické; dôvod ostáva
    let mut s = Arc::into_inner(film(false, Tvar::TsAacPoSiestich)).unwrap();
    s.subory.remove(&format!("{ZAKLAD}cs/zvuk.m3u8"));
    let (stopy, n, riadky, volba) = prehraj(Arc::new(s));
    assert_eq!((stopy.iter().filter(|t| t.druh == DruhStopy::Zvuk).count(), n), (1, 144));
    let (dovod, segmenty) = volba.neotvorene().expect("dôvod neotvoreného vydania");
    assert_eq!((dovod.as_str(), segmenty), ("vstup a výstup: sieť: server odpovedal 404 (…", "?"));
    assert_eq!(volba.segmenty(), Some("ts"), "typ segmentov vydania, ktoré hrá");
    assert_eq!(
        riadky[1..],
        [
            "HLS: zvukové vydanie 1/2 sa neotvorilo (segmenty ?): vstup a výstup: sieť: server odpovedal 404 (…",
            "HLS: zvukové vydanie sa neotvorilo (1×) – hrá záložné vydanie",
        ]
    );
    assert_eq!(volba.vyber().map(|v| (v.dovod, v.neotvorenych)), Some(("zaloha", 1)));
    // obe vydania majú segmenty, ktoré nie sú zvuk (stránka chyby namiesto segmentu) → film bez zvuku, dôvod prvého
    let mut s = Arc::into_inner(film(false, Tvar::BalenyAac)).unwrap();
    for (a, d) in s.subory.iter_mut() {
        if a.ends_with(".aac") {
            *d = b"<html><body>403 Forbidden</body></html>".repeat(40);
        }
    }
    let (stopy, n, riadky, volba) = prehraj(Arc::new(s));
    assert_eq!((stopy.iter().filter(|t| t.druh == DruhStopy::Zvuk).count(), n), (0, 0));
    let (dovod, segmenty) = volba.neotvorene().unwrap();
    assert!(dovod.contains("neznámy formát"), "{dovod}");
    assert_eq!(segmenty, "aac");
    assert_eq!(riadky.len(), 4, "{riadky:?}");
    assert!(riadky[1].starts_with("HLS: zvukové vydanie 1/2 sa neotvorilo (segmenty aac): "), "{riadky:?}");
    assert_eq!(riadky[3], "HLS: zvukové vydanie sa neotvorilo – len obraz");
    assert_eq!(volba.vyber().map(|v| (v.poradie, v.dovod, v.neotvorenych)), Some((None, "neotvorene", 2)));
    for r in &riadky {
        assert!(!r.contains("iptv.test") && !r.contains("heslo") && !r.contains("http"), "{r}");
    }
}

/// **H408b:** zoznam zvukového vydania s formálnymi chybami, s ktorými bežné prehrávače hrajú (verzia 9, verzia
/// dvakrát, bez `EXT-X-TARGETDURATION`), sa neodmietne – rozoberá sa zhovievavo a zvuk hrá. Prísny rozbor ho
/// odmietal a film ostal bez zvuku.
#[test]
fn h408b_zoznam_vydania_s_formalnymi_chybami() {
    let mut s = Arc::into_inner(film(false, Tvar::TsAacPoSiestich)).unwrap();
    let a = format!("{ZAKLAD}cs/zvuk.m3u8");
    let t = String::from_utf8(s.subory[&a].clone()).unwrap();
    assert!(t.contains("#EXT-X-TARGETDURATION:2\n") && t.contains("#EXT-X-VERSION:7\n"));
    let t = t
        .replace("#EXT-X-TARGETDURATION:2\n", "")
        .replace("#EXT-X-VERSION:7\n", "#EXT-X-VERSION:9\n#EXT-X-VERSION:9\n");
    assert!(orchidea_media::hls::rozober(&t, &a).is_err(), "prísny rozbor zoznam odmieta");
    s.subory.insert(a, t.into_bytes());
    let (stopy, n, riadky, volba) = prehraj(Arc::new(s));
    assert_eq!((stopy.iter().filter(|t| t.druh == DruhStopy::Zvuk).count(), n), (1, 144), "{riadky:?}");
    assert_eq!((volba.neotvorene(), volba.segmenty()), (None, Some("ts")));
}

/// **H408b (poskytovateľ: účet má jedno súbežné sledovanie):** server zoznam zvukového vydania odmietne stavom 458
/// – prehrávač filmu krátko počká a skúsi to isté vydanie znova (nie hneď iný jazyk); živý prúd ostáva pri jednom
/// pokuse. Stav HTTP je v dôvode.
#[test]
fn h408b_odmietnute_vydanie_sa_skusi_znova() {
    let s = film(false, Tvar::TsAacPoSiestich);
    s.odmietne.lock().unwrap().insert(format!("{ZAKLAD}cs/zvuk.m3u8"), 1);
    let od = std::time::Instant::now();
    let (stopy, n, riadky, volba) = prehraj(s.clone());
    assert!(od.elapsed() >= std::time::Duration::from_secs(1), "čakalo sa pred opakovaním");
    assert_eq!((stopy.iter().filter(|t| t.druh == DruhStopy::Zvuk).count(), n), (1, 144), "{riadky:?}");
    assert_eq!(stopy.iter().find(|t| t.druh == DruhStopy::Zvuk).unwrap().jazyk.as_deref(), Some("cs"));
    assert_eq!(riadky[1], "HLS: zvukové vydanie 1/2 server odmietol – znova po 1 s");
    assert_eq!(volba.neotvorene(), None);
    assert!(!s.poziadavky.lock().unwrap().iter().any(|a| a.contains("/en/")), "iný jazyk sa neskúšal");
    // odmietnutie trvá: po dvoch opakovaniach záložné vydanie a dôvod so stavom HTTP
    let s = film(false, Tvar::TsAacPoSiestich);
    s.odmietne.lock().unwrap().insert(format!("{ZAKLAD}cs/zvuk.m3u8"), 9);
    let (_, n, riadky, volba) = prehraj(s);
    assert_eq!(n, 144, "{riadky:?}");
    assert_eq!(volba.neotvorene(), Some(("vstup a výstup: sieť: server odpovedal 458".to_string(), "?")));
}
