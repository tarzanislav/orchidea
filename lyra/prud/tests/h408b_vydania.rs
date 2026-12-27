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
    prehraj_s(s, &format!("{ZAKLAD}7.m3u8"), false)
}

/// Hranice filmu ako X96 (H.264 do 1080p).
fn hranice() -> orchidea_media::hls::HraniceFilmu {
    orchidea_media::hls::HraniceFilmu {
        obraz: vec![orchidea_media::hls::HranicaObrazu {
            kodek: Kodek::H264,
            sirka: 1920,
            vyska: 1080,
            bitov: 8,
        }],
        zvuk: vec![Kodek::Aac, Kodek::Ac3],
        strop: (1920, 1080),
    }
}

/// Ako [`prehraj`] s vlastným sťahovačom a adresou; `film` = s hranicami filmu ([`VolbyHls::film`] – tak otvára
/// prehrávač filmu IPTV).
fn prehraj_s(
    s: Arc<dyn Stahovac>,
    adresa: &str,
    film: bool,
) -> (Vec<orchidea_media::Stopa>, usize, Vec<String>, Arc<VolbaZvuku>) {
    let volba = VolbaZvuku::s_poradim(None, &["cs".to_string(), "povodny".to_string()]);
    let riadky = Arc::new(Mutex::new(Vec::<String>::new()));
    let r = riadky.clone();
    let volby = VolbyHls {
        hlasenie: Some(Arc::new(move |t: &str| r.lock().unwrap().push(t.into()))),
        volba_zvuku: Some(volba.clone()),
        film: film.then(hranice),
        zivy_bez_konca: false,
        ..VolbyHls::default()
    };
    let mut k = hls::otvor(s, adresa, volby).unwrap();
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

// ------------------------------------------------------------------ A Fable zvuk (25. 12. 2026)

/// Sťahovač ako poskytovateľ IPTV: počíta **naraz otvorené telá** (spojenia), voliteľne žiada token v otázke adresy
/// (bez neho 403 textom skutočného klienta) a vie raz odmietnuť adresu stavom 403.
#[derive(Default)]
struct Poskytovatel {
    subory: HashMap<String, Vec<u8>>,
    otvorenych: Arc<Mutex<(usize, usize)>>,
    token: Option<&'static str>,
    odmietne_403: Mutex<HashMap<String, u32>>,
    poziadavky: Mutex<Vec<String>>,
}

struct Telo(Cursor<Vec<u8>>, Arc<Mutex<(usize, usize)>>, bool);

impl Telo {
    fn zavri(&mut self) {
        if !std::mem::replace(&mut self.2, true) {
            self.1.lock().unwrap().0 -= 1;
        }
    }
}

impl Read for Telo {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        // po malých kúskoch – telo ostáva otvorené, kým ho čitateľ nedočíta
        let n = b.len().min(16 << 10);
        let n = self.0.read(&mut b[..n])?;
        if n == 0 {
            self.zavri();
        }
        Ok(n)
    }
}

impl Drop for Telo {
    fn drop(&mut self) {
        self.zavri();
    }
}

const TEXT_403: &str = "sieť: server adresu odmietol (403) – podpísaná adresa vypršala, treba nový plán";

impl Stahovac for Poskytovatel {
    fn stiahni(&self, adresa: &str, rozsah: Option<(u64, u64)>) -> Vysledok<Box<dyn Read + Send>> {
        assert!(rozsah.is_none());
        self.poziadavky.lock().unwrap().push(adresa.to_string());
        let (cesta, otazka) = adresa.split_once('?').unwrap_or((adresa, ""));
        if self.token.is_some_and(|t| otazka != t) {
            return Err(Chyba::VstupVystup(TEXT_403.into()));
        }
        if let Some(n) = self.odmietne_403.lock().unwrap().get_mut(cesta).filter(|n| **n > 0) {
            *n -= 1;
            return Err(Chyba::VstupVystup(TEXT_403.into()));
        }
        let d = self.subory.get(cesta).cloned();
        let d = d.ok_or_else(|| Chyba::VstupVystup("sieť: server odpovedal 404".into()))?;
        let mut o = self.otvorenych.lock().unwrap();
        o.0 += 1;
        o.1 = o.1.max(o.0);
        Ok(Box::new(Telo(Cursor::new(d), self.otvorenych.clone(), false)))
    }
}

/// Film ako [`film`], ale segmenty obrazu majú ≈ 1,5 MiB (ako skutočný film 1080p – prvý segment sa pri otvorení
/// nestiahne celý).
fn velky_film(tvar: Tvar) -> Poskytovatel {
    let mut subory = Arc::into_inner(film(false, tvar)).unwrap().subory;
    for k in 0..SEGMENTOV as u64 {
        let mut z = ts::Zapisovac::novy(188);
        z.pat(&[(1, 0x1000)]);
        z.pmt(0x1000, 1, &[], &[(0x1B, 0x100, vec![])]);
        for s in 0..25 {
            let t = 900_000 + (k * 25 + s) * 3600;
            z.pes(0x100, 0xE0, Some(t), Some(t), s == 0, &ts::h264(s == 0, 60_000, s as u8), false);
        }
        assert!(z.data.len() > (1 << 20) + (1 << 18));
        subory.insert(format!("{ZAKLAD}obraz/o{k}.ts"), z.data);
    }
    Poskytovatel { subory, ..Poskytovatel::default() }
}

/// **A Fable zvuk – film IPTV sťahuje po jednom.** \[F\] Film so samostatným zvukovým vydaním mal od prvej sekundy
/// **dve otvorené telá naraz** (rozpracovaný segment obrazu a zoznam či segment zvuku) – poskytovateľ, ktorý účtu
/// dovolí jedno sledovanie, môže druhé súbežné spojenie odmietnuť (všetky vydania „neotvorené“). Prehrávač filmu
/// bez servera ([`VolbyHls::film`]) teraz pred každou požiadavkou dočíta rozpracované telo: naraz je otvorené
/// najviac jedno a pakety sú tie isté. Bez hraníc filmu (živé stanice, plán servera) ostáva sťahovanie ako doteraz.
#[test]
fn fable_film_stahuje_po_jednom() {
    for tvar in [Tvar::TsAacPoSiestich, Tvar::BalenyAac, Tvar::BalenyEac3] {
        let mut vysledky = Vec::new();
        for film in [false, true] {
            let p = Arc::new(velky_film(tvar));
            let (stopy, n, riadky, volba) = prehraj_s(p.clone(), &format!("{ZAKLAD}7.m3u8"), film);
            assert_eq!(stopy.iter().filter(|t| t.druh == DruhStopy::Zvuk).count(), 1, "{tvar:?}: {riadky:?}");
            assert_eq!(volba.neotvorene(), None, "{tvar:?}");
            let o = *p.otvorenych.lock().unwrap();
            assert_eq!(o.0, 0, "{tvar:?}: všetky telá zavreté");
            vysledky.push((n, o.1));
        }
        assert_eq!(vysledky[0].0, vysledky[1].0, "{tvar:?}: tie isté pakety zvuku");
        assert!(vysledky[0].0 >= 90, "{tvar:?}: {vysledky:?}");
        assert_eq!(vysledky[0].1, 2, "{tvar:?}: doteraz dve telá naraz (obraz + zvuk)");
        assert_eq!(vysledky[1].1, 1, "{tvar:?}: film – najviac jedno telo naraz");
    }
}

/// **A Fable zvuk:** stav 403 hlási skutočný klient textom „server adresu odmietol (403)“ – opakovanie H408b ho
/// nepoznalo (čakalo „server odpovedal 403“), takže vydanie odmietnuté 403 sa znova neskúsilo. Teraz sa po 1 s skúsi
/// to isté vydanie znova a hrá.
#[test]
fn fable_403_skutocneho_klienta_sa_skusi_znova() {
    let p = Poskytovatel {
        subory: Arc::into_inner(film(false, Tvar::TsAacPoSiestich)).unwrap().subory,
        ..Poskytovatel::default()
    };
    p.odmietne_403.lock().unwrap().insert(format!("{ZAKLAD}cs/zvuk.m3u8"), 1);
    let p = Arc::new(p);
    let (stopy, n, riadky, volba) = prehraj_s(p.clone(), &format!("{ZAKLAD}7.m3u8"), true);
    assert_eq!((stopy.iter().filter(|t| t.druh == DruhStopy::Zvuk).count(), n), (1, 144), "{riadky:?}");
    assert!(
        riadky.contains(&"HLS: zvukové vydanie 1/2 server odmietol – znova po 1 s".to_string()),
        "{riadky:?}"
    );
    assert_eq!(volba.neotvorene(), None);
    assert!(!p.poziadavky.lock().unwrap().iter().any(|a| a.contains("/en/")), "iný jazyk sa neskúšal");
}

/// **A Fable zvuk – token relácie len na riadkoch s adresou:** server žiada token v otázke každej adresy. Hlavný
/// zoznam ho dal adrese variantu (riadok), ale nie atribútu `URI="…"` zvukových vydaní, a zoznam vydania ho nedal
/// segmentom → server vydania odmieta (403) a film bol bez zvuku. Teraz sa odmietnuté vydanie bez otázky skúsi
/// s otázkou adresy variantu (potom filmu) a tá sa doplní aj jeho segmentom.
#[test]
fn fable_vydanie_s_otazkou_variantu() {
    let mut subory = Arc::into_inner(film(false, Tvar::TsAacPoSiestich)).unwrap().subory;
    let s_tokenom = |m: &mut HashMap<String, Vec<u8>>, a: &str, co: &[&str]| {
        let mut t = String::from_utf8(m[a].clone()).unwrap();
        for c in co {
            assert!(t.contains(c), "{c}");
            t = t.replace(c, &format!("{c}?t=abc"));
        }
        m.insert(a.to_string(), t.into_bytes());
    };
    s_tokenom(&mut subory, &format!("{ZAKLAD}7.m3u8"), &["obraz/index.m3u8"]);
    s_tokenom(&mut subory, &format!("{ZAKLAD}obraz/index.m3u8"), &["o0.ts", "o1.ts", "o2.ts"]);
    let p = Arc::new(Poskytovatel { subory, token: Some("t=abc"), ..Poskytovatel::default() });
    let (stopy, n, riadky, volba) = prehraj_s(p.clone(), &format!("{ZAKLAD}7.m3u8?t=abc"), true);
    assert_eq!((stopy.iter().filter(|t| t.druh == DruhStopy::Zvuk).count(), n), (1, 144), "{riadky:?}");
    assert_eq!(stopy.iter().find(|t| t.druh == DruhStopy::Zvuk).unwrap().jazyk.as_deref(), Some("cs"));
    assert!(
        riadky.iter().any(|r| r
            == "HLS: zvukové vydanie 1/2 otvorené s otázkou adresy variantu (server ho bez nej odmietol)"),
        "{riadky:?}"
    );
    assert_eq!(volba.vyber().map(|v| (v.poradie, v.neotvorenych)), Some((Some(1), 0)));
    for r in &riadky {
        assert!(!r.contains("abc") && !r.contains("iptv.test"), "{r}");
    }
}

/// **A Fable zvuk:** dôvod neotvoreného vydania povie, čo server namiesto zoznamu alebo segmentu poslal – hrubý druh
/// tela a najviac 8 bajtov (stránka chyby, JSON, prázdne telo), bez adries.
#[test]
fn fable_dovod_povie_co_server_poslal() {
    let mut s = Arc::into_inner(film(false, Tvar::BalenyAac)).unwrap();
    for (a, d) in s.subory.iter_mut() {
        if a.ends_with(".aac") {
            *d = b"<html><body>Max connections</body></html>".repeat(40);
        }
        if a.ends_with("en/zvuk.m3u8") {
            *d = br#"{"error":"account in use"}"#.to_vec();
        }
    }
    let (_, n, riadky, volba) = prehraj(Arc::new(s));
    assert_eq!(n, 0);
    assert_eq!(
        riadky[1..3],
        [
            "HLS: zvukové vydanie 1/2 sa neotvorilo (segmenty aac): poškodené dáta: HLS: segment má neznámy \
             formát (druh=html zaciatok=3c68746d6c3e3c62 bajtov=1640)",
            "HLS: zvukové vydanie 2/2 sa neotvorilo (segmenty ?): poškodené dáta: HLS: namiesto zoznamu prišlo iné \
             telo (druh=json zaciatok=7b226572726f7222 bajtov=26)",
        ]
    );
    assert!(volba.neotvorene().unwrap().0.contains("druh=html"));
}

/// **A Fable 206 – HE-AAC vo fMP4 sa naozaj dekóduje** (X96 25. 12.: `FILM_VARIANT … kodeky=avc1.640028,mp4a.40.5,
/// ec-3`): zvukové vydanie fMP4 so skutočnými blokmi HE-AAC (jadro AAC-LC 24 kHz, výplňový prvok s údajmi SBR;
/// `orchidea_aac_dekoder::skusobne`) a `esds` s výslovnou signalizáciou SBR (typ objektu 5 = `mp4a.40.5`) aj PS (29 =
/// `mp4a.40.29`) prejde cestou prehrávača filmu a **každý paket** dá 2048 vzoriek na 48 kHz v dvoch kanáloch – bez
/// ohľadu na to, či záznam vzorky hlási výstup (48 kHz, 2 kanály) alebo jadro (24 kHz, 1 kanál). Ostatné skúšky tohto
/// súboru pakety zvuku len počítajú (obsah nie je zvuk); rozhodca s FFmpeg skutočný kodér HE-AAC nemá.
#[test]
fn fable_he_aac_vo_fmp4_sa_dekoduje() {
    use orchidea_media::prehravanie::vystup_zvuku;
    use orchidea_media::r5::{FormatVzoriekHdmi, SchopnostiHdmi};
    use orchidea_media::{BlokZvuku, RozlozenieKanalov, VolbyZvuku};
    let tv = SchopnostiHdmi {
        formaty: vec![FormatVzoriekHdmi::S32Le, FormatVzoriekHdmi::S16Le],
        max_kanalov: 2,
        frekvencie: vec![44_100, 48_000],
        max_bitov: 24,
        priechod_ac3: false,
        priechod_eac3: false,
        oneskorenie_tv_ns: None,
    };
    // (PS, kanály a frekvencia záznamu vzorky)
    for (ps, kanalov, frekvencia) in
        [(false, 2u16, 48_000u32), (false, 1, 24_000), (true, 2, 48_000), (true, 1, 24_000)]
    {
        let (blok, k) = orchidea_aac_dekoder::skusobne::blok_he(ps, Some(6));
        let asc = k.na_asc();
        // výslovná signalizácia: typ objektu 5 (SBR) alebo 29 (PS) v prvých 5 bitoch
        assert_eq!(asc[0] >> 3, if ps { 29 } else { 5 });
        let (_, deti) = mp4a(&asc);
        // deti záznamu `mp4a` z pomocníka (esds) so záznamom vzorky s inými kanálmi a frekvenciou
        let esds = deti[28..].to_vec();
        let (init, segmenty) =
            fmp4_zvuk(mp4::zvuk(b"mp4a", kanalov, 16, frekvencia, &esds), 2048, 24, &|_| blok.clone());
        let mut s = Arc::into_inner(film(true, Tvar::Fmp4HeAac)).unwrap();
        for jazyk in ["cs", "en"] {
            s.subory.insert(format!("{ZAKLAD}{jazyk}/init.mp4"), init.clone());
            for (i, seg) in segmenty.iter().enumerate() {
                s.subory.insert(format!("{ZAKLAD}{jazyk}/s{i}.m4s"), seg.clone());
            }
        }
        let volby = VolbyHls { film: Some(hranice()), zivy_bez_konca: false, ..VolbyHls::default() };
        let mut kont = hls::otvor(Arc::new(s), &format!("{ZAKLAD}7.m3u8"), volby).unwrap();
        let stopy = kont.stopy().to_vec();
        let i = stopy.iter().position(|t| t.druh == DruhStopy::Zvuk).expect("zvuková stopa");
        assert_eq!(stopy[i].kodek, Kodek::Aac);
        let (prevodnik, dekoder) = vystup_zvuku(&stopy[i], &tv, VolbyZvuku::default(), None).unwrap();
        let mut dekoder = dekoder.expect("vlastný dekodér (nie priechod)");
        let pripad = (ps, kanalov, frekvencia);
        assert_eq!((dekoder.parametre().frekvencia, dekoder.parametre().kanalov), (48_000, 2), "{pripad:?}");
        let n = prevodnik.nastavenie();
        assert_eq!((n.frekvencia, n.kanalov), (48_000, 2), "{pripad:?}: výstup HDMI");
        let mut blok_pcm = BlokZvuku::f32(48_000, RozlozenieKanalov::STEREO);
        let (mut paketov, mut ramcov) = (0, 0);
        while let Some(p) = kont.dalsi_paket().unwrap() {
            if p.stopa == i {
                dekoder
                    .dekoduj(&p, &mut blok_pcm)
                    .unwrap_or_else(|e| panic!("{pripad:?} paket {paketov}: {e}"));
                assert_eq!((blok_pcm.ramcov, blok_pcm.kanalov(), blok_pcm.frekvencia), (2048, 2, 48_000));
                paketov += 1;
                ramcov += blok_pcm.ramcov;
            }
        }
        assert_eq!((paketov, ramcov), (24 * SEGMENTOV, 24 * SEGMENTOV * 2048), "{pripad:?}");
    }
}

/// **A Fable 206 – film: zvukové vydanie po chybe segmentu pokračuje ďalším.** \[F\] Jeden segment zvuku, ktorý server
/// nemá (404), ukončil zvuk do konca filmu (variant filmu IPTV vlastný zvuk nemá) a záznam nepovedal prečo. Teraz
/// prehrávač filmu bez servera ([`VolbyHls::film`]) chybný segment vynechá a pokračuje ďalším – zvuk chýba len
/// v ňom; dôvod aj pokračovanie sú v zázname. Bez hraníc filmu (živé stanice, plán servera) ostáva správanie ako
/// doteraz (H108: zvuk vo variante alebo len obraz).
#[test]
fn fable_zvuk_filmu_pokracuje_po_chybnom_segmente() {
    use Tvar::*;
    for (obraz_fmp4, tvar, pripona, v_segmente) in [
        (true, Fmp4Aac, "m4s", 48),
        (true, Fmp4Eac3, "m4s", 32),
        (false, TsAacPoSiestich, "ts", 48),
        (false, BalenyAac, "aac", 48),
        (false, BalenyEac3, "ec3", 32),
    ] {
        let bez = |segmenty: &[usize]| {
            let mut s = Arc::into_inner(film(obraz_fmp4, tvar)).unwrap();
            for k in segmenty {
                s.subory.remove(&format!("{ZAKLAD}cs/s{k}.{pripona}")).expect("segment");
            }
            Arc::new(s)
        };
        // segment 1 z troch chýba: film – zvuk zo segmentov 0 a 2
        let s = bez(&[1]);
        let (stopy, n, riadky, volba) = prehraj_s(s.clone(), &format!("{ZAKLAD}7.m3u8"), true);
        assert_eq!(stopy.iter().filter(|t| t.druh == DruhStopy::Zvuk).count(), 1, "{tvar:?}");
        // (čítačka MPEG-TS posledný paket segmentu odovzdá až so začiatkom ďalšieho)
        assert!((2 * v_segmente - 1..=2 * v_segmente).contains(&n), "{tvar:?}: {n} paketov, {riadky:?}");
        assert_eq!(volba.neotvorene(), None, "{tvar:?}");
        let chyba = "HLS: zvukové vydanie – chyba segmentu: vstup a výstup: sieť: server odpovedal 404 (…";
        assert_eq!(
            riadky[riadky.len() - 2..],
            [chyba, "HLS: zvukové vydanie pokračuje od segmentu 3 zo 3 (obnova 1 zo 6)"],
            "{tvar:?}"
        );
        // časy: zvuk po diere sedí na osi obrazu – segment 2 začína o 2 segmenty (2 × 1,024 s; MPEG-TS 2 × 1 s) za
        // prvým paketom, v segmente 1 zvuk nie je; prvý paket po diere nesie `prerusenie`
        let volby = VolbyHls { film: Some(hranice()), zivy_bez_konca: false, ..VolbyHls::default() };
        let mut k = hls::otvor(bez(&[1]), &format!("{ZAKLAD}7.m3u8"), volby).unwrap();
        let st = k.stopy().to_vec();
        let zvuk = st.iter().position(|t| t.druh == DruhStopy::Zvuk).unwrap();
        let mut casy = Vec::new();
        while let Some(p) = k.dalsi_paket().unwrap() {
            if p.stopa == zvuk {
                let t = orchidea_media::cas::na_ns(p.pts.unwrap(), st[zvuk].zakladna).unwrap();
                casy.push((t / 1_000_000, p.prerusenie));
            }
        }
        let od = casy[0].0;
        let segment = if pripona == "ts" { 1000 } else { 1024 };
        // (hranice segmentov zvuku MPEG-TS nesedia na rámec – rezerva 150 ms)
        let po_diere: Vec<_> = casy.iter().filter(|c| c.0 - od >= 2 * segment - 150).collect();
        assert_eq!(po_diere.len(), v_segmente, "{tvar:?}: {casy:?}");
        assert!(po_diere[0].1 && po_diere[1..].iter().all(|c| !c.1), "{tvar:?}: prerusenie len na prvom");
        assert!(
            casy.iter().all(|c| c.0 - od < segment + 150 || c.0 - od >= 2 * segment - 150),
            "{tvar:?}: v chýbajúcom segmente zvuk nie je: {casy:?}"
        );
        assert!(casy.windows(2).all(|w| w[0].0 <= w[1].0), "{tvar:?}: časy rastú");
        // segment 2 sa žiadal raz, chýbajúci segment 1 tiež len raz; anglické vydanie sa nesťahovalo
        let z = s.poziadavky.lock().unwrap().clone();
        for k in [1, 2] {
            let a = format!("{ZAKLAD}cs/s{k}.{pripona}");
            assert_eq!(z.iter().filter(|x| **x == a).count(), 1, "{tvar:?}: segment {k}: {z:?}");
        }
        assert!(!z.iter().any(|a| a.contains("/en/")), "{tvar:?}");
        // bez hraníc filmu (živé stanice, plán servera): ako doteraz – zvuk po chybe končí
        let (_, n, riadky, _) = prehraj_s(bez(&[1]), &format!("{ZAKLAD}7.m3u8"), false);
        assert!((v_segmente - 1..=v_segmente).contains(&n), "{tvar:?}: {n} paketov, {riadky:?}");
        assert_eq!(
            riadky[riadky.len() - 2..],
            [chyba, "HLS: zvukové vydanie skončilo chybou – len obraz"],
            "{tvar:?}"
        );
        // chýbajú segmenty 1 aj 2: po segmente 1 sa neotvorí ani segment 2 a ďalší už nie je – zvuk končí
        let (_, n, riadky, _) = prehraj_s(bez(&[1, 2]), &format!("{ZAKLAD}7.m3u8"), true);
        assert!((v_segmente - 1..=v_segmente).contains(&n), "{tvar:?}: {n} paketov, {riadky:?}");
        assert_eq!(
            riadky[riadky.len() - 3..],
            [chyba, chyba, "HLS: zvukové vydanie skončilo chybou – len obraz"],
            "{tvar:?}"
        );
        for r in &riadky {
            assert!(!r.contains("iptv.test") && !r.contains("heslo") && !r.contains("http"), "{r}");
        }
    }
}

/// **A Fable 206 – stránka chyby namiesto segmentu fMP4 (stav 200):** \[F\] čítačka fMP4 vzala začiatok HTML ako
/// veľkosť boxu (≈ 1 GB), všetky ďalšie segmenty „preskočila“ a zvuk **potichu skončil** – 48 paketov zo 144, žiadny
/// riadok v zázname; pri chybnom prvom segmente sa vydanie „otvorilo“ a nedalo ani jeden paket. Teraz segment fMP4,
/// ktorý nezačína boxom, do čítačky nejde: uprostred filmu sa vynechá a zvuk pokračuje ďalším, pri otvorení sa vydanie
/// neotvorí (s dôvodom) a hrá záložné; obraz skončí chybou so zrozumiteľným dôvodom. MPEG-TS a balený zvuk také telo
/// preskočia samy (ako doteraz).
#[test]
fn fable_segment_fmp4_so_strankou_chyby() {
    let stranka = b"<html><body>404 Not Found</body></html>".repeat(40);
    let dovod =
        "poškodené dáta: HLS: segment fMP4 nezačína boxom (druh=html zaciatok=3c68746d6c3e3c62 bajtov≥1560)";
    let so_strankou = |tvar: Tvar, co: &str| {
        let mut s =
            Arc::into_inner(film(tvar != Tvar::TsAacPoSiestich && tvar != Tvar::BalenyAac, tvar)).unwrap();
        assert!(s.subory.insert(format!("{ZAKLAD}{co}"), stranka.clone()).is_some(), "{co}");
        Arc::new(s)
    };
    for tvar in [Tvar::Fmp4Aac, Tvar::Fmp4HeAac, Tvar::Fmp4Eac3] {
        let v_segmente = if tvar == Tvar::Fmp4Aac {
            48
        } else if tvar == Tvar::Fmp4HeAac {
            24
        } else {
            32
        };
        // uprostred filmu: segment 1 je stránka chyby – zvuk zo segmentov 0 a 2
        let (_, n, riadky, volba) =
            prehraj_s(so_strankou(tvar, "cs/s1.m4s"), &format!("{ZAKLAD}7.m3u8"), true);
        assert_eq!(n, 2 * v_segmente, "{tvar:?}: {riadky:?}");
        assert_eq!(
            riadky[riadky.len() - 2..],
            [
                format!("HLS: zvukové vydanie – chyba segmentu: {dovod}"),
                "HLS: zvukové vydanie pokračuje od segmentu 3 zo 3 (obnova 1 zo 6)".to_string()
            ],
            "{tvar:?}"
        );
        assert_eq!(volba.neotvorene(), None);
        // pri otvorení: prvý segment českého vydania je stránka chyby – vydanie sa neotvorí, hrá anglické celé
        let s = so_strankou(tvar, "cs/s0.m4s");
        let (stopy, n, riadky, volba) = prehraj_s(s, &format!("{ZAKLAD}7.m3u8"), true);
        assert_eq!(n, 3 * v_segmente, "{tvar:?}: {riadky:?}");
        assert_eq!(stopy.iter().find(|t| t.druh == DruhStopy::Zvuk).unwrap().jazyk.as_deref(), Some("en"));
        assert_eq!(volba.neotvorene(), Some((dovod.to_string(), "fmp4")), "{tvar:?}");
        assert!(
            riadky.contains(&format!("HLS: zvukové vydanie 1/2 sa neotvorilo (segmenty fmp4): {dovod}")),
            "{tvar:?}: {riadky:?}"
        );
    }
    // obraz fMP4: chyba so zrozumiteľným dôvodom (predtým obraz potichu skončil a zvuk hral do konca sám)
    let volby = VolbyHls { film: Some(hranice()), zivy_bez_konca: false, ..VolbyHls::default() };
    let mut k =
        hls::otvor(so_strankou(Tvar::Fmp4Aac, "obraz/o1.m4s"), &format!("{ZAKLAD}7.m3u8"), volby).unwrap();
    let e = loop {
        match k.dalsi_paket() {
            Ok(Some(_)) => {}
            Ok(None) => panic!("obraz skončil bez chyby"),
            Err(e) => break e.to_string(),
        }
    };
    assert_eq!(e, dovod);
    // MPEG-TS a balený zvuk: čítačka stránku preskočí sama – zvuk zo segmentov 0 a 2 bez chyby
    for (tvar, co) in [(Tvar::TsAacPoSiestich, "cs/s1.ts"), (Tvar::BalenyAac, "cs/s1.aac")] {
        let (_, n, riadky, _) = prehraj_s(so_strankou(tvar, co), &format!("{ZAKLAD}7.m3u8"), true);
        assert_eq!(n, 96, "{tvar:?}: {riadky:?}");
        assert!(!riadky.iter().any(|r| r.contains("chyba segmentu")), "{tvar:?}: {riadky:?}");
    }
}

// ------------------------------------------------------------------ H446, A Fable 206 (25. 12. 2026)

/// **H446, A Fable 206 – server odpovedá 206 Partial Content aj na `GET` bez poľa `Range`** (X96 25. 12., obraz
/// 87a2479: `HLS: zvukové vydanie i/4 sa neotvorilo (segmenty fmp4): … server odpovedal 206` pri všetkých štyroch
/// vydaniach, film hral bez zvuku). Skutočný klient HTTP ([`lyra_prud::KlientHttp`]) proti skúšobnému serveru na
/// `127.0.0.1` (trvalé spojenia HTTP/1.1), film tou istou cestou ako prehrávač filmu bez servera.
///
/// WebAssembly (WASI) nemá sokety ani vlákna – skúšky len mimo neho.
#[cfg(not(target_family = "wasm"))]
mod h446 {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    use lyra_prud::KlientHttp;
    use lyra_prud::http::pocty_206;

    /// Odpoveď skúšobného servera: stav, polia navyše (riadky s `\r\n`, bez `Content-Length`) a telo.
    type Odpoved = (u16, String, Vec<u8>);
    /// Pole `Range` požiadavky: prvý bajt a posledný (`None` = po koniec).
    type Rozsah = Option<(usize, Option<usize>)>;
    type Obsluha = dyn Fn(&str, Rozsah) -> Odpoved + Send + Sync;
    type Poziadavky = Arc<Mutex<Vec<(String, Rozsah)>>>;

    /// Spojenia TCP, ktoré skúšobné servery tohto vlákna doteraz prijali (každá skúška má svoje vlákno).
    fn spojeni(port: u16) -> usize {
        SPOJENI.lock().unwrap().get(&port).copied().unwrap_or(0)
    }

    static SPOJENI: Mutex<std::collections::BTreeMap<u16, usize>> =
        Mutex::new(std::collections::BTreeMap::new());

    /// Server HTTP/1.1 s trvalými spojeniami: `obsluha(cesta, range)` dá odpoveď (s poľom `Transfer-Encoding:
    /// chunked` ide telo po kúskoch, inak s `Content-Length`). Vráti port a záznam požiadaviek.
    fn server(obsluha: Arc<Obsluha>) -> (u16, Poziadavky) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let poziadavky: Poziadavky = Arc::default();
        let p2 = poziadavky.clone();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                *SPOJENI.lock().unwrap().entry(port).or_default() += 1;
                let (o, p) = (obsluha.clone(), p2.clone());
                std::thread::spawn(move || {
                    let _ = s.set_nodelay(true);
                    let mut r = BufReader::new(s.try_clone().unwrap());
                    let mut s = s;
                    loop {
                        let (mut prvy, mut rozsah) = (String::new(), None);
                        if r.read_line(&mut prvy).unwrap_or(0) == 0 {
                            return;
                        }
                        loop {
                            let mut h = String::new();
                            if r.read_line(&mut h).unwrap_or(0) == 0 {
                                return;
                            }
                            if h.trim_end().is_empty() {
                                break;
                            }
                            if let Some(v) = h.trim_end().to_ascii_lowercase().strip_prefix("range: bytes=") {
                                let (a, b) = v.split_once('-').unwrap();
                                rozsah = Some((a.parse().unwrap(), b.parse().ok()));
                            }
                        }
                        let cesta = prvy.split(' ').nth(1).unwrap_or("/").to_string();
                        p.lock().unwrap().push((cesta.clone(), rozsah));
                        let (stav, polia, telo) = o(&cesta, rozsah);
                        let v = if polia.contains("Transfer-Encoding: chunked") {
                            // dva kúsky a záverečný kúsok dĺžky 0 (RFC 9112 §7.1)
                            let (a, b) = telo.split_at(telo.len() / 2);
                            let mut v = format!("HTTP/1.1 {stav} Stav\r\n{polia}\r\n").into_bytes();
                            for kus in [a, b].into_iter().filter(|k| !k.is_empty()) {
                                v.extend(format!("{:x}\r\n", kus.len()).into_bytes());
                                v.extend_from_slice(kus);
                                v.extend(b"\r\n");
                            }
                            v.extend(b"0\r\n\r\n");
                            v
                        } else {
                            let mut v = format!(
                                "HTTP/1.1 {stav} Stav\r\n{polia}Content-Length: {}\r\n\r\n",
                                telo.len()
                            )
                            .into_bytes();
                            v.extend(telo);
                            v
                        };
                        if s.write_all(&v).is_err() {
                            return;
                        }
                    }
                });
            }
        });
        (port, poziadavky)
    }

    fn klient() -> Arc<dyn Stahovac> {
        Arc::new(KlientHttp::novy(None).s_prekladom(Box::new(|_| Ok(vec!["127.0.0.1".parse().unwrap()]))))
    }

    /// Ako server odpovie na `GET` bez poľa `Range`.
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Ako {
        /// 200 OK
        Ok,
        /// 206, `Content-Range: bytes 0-(n−1)/n`, celé telo
        Cele,
        /// 206 bez `Content-Range`, celé telo
        BezPola,
        /// 206, `Content-Range: bytes 0-(n−1)/*`
        Hviezda,
        /// 206, jednotka veľkým písmenom (`Bytes`) – mená jednotiek veľkosť písmen nerozlišujú (RFC 9110 §14.1)
        Velke,
        /// 206, úsek „odinakiaľ“ (`bytes 1000-(999+n)/(2000+n)`) s celým telom – server skladá odpoveď z väčšieho
        /// súboru a hlási jeho rozsah
        Od,
        /// 206, len prvých `k` bajtov (`bytes 0-(k−1)/n`); aj na požiadavku s `Range` najviac `k` bajtov
        Cast(usize),
        /// H448: „virtuálny súbor“ – `bytes 0-(n−1)/(n+1000000)` s celým telom, aj na požiadavku s `Range` (server
        /// `Range` ignoruje; \[F\] X96 25. 12., obraz 95cba41)
        Virtualny,
    }

    /// Odpoveď servera na súbor `d` podľa [`Ako`] a poľa `Range` požiadavky.
    fn odpoved(d: &[u8], ako: Ako, rozsah: Rozsah) -> Odpoved {
        let n = d.len();
        let strop = match ako {
            Ako::Cast(k) => k,
            _ => usize::MAX,
        };
        match (rozsah, ako) {
            (_, Ako::Virtualny) => {
                (206, format!("Content-Range: bytes 0-{}/{}\r\n", n - 1, n + 1_000_000), d.to_vec())
            }
            (Some((od, _)), _) if od >= n => (416, format!("Content-Range: bytes */{n}\r\n"), Vec::new()),
            (Some((od, po)), _) => {
                let po = po.unwrap_or(n - 1).min(n - 1).min(od.saturating_add(strop - 1));
                (206, format!("Content-Range: bytes {od}-{po}/{n}\r\n"), d[od..=po].to_vec())
            }
            (None, Ako::Ok) => (200, String::new(), d.to_vec()),
            (None, Ako::Cele) => (206, format!("Content-Range: bytes 0-{}/{n}\r\n", n - 1), d.to_vec()),
            (None, Ako::BezPola) => (206, String::new(), d.to_vec()),
            (None, Ako::Hviezda) => (206, format!("Content-Range: bytes 0-{}/*\r\n", n - 1), d.to_vec()),
            (None, Ako::Velke) => (206, format!("Content-Range: Bytes 0-{}/{n}\r\n", n - 1), d.to_vec()),
            (None, Ako::Od) => {
                (206, format!("Content-Range: bytes 1000-{}/{}\r\n", 999 + n, 2000 + n), d.to_vec())
            }
            (None, Ako::Cast(k)) => {
                let k = k.min(n);
                (206, format!("Content-Range: bytes 0-{}/{n}\r\n", k - 1), d[..k].to_vec())
            }
        }
    }

    /// Ktorým súborom filmu platí [`Ako`].
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Komu {
        /// inicializácia a segmenty zvukových vydaní (ako server z čiernej skrinky: obraz hral)
        Zvuk,
        /// všetko – zoznamy, obraz aj zvuk
        Vsetko,
    }

    /// Film ([`film`]) na skúšobnom serveri; vráti adresu hlavného zoznamu a záznam požiadaviek.
    fn film_na_serveri(obraz_fmp4: bool, tvar: Tvar, ako: Ako, komu: Komu) -> (String, Poziadavky) {
        let subory = Arc::into_inner(film(obraz_fmp4, tvar)).unwrap().subory;
        let (port, poziadavky) = server(Arc::new(move |cesta: &str, rozsah: Rozsah| {
            let Some(d) = subory.get(&format!("http://iptv.test{cesta}")) else {
                return (404, String::new(), Vec::new());
            };
            let zvuk = (cesta.contains("/cs/") || cesta.contains("/en/")) && !cesta.ends_with(".m3u8");
            let plati = komu == Komu::Vsetko || zvuk;
            odpoved(d, if plati { ako } else { Ako::Ok }, rozsah)
        }));
        (format!("http://iptv.test:{port}/movie/meno/heslo/7.m3u8"), poziadavky)
    }

    /// Čo film dal: zvukové stopy (kodek, jazyk), pakety zvuku a obrazu (dĺžky a súčet bajtov), riadky záznamu.
    #[derive(Debug, PartialEq)]
    struct Prehrany {
        zvuk: Vec<(Kodek, Option<String>)>,
        paketov_zvuku: usize,
        paketov_obrazu: usize,
        /// odtlačok paketov (stopa, čas, dĺžka, súčet bajtov) – ten istý film musí dať ten istý
        odtlacok: u64,
    }

    /// Prehrá film ako prehrávač filmu bez servera ([`VolbyHls::film`]) – celý, všetky pakety.
    fn prehraj_film(s: Arc<dyn Stahovac>, adresa: &str) -> (Prehrany, Vec<String>, Arc<VolbaZvuku>) {
        let volba = VolbaZvuku::s_poradim(None, &["cs".to_string(), "povodny".to_string()]);
        let riadky = Arc::new(Mutex::new(Vec::<String>::new()));
        let r = riadky.clone();
        let volby = VolbyHls {
            hlasenie: Some(Arc::new(move |t: &str| r.lock().unwrap().push(t.into()))),
            volba_zvuku: Some(volba.clone()),
            film: Some(hranice()),
            zivy_bez_konca: false,
            ..VolbyHls::default()
        };
        let mut k = hls::otvor(s, adresa, volby).unwrap();
        let stopy = k.stopy().to_vec();
        let mut p = Prehrany {
            zvuk: stopy
                .iter()
                .filter(|t| t.druh == DruhStopy::Zvuk)
                .map(|t| (t.kodek.clone(), t.jazyk.clone()))
                .collect(),
            paketov_zvuku: 0,
            paketov_obrazu: 0,
            odtlacok: 0,
        };
        while let Some(x) = k.dalsi_paket().unwrap() {
            match stopy[x.stopa].druh {
                DruhStopy::Zvuk => p.paketov_zvuku += 1,
                DruhStopy::Video => p.paketov_obrazu += 1,
                _ => {}
            }
            let sucet: u64 = x.data.iter().map(|&b| u64::from(b)).sum();
            for c in [x.stopa as u64, x.pts.unwrap_or(-1) as u64, x.data.len() as u64, sucet] {
                p.odtlacok = p.odtlacok.wrapping_mul(1_099_511_628_211).wrapping_add(c);
            }
        }
        let riadky = riadky.lock().unwrap().clone();
        (p, riadky, volba)
    }

    /// **H446 (prípad z čiernej skrinky):** inicializácia a segmenty zvukového vydania fMP4 prídu so stavom 206 na
    /// `GET` bez `Range` – s celým telom a `Content-Range` od bajtu 0, bez `Content-Range`, s neznámou celkovou
    /// dĺžkou (`/*`) aj s jednotkou `Bytes`. Zvuk hrá (HE-AAC aj E-AC-3 ako kodeky z `FILM_VARIANT`), pakety sú tie
    /// isté ako zo servera, ktorý odpovedá 200, a do záznamu ide riadok s počtami (značka čiernej skrinky).
    #[test]
    fn h446_206_bez_range_od_zaciatku() {
        for (tvar, kodek, paketov) in [
            (Tvar::Fmp4Aac, Kodek::Aac, 144),
            (Tvar::Fmp4HeAac, Kodek::Aac, 72),
            (Tvar::Fmp4Eac3, Kodek::Eac3, 96),
        ] {
            let (adresa, _) = film_na_serveri(true, tvar, Ako::Ok, Komu::Zvuk);
            let (vzor, riadky, _) = prehraj_film(klient(), &adresa);
            assert_eq!((vzor.paketov_zvuku, vzor.paketov_obrazu), (paketov, 75), "{tvar:?}: {riadky:?}");
            assert_eq!(vzor.zvuk, [(kodek, Some("cs".to_string()))], "{tvar:?}");
            assert!(!riadky.iter().any(|r| r.contains("206")), "{riadky:?}");
            for ako in [Ako::Cele, Ako::BezPola, Ako::Hviezda, Ako::Velke] {
                let (adresa, poziadavky) = film_na_serveri(true, tvar, ako, Komu::Zvuk);
                let (p, riadky, volba) = prehraj_film(klient(), &adresa);
                assert_eq!(p, vzor, "{tvar:?} {ako:?}: {riadky:?}");
                assert_eq!(volba.neotvorene(), None, "{tvar:?} {ako:?}");
                assert_eq!(volba.vyber().map(|v| (v.poradie, v.neotvorenych)), Some((Some(1), 0)));
                // inicializácia a prvý segment vydania pri otvorení: 2 odpovede 206 bez `Range`; obraz 200
                let (cele, bez) = if ako == Ako::BezPola { (0, 2) } else { (2, 0) };
                assert_eq!(
                    riadky[2],
                    format!(
                        "HLS: zvukové vydanie 1/2 – server odpovedá 206 aj bez Range: zvuk 2×: celé {cele}, bez \
                         Content-Range {bez}, po častiach 0, od iného bajtu 0, dočítaní 0; obraz 0×"
                    ),
                    "{tvar:?} {ako:?}"
                );
                assert_eq!(riadky.len(), 3, "{riadky:?}");
                // nič sa nežiadalo dvakrát ani s `Range`; anglické vydanie sa nesťahovalo
                let z = poziadavky.lock().unwrap().clone();
                assert!(z.iter().all(|(c, r)| r.is_none() && !c.contains("/en/")), "{z:?}");
                // hlavný zoznam, potom zoznam, inicializácia a segmenty obrazu a vybratého vydania – každé raz
                assert_eq!(z.len(), 1 + 2 * (2 + SEGMENTOV), "{tvar:?} {ako:?}: {z:?}");
            }
        }
    }

    /// **A Fable 206 – server dal len začiatok** (`Content-Range: bytes 0-(k−1)/n`, k < n – napr. server s najväčšou
    /// dĺžkou jednej odpovede): zvyšok sa dočíta ďalšími požiadavkami s `Range` (RFC 9110 §15.3.7 – klient podľa
    /// `Content-Range` zistí, či treba ďalšie požiadavky). \[F\] Po H446 sa začiatok bral ako celé telo: skrátený
    /// segment, čítačka fMP4 stratila hranice boxov a zvuk bol poškodený (93 z 282 paketov, chyby dekodéra). Platí
    /// pre segmenty, inicializáciu aj zoznamy – a rovnako pre obraz.
    #[test]
    fn fable_206_len_zaciatok_sa_docita() {
        for (obraz_fmp4, tvar) in
            [(true, Tvar::Fmp4Aac), (true, Tvar::Fmp4Eac3), (false, Tvar::TsAacPoSiestich)]
        {
            let (adresa, _) = film_na_serveri(obraz_fmp4, tvar, Ako::Ok, Komu::Vsetko);
            let (vzor, _, _) = prehraj_film(klient(), &adresa);
            assert!(vzor.paketov_zvuku >= 96 && vzor.paketov_obrazu >= 75, "{vzor:?}");
            for (k, komu) in [(4000, Komu::Zvuk), (1000, Komu::Zvuk), (700, Komu::Vsetko), (64, Komu::Vsetko)]
            {
                let pred = pocty_206();
                let (adresa, poziadavky) = film_na_serveri(obraz_fmp4, tvar, Ako::Cast(k), komu);
                let (p, riadky, volba) = prehraj_film(klient(), &adresa);
                assert_eq!(p, vzor, "{tvar:?} po {k} B: {riadky:?}");
                assert_eq!(volba.neotvorene(), None, "{tvar:?} po {k} B");
                // každá ďalšia požiadavka pokračuje presne tam, kde predošlá časť skončila
                let z = poziadavky.lock().unwrap().clone();
                let s_range = z.iter().filter(|(_, r)| r.is_some()).count();
                assert!(z.iter().all(|(_, r)| r.is_none_or(|(od, po)| od % k == 0 && po.is_some())), "{z:?}");
                let d = pocty_206().od(&pred);
                assert_eq!(d.docitani as usize, s_range, "{tvar:?} po {k} B");
                // film sťahuje po jednom (A Fable zvuk) – aj stovky častí idú po jedinom spojení
                let port: u16 = adresa.split(':').nth(2).unwrap().split('/').next().unwrap().parse().unwrap();
                assert_eq!(spojeni(port), 1, "{tvar:?} po {k} B: požiadaviek {}", z.len());
                // každý segment zvuku (≥ 8 kB) prišiel aspoň na tri časti
                assert!(d.casti >= 3 && s_range >= 2 * SEGMENTOV, "{tvar:?} po {k} B: {d:?}");
                assert!(
                    riadky
                        .iter()
                        .any(|r| r.starts_with("HLS: zvukové vydanie 1/2 – server odpovedá 206 aj bez")),
                    "{riadky:?}"
                );
            }
        }
    }

    /// **H448 – virtuálny súbor** (\[F\] X96 25. 12., obraz 95cba41: `zvukové vydanie 1/4 sa neotvorilo (segmenty
    /// fmp4): … server odpovedal 206 s iným úsekom (od 0 po 902 namiesto od 903)`): server dá celé telo adresy so
    /// stavom 206 a `Content-Range: bytes 0-(n−1)/(väčší celok)` a na dočítanie s `Range` znova to isté. fMP4
    /// (inicializácia aj segmenty – celé boxy): prijaté podľa obsahu bez dočítania; MPEG-TS: po prvom dočítaní
    /// (server `Range` ignoruje) – stiahnuté telo je celý zdroj. Pakety tie isté ako zo servera, ktorý odpovedá 200.
    #[test]
    fn h448_virtualny_subor() {
        for (obraz_fmp4, tvar, komu) in [
            (true, Tvar::Fmp4Aac, Komu::Zvuk),
            (true, Tvar::Fmp4HeAac, Komu::Zvuk),
            (true, Tvar::Fmp4Eac3, Komu::Zvuk),
            (true, Tvar::Fmp4Eac3, Komu::Vsetko),
            (false, Tvar::TsAacPoSiestich, Komu::Vsetko),
        ] {
            let (adresa, _) = film_na_serveri(obraz_fmp4, tvar, Ako::Ok, komu);
            let (vzor, _, _) = prehraj_film(klient(), &adresa);
            assert!(vzor.paketov_zvuku >= 72 && vzor.paketov_obrazu >= 75, "{vzor:?}");
            let pred = pocty_206();
            let (adresa, poziadavky) = film_na_serveri(obraz_fmp4, tvar, Ako::Virtualny, komu);
            let (p, riadky, volba) = prehraj_film(klient(), &adresa);
            assert_eq!(p, vzor, "{tvar:?} {komu:?}: {riadky:?}");
            assert_eq!(volba.neotvorene(), None, "{tvar:?} {komu:?}");
            assert_eq!(volba.vyber().map(|v| (v.poradie, v.neotvorenych)), Some((Some(1), 0)));
            let d = pocty_206().od(&pred);
            let z = poziadavky.lock().unwrap().clone();
            let s_range = z.iter().filter(|(_, r)| r.is_some()).count() as u64;
            let riadok = riadky
                .iter()
                .find(|r| r.starts_with("HLS: zvukové vydanie 1/2 – server odpovedá 206 aj bez"));
            let riadok = riadok.unwrap_or_else(|| panic!("{riadky:?}"));
            if tvar == Tvar::TsAacPoSiestich {
                // každý zdroj (aj zoznamy) – jedno dočítanie, server ho ignoruje
                assert!(d.ignoruje > 0 && d.ignoruje == d.docitani && d.docitani == s_range, "{d:?}");
                assert_eq!(d.casti, d.ignoruje, "{d:?}");
                assert!(riadok.contains(", ignoruje Range "), "{riadok}");
            } else {
                // inicializácia a segmenty fMP4 sú celé boxy – bez jedinej požiadavky s `Range`
                assert!(d.obsah >= 2, "{d:?}");
                assert!(riadok.contains(", celé podľa obsahu "), "{riadok}");
                if komu == Komu::Zvuk {
                    assert_eq!((d.casti, d.docitani, d.ignoruje, s_range), (0, 0, 0, 0), "{d:?} {z:?}");
                } else {
                    // zoznamy (text) sa dočítajú raz a server Range ignoruje
                    assert_eq!(d.ignoruje, s_range, "{d:?} {z:?}");
                }
            }
        }
    }

    /// **A Fable 206 – úsek „odinakiaľ“ na požiadavku bez `Range`** (`Content-Range: bytes 1000-…`, telo celé): server
    /// skladá odpoveď z väčšieho súboru a hlási jeho rozsah – iné telo pre adresu nemá. H446 to bralo ako chybu
    /// (`server odpovedal 206`, film bez zvuku); bežné prehrávače telo prehrajú. Teraz hrá a záznam to povie.
    #[test]
    fn fable_206_usek_od_ineho_bajtu() {
        let (adresa, _) = film_na_serveri(true, Tvar::Fmp4HeAac, Ako::Ok, Komu::Zvuk);
        let (vzor, _, _) = prehraj_film(klient(), &adresa);
        let (adresa, _) = film_na_serveri(true, Tvar::Fmp4HeAac, Ako::Od, Komu::Zvuk);
        let (p, riadky, volba) = prehraj_film(klient(), &adresa);
        assert_eq!(p, vzor, "{riadky:?}");
        assert_eq!(volba.neotvorene(), None);
        assert_eq!(
            riadky[2],
            "HLS: zvukové vydanie 1/2 – server odpovedá 206 aj bez Range: zvuk 2×: celé 0, bez Content-Range 0, po \
             častiach 0, od iného bajtu 2, dočítaní 0; obraz 0×"
        );
    }

    /// Jeden súbor na serveri s vlastnou obsluhou; vráti adresu a záznam požiadaviek.
    fn subor(obsluha: Arc<Obsluha>) -> (String, Poziadavky) {
        let (port, poziadavky) = server(obsluha);
        (format!("http://iptv.test:{port}/movie/meno/heslo/zvuk.mp4"), poziadavky)
    }

    fn cele(mut t: Box<dyn Read + Send>) -> std::io::Result<Vec<u8>> {
        let mut v = Vec::new();
        t.read_to_end(&mut v).map(|_| v)
    }

    /// **A Fable 206 – žiadaný úsek (`EXT-X-BYTERANGE`) a odpoveď 206, ktorá nesedí so žiadosťou:** server pošle so
    /// stavom 206 celý zdroj od 0 alebo viac, ako sa žiadalo → vezme sa presne žiadaný úsek (predtým by sa celé telo
    /// bralo ako úsek); kratšiu časť dočíta; úsek, v ktorom žiadaný prvý bajt nie je, a viac úsekov v jednom tele sú
    /// chyba so stavom 206 v texte (bez adries).
    #[test]
    fn fable_206_ziadany_usek() {
        let d: Arc<Vec<u8>> = Arc::new((0..5000u32).map(|i| (i * 7 % 251) as u8).collect());
        let n = d.len();
        // žiadosť: 300 bajtov od 1000
        let (dlzka, posun) = (300u64, 1000u64);
        let vzor = d[1000..1300].to_vec();
        type Tvar206 = (&'static str, fn(&[u8], usize) -> Odpoved);
        let dobre: [Tvar206; 5] = [
            ("presne", |d, n| {
                (206, format!("Content-Range: bytes 1000-1299/{n}\r\n"), d[1000..1300].to_vec())
            }),
            ("celý zdroj so stavom 206", |d, n| {
                (206, format!("Content-Range: bytes 0-{}/{n}\r\n", n - 1), d.to_vec())
            }),
            ("po koniec zdroja", |d, n| {
                (206, format!("Content-Range: bytes 1000-{}/{n}\r\n", n - 1), d[1000..].to_vec())
            }),
            ("skorší začiatok", |d, n| {
                (206, format!("Content-Range: bytes 900-1499/{n}\r\n"), d[900..1500].to_vec())
            }),
            ("bez Content-Range", |d, _| (206, String::new(), d[1000..1300].to_vec())),
        ];
        for (meno, f) in dobre {
            let d2 = d.clone();
            let (adresa, z) = subor(Arc::new(move |_: &str, _: Rozsah| f(&d2, n)));
            let t = klient().stiahni(&adresa, Some((dlzka, posun))).unwrap();
            assert_eq!(cele(t).unwrap(), vzor, "{meno}");
            assert_eq!(
                *z.lock().unwrap(),
                [("/movie/meno/heslo/zvuk.mp4".to_string(), Some((1000, Some(1299))))]
            );
        }
        // kratšia časť, ako sa žiadalo (server dáva najviac 128 B) → dočíta sa
        let d2 = d.clone();
        let (adresa, z) = subor(Arc::new(move |_: &str, r: Rozsah| odpoved(&d2, Ako::Cast(128), r)));
        assert_eq!(cele(klient().stiahni(&adresa, Some((dlzka, posun))).unwrap()).unwrap(), vzor);
        let z: Vec<Rozsah> = z.lock().unwrap().iter().map(|x| x.1).collect();
        assert_eq!(z, [Some((1000, Some(1299))), Some((1128, Some(1299))), Some((1256, Some(1299)))]);
        // žiadaný úsek siaha za koniec zdroja (zoznam s dĺžkou navyše) → po koniec zdroja, bez ďalšej požiadavky
        let d2 = d.clone();
        let (adresa, z) = subor(Arc::new(move |_: &str, r: Rozsah| odpoved(&d2, Ako::Ok, r)));
        assert_eq!(cele(klient().stiahni(&adresa, Some((900, 4500))).unwrap()).unwrap(), d[4500..]);
        assert_eq!(z.lock().unwrap().len(), 1);
        // chyby: úsek bez žiadaného prvého bajtu, viac úsekov v jednom tele
        let zle: [Tvar206; 3] = [
            ("úsek za žiadaným začiatkom", |d, n| {
                (206, format!("Content-Range: bytes 2000-2299/{n}\r\n"), d[2000..2300].to_vec())
            }),
            ("úsek pred žiadaným začiatkom", |d, n| {
                (206, format!("Content-Range: bytes 0-499/{n}\r\n"), d[..500].to_vec())
            }),
            ("viac úsekov", |d, _| {
                (206, "Content-Type: Multipart/ByteRanges; boundary=x\r\n".into(), d[..64].to_vec())
            }),
        ];
        for (meno, f) in zle {
            let d2 = d.clone();
            let (adresa, _) = subor(Arc::new(move |_: &str, _: Rozsah| f(&d2, n)));
            let e = klient().stiahni(&adresa, Some((dlzka, posun))).err().expect(meno).to_string();
            assert!(e.contains("sieť: server odpovedal 206 s "), "{meno}: {e}");
            assert!(!e.contains("iptv.test") && !e.contains("heslo") && !e.contains('/'), "{meno}: {e}");
        }
    }

    /// **A Fable 206 – dočítanie zvyšku, keď server na ďalšie požiadavky neodpovie úsekom, ktorý sa žiadal:** 200
    /// (server `Range` nevzal – celý zdroj, preskočí sa, čo už prešlo), 206 so skorším začiatkom (preskočí sa), 206
    /// bez `Content-Range` (berie sa ako žiadaný úsek) a 416 (za koncom – koniec tela) sa prečítajú správne; iná
    /// celková dĺžka, úsek bez žiadanej polohy a chybový stav sú chyba čítania tela (nie ticho skrátené telo); časť
    /// kratšia, ako server ohlásil, je prerušené telo (`UnexpectedEof` – segment HLS sa stiahne znova).
    #[test]
    fn fable_206_docitanie_zvysku() {
        let d: Arc<Vec<u8>> = Arc::new((0..3000u32).map(|i| (i * 13 % 251) as u8).collect());
        let n = d.len();
        // prvá odpoveď vždy: len prvých 1000 B z 3000
        type Dalsia = fn(&[u8], usize, usize) -> Odpoved;
        let prva =
            |d: &[u8]| (206, format!("Content-Range: bytes 0-999/{}\r\n", d.len()), d[..1000].to_vec());
        let dobre: [(&str, Dalsia, usize); 5] = [
            ("200 – celý zdroj", |d, _, _| (200, String::new(), d.to_vec()), 2),
            (
                "206 po 1000 B, telo po kúskoch",
                |d, od, n| {
                    let po = (od + 999).min(n - 1);
                    let polia =
                        format!("Content-Range: bytes {od}-{po}/{n}\r\nTransfer-Encoding: chunked\r\n");
                    (206, polia, d[od..=po].to_vec())
                },
                3,
            ),
            (
                "206 so skorším začiatkom",
                |d, od, n| {
                    (
                        206,
                        format!("Content-Range: bytes {}-{}/{n}\r\n", od - 100, n - 1),
                        d[od - 100..].to_vec(),
                    )
                },
                2,
            ),
            ("206 bez Content-Range", |d, od, _| (206, String::new(), d[od..].to_vec()), 2),
            (
                "206 po 1000 B",
                |d, od, n| {
                    let po = (od + 999).min(n - 1);
                    (206, format!("Content-Range: bytes {od}-{po}/{n}\r\n"), d[od..=po].to_vec())
                },
                3,
            ),
        ];
        for (meno, f, poziadaviek) in dobre {
            let d2 = d.clone();
            let (adresa, z) = subor(Arc::new(move |_: &str, r: Rozsah| match r {
                None => prva(&d2),
                Some((od, _)) => f(&d2, od, n),
            }));
            assert_eq!(cele(klient().stiahni(&adresa, None).unwrap()).unwrap(), *d, "{meno}");
            let z: Vec<Rozsah> = z.lock().unwrap().iter().map(|x| x.1).collect();
            assert_eq!(z.len(), poziadaviek, "{meno}: {z:?}");
            assert_eq!(z[..2], [None, Some((1000, Some(2999)))], "{meno}");
            // všetky časti po jednom spojení (dočítaná časť ho vráti do bazéna – aj telo po kúskoch); len odpoveď 200
            // so zvyškom tela navyše spojenie zavrie
            let port: u16 = adresa.split(':').nth(2).unwrap().split('/').next().unwrap().parse().unwrap();
            assert_eq!(spojeni(port), 1, "{meno}");
        }
        // 416 na ďalšiu požiadavku: server viac nemá – telo končí tým, čo prišlo
        let d2 = d.clone();
        let (adresa, _) = subor(Arc::new(move |_: &str, r: Rozsah| match r {
            None => prva(&d2),
            Some(_) => (416, "Content-Range: bytes */1000\r\n".into(), Vec::new()),
        }));
        assert_eq!(cele(klient().stiahni(&adresa, None).unwrap()).unwrap(), d[..1000]);
        let zle: [(&str, Dalsia, std::io::ErrorKind); 4] = [
            (
                "iná celková dĺžka",
                |d, od, n| {
                    (206, format!("Content-Range: bytes {od}-{}/{}\r\n", n - 1, n + 5), d[od..].to_vec())
                },
                std::io::ErrorKind::InvalidData,
            ),
            (
                "úsek bez žiadanej polohy",
                |d, _, n| (206, format!("Content-Range: bytes 2000-{}/{n}\r\n", n - 1), d[2000..].to_vec()),
                std::io::ErrorKind::InvalidData,
            ),
            (
                "chybový stav",
                |_, _, _| (404, String::new(), b"nie je".to_vec()),
                std::io::ErrorKind::InvalidData,
            ),
            (
                "časť kratšia, ako server ohlásil",
                |d, od, n| {
                    (206, format!("Content-Range: bytes {od}-{}/{n}\r\n", n - 1), d[od..n - 500].to_vec())
                },
                std::io::ErrorKind::UnexpectedEof,
            ),
        ];
        for (meno, f, druh) in zle {
            let d2 = d.clone();
            let (adresa, _) = subor(Arc::new(move |_: &str, r: Rozsah| match r {
                None => prva(&d2),
                Some((od, _)) => f(&d2, od, n),
            }));
            let mut t = klient().stiahni(&adresa, None).unwrap();
            let mut v = Vec::new();
            let e = t.read_to_end(&mut v).expect_err(meno);
            assert_eq!(e.kind(), druh, "{meno}: {e}");
            assert!(v.len() >= 1000 && v[..] == d[..v.len()], "{meno}: prečítané bajty sú zo zdroja");
            assert!(!e.to_string().contains("iptv.test") && !e.to_string().contains("heslo"), "{meno}: {e}");
        }
    }

    /// **A Fable 206 – prerušená časť sa nestratí:** segment, ktorý server dáva po častiach a jednu časť pošle kratšiu,
    /// ako ohlásil (spojenie sa prerušilo), prehrávač stiahne znova a preskočí, čo už prešlo (H52, `TeloSegmentu`) –
    /// film dá tie isté pakety.
    #[test]
    fn fable_206_prerusena_cast_sa_stiahne_znova() {
        let (adresa, _) = film_na_serveri(true, Tvar::Fmp4Aac, Ako::Ok, Komu::Zvuk);
        let (vzor, _, _) = prehraj_film(klient(), &adresa);
        let subory = Arc::into_inner(film(true, Tvar::Fmp4Aac)).unwrap().subory;
        let skratene = Arc::new(Mutex::new(0u32));
        let s2 = skratene.clone();
        let (port, poziadavky) = server(Arc::new(move |cesta: &str, rozsah: Rozsah| {
            let d = &subory[&format!("http://iptv.test{cesta}")];
            if !cesta.ends_with("/cs/s1.m4s") {
                return odpoved(d, Ako::Ok, rozsah);
            }
            let (stav, polia, mut telo) = odpoved(d, Ako::Cast(3000), rozsah);
            // druhá časť segmentu (od 3000) raz príde kratšia, ako hlási `Content-Range` aj `Content-Length`
            let mut s = s2.lock().unwrap();
            if rozsah.is_some_and(|r| r.0 == 3000) && *s == 0 {
                *s += 1;
                telo.truncate(telo.len() - 1000);
                // (dĺžku tela hlási server podľa skutočného tela – skrátenie je voči `Content-Range`)
            }
            (stav, polia, telo)
        }));
        let klient: Arc<dyn Stahovac> = Arc::new({
            let mut k =
                KlientHttp::novy(None).s_prekladom(Box::new(|_| Ok(vec!["127.0.0.1".parse().unwrap()])));
            k.prvy_odstup = std::time::Duration::from_millis(1);
            k
        });
        let volba = VolbaZvuku::s_poradim(None, &["cs".to_string(), "povodny".to_string()]);
        let volby = VolbyHls {
            volba_zvuku: Some(volba.clone()),
            film: Some(hranice()),
            zivy_bez_konca: false,
            prvy_odstup: std::time::Duration::from_millis(1),
            ..VolbyHls::default()
        };
        let mut k =
            hls::otvor(klient, &format!("http://iptv.test:{port}/movie/meno/heslo/7.m3u8"), volby).unwrap();
        let stopy = k.stopy().to_vec();
        let (mut zvuku, mut obrazu) = (0, 0);
        while let Some(x) = k.dalsi_paket().unwrap() {
            match stopy[x.stopa].druh {
                DruhStopy::Zvuk => zvuku += 1,
                DruhStopy::Video => obrazu += 1,
                _ => {}
            }
        }
        assert_eq!((zvuku, obrazu), (vzor.paketov_zvuku, vzor.paketov_obrazu));
        assert_eq!(*skratene.lock().unwrap(), 1);
        // segment sa po prerušení žiadal znova od začiatku (bez `Range`)
        let z = poziadavky.lock().unwrap().clone();
        assert_eq!(z.iter().filter(|(c, r)| c.ends_with("/cs/s1.m4s") && r.is_none()).count(), 2, "{z:?}");
    }
}
