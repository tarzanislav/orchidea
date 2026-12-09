//! H128 (A, 9. 12. 2026): **cena procesora dátovej cesty filmu** na sekundu obsahu – vlastné meracie skúšky
//! (`#[ignore]`, `std::time::Instant`), ručne na PC alebo na krabičke:
//!
//! `ORCHIDEA_ZVUK=<priečinok so skúšobnými súbormi R6> cargo test --release -p orchidea-media --test cena_cpu --
//!  --ignored --nocapture --test-threads=1`
//!
//! - **zvuk** – súbory R6 z CI (`media/nastroje/meranie_subory.py`: `film51.mkv` AC-3 5.1 448 kb/s, `hudba.m4a`
//!   AAC-LC 2.0, `film51aac.mkv` AAC-LC 5.1; v artefakte s príponou `.zvuk`) cestou prehrávača ako na 02 X96
//!   ([`vystup_zvuku`]: dekodér, pri 5.1 zmiešanie na stereo – AC-3 pred IMDCT, H124 – a prevod HDMI S32 48 kHz);
//!   bez premennej `ORCHIDEA_ZVUK` sa zvuk vynechá. Riadok `ODTLACOK` (BLAKE3 výstupu HDMI) – pred a po zmene
//!   dekodéra musí byť rovnaký (bitová zhoda).
//! - **demux MPEG-TS** – 60 s syntetického toku 8 Mb/s (H.264 25 snímok/s + ADTS) z vlastného zapisovača.
//!
//! Výsledok: µs procesora (čas vlákna zo `schedstat`) na 1 s obsahu (najrýchlejší z 3 behov) – pri takte 1 GHz je 10 000 µs/s = 1 % jadra.

mod spolocne;

use orchidea_jadro::odtlacok::Hasovac;
use orchidea_media::hdmi::VolbyZvuku;
use orchidea_media::prehravanie::vystup_zvuku;
use orchidea_media::r5::{FormatVzoriekHdmi, SchopnostiHdmi};
use orchidea_media::stopa::Stopa;
use orchidea_media::ts::Ts;
use orchidea_media::zdroj::SuborovyZdroj;
use orchidea_media::zvuk::BlokZvuku;
use orchidea_media::{Kontajner, Limity, Paket, PametovyZdroj, kontajner};
use spolocne::ts::{Zapisovac, adts, h264};
use std::time::Instant;

fn nacitaj(cesta: &str) -> Option<(Stopa, Vec<Paket>)> {
    let mut k = kontajner::otvor(SuborovyZdroj::otvor(cesta).ok()?, Limity::default()).ok()?;
    let (index, stopa) =
        k.stopy().iter().enumerate().find(|(_, s)| s.zvuk.is_some()).map(|(i, s)| (i, s.clone()))?;
    let mut pakety = Vec::new();
    while let Some(p) = k.dalsi_paket().ok()? {
        if p.stopa == index {
            pakety.push(p);
        }
    }
    Some((stopa, pakety))
}

/// TV ako 02 X96 (FILM_ZVUK 8. 12.: 32 bitov, 48 kHz, 2 kanály).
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

/// Čas procesora tohto vlákna v sekundách: `/proc/thread-self/schedstat` (prvé pole – ns na procesore); bez neho
/// nástenné hodiny (na vyťaženom stroji nadsadené).
fn cpu_vlakna() -> f64 {
    static ZACIATOK: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    std::fs::read_to_string("/proc/thread-self/schedstat")
        .ok()
        .and_then(|s| s.split_whitespace().next()?.parse::<u64>().ok())
        .map_or_else(|| ZACIATOK.get_or_init(Instant::now).elapsed().as_secs_f64(), |ns| ns as f64 * 1e-9)
}

/// Jeden beh cesty prehrávača: (sekundy procesora, sekúnd zvuku, odtlačok výstupu HDMI). `prevod` = aj prevod
/// HDMI (inak len dekodér).
fn beh(stopa: &Stopa, pakety: &[Paket], prevod: bool, odtlacok: bool) -> (f64, f64, String) {
    let (mut p, d) = vystup_zvuku(stopa, &tv_stereo(), VolbyZvuku::default(), None).expect("výstup zvuku");
    let mut d = d.expect("dekodér");
    let par = *d.parametre();
    let mut blok = BlokZvuku::f32(par.frekvencia, par.rozlozenie);
    let mut data = Vec::new();
    let mut ramcov = 0u64;
    let mut has = Hasovac::novy();
    let t = cpu_vlakna();
    for paket in pakety {
        if d.dekoduj(paket, &mut blok).is_err() || blok.ramcov == 0 {
            continue;
        }
        ramcov += blok.ramcov as u64;
        if prevod {
            p.pcm_do(&blok, &mut data).expect("prevod HDMI");
            if odtlacok {
                has.pridaj(&data);
            }
        }
    }
    let cpu = cpu_vlakna() - t;
    (cpu, ramcov as f64 / par.frekvencia.max(1) as f64, has.dokonci().sestnastkovo())
}

#[test]
#[ignore]
fn cena_zvuku() {
    let Ok(priecinok) = std::env::var("ORCHIDEA_ZVUK") else {
        println!("ORCHIDEA_ZVUK nie je nastavená – zvuk sa nemeria");
        return;
    };
    for (meno, opis) in [
        ("film51.mkv.zvuk", "AC-3 5.1 448 kb/s → stereo"),
        ("hudba.m4a.zvuk", "AAC-LC 2.0 128 kb/s"),
        ("film51aac.mkv.zvuk", "AAC-LC 5.1 384 kb/s → stereo"),
        ("hudba.mp2.zvuk", "MPEG-1 vrstva II 2.0"),
    ] {
        let cesta = format!("{priecinok}/{meno}");
        let Some((stopa, pakety)) = nacitaj(&cesta) else {
            println!("{meno}: nedá sa načítať – vynechané");
            continue;
        };
        let (_, sekund, odtlacok) = beh(&stopa, &pakety, true, true);
        let najlepsi =
            |prevod: bool| (0..3).map(|_| beh(&stopa, &pakety, prevod, false).0).fold(f64::MAX, f64::min);
        let (dekoder, spolu) = (najlepsi(false), najlepsi(true));
        let na_s = |x: f64| x * 1e6 / sekund.max(1e-9);
        println!(
            "ZVUK {opis:<30} dekodér {:>8.0} µs/s  prevod HDMI {:>6.0} µs/s  ({sekund:.1} s)",
            na_s(dekoder),
            na_s((spolu - dekoder).max(0.0))
        );
        println!("ODTLACOK {meno} {odtlacok}");
    }
}

/// 60 s MPEG-TS 8 Mb/s: H.264 25 snímok/s (snímka ≈ 39 KB, IDR každých 25 trojnásobná) a ADTS 48 kHz.
fn ts_8mbs(sekund: u64) -> Vec<u8> {
    let mut z = Zapisovac::novy(188);
    z.pat(&[(1, 0x1000)]);
    z.pmt(0x1000, 1, &[], &[(0x1B, 0x100, vec![]), (0x0F, 0x101, vec![])]);
    let mut zvuk_t = 0u64; // rámcov zvuku (1024 vzoriek)
    for s in 0..25 * sekund {
        let dts = 126_000 + s * 3600;
        let idr = s % 25 == 0;
        let n = if idr { 3 * 36_000 } else { 36_000 + (s as usize * 977) % 6000 };
        z.pes(0x100, 0xE0, Some(dts + 3600), Some(dts), idr, &h264(idr, n, s as u8), false);
        while zvuk_t * 1024 * 25 <= (s + 1) * 48_000 {
            let pts = 126_000 + zvuk_t * 1920;
            z.pes(0x101, 0xC0, Some(pts), None, false, &adts(500, zvuk_t as u8), true);
            zvuk_t += 1;
        }
        if s % 50 == 49 {
            z.pat(&[(1, 0x1000)]);
        }
    }
    z.data
}

#[test]
#[ignore]
fn cena_demuxu_ts() {
    let sekund = 60;
    let d = ts_8mbs(sekund);
    let mbps = d.len() as f64 * 8.0 / sekund as f64 / 1e6;
    let mut paketov = 0usize;
    let mut cas = f64::MAX;
    for _ in 0..3 {
        let kopia = d.clone();
        let t = cpu_vlakna();
        let mut m = Ts::otvor(PametovyZdroj::novy(kopia), Limity::default()).expect("TS");
        paketov = std::iter::from_fn(|| m.dalsi_paket().expect("paket")).count();
        cas = cas.min(cpu_vlakna() - t);
    }
    println!(
        "DEMUX MPEG-TS {mbps:.1} Mb/s {:>8.0} µs/s  ({paketov} paketov, {} MB)",
        cas * 1e6 / sekund as f64,
        d.len() >> 20
    );
    assert!(paketov > 25 * sekund as usize);
}
