//! H55: preklad mien v procese správcu systému (KLÍČ) celou cestou `http::preloz_systemom` – vlastný prekladač
//! (falošný server DNS na 127.0.0.1), záloha knižnicou C a spoločná pamäť prekladov medzi **dvoma procesmi**
//! (proces B = tento program spustený znova, ako prehrávač po Domove).
//!
//! Samostatný program skúšok: nastavenie prekladača je pre celý proces ([`orchidea_siet::preklad::zapni`]).

use orchidea_siet::{dns, http, odolnost, preklad};
use std::net::{IpAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Premenná prostredia: súbor spoločnej pamäte pre proces B.
const PROCES_B: &str = "ORCHIDEA_H55_SPOLOCNA";
const A: [u8; 4] = [192, 0, 2, 7];

/// Odpoveď na otázku `q` (bez OPT): to isté číslo, záznam A s TTL alebo NXDOMAIN (`adresa` = None).
fn odpoved(q: &[u8], adresa: Option<[u8; 4]>, ttl: u32) -> Vec<u8> {
    let (id, meno, _) = dns::otazka_klienta(q).unwrap();
    let mut v = id.to_be_bytes().to_vec();
    v.extend_from_slice(&(if adresa.is_some() { 0x8180u16 } else { 0x8183 }).to_be_bytes());
    v.extend_from_slice(&[0, 1, 0, u8::from(adresa.is_some()), 0, 0, 0, 0]);
    v.extend_from_slice(&dns::otazka(0, &meno, dns::Typ::A, false).unwrap()[12..]);
    if let Some(a) = adresa {
        v.extend_from_slice(&[0xC0, 0x0C, 0, 1, 0, 1]);
        v.extend_from_slice(&ttl.to_be_bytes());
        v.extend_from_slice(&[0, 4]);
        v.extend_from_slice(&a);
    }
    v
}

/// Falošný server DNS: na `iptv.h55.test` adresa (TTL 300), na všetko ostatné NXDOMAIN. Vráti port a počítadlo
/// otázok na `iptv.h55.test`.
fn falosny_server() -> (u16, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    let s = UdpSocket::bind("127.0.0.1:0").unwrap();
    let port = s.local_addr().unwrap().port();
    let pocet = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let p = pocet.clone();
    std::thread::spawn(move || {
        let mut b = [0u8; 1500];
        while let Ok((n, od)) = s.recv_from(&mut b) {
            let Ok((_, meno, _)) = dns::otazka_klienta(&b[..n]) else { continue };
            let iptv = meno == "iptv.h55.test";
            if iptv {
                p.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            let _ = s.send_to(&odpoved(&b[..n], iptv.then_some(A), 300), od);
        }
    });
    (port, pocet)
}

fn priecinok() -> PathBuf {
    let p = std::env::temp_dir().join(format!("orchidea-h55-klic-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn zapni(resolv: &Path, port: u16, spolocna: &Path) {
    preklad::zapni(preklad::Nastavenie {
        resolv: resolv.to_path_buf(),
        port,
        spolocna_pamat: Some(spolocna.to_path_buf()),
    });
}

#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá zásuvky UDP ani procesy")]
fn proces_klica_vlastny_prekladac_a_spolocna_pamat() {
    let pr = priecinok();
    let (port, otazok) = falosny_server();
    let resolv = pr.join("resolv.conf");
    std::fs::write(&resolv, "nameserver 127.0.0.1\noptions timeout:2 attempts:3\n").unwrap();
    let spolocna = pr.join("run").join("dns");
    zapni(&resolv, port, &spolocna);

    // proces A (Domov): vlastný prekladač, skutočný TTL, zápis do spoločnej pamäte
    let pred = odolnost::pocitadla();
    assert_eq!(http::preloz_systemom("iptv.h55.test").unwrap(), vec![IpAddr::from(A)]);
    assert_eq!(http::preloz_systemom("IPTV.h55.test").unwrap(), vec![IpAddr::from(A)]);
    assert_eq!(otazok.load(std::sync::atomic::Ordering::SeqCst), 1, "druhý preklad z pamäte procesu");
    let d = odolnost::pocitadla().od(&pred);
    assert_eq!((d.dns_vlastny, d.dns_c, d.dns_z_pamate), (1, 0, 1));
    let text = std::fs::read_to_string(&spolocna).unwrap();
    let riadok = text.lines().nth(1).unwrap();
    let c: Vec<u64> = riadok.split(' ').skip(1).take(2).map(|x| x.parse().unwrap()).collect();
    assert!(riadok.starts_with("iptv.h55.test ") && riadok.ends_with(" 192.0.2.7"), "{riadok}");
    assert_eq!(c[1] - c[0], 300_000, "TTL 300 s zo servera");

    // meno, ktoré server nepozná (NXDOMAIN), skúsi knižnica C (localhost z /etc/hosts)
    let pred = odolnost::pocitadla();
    let a = http::preloz_systemom("localhost").unwrap();
    assert!(!a.is_empty() && a.iter().all(IpAddr::is_loopback), "{a:?}");
    let d = odolnost::pocitadla().od(&pred);
    assert_eq!((d.dns_vlastny, d.dns_c), (0, 1));

    // proces B (prehrávač): prázdna pamäť procesu, server DNS nedostupný – adresa zo spoločnej pamäte.
    // 32-bitový ARM v CI beží pod qemu-arm (`-L` sysroot len pre rodiča); dieťa spustené cez binfmt knižnice
    // nenájde („Could not open /lib/ld-linux-armhf.so.3“) – proces B overujú 64-bitové ciele (logika je rovnaká).
    if cfg!(target_arch = "arm") {
        let _ = std::fs::remove_dir_all(&pr);
        return;
    }
    let vysledok = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "proces_b_prehravac", "--test-threads=1", "--nocapture"])
        .env(PROCES_B, &spolocna)
        .output()
        .unwrap();
    assert!(
        vysledok.status.success(),
        "proces B: {}\n{}",
        String::from_utf8_lossy(&vysledok.stdout),
        String::from_utf8_lossy(&vysledok.stderr)
    );
    assert!(String::from_utf8_lossy(&vysledok.stdout).contains("1 passed"), "proces B naozaj bežal");
    assert_eq!(otazok.load(std::sync::atomic::Ordering::SeqCst), 1, "proces B sa servera nepýtal");
    let _ = std::fs::remove_dir_all(&pr);
}

/// Proces B – beží len ako dieťa skúšky vyššie (inak nič).
#[test]
fn proces_b_prehravac() {
    let Some(spolocna) = std::env::var_os(PROCES_B) else { return };
    // server DNS, ktorý nikdy neodpovie (zásuvka bez čítania) – otázka by trvala sekundy a skúška by zlyhala
    let ticho = UdpSocket::bind("127.0.0.1:0").unwrap();
    let port = ticho.local_addr().unwrap().port();
    let resolv = std::env::temp_dir().join(format!("orchidea-h55-b-{}.conf", std::process::id()));
    std::fs::write(&resolv, "nameserver 127.0.0.1\n").unwrap();
    zapni(&resolv, port, Path::new(&spolocna));
    let t0 = std::time::Instant::now();
    assert_eq!(http::preloz_systemom("iptv.h55.test").unwrap(), vec![IpAddr::from(A)]);
    assert!(t0.elapsed() < Duration::from_millis(500), "bez otázky na server");
    let d = odolnost::pocitadla();
    assert_eq!((d.dns_spolocne, d.dns_vlastny, d.dns_c), (1, 0, 0));
    let _ = std::fs::remove_file(&resolv);
}
