//! Skúšky H205 (rúra prehrávača – zápis bez čakania); H453: presunuté z `tv_obrazovka.rs` (strážca H423).

use super::*;

/// D2: prehrávač nečíta (zaseknutý v jadre) – tri panely stanice (~33 kB) a riadky: zápis nikdy nečaká, väčšia
/// správa sa pošle celá alebo vôbec; po Stop sa neposiela nič okrem odpovede na žiadosť o obrazovku.
#[test]
fn d2_zapis_bez_cakania_ked_prehravac_necita() {
    let mut dieta = std::process::Command::new("sleep")
        .arg("30")
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("sleep");
    let mut w = RuraPrehravaca::nova(dieta.stdin.take().unwrap());
    let panel = orchidea_tv::iptv::PanelStanice {
        cislo: 61,
        meno: "Lúka jedna".into(),
        relacia: None,
        logo: Some(orchidea_tv::s3::Plagat { body: vec![0xFF00_FF00; 128 * 64], w: 128, h: 64 }),
    };
    let od = std::time::Instant::now();
    let mut poslane = Vec::new();
    for _ in 0..3 {
        crate::prehravac_prud::zapis_panel_stanice(&mut w, &panel).unwrap();
        poslane.push(w.odosli("panel stanice"));
    }
    // malé riadky, kým sa rúra nenaplní – potom zahodené, nie čakanie
    let mut riadkov = 0;
    while w.riadok(&"PRUD_CISLO 1 1 -".repeat(100)) {
        riadkov += 1;
        assert!(riadkov < 100, "rúra sa nenaplnila");
    }
    let cas = od.elapsed();
    let _ = dieta.kill();
    let _ = dieta.wait();
    assert_eq!(poslane, [true, false, false], "druhý panel sa do 64 kB nezmestí celý");
    assert!(cas < std::time::Duration::from_millis(500), "zápis čakal {cas:?}");
    w.stop();
    assert!(!w.riadok("PRUD_CISLO -"), "po Stop sa nič neposiela");
}

/// D1: počas otvárania stanice (zoznam na obrazovke relácie) sa kreslí až pri prázdnom kanáli – desať log
/// a žiadosť o obrazovku: žiadosť sa vybaví bez jediného kreslenia; keď prehrávač žiada obrazovku, nekreslí sa.
#[test]
fn d1_ziadost_o_obrazovku_pred_kreslenim() {
    let (tx, rx) = mpsc::channel();
    for i in 0..10 {
        let logo = orchidea_tv::s3::Plagat { body: vec![0; 4], w: 2, h: 2 };
        tx.send(Vstup::Iptv(crate::iptv::SpravaIptv::Logo(i, logo))).unwrap();
    }
    tx.send(Vstup::Prehravac(crate::prehravac_prud::RIADOK_ZIADOST_OBRAZOVKY.into())).unwrap();
    let mut odlozene = OdlozeneKreslenie::default();
    let mut kresleni = 0;
    let od = std::time::Instant::now();
    let mut vybavena = None;
    // ako slučka `prehraj_prud`: kreslenie (na 02 ~200 ms) len pri prázdnom kanáli
    while vybavena.is_none() {
        let x = match pred_prijatim(&rx, &odlozene, false) {
            PredPrijatim::Sprava(x) => x,
            PredPrijatim::Kreslit => {
                kresleni += 1;
                std::thread::sleep(std::time::Duration::from_millis(200));
                odlozene = OdlozeneKreslenie::default();
                continue;
            }
            PredPrijatim::Cakat => rx.recv().unwrap(),
        };
        match x {
            Vstup::Iptv(_) => odlozene.pridaj(&crate::iptv::KrokIptv::KresliOblast(vec![
                orchidea_tv::navigacia::Obdlznik::novy(0.0, 0.0, 10.0, 10.0),
            ])),
            Vstup::Prehravac(r) if r == crate::prehravac_prud::RIADOK_ZIADOST_OBRAZOVKY => {
                vybavena = Some(od.elapsed())
            }
            _ => {}
        }
    }
    assert_eq!(kresleni, 0, "pred žiadosťou o obrazovku sa nekreslilo");
    assert!(vybavena.unwrap() < std::time::Duration::from_millis(200), "{vybavena:?}");
    assert!(odlozene.je(), "kreslenie čaká");
    // prehrávač žiada obrazovku (príznak z čítania výstupu) – pri prázdnom kanáli sa nekreslí, čaká sa
    assert!(matches!(pred_prijatim(&rx, &odlozene, true), PredPrijatim::Cakat));
    assert!(matches!(pred_prijatim(&rx, &odlozene, false), PredPrijatim::Kreslit));
    assert!(matches!(pred_prijatim(&rx, &OdlozeneKreslenie::default(), false), PredPrijatim::Cakat));
}

/// **H340:** server médií hneď po štarte – len zapnuté, raz za beh (značka), nie po hybride či meraní a nie nad
/// oknom Počasia.
#[test]
#[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
fn h340_s3_po_starte_raz_za_beh() {
    let d = std::env::temp_dir().join(format!("klic-h340-{}", std::process::id()));
    let z = d.join("s3-po-starte");
    let _ = std::fs::remove_dir_all(&d);
    assert!(!s3_po_starte_raz(false, false, false, &z), "vypnuté");
    assert!(!s3_po_starte_raz(true, true, false, &z), "po hybride alebo meraní");
    assert!(!s3_po_starte_raz(true, false, true, &z), "nad oknom Počasia");
    assert!(!z.exists());
    assert!(s3_po_starte_raz(true, false, false, &z), "prvý štart Domova");
    assert!(!s3_po_starte_raz(true, false, false, &z), "druhý štart Domova v tom istom behu");
    let _ = std::fs::remove_dir_all(&d);
}
