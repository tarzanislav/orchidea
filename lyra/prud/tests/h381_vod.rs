//! **H381 – filmy IPTV (Xtream VOD) zo servera, ktorý na prvú požiadavku s `Range` pošle 200** ([F] 23. 12., X96:
//! `FILM_CHYBA S3: chýba: S3: priamy prúd bez čítania od pozície (stav 200)`, 5 filmov, živé stanice idú).
//!
//! Skutočné spojenie TCP s vlastným malým serverom HTTP/1.1 v troch správaniach (RFC 9110 §14 – server smie `Range`
//! ignorovať): **206 vždy**; **200 na `bytes=0-`, 206 inak**; **`Range` vôbec nie** (vždy 200). Pre každé sa film
//! MKV, MP4 aj MPEG-TS (zapisovače skúšok `media/tests/spolocne`) otvorí cez [`ZdrojRozsahu`] a pakety sa zhodujú so
//! súborom z pamäte; skok dopredu buď funguje (pakety ako z pamäte), alebo dá jasnú hlášku
//! [`lyra_prud::NEDOVOLUJE_PRETACANIE`]. Presmerovanie 302 (Xtream → server s filmom) nesie `Range` ďalej.
//!
//! WebAssembly (WASI) nemá sokety ani vlákna – skúšky len mimo neho.
#![cfg(not(target_family = "wasm"))]

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lyra_prud::{
    CitanieOdPozicie, KontajnerVoVlakne, NEDOVOLUJE_PRETACANIE, OtvaracHttp, Otvaranie, Otvorenie, Ovladanie,
    VolbyRozsahu, VolbyVlakna, ZdrojRozsahu,
};
use orchidea_media::kontajner::{self, Kontajner, Posun};
use orchidea_media::{Limity, Paket, PametovyZdroj};

#[path = "../../../media/tests/spolocne/mod.rs"]
mod spolocne;

/// Ako server odpovedá na `Range`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spravanie {
    Vzdy206,
    Cele0Inak206,
    BezRange,
}

const SPRAVANIA: [Spravanie; 3] = [Spravanie::Vzdy206, Spravanie::Cele0Inak206, Spravanie::BezRange];

struct Server {
    port: u16,
    /// „cesta | Range“ každej požiadavky
    poziadavky: Arc<Mutex<Vec<String>>>,
}

/// Cesta `/movie/…` (ako Xtream) presmeruje 302 na `/cdn/film?token=…`; ostatné cesty dajú súbor.
fn obsluz(s: TcpStream, data: &[u8], sp: Spravanie, poziadavky: &Mutex<Vec<String>>) {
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
    let cesta = riadky.first().and_then(|r| r.split(' ').nth(1)).unwrap_or("/").to_string();
    poziadavky.lock().unwrap().push(format!("{cesta} | {}", pole("range").unwrap_or_default()));
    let mut s = s;
    if cesta.starts_with("/movie/") {
        let _ = s.write_all(
            b"HTTP/1.1 302 Found\r\nLocation: /cdn/film.bin?token=t1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        return;
    }
    let rozsah: Option<(usize, Option<usize>)> = pole("range").and_then(|r| {
        let (a, b) = r.strip_prefix("bytes=")?.split_once('-')?;
        Some((a.parse().ok()?, if b.is_empty() { None } else { Some(b.parse().ok()?) }))
    });
    let etag = "\"v7\"";
    let cele = match (sp, rozsah) {
        (Spravanie::BezRange, _) | (_, None) => true,
        (Spravanie::Cele0Inak206, Some((0, _))) => true,
        _ => pole("if-range").is_some_and(|z| z != etag),
    };
    let (hlavicka, telo) = match rozsah {
        Some((od, _)) if !cele && od >= data.len() => (
            format!(
                "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{}\r\nContent-Length: 0\r\n",
                data.len()
            ),
            &data[..0],
        ),
        Some((od, po)) if !cele => {
            let po = po.map_or(data.len() - 1, |p| p.min(data.len() - 1));
            (
                format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {od}-{po}/{}\r\nContent-Length: {}\r\nETag: {etag}\r\nAccept-Ranges: bytes\r\n",
                    data.len(),
                    po + 1 - od
                ),
                &data[od..=po],
            )
        }
        _ => (
            match sp {
                Spravanie::BezRange => {
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: none\r\n", data.len())
                }
                _ => format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nETag: {etag}\r\nAccept-Ranges: bytes\r\n",
                    data.len()
                ),
            },
            data,
        ),
    };
    if s.write_all(format!("{hlavicka}Connection: close\r\n\r\n").as_bytes()).is_err() {
        return;
    }
    for kus in telo.chunks(16 * 1024) {
        if s.write_all(kus).is_err() {
            return;
        }
    }
    let _ = s.shutdown(std::net::Shutdown::Both);
}

fn server(data: Arc<Vec<u8>>, sp: Spravanie) -> Server {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let poziadavky = Arc::new(Mutex::new(Vec::new()));
    let p = poziadavky.clone();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let (d, p) = (data.clone(), p.clone());
            std::thread::spawn(move || obsluz(s, &d, sp, &p));
        }
    });
    Server { port, poziadavky }
}

/// Adresa ako Xtream (meno a heslo v ceste) – nikdy do denníka.
fn adresa(port: u16) -> String {
    format!("http://127.0.0.1:{port}/movie/tajne_meno/tajne_heslo/4711.mkv")
}

fn volby(preskocit: u64) -> VolbyRozsahu {
    VolbyRozsahu {
        blok: 16 << 10,
        blokov: 4,
        usek: 16 << 10,
        preskocit_najviac: preskocit,
        prestavka: Duration::from_millis(5),
        ..VolbyRozsahu::default()
    }
}

fn otvor(port: u16, v: VolbyRozsahu) -> Result<(KontajnerVoVlakne, Ovladanie), String> {
    let o = OtvaracHttp::novy(&adresa(port), None).unwrap();
    let z = match ZdrojRozsahu::otvor(Arc::new(o), v).map_err(|e| e.to_string())? {
        Otvorenie::Rozsah(z) => z,
        Otvorenie::BezRozsahu(o) => return Err(format!("bez rozsahu: {o:?}")),
    };
    let ovl = z.ovladanie();
    let k = Otvaranie::spusti(
        move || kontajner::otvor(z, Limity::default()),
        VolbyVlakna {
            najviac_bajtov: 256 << 10,
            cakanie_posunu: Duration::from_secs(20),
            ..VolbyVlakna::default()
        },
    )
    .unwrap()
    .cakaj(Duration::from_secs(30))
    .map_err(|e| e.to_string())?;
    Ok((k, ovl))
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

/// Prvých `n` paketov.
fn prve(k: &mut dyn Kontajner, n: usize) -> Vec<Paket> {
    let mut v = Vec::new();
    let zaciatok = Instant::now();
    while v.len() < n {
        match k.dalsi_paket().unwrap() {
            Some(p) => v.push(p),
            None if k.caka_na_udaje() => {
                assert!(zaciatok.elapsed() < Duration::from_secs(60), "čítanie sa zaseklo");
                std::thread::sleep(Duration::from_millis(1));
            }
            None => break,
        }
    }
    v
}

fn rovnake(a: &[Paket], b: &[Paket], co: &str) {
    let opis = |p: &Paket| (p.pts, p.pozicia, p.data.len(), p.klucovy);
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

/// Matroska H.264 25 snímok/s, `zhlukov` zhlukov po 1 s, snímky po `velkost` B; `SeekHead` ukazuje na `Cues` na
/// konci súboru (ako mkvmerge) – pri otvorení skok na koniec.
fn mkv(zhlukov: u64, velkost: usize) -> Vec<u8> {
    use spolocne::{cues, info, prvok, seek_head, simple, spoj, stopa, stopy, uint, video, zhluk};
    let avcc = vec![1u8, 0x64, 0, 0x28, 0xFF, 0xE1, 0, 4, 0x67, 0x64, 0, 0x28, 1, 0, 3, 0x68, 0xEE, 0x3C];
    let hlavicka = spoj(&[
        info(1_000_000, zhlukov as f64 * 1000.0),
        stopy(&[stopa(
            1,
            1,
            "V_MPEG4/ISO/AVC",
            &[uint(0x23E383, 40_000_000), prvok(0x63A2, &avcc), video(320, 240)],
        )]),
    ]);
    let zhluky: Vec<Vec<u8>> = (0..zhlukov)
        .map(|z| {
            let bloky: Vec<Vec<u8>> = (0..25u64)
                .map(|k| simple(1, (k * 40) as i16, k == 0, &vec![(z * 25 + k) as u8; velkost + k as usize]))
                .collect();
            zhluk(z * 1000, &bloky)
        })
        .collect();
    // poloha Cues závisí od dĺžky SeekHead – dvakrát (dĺžka čísla sa ustáli)
    let mut sh = seek_head(&[(0x1C53BB6B, 0)]);
    let mut obsah = Vec::new();
    for _ in 0..2 {
        let mut poloha = (sh.len() + hlavicka.len()) as u64;
        let mut body = Vec::new();
        for (z, zh) in zhluky.iter().enumerate() {
            body.push((z as u64 * 1000, 1, poloha));
            poloha += zh.len() as u64;
        }
        let c = cues(&body);
        sh = seek_head(&[(0x1C53BB6B, poloha)]);
        obsah = spoj(&[sh.clone(), hlavicka.clone(), spoj(&zhluky), c]);
    }
    spoj(&[spolocne::ebml("matroska"), spolocne::segment(&obsah)])
}

/// MP4 s `moov` na konci (index na konci súboru): H.264 25 snímok/s po `velkost` B a zvuk 48 kHz.
fn mp4(sekund: u32, velkost: usize, moov_na_konci: bool) -> Vec<u8> {
    use spolocne::mp4::{StopaMp4, avc1, subor, zvuk};
    let v = (0..25 * sekund)
        .map(|k| (vec![(k % 251) as u8; velkost + (k % 7) as usize], 512, 0, k % 25 == 0))
        .collect();
    let a = (0..47 * sekund).map(|k| (vec![0xA0 | (k % 16) as u8, k as u8], 1024, 0, true)).collect();
    subor(
        &[
            StopaMp4 {
                id: 1,
                video: true,
                mierka: 12800,
                vzorky: v,
                vzoriek_v_kusku: 5,
                uprava: None,
                zaznam: avc1(),
            },
            StopaMp4 {
                id: 2,
                video: false,
                mierka: 48000,
                vzorky: a,
                vzoriek_v_kusku: 10,
                uprava: None,
                zaznam: zvuk(b"mp4a", 2, 16, 48000, &[]),
            },
        ],
        moov_na_konci,
        false,
        false,
    )
}

/// Skúšobné filmy väčšie ako okno čítačky kontajnera (4 MiB) – posun ide naozaj na sieť: MKV s Cues na konci,
/// MP4 s `moov` na konci (index na konci súboru), MPEG-TS (trvanie z konca súboru).
fn filmy() -> Vec<(&'static str, Vec<u8>)> {
    let v = vec![
        ("mkv", mkv(120, 3000)),
        ("mp4", mp4(120, 3000, true)),
        ("ts", spolocne::ts::typicky(188, 300, 900_000).0),
    ];
    for (m, d) in &v {
        assert!(d.len() > 8 << 20, "{m}: {} B", d.len());
    }
    v
}

/// **H381 bod 5:** tri správania servera × MKV, MP4, TS – otvorenie, pakety ako z pamäte, skok dopredu. Pri
/// serveri bez `Range` s dostatočným limitom preskočenia skok funguje (postupné čítanie), s malým dá jasnú hlášku.
#[test]
fn tri_spravania_servera() {
    for (meno, data) in filmy() {
        let data = Arc::new(data);
        for sp in SPRAVANIA {
            let co = format!("{meno} / {sp:?}");
            let s = server(data.clone(), sp);
            let mut pamat = kontajner::otvor(PametovyZdroj::novy(data.to_vec()), Limity::default()).unwrap();
            let (mut siet, ovl) = otvor(s.port, volby(64 << 20)).unwrap_or_else(|e| panic!("{co}: {e}"));
            assert_eq!(siet.stopy(), pamat.stopy(), "{co}");
            rovnake(&prve(&mut siet, 50), &prve(pamat.as_mut(), 50), &format!("{co}: prvé pakety"));
            // skok dopredu (2/3 filmu) a späť na začiatok
            let t = pamat.trvanie_ns().unwrap_or(10_000_000_000);
            for ciel in [t * 2 / 3, t / 5] {
                let ts = siet
                    .posun(ciel, Posun::KlucovyPred)
                    .unwrap_or_else(|e| panic!("{co}: posun {ciel}: {e}"));
                let tp = pamat.posun(ciel, Posun::KlucovyPred).unwrap();
                assert_eq!(ts, tp, "{co}: posun na {ciel}");
                rovnake(
                    &prve(&mut siet, 200),
                    &prve(pamat.as_mut(), 200),
                    &format!("{co}: po posune na {ciel}"),
                );
            }
            rovnake(&vsetky(&mut siet), &vsetky(pamat.as_mut()), &format!("{co}: do konca"));
            let ocakavane = match sp {
                Spravanie::Vzdy206 => CitanieOdPozicie::Ano,
                Spravanie::Cele0Inak206 => CitanieOdPozicie::LenOdNenulovej,
                Spravanie::BezRange => CitanieOdPozicie::Nie,
            };
            assert_eq!(ovl.citanie_od_pozicie(), ocakavane, "{co}: {}", ovl.opis_zdroja());
            let p = s.poziadavky.lock().unwrap().clone();
            // presmerovanie: každá požiadavka na súbor prišla po 302 a s `Range`
            assert!(
                p.iter().filter(|r| r.starts_with("/cdn/")).all(|r| r.contains("| bytes=")),
                "{co}: {p:?}"
            );
            assert_eq!(
                p.iter().filter(|r| r.starts_with("/movie/")).count(),
                p.iter().filter(|r| r.starts_with("/cdn/")).count(),
                "{co}: {p:?}"
            );
            if sp == Spravanie::Cele0Inak206 {
                assert!(p.iter().any(|r| r.starts_with("/cdn/") && !r.contains("bytes=0-")), "{co}: {p:?}");
            }
        }
    }
}

/// **H381 bod 1–2:** server bez `Range` a skok ďalej, ako dovolí preskočenie – jasná chyba; MKV a TS sa otvoria aj
/// tak (Cues na konci, trvanie z konca nie sú nutné – hrá sa bez nich), MP4 s `moov` na konci nie – jasná chyba.
#[test]
fn bez_range_velky_skok_jasna_hlaska() {
    for (meno, data) in filmy() {
        let data = Arc::new(data);
        let s = server(data.clone(), Spravanie::BezRange);
        let r = otvor(s.port, volby(256 << 10));
        if meno == "mp4" {
            // `moov` na konci: index sa nedá prečítať – chyba, nie tichý pád ani stiahnutie celého súboru
            let Err(e) = r else { panic!("mp4 s moov na konci bez Range sa otvorilo") };
            assert!(e.contains(NEDOVOLUJE_PRETACANIE), "{meno}: {e}");
            continue;
        }
        let (mut siet, ovl) = r.unwrap_or_else(|e| panic!("{meno}: {e}"));
        let mut pamat = kontajner::otvor(PametovyZdroj::novy(data.to_vec()), Limity::default()).unwrap();
        rovnake(&prve(&mut siet, 100), &prve(pamat.as_mut(), 100), &format!("{meno}: prvé pakety"));
        let t = pamat.trvanie_ns().unwrap_or(10_000_000_000);
        let e = siet.posun(t * 2 / 3, Posun::KlucovyPred).unwrap_err();
        assert!(e.to_string().contains(NEDOVOLUJE_PRETACANIE), "{meno}: {e}");
        assert!(ovl.bez_pretacania(), "{meno}");
        // kontajner bez indexu hľadá cieľ aj súvislým čítaním dopredu (to limit nemá) a skončí jasnou chybou – na
        // krabičke posun v takom zdroji odmietne prehrávač vopred (`Ovladanie::bez_pretacania`), film hrá ďalej
    }
}

/// **H381 bod 2 a 4:** úloha prehrávača (cesta filmu IPTV na krabičke – `klic --prehraj --s3`): MKV zo servera
/// „200 na `bytes=0-`“ cez presmerovanie hrá, riadok denníka o zdroji bez adresy, mena a hesla; MP4 s `moov` na
/// konci zo servera bez `Range` (väčšie ako preskočenie 32 MiB) – jasná chyba „zdroj bez Range a index na konci“.
#[test]
fn uloha_prehravaca_riadok_a_chyba() {
    let uloha = |port: u16| lyra_prud::UlohaS3 {
        adresa: adresa(port),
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
    let hotove = |o: &mut lyra_prud::OtvorenyPlan| {
        let zaciatok = Instant::now();
        loop {
            if let Some(k) = o.otvaranie.hotove() {
                return k;
            }
            assert!(zaciatok.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    // MKV, 200 na bytes=0-
    let mkv = mkv(120, 3000);
    let s = server(Arc::new(mkv.clone()), Spravanie::Cele0Inak206);
    let mut o =
        lyra_prud::otvor_ulohu(&uloha(s.port), None, VolbyVlakna::default(), lyra_prud::VolbyHls::default())
            .unwrap();
    let mut k = hotove(&mut o).unwrap();
    let mut pamat = kontajner::otvor(PametovyZdroj::novy(mkv), Limity::default()).unwrap();
    rovnake(&vsetky(&mut k), &vsetky(pamat.as_mut()), "úloha MKV");
    let r = o.riadok_zdroja().expect("priamy prúd");
    // H395: aj dĺžka a kúsky prvej odpovede
    assert!(
        r.starts_with("FILM_ZDROJ prva_odpoved=200 dlzka=ano chunked=nie accept_ranges=bytes range="),
        "{r}"
    );
    // H406: na konci prípona cesty, typ obsahu a presmerovanie (302 ako Xtream; bez adresy)
    assert!(r.ends_with(" kontajner=Matroska pripona=mkv typ=- presmerovane=ano"), "{r}");
    for zakazane in ["tajne_meno", "tajne_heslo", "4711", "127.0.0.1", "movie", "token", &s.port.to_string()]
    {
        assert!(!r.contains(zakazane), "„{zakazane}“ v {r}");
    }
    // MP4 s moov na konci, 40 MiB, server bez Range
    let velka: Vec<(Vec<u8>, u32, i32, bool)> =
        (0..40u32).map(|i| (vec![(i % 251) as u8; 1 << 20], 512, 0, i % 10 == 0)).collect();
    let mp4 = spolocne::mp4::subor(
        &[spolocne::mp4::StopaMp4 {
            id: 1,
            video: true,
            mierka: 12800,
            vzorky: velka,
            vzoriek_v_kusku: 1,
            uprava: None,
            zaznam: spolocne::mp4::avc1(),
        }],
        true,
        false,
        false,
    );
    let n = mp4.len() as u64;
    let s = server(Arc::new(mp4), Spravanie::BezRange);
    let mut o =
        lyra_prud::otvor_ulohu(&uloha(s.port), None, VolbyVlakna::default(), lyra_prud::VolbyHls::default())
            .unwrap();
    let Err(e) = hotove(&mut o) else { panic!("mp4 s moov na konci bez Range sa otvorilo") };
    let e = e.to_string();
    assert!(e.contains("zdroj bez Range a index na konci súboru (kontajner MP4)"), "{e}");
    assert!(!e.contains("tajne_") && !e.contains("127.0.0.1"), "{e}");
    let st = o.ovladanie().expect("ovládanie").statistika();
    assert!(st.bajtov < n / 2, "celý súbor sa nesťahoval: {st:?}");
    let r = o.riadok_zdroja().unwrap();
    assert!(
        r.contains("prva_odpoved=200 dlzka=ano chunked=nie accept_ranges=none range=nie kontajner=MP4"),
        "{r}"
    );
}
