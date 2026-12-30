use super::skusobne_jadro::Karta;
use super::*;
use crate::s3::OddielKarty;
use std::time::Duration;

const PAMAT: &str = "ORCHIDEA/PAMAT/SKUSKA";

/// Beh vo vlákne s menom hlavného vlákna procesu (slučka obrazovky – tá na kartu nikdy nečaká).
pub fn v_hlavnom_vlakne<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new().name("main".into()).spawn(f).unwrap().join().unwrap()
}

/// PID, ktorý určite nežije (nad najväčším PID jadra – `pid_max` najviac 2^22).
const MRTVY_PID: u32 = (1 << 22) + 77;

/// **Nález 05 (30. 12. 2026):** Domov skončil, kým jeho vlákno malo otvorenú kartu – oddiel ostal pripojený. Nový
/// proces sa ku karte aj tak dostane (doteraz `EBUSY` až do reštartu krabičky).
#[test]
fn h489_zvysok_skonceneho_procesu_nezablokuje_kartu() {
    let k = Karta::nova("zvysok");
    std::fs::create_dir_all(k.koren.join("p2").join(PAMAT)).unwrap();
    std::fs::write(k.koren.join("p2").join(PAMAT).join("x"), b"udaj").unwrap();
    k.nechaj_zvysok(&bod_procesu(MRTVY_PID));
    let o = k.oddiely().otvor_na_datovom(PAMAT).expect("karta po zvyšku mŕtveho procesu");
    assert_eq!(std::fs::read(o.priecinok().join("x")).unwrap(), b"udaj");
}

/// Oddiel zaneprázdnený len chvíľu (kontrola karty ho má otvorený výlučne): vlákno na pozadí počká a otvorí ho,
/// hlavné vlákno (obrazovka) nečaká nikdy.
#[test]
fn h489_zaneprazdnena_karta_sa_skusi_znova_hlavne_vlakno_necaka() {
    let k = Karta::nova("chvila");
    std::fs::create_dir_all(k.koren.join("p2/ORCHIDEA")).unwrap();
    k.zaneprazdni(3);
    k.oddiely().otvor_na_datovom(PAMAT).expect("po uvoľnení");
    assert_eq!(k.pokusy(), 4);
    k.zaneprazdni(u32::MAX);
    let o = k.oddiely();
    let pred = k.pokusy();
    let e = v_hlavnom_vlakne(move || o.otvor_na_datovom(PAMAT).unwrap_err());
    assert_eq!((e.raw_os_error(), k.pokusy() - pred), (Some(16), 1), "hlavné vlákno len raz");
}

/// Zvyšok po skončenom procese sa odpojí a jeho bod zmizne; bod živého procesu ostane.
#[test]
fn h489_upratanie_po_skoncenych_procesoch() {
    let k = Karta::nova("upratanie");
    let mrtvy = bod_procesu(MRTVY_PID + 1);
    k.nechaj_zvysok(&mrtvy);
    // proces 1 žije vždy
    let zivy = bod_procesu(1);
    k.nechaj_zvysok(&zivy);
    uprac_po_mrtvych();
    assert!(!obsadene_body().contains(&mrtvy) && !std::path::Path::new(&mrtvy).exists());
    assert!(obsadene_body().contains(&zivy), "karta živého procesu sa nesmie odpojiť");
}

/// Dlhšie zaneprázdnená karta: dôležité čítanie na pozadí počká, iná chyba sa vráti hneď.
#[test]
fn h489_trpezlive_citanie() {
    let mut n = 0;
    let r = trpezlivo(|| {
        n += 1;
        if n <= 14 { Err(io::ErrorKind::ResourceBusy.into()) } else { Ok(n) }
    });
    assert_eq!(r.unwrap(), 15, "6 + 6 + 3 pokusy");
    let mut n = 0;
    let r: io::Result<()> = trpezlivo(|| {
        n += 1;
        Err(io::ErrorKind::PermissionDenied.into())
    });
    assert_eq!((r.unwrap_err().kind(), n), (io::ErrorKind::PermissionDenied, 1));
}

/// Zaneprázdnený dátový oddiel nie je „karta bez priečinka“: nič sa nevytvorí na 1. oddiele.
#[test]
fn h489_zaneprazdneny_oddiel_sa_nenahradi_prvym() {
    let k = Karta::nova("nahrada");
    k.zaneprazdni(u32::MAX);
    assert!(k.oddiely().otvor_priecinok("DOMOV").is_err());
    assert!(!k.koren.join("p1/DOMOV").exists(), "na 1. oddiele vznikol prázdny priečinok nastavení");
}

// ---------------------------------------------------------------------------------------------------------------
// skutočné jadro – ručne ako root v súkromnom mennom priestore pripojení
// ---------------------------------------------------------------------------------------------------------------

const ULOHA: &str = "KLIC_H489_ULOHA";
const ODDIELY: &str = "KLIC_H489_ODDIELY";

fn oddiely_z_prostredia() -> OddielKarty {
    OddielKarty { oddiely: std::env::var(ODDIELY).unwrap().split(',').map(String::from).collect() }
}

/// Proces skúšky [`h489_naozaj_dva_procesy`] (bez premennej [`ULOHA`] nič): `skonci` = vlákno drží kartu a hlavné
/// vlákno skončí proces; `dokonci` = to isté, ale s čakaním na kartu pri konci; `citaj` = prečíta uložený súbor.
#[test]
#[ignore]
fn h489_pomocny_proces() {
    let Ok(uloha) = std::env::var(ULOHA) else { return };
    let karta = oddiely_z_prostredia();
    if uloha == "citaj" {
        let r = karta.otvor_na_datovom(PAMAT).map(|o| std::fs::read(o.priecinok().join("album")));
        println!("VYSLEDOK {:?}", r.map(|x| x.map(|b| b.len()).unwrap_or(0)).map_err(|e| e.raw_os_error()));
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let o = karta.otvor_na_datovom(PAMAT).unwrap();
        tx.send(()).unwrap();
        // zápis, ktorý trvá (ako `fsync` na karte SD)
        std::thread::sleep(Duration::from_millis(300));
        std::fs::write(o.priecinok().join("album"), vec![7u8; 5000]).unwrap();
    });
    rx.recv().unwrap();
    if uloha == "dokonci" {
        assert!(zamkni_pri_konci(Duration::from_secs(2)));
    }
    std::process::exit(0);
}

fn spusti(uloha: &str, oddiely: &str) -> String {
    let v = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "karta_pripojenie::skusky::h489_pomocny_proces", "--ignored", "--nocapture"])
        .env(ULOHA, uloha)
        .env(ODDIELY, oddiely)
        .output()
        .unwrap();
    let t = String::from_utf8_lossy(&v.stdout).into_owned();
    t.lines().find(|r| r.contains("VYSLEDOK")).unwrap_or("").to_string()
}

fn prikaz(p: &str, a: &[&str]) -> String {
    let v = std::process::Command::new(p).args(a).output().unwrap();
    assert!(v.status.success(), "{p} {a:?}: {}", String::from_utf8_lossy(&v.stderr));
    String::from_utf8_lossy(&v.stdout).trim().to_string()
}

fn zvysky_v_jadre() -> Vec<String> {
    let z = zaklad().to_string_lossy().into_owned();
    std::fs::read_to_string("/proc/self/mounts")
        .unwrap()
        .lines()
        .filter(|r| r.contains(&z))
        .map(String::from)
        .collect()
}

/// **H489 – naozaj, dva procesy a skutočné jadro** (ručne ako root):
/// `KLIC_SKUSKA_FS=ext4 unshare -m --propagation private <skúšky> --exact
/// karta_pripojenie::skusky::h489_naozaj_dva_procesy --ignored --nocapture` (alebo `vfat`, keď ho jadro má).
#[test]
#[ignore]
fn h489_naozaj_dva_procesy() {
    let fs = std::env::var("KLIC_SKUSKA_FS").expect("KLIC_SKUSKA_FS=ext4 alebo vfat");
    let d = std::env::temp_dir().join(format!("klic-h489-naozaj-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let mut zar = Vec::new();
    for m in ["p2", "p1"] {
        let s = d.join(m);
        std::fs::File::create(&s).unwrap().set_len(16 << 20).unwrap();
        let s = s.to_string_lossy().into_owned();
        let volby: &[&str] = if fs == "ext4" { &["-q", "-F"] } else { &[] };
        prikaz(&format!("mkfs.{fs}"), &[volby, &[&s]].concat());
        zar.push(prikaz("losetup", &["-f", "--show", &s]));
    }
    let oddiely = zar.join(",");
    let vysledok = std::panic::catch_unwind(|| {
        // 1. proces skončí, kým jeho vlákno má kartu otvorenú
        spusti("skonci", &oddiely);
        println!("po skončení procesu ostalo pripojené: {:?}", zvysky_v_jadre());
        // 2. nový proces kartu otvorí a zvyšok uprace
        let r = spusti("citaj", &oddiely);
        println!("nový proces: {r}");
        assert!(r.contains("VYSLEDOK Ok"), "{r}");
        assert!(zvysky_v_jadre().is_empty(), "{:?}", zvysky_v_jadre());
        // 3. riadny koniec procesu na kartu počká – súbor je celý a nič neostane pripojené
        spusti("dokonci", &oddiely);
        assert!(zvysky_v_jadre().is_empty(), "{:?}", zvysky_v_jadre());
        let r = spusti("citaj", &oddiely);
        assert!(r.contains("VYSLEDOK Ok(5000)"), "{r}");
    });
    for z in zvysky_v_jadre() {
        let _ = crate::sys::odpoj_s(z.split(' ').nth(1).unwrap(), true);
    }
    for z in &zar {
        prikaz("losetup", &["-d", z]);
    }
    let _ = std::fs::remove_dir_all(&d);
    vysledok.unwrap();
}
