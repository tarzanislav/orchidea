//! **H395 – filmy IPTV (Xtream VOD) zo servera, ktorý na prvú požiadavku s `Range` pošle 200 bez dĺžky** ([F] 23. 12.,
//! X96, 5 filmov: `FILM_CHYBA S3: chýba: S3: priamy prúd bez dĺžky súboru a bez čítania od pozície (stav 200,
//! accept_ranges=-)`, `paketov=0`).
//!
//! Skutočné spojenie TCP s vlastným malým serverom HTTP v troch správaniach: **200 po kúskoch** (`Transfer-Encoding:
//! chunked`, RFC 9112 §7.1, trvalé spojenie) bez `Content-Length` a bez `Accept-Ranges`, `Range` nikdy; **200 bez dĺžky
//! do zatvorenia spojenia** (HTTP/1.0, RFC 9112 §6.3 bod 8); **200 po kúskoch na `bytes=0-`, 206 od nenulovej
//! pozície** (dĺžka z `Content-Range`). Film MKV (Cues na konci cez SeekHead), MPEG-TS a MP4 s `moov` na začiatku
//! hrá postupným čítaním – pakety sa zhodujú so súborom z pamäte; MP4 s `moov` na konci = jasná chyba bez stiahnutia
//! celého súboru. Presmerovanie 302 (Xtream → server s filmom) → 200 po kúskoch.
//!
//! WebAssembly (WASI) nemá sokety ani vlákna – skúšky len mimo neho.
#![cfg(not(target_family = "wasm"))]

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lyra_prud::{
    BEZ_DLZKY_A_PRETACANIA, CitanieOdPozicie, KontajnerVoVlakne, NEZNAMA_DLZKA, OtvaracHttp, Otvaranie,
    Otvorenie, Ovladanie, VolbyRozsahu, VolbyVlakna, ZdrojRozsahu,
};
use orchidea_media::kontajner::{self, Kontajner, Posun};
use orchidea_media::{Limity, Paket, PametovyZdroj};

#[path = "../../../media/tests/spolocne/mod.rs"]
mod spolocne;

/// Ako server odpovedá.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spravanie {
    /// vždy 200 po kúskoch, bez dĺžky, `Range` nevie (trvalé spojenie HTTP/1.1)
    Kusky,
    /// vždy 200 bez dĺžky, telo do zatvorenia spojenia (HTTP/1.0)
    DoZatvorenia,
    /// 200 po kúskoch na `bytes=0-` (a bez `Range`), 206 s `Content-Range` od nenulovej pozície
    KuskyInak206,
}

struct Server {
    port: u16,
    /// „cesta | Range“ každej požiadavky
    poziadavky: Arc<Mutex<Vec<String>>>,
}

/// Hlavička požiadavky; `None` = spojenie skončilo.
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

/// Telo po kúskoch rôznej veľkosti (aj s rozšírením kúska, RFC 9112 §7.1.1) a záverečným poľom (§7.1.2).
fn po_kuskoch(s: &mut TcpStream, telo: &[u8]) -> std::io::Result<()> {
    let mut w = std::io::BufWriter::new(s);
    let mut i = 0;
    let mut k = 0usize;
    while i < telo.len() {
        let n = [7001usize, 16 * 1024, 333, 65_536][k % 4].min(telo.len() - i);
        if k % 5 == 3 {
            write!(w, "{n:X};ext=1\r\n")?;
        } else {
            write!(w, "{n:x}\r\n")?;
        }
        w.write_all(&telo[i..i + n])?;
        w.write_all(b"\r\n")?;
        i += n;
        k += 1;
    }
    w.write_all(b"0\r\nX-Koniec: ano\r\n\r\n")?;
    w.flush()
}

/// Cesta `/movie/…` (ako Xtream) presmeruje 302 na `/cdn/film.bin?token=…`; ostatné cesty dajú súbor.
fn obsluz(s: TcpStream, data: &[u8], sp: Spravanie, poziadavky: &Mutex<Vec<String>>) {
    let mut r = BufReader::new(match s.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
    let mut s = s;
    // trvalé spojenie: ďalšia požiadavka na tom istom spojení (okrem HTTP/1.0 do zatvorenia)
    while let Some(riadky) = citaj_poziadavku(&mut r) {
        let pole = |m: &str| {
            riadky.iter().find_map(|r| {
                let (k, v) = r.split_once(':')?;
                k.trim().eq_ignore_ascii_case(m).then(|| v.trim().to_string())
            })
        };
        let cesta = riadky.first().and_then(|r| r.split(' ').nth(1)).unwrap_or("/").to_string();
        poziadavky.lock().unwrap().push(format!("{cesta} | {}", pole("range").unwrap_or_default()));
        if cesta.starts_with("/movie/") {
            let h = "HTTP/1.1 302 Found\r\nLocation: /cdn/film.bin?token=t1\r\nContent-Length: 0\r\n\r\n";
            if s.write_all(h.as_bytes()).is_err() {
                return;
            }
            continue;
        }
        let od: Option<usize> = pole("range").and_then(|r| {
            let (a, _) = r.strip_prefix("bytes=")?.split_once('-')?;
            a.parse().ok()
        });
        match (sp, od) {
            (Spravanie::KuskyInak206, Some(od)) if od > 0 && od < data.len() => {
                let h = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {od}-{}/{}\r\nContent-Length: {}\r\n\r\n",
                    data.len() - 1,
                    data.len(),
                    data.len() - od
                );
                if s.write_all(h.as_bytes()).is_err() || s.write_all(&data[od..]).is_err() {
                    return;
                }
            }
            (Spravanie::KuskyInak206, Some(od)) if od > 0 => {
                let h = format!(
                    "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{}\r\nContent-Length: 0\r\n\r\n",
                    data.len()
                );
                if s.write_all(h.as_bytes()).is_err() {
                    return;
                }
            }
            (Spravanie::DoZatvorenia, _) => {
                let _ = s.write_all(b"HTTP/1.0 200 OK\r\nContent-Type: video/x-matroska\r\n\r\n");
                for kus in data.chunks(16 * 1024) {
                    if s.write_all(kus).is_err() {
                        return;
                    }
                }
                let _ = s.shutdown(std::net::Shutdown::Both);
                return;
            }
            _ => {
                let h =
                    "HTTP/1.1 200 OK\r\nContent-Type: video/x-matroska\r\nTransfer-Encoding: chunked\r\n\r\n";
                if s.write_all(h.as_bytes()).is_err() || po_kuskoch(&mut s, data).is_err() {
                    return;
                }
            }
        }
    }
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

/// Adresa ako Xtream (meno a heslo v ceste, 302 na server s filmom) – nikdy do denníka.
fn adresa(port: u16) -> String {
    format!("http://127.0.0.1:{port}/movie/tajne_meno/tajne_heslo/4711.mkv")
}

/// Adresa bez presmerovania.
fn adresa_priamo(port: u16) -> String {
    format!("http://127.0.0.1:{port}/priamo/tajne_meno/tajne_heslo/4711.mkv")
}

fn volby() -> VolbyRozsahu {
    VolbyRozsahu {
        blok: 16 << 10,
        blokov: 4,
        usek: 16 << 10,
        prestavka: Duration::from_millis(5),
        bez_dlzky: true,
        ..VolbyRozsahu::default()
    }
}

/// Nastavenie ako na krabičke (bloky 1 MiB, 8 v pamäti) – počty požiadaviek ako pri skutočnom filme.
fn volby_krabicky() -> VolbyRozsahu {
    VolbyRozsahu { prestavka: Duration::from_millis(5), bez_dlzky: true, ..VolbyRozsahu::default() }
}

fn otvor(adresa: &str, v: VolbyRozsahu) -> Result<(KontajnerVoVlakne, Ovladanie), String> {
    let o = OtvaracHttp::novy(adresa, None).unwrap();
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

/// MP4: H.264 25 snímok/s po `velkost` B a zvuk 48 kHz; `moov` na začiatku (rýchly štart) alebo na konci.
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

/// Filmy, ktoré bez dĺžky a bez `Range` hrať musia: MKV s Cues na konci, MPEG-TS (trvanie z konca sa nezisťuje),
/// MP4 s `moov` na začiatku – väčšie ako okno čítačky kontajnera (4 MiB) aj ako preskočenie v skúške.
fn filmy() -> Vec<(&'static str, Vec<u8>)> {
    let v = vec![
        ("mkv", mkv(120, 3000)),
        ("ts", spolocne::ts::typicky(188, 300, 900_000).0),
        ("mp4", mp4(120, 3000, false)),
    ];
    for (m, d) in &v {
        assert!(d.len() > 8 << 20, "{m}: {} B", d.len());
    }
    v
}

/// Žiadna požiadavka s polohou odvodenou od neznámej dĺžky (`NEZNAMA_DLZKA`) a najviac `najviac` požiadaviek na súbor.
fn skontroluj_poziadavky(p: &[String], dlzka: usize, najviac: usize, co: &str) {
    let na_subor: Vec<&String> = p.iter().filter(|r| !r.starts_with("/movie/")).collect();
    assert!(na_subor.len() <= najviac, "{co}: {} požiadaviek na súbor: {p:?}", na_subor.len());
    for r in &na_subor {
        let od =
            r.split("bytes=").nth(1).and_then(|z| z.split('-').next()).and_then(|z| z.parse::<u64>().ok());
        assert!(od.is_none_or(|od| od < dlzka as u64), "{co}: požiadavka mimo súboru {r} (dĺžka {dlzka})");
    }
}

/// **H395 bod 1, 2 a 5:** 200 po kúskoch (cez presmerovanie 302) a 200 do zatvorenia spojenia × MKV, MPEG-TS, MP4
/// s `moov` na začiatku – film sa otvorí, pakety do konca sa zhodujú so súborom z pamäte, pretáčanie je vypnuté (dĺžka
/// neznáma), na konci prúdu je dĺžka známa; trvanie z hlavičky kontajnera (MKV `Duration`, MP4 `mvhd`), MPEG-TS bez
/// neho. Žiadna požiadavka „od konca“ neznámej dĺžky.
#[test]
fn bez_dlzky_hra_postupne() {
    for (meno, data) in filmy() {
        let data = Arc::new(data);
        for (sp, presmerovat) in [(Spravanie::Kusky, true), (Spravanie::DoZatvorenia, false)] {
            let co = format!("{meno} / {sp:?}");
            let s = server(data.clone(), sp);
            let a = if presmerovat { adresa(s.port) } else { adresa_priamo(s.port) };
            let mut pamat = kontajner::otvor(PametovyZdroj::novy(data.to_vec()), Limity::default()).unwrap();
            let (mut siet, ovl) = otvor(&a, volby_krabicky()).unwrap_or_else(|e| panic!("{co}: {e}"));
            assert_eq!(siet.stopy(), pamat.stopy(), "{co}");
            assert!(ovl.bez_pretacania(), "{co}: dĺžka neznáma – bez pretáčania");
            let opis = ovl.opis_zdroja();
            let kusky = if sp == Spravanie::Kusky { "ano" } else { "nie" };
            assert!(
                opis.starts_with(&format!(
                    "prva_odpoved=200 dlzka=nie chunked={kusky} accept_ranges=- range="
                )),
                "{co}: {opis}"
            );
            match meno {
                "ts" => assert_eq!(siet.trvanie_ns(), None, "{co}: MPEG-TS bez trvania z konca"),
                _ => assert_eq!(siet.trvanie_ns(), pamat.trvanie_ns(), "{co}: trvanie z hlavičky"),
            }
            rovnake(&vsetky(&mut siet), &vsetky(pamat.as_mut()), &co);
            assert!(ovl.dlzka_znama(), "{co}: koniec prúdu = dĺžka známa");
            // MKV menšie ako preskočenie (32 MiB): Cues sa prečítajú preskočením (druhé spojenie) a film od začiatku
            // tretím – najviac ≈ 2× súbor a okno čítačky; väčší film Cues vynechá (jasná chyba skoku, nič navyše)
            let st = ovl.statistika();
            assert!(st.bajtov < data.len() as u64 * 3, "{co}: súbor sa nesťahoval opakovane: {st:?}");
            let p = s.poziadavky.lock().unwrap().clone();
            // MKV: skok na Cues (jediná požiadavka navyše – `Range` od pozície) a nové spojenie od 0; TS a MP4: jedna
            skontroluj_poziadavky(&p, data.len(), if meno == "mkv" { 3 } else { 1 }, &co);
            if meno == "mkv" {
                assert_eq!(ovl.citanie_od_pozicie(), CitanieOdPozicie::Nie, "{co}: {opis}");
            }
            if presmerovat {
                assert!(p.first().is_some_and(|r| r.starts_with("/movie/")), "{co}: {p:?}");
            }
        }
    }
}

/// **H395 bod 3:** server po kúskoch na `bytes=0-`, od nenulovej pozície 206 s `Content-Range` (dĺžka). Skok MKV na Cues
/// (jediná požiadavka navyše) dá celkovú dĺžku – odteraz sa pretáča ako pri H381; pakety po posune ako z pamäte.
#[test]
fn dlzka_z_content_range_pretacanie_ide() {
    let data = Arc::new(mkv(120, 3000));
    let s = server(data.clone(), Spravanie::KuskyInak206);
    let mut pamat = kontajner::otvor(PametovyZdroj::novy(data.to_vec()), Limity::default()).unwrap();
    let (mut siet, ovl) = otvor(&adresa(s.port), volby()).unwrap();
    assert!(ovl.dlzka_znama(), "dĺžka z Content-Range po skoku na Cues: {}", ovl.opis_zdroja());
    assert_eq!(ovl.citanie_od_pozicie(), CitanieOdPozicie::LenOdNenulovej);
    assert!(!ovl.bez_pretacania());
    assert!(
        ovl.opis_zdroja().starts_with("prva_odpoved=200 dlzka=nie chunked=ano "),
        "{}",
        ovl.opis_zdroja()
    );
    let t = pamat.trvanie_ns().unwrap();
    for ciel in [t * 2 / 3, t / 5] {
        let ts = siet.posun(ciel, Posun::KlucovyPred).unwrap();
        assert_eq!(ts, pamat.posun(ciel, Posun::KlucovyPred).unwrap(), "posun na {ciel}");
    }
    rovnake(&vsetky(&mut siet), &vsetky(pamat.as_mut()), "po posune do konca");
    skontroluj_poziadavky(&s.poziadavky.lock().unwrap(), data.len(), 16, "206 inak");
}

/// Úloha prehrávača bez adresy filmu (meno a heslo len v ceste).
fn uloha(adresa: String) -> lyra_prud::UlohaS3 {
    lyra_prud::UlohaS3 {
        adresa,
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
    }
}

fn hotove(o: &mut lyra_prud::OtvorenyPlan) -> orchidea_jadro::Vysledok<KontajnerVoVlakne> {
    let zaciatok = Instant::now();
    loop {
        if let Some(k) = o.otvaranie.hotove() {
            return k;
        }
        assert!(zaciatok.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn bez_tajomstiev(r: &str, port: u16) {
    for zakazane in ["tajne_meno", "tajne_heslo", "4711", "127.0.0.1", "movie", "token", &port.to_string()] {
        assert!(!r.contains(zakazane), "„{zakazane}“ v {r}");
    }
}

/// **H395 bod 2, 4 a 5:** úloha prehrávača (cesta filmu IPTV na krabičke – `klic --prehraj --s3`). MKV zo servera
/// „200 po kúskoch“ cez 302 hrá, riadok `FILM_ZDROJ` (`dlzka=nie chunked=ano … kontajner=Matroska`) bez adresy, mena
/// a hesla; MP4 s `moov` na konci (40 MiB, viac ako preskočenie 32 MiB) – jasná chyba „server neposiela dĺžku ani
/// pretáčanie…“, celý súbor sa nesťahuje, riadok `FILM_ZDROJ` aj pri zlyhaní.
#[test]
fn uloha_prehravaca_bez_dlzky() {
    let mkv = mkv(120, 3000);
    let s = server(Arc::new(mkv.clone()), Spravanie::Kusky);
    let mut o = lyra_prud::otvor_ulohu(
        &uloha(adresa(s.port)),
        None,
        VolbyVlakna::default(),
        lyra_prud::VolbyHls::default(),
    )
    .unwrap();
    let mut k = hotove(&mut o).unwrap();
    let r = o.riadok_zdroja().expect("priamy prúd");
    assert!(r.starts_with("FILM_ZDROJ prva_odpoved=200 dlzka=nie chunked=ano accept_ranges=- range="), "{r}");
    // H406: na konci prípona cesty, typ obsahu a presmerovanie (302 Xtream → server s filmom; bez adresy)
    assert!(r.ends_with(" kontajner=Matroska pripona=mkv typ=video/x-matroska presmerovane=ano"), "{r}");
    bez_tajomstiev(&r, s.port);
    assert!(o.ovladanie().unwrap().bez_pretacania());
    let mut pamat = kontajner::otvor(PametovyZdroj::novy(mkv), Limity::default()).unwrap();
    rovnake(&vsetky(&mut k), &vsetky(pamat.as_mut()), "úloha MKV po kúskoch");

    // MP4 s moov na konci, 40 MiB, server po kúskoch bez Range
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
    let s = server(Arc::new(mp4), Spravanie::Kusky);
    let mut o = lyra_prud::otvor_ulohu(
        &uloha(adresa(s.port)),
        None,
        VolbyVlakna::default(),
        lyra_prud::VolbyHls::default(),
    )
    .unwrap();
    let Err(e) = hotove(&mut o) else { panic!("mp4 s moov na konci bez dĺžky a Range sa otvorilo") };
    let e = e.to_string();
    assert!(e.contains(BEZ_DLZKY_A_PRETACANIA), "{e}");
    assert!(e.contains("kontajner MP4"), "{e}");
    bez_tajomstiev(&e, s.port);
    let st = o.ovladanie().expect("ovládanie").statistika();
    assert!(st.bajtov < n / 2, "celý súbor sa nesťahoval: {st:?}");
    let r = o.riadok_zdroja().unwrap();
    assert!(
        r.contains("prva_odpoved=200 dlzka=nie chunked=ano accept_ranges=- range=nie kontajner=MP4"),
        "{r}"
    );
    bez_tajomstiev(&r, s.port);
    skontroluj_poziadavky(&s.poziadavky.lock().unwrap(), n as usize, 2, "mp4 moov na konci");
}

/// **H395:** MP4 s `moov` na konci, ktorý sa zmestí do preskočenia (malý súbor, väčší ako okno čítačky 4 MiB) – otvorí sa
/// postupným čítaním aj bez dĺžky (skok: jedna požiadavka s `Range`, server ho nevie → preskočenie, späť nové spojenie
/// od 0), pakety ako z pamäte. Súbor menší ako okno čítačky sa prečíta celý hneď – dĺžka je známa, `Range` neoverený.
#[test]
fn male_mp4_moov_na_konci_bez_dlzky_hra() {
    let data = Arc::new(mp4(120, 3000, true));
    assert!(data.len() > 8 << 20);
    let s = server(data.clone(), Spravanie::Kusky);
    let (mut siet, ovl) = otvor(&adresa_priamo(s.port), volby()).unwrap();
    assert!(ovl.dlzka_znama(), "moov na konci – prúd sa prečítal po koniec");
    assert_eq!(ovl.citanie_od_pozicie(), CitanieOdPozicie::Nie);
    assert!(ovl.bez_pretacania());
    let mut pamat = kontajner::otvor(PametovyZdroj::novy(data.to_vec()), Limity::default()).unwrap();
    rovnake(&vsetky(&mut siet), &vsetky(pamat.as_mut()), "malé mp4");
    skontroluj_poziadavky(&s.poziadavky.lock().unwrap(), data.len(), 3, "malé mp4");
    // menšie ako okno čítačky: celé v prvej dávke, dĺžka známa bez skoku – `Range` neoverený, pretáčanie ostáva
    // vypnuté (prvý posun zo servera bez Range by mohol skončiť chybou)
    let data = Arc::new(mp4(20, 3000, true));
    assert!(data.len() < 4 << 20);
    let s = server(data.clone(), Spravanie::Kusky);
    let (mut siet, ovl) = otvor(&adresa_priamo(s.port), volby()).unwrap();
    assert!(ovl.dlzka_znama(), "{}", ovl.opis_zdroja());
    assert_eq!(ovl.citanie_od_pozicie(), CitanieOdPozicie::Nezname);
    assert!(ovl.bez_pretacania());
    let mut pamat = kontajner::otvor(PametovyZdroj::novy(data.to_vec()), Limity::default()).unwrap();
    rovnake(&vsetky(&mut siet), &vsetky(pamat.as_mut()), "veľmi malé mp4");
    assert_eq!(NEZNAMA_DLZKA, 1 << 62);
}
