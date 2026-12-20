//! Počasie pre Prehľad okna zberača (R276; vlastník 29. 11. 2026 17:29 „áno“, obec 30. 11. 10:38).
//!
//! **Server zberača je jediný bod do internetu:** 5× denne (ráno, naobed, poobede, večer, v noci – vlastník 30. 11.
//! 2026 10:52 „netreba toľkokrát“) sa opýta služby Open-Meteo (údaje CC BY 4.0) na
//! počasie pre obec z `_poloha.txt` – súradnice zaokrúhlené na 0,1° (~10 km) sú jediné údaje, ktoré odídu von. Výsledok
//! pripíše ako jeden riadok do `_pocasie/RRRR-MM-DD.txt` v priečinku meraní – súbor len rastie, preto sa bez
//! konfliktov synchronizuje na PC (A11, „nič sa nemaže“). Okno zberača ukáže posledný riadok.
//!
//! Formát riadka (všetky čísla s bodkou):
//! ```text
//! 10:45 teraz teplota=1.2 vlhkost=85 kod=3 vietor_kmh=8.1 | den=2026-11-30 kod=3 max=3.1 min=-2.0 zrazky_mm=0.4 vychod=07:21 zapad=15:52 | den=…
//! ```
//! `_poloha.txt` (zapisuje vlastník alebo okno; platí posledný úplný riadok):
//! ```text
//! obec=Trnava sirka=48.4 dlzka=17.6
//! ```
//! Adresa otázky, rozbor odpovede (vlastný malý rozbor JSON, RFC 8259) a časy otázok sú spoločné s domovskou
//! obrazovkou TV (A14, 4. 12. 2026) v [`sklenik_korene::pocasie`]; tu ostáva miesto, riadok `_pocasie` a sieť.
//!
//! **H337 (20. 12. 2026):** to isté miesto dostanú TV krabičky pre počasie Domova ([`odpoved_krabicke`], žiadosť
//! `poloha` s odtlačkom – vzor H206); rozbor `_poloha.txt` je spoločný v [`sklenik_korene::poloha`].
#![cfg_attr(not(test), allow(dead_code))]

use std::path::{Path, PathBuf};
use std::time::Duration;

/// Miesto pre počasie (v koreni MERANIA, synchronizuje sa).
pub const POLOHA: &str = sklenik_korene::poloha::SUBOR;
/// Priečinok s riadkami počasia (deň = súbor).
pub const PRIECINOK: &str = "_pocasie";
pub use sklenik_korene::pocasie::{Den, Teraz, ZDROJ, posledny_cas};
/// Po chybe ďalší pokus o 30 min (kým nepríde ďalší čas z [`sklenik_korene::pocasie::CASY`]).
const PO_CHYBE: Duration = Duration::from_secs(sklenik_korene::pocasie::PO_CHYBE_S as u64);

/// Obec a súradnice zaokrúhlené na 0,1° – **H337:** typ a rozbor sú v KORENIACH ([`sklenik_korene::poloha`]),
/// jedno pravidlo so zberačom aj s krabičkou (počasie Domova); `Debug` obsah skryje.
pub use sklenik_korene::poloha::Poloha;

/// Posledný úplný riadok `obec=… sirka=… dlzka=…` (meno obce môže mať medzery – končí pred ` sirka=`) –
/// [`sklenik_korene::poloha::z_textu`].
pub fn poloha(text: &str) -> Option<Poloha> {
    sklenik_korene::poloha::z_textu(text)
}

/// **H337:** odpoveď na žiadosť TV krabičky [`sklenik_korene::poloha::ZIADOST`] – miesto domácnosti z `_poloha.txt`
/// v koreni priečinka meraní tohto zberača (server aj PC – súbor sa synchronizuje ako ostatné súbory zberača):
/// prázdna pri rovnakom odtlačku, inak celý zápis (aj „nič“ – súbor nie je alebo je chybný). Druhá hodnota: odtlačok
/// a popis bez obsahu poslaného zápisu (do okna raz, odtlačok skrátený) – nikdy obec ani súradnice.
pub fn odpoved_krabicke(
    koren: &Path,
    s: &sklenik_korene::zber::Sprava,
) -> (Vec<u8>, Option<(String, &'static str)>) {
    let m = sklenik_korene::poloha::zo_priecinka(koren);
    let (d, o) = sklenik_korene::poloha::odpoved_krabicke(
        &m,
        s.pole(sklenik_korene::poloha::POLE_ODTLACKU).unwrap_or(""),
    );
    (d, o.map(|o| (o, m.popis())))
}

/// Adresa otázky na Open-Meteo: teraz, hodiny a 7 dní (dnes + 6 – H238), časové pásmo Bratislavy.
pub fn adresa(p: &Poloha) -> String {
    sklenik_korene::pocasie::adresa(p.sirka, p.dlzka)
}

// ---------------------------------------------------------------- riadok počasia

/// Odpoveď Open-Meteo → riadok `_pocasie` (bez času na začiatku).
pub fn riadok_z_odpovede(text: &str) -> Result<String, String> {
    let o = sklenik_korene::pocasie::rozober_odpoved(text)?;
    let t = &o.teraz;
    let mut r = String::from("teraz");
    for (x, meno) in [
        (t.teplota, "teplota"),
        (t.vlhkost, "vlhkost"),
        (t.kod.map(f64::from), "kod"),
        (t.vietor_kmh, "vietor_kmh"),
    ] {
        if let Some(x) = x {
            r += &format!(" {meno}={}", cislo(x));
        }
    }
    for d in o.dni.iter().take(7) {
        r += &format!(" | den={}", d.datum);
        for (x, meno) in
            [(d.kod.map(f64::from), "kod"), (d.max, "max"), (d.min, "min"), (d.zrazky_mm, "zrazky_mm")]
        {
            if let Some(x) = x {
                r += &format!(" {meno}={}", cislo(x));
            }
        }
        for (t, meno) in [(&d.vychod, "vychod"), (&d.zapad, "zapad")] {
            if !t.is_empty() {
                r += &format!(" {meno}={t}");
            }
        }
    }
    Ok(r)
}

fn cislo(x: f64) -> String {
    let t = format!("{x:.1}");
    t.strip_suffix(".0").map_or(t.clone(), str::to_string)
}

/// Posledné počasie: čas stiahnutia („10:45“), teraz a dni.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Predpoved {
    pub cas: String,
    pub teraz: Teraz,
    pub dni: Vec<Den>,
}

/// Riadok `_pocasie` → predpoveď (chybný riadok `None`).
pub fn rozober_riadok(r: &str) -> Option<Predpoved> {
    let (cas, zvysok) = r.trim().split_once(' ')?;
    (cas.len() == 5 && cas.as_bytes()[2] == b':').then_some(())?;
    let mut casti = zvysok.split(" | ");
    let teraz = casti.next()?.strip_prefix("teraz")?;
    let hodnoty = |t: &str| -> Vec<(String, String)> {
        t.split_whitespace().filter_map(|p| p.split_once('=')).map(|(k, v)| (k.into(), v.into())).collect()
    };
    let n =
        |v: &[(String, String)], k: &str| v.iter().find(|x| x.0 == k).and_then(|x| x.1.parse::<f64>().ok());
    let t = hodnoty(teraz);
    let mut p = Predpoved {
        cas: cas.into(),
        teraz: Teraz {
            teplota: n(&t, "teplota"),
            vlhkost: n(&t, "vlhkost"),
            kod: n(&t, "kod").map(|x| x as u8),
            vietor_kmh: n(&t, "vietor_kmh"),
            ..Default::default()
        },
        dni: Vec::new(),
    };
    for c in casti {
        let v = hodnoty(c);
        let s = |k: &str| v.iter().find(|x| x.0 == k).map(|x| x.1.clone()).unwrap_or_default();
        let datum = s("den");
        if datum.is_empty() {
            continue;
        }
        p.dni.push(Den {
            datum,
            kod: n(&v, "kod").map(|x| x as u8),
            max: n(&v, "max"),
            min: n(&v, "min"),
            zrazky_mm: n(&v, "zrazky_mm"),
            vychod: s("vychod"),
            zapad: s("zapad"),
        });
    }
    Some(p)
}

/// Najnovšie počasie z priečinka `_pocasie` (posledný platný riadok najnovšieho dňa) a deň súboru.
pub fn najnovsie(koren: &Path) -> Option<(String, Predpoved)> {
    let mut subory: Vec<PathBuf> = std::fs::read_dir(koren.join(PRIECINOK))
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .collect();
    subory.sort();
    for s in subory.iter().rev() {
        let text = std::fs::read_to_string(s).unwrap_or_default();
        if let Some(p) = text.lines().rev().find_map(rozober_riadok) {
            let den = s.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            return Some((den, p));
        }
    }
    None
}

/// Stav počasia podľa kódu WMO (tabuľka 4677, podmnožina, ktorú používa Open-Meteo) – po slovensky.
pub fn popis_kodu(kod: u8) -> &'static str {
    match kod {
        0 => "jasno",
        1 => "prevažne jasno",
        2 => "polojasno",
        3 => "zamračené",
        45 => "hmla",
        48 => "hmla s námrazou",
        51 => "slabé mrholenie",
        53 => "mrholenie",
        55 => "silné mrholenie",
        56 | 57 => "mrznúce mrholenie",
        61 => "slabý dážď",
        63 => "dážď",
        65 => "silný dážď",
        66 | 67 => "mrznúci dážď",
        71 => "slabé sneženie",
        73 => "sneženie",
        75 => "silné sneženie",
        77 => "snehové zrná",
        80 => "slabé prehánky",
        81 => "prehánky",
        82 => "prudké prehánky",
        85 => "snehové prehánky",
        86 => "silné snehové prehánky",
        95 => "búrka",
        96 | 99 => "búrka s krupobitím",
        _ => "?",
    }
}

// ---------------------------------------------------------------- server zberača

fn stiahni(p: &Poloha) -> Result<String, String> {
    let o = crate::stahovanie::overenie();
    let mut odp = orchidea_siet::http::stiahni_s(&adresa(p), &[], &mut crate::stahovanie::preloz, {
        crate::stahovanie::nastavenie(&o, 2)
    })
    .map_err(|e| e.to_string())?;
    if odp.hlavicka.stav != 200 {
        return Err(format!("Open-Meteo odpovedal {}", odp.hlavicka.stav));
    }
    let b = odp.telo.cele(1 << 20).map_err(|e| e.to_string())?;
    riadok_z_odpovede(&String::from_utf8_lossy(&b))
}

/// Server zberača: počasie pre `_poloha.txt` → `_pocasie/RRRR-MM-DD.txt` v časoch
/// [`sklenik_korene::pocasie::CASY`] (a hneď po štarte, ak posledný čas ešte nemá údaje). Bez polohy nič neposiela.
/// Chyba sa zapíše do denníka len pri zmene.
pub fn spusti(koren: PathBuf, hlas: std::sync::Arc<dyn Fn(&str) + Send + Sync>) {
    let _ = std::thread::Builder::new().name("pocasie".into()).spawn(move || {
        let mut posledna_chyba = String::new();
        // po reštarte servera (aktualizácie) sa znova nepýta, ak posledný čas už má údaje v súbore
        let mut hotovy: Option<(i64, usize)> = najnovsie(&koren).and_then(|(den, p)| {
            let mut d = den.split('-').filter_map(|x| x.parse::<u32>().ok());
            let (r, m, dd) = (d.next()?, d.next()?, d.next()?);
            let (h, mi) = p.cas.split_once(':')?;
            Some(posledny_cas(crate::dni_od_1970(r as i32, m, dd), h.parse().ok()?, mi.parse().ok()?))
        });
        let mut pokus: Option<std::time::Instant> = None;
        std::thread::sleep(Duration::from_secs(20));
        loop {
            let c = crate::cas();
            let teraz = posledny_cas(crate::dni_od_1970(c.0, c.1, c.2), c.3, c.4);
            let na_rade = hotovy != Some(teraz) && pokus.is_none_or(|t| t.elapsed() >= PO_CHYBE);
            // H337: rozbor a limit čítania spoločné s odpoveďou krabičkám (sklenik_korene::poloha)
            if let (true, Some(p)) = (na_rade, sklenik_korene::poloha::zo_priecinka(&koren).poloha) {
                pokus = Some(std::time::Instant::now());
                match stiahni(&p) {
                    Ok(r) => {
                        let d = koren.join(PRIECINOK);
                        let _ = std::fs::create_dir_all(&d);
                        let subor = d.join(format!("{:04}-{:02}-{:02}.txt", c.0, c.1, c.2));
                        let novy = !subor.exists();
                        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&subor) {
                            use std::io::Write as _;
                            if novy {
                                let _ = writeln!(
                                    f,
                                    "# ORCHIDEA – počasie (R276) pre obec {} (~10 km), zdroj {ZDROJ}; riadok 5× denne",
                                    p.obec
                                );
                            }
                            let _ = writeln!(f, "{:02}:{:02} {r}", c.3, c.4);
                        }
                        hotovy = Some(teraz);
                        pokus = None;
                        if !posledna_chyba.is_empty() {
                            hlas(&format!("počasie: znova funguje ({})", p.obec));
                            posledna_chyba.clear();
                        }
                    }
                    Err(e) => {
                        if e != posledna_chyba {
                            hlas(&format!("počasie: {e} (ďalší pokus o 30 min)"));
                            posledna_chyba = e;
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(60));
        }
    });
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Odpoveď v tvare Open-Meteo (vlastná vzorka – tvar podľa dokumentácie služby, hodnoty vymyslené).
    const ODPOVED: &str = r#"{"latitude":48.4,"longitude":17.6,"generationtime_ms":0.05,"utc_offset_seconds":3600,
        "timezone":"Europe/Bratislava","timezone_abbreviation":"GMT+1","elevation":146.0,
        "current_units":{"time":"iso8601","interval":"seconds","temperature_2m":"°C"},
        "current":{"time":"2026-11-30T10:45","interval":900,"temperature_2m":1.2,"relative_humidity_2m":85,
        "weather_code":3,"wind_speed_10m":8.1},
        "daily":{"time":["2026-11-30","2026-12-01"],"weather_code":[3,71],"temperature_2m_max":[3.1,0.0],
        "temperature_2m_min":[-2.0,-4.6],"precipitation_sum":[0.4,2.0],
        "sunrise":["2026-11-30T07:21","2026-12-01T07:22"],"sunset":["2026-11-30T15:52","2026-12-01T15:51"]}}"#;

    #[test]
    fn odpoved_na_riadok_a_spat() {
        let r = riadok_z_odpovede(ODPOVED).unwrap();
        assert_eq!(
            r,
            "teraz teplota=1.2 vlhkost=85 kod=3 vietor_kmh=8.1 | den=2026-11-30 kod=3 max=3.1 min=-2 zrazky_mm=0.4 \
             vychod=07:21 zapad=15:52 | den=2026-12-01 kod=71 max=0 min=-4.6 zrazky_mm=2 vychod=07:22 zapad=15:51"
        );
        let p = rozober_riadok(&format!("10:45 {r}")).unwrap();
        assert_eq!(p.cas, "10:45");
        assert_eq!(p.teraz.teplota, Some(1.2));
        assert_eq!(p.teraz.kod, Some(3));
        assert_eq!(p.dni.len(), 2);
        assert_eq!((p.dni[1].kod, p.dni[1].min, p.dni[1].zapad.as_str()), (Some(71), Some(-4.6), "15:51"));
        assert_eq!(popis_kodu(71), "slabé sneženie");
    }

    #[test]
    fn chyba_sluzby_a_zly_json() {
        // rozbor JSON a hĺbku vnorenia skúša spoločný modul (sklenik_korene::pocasie)
        assert_eq!(
            riadok_z_odpovede(r#"{"error":true,"reason":"Latitude must be in range"}"#).unwrap_err(),
            "Open-Meteo: Latitude must be in range"
        );
        assert!(riadok_z_odpovede("{\"current\":").is_err());
        assert!(riadok_z_odpovede("[1,2,]").is_err());
    }

    #[test]
    fn casy_dna() {
        assert_eq!(posledny_cas(100, 5, 59), (99, 4), "pred 6:00 platí včerajšia noc");
        assert_eq!(posledny_cas(100, 6, 0), (100, 0));
        assert_eq!(posledny_cas(100, 14, 59), (100, 1));
        assert_eq!(posledny_cas(100, 23, 30), (100, 4));
    }

    #[test]
    fn poloha_posledny_riadok() {
        let t = "# miesto\nobec=Iná sirka=48.1 dlzka=17.1\nobec=Nové Mesto nad Váhom sirka=48.76 dlzka=17.83\nzlé\n";
        let p = poloha(t).unwrap();
        assert_eq!((p.obec.as_str(), p.sirka, p.dlzka), ("Nové Mesto nad Váhom", 48.8, 17.8));
        assert!(poloha("obec= sirka=1 dlzka=2").is_none());
        assert!(poloha("obec=X sirka=91 dlzka=2").is_none());
        assert!(adresa(&p).contains("latitude=48.8&longitude=17.8"));
    }

    /// H337: odpoveď TV krabičke z `_poloha.txt` tohto zberača – bez súboru „nič“, pri rovnakom odtlačku prázdna,
    /// po pripísaní nového riadku iný odtlačok a nové miesto; popis bez obce.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn h337_odpoved_krabicke() {
        use sklenik_korene::poloha as kp;
        use sklenik_korene::zber::Sprava;
        let d = std::env::temp_dir().join(format!("orchidea-pocasie-h337-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let ziadost = |o: &str| Sprava::nova().s("ziadost", kp::ZIADOST).s(kp::POLE_ODTLACKU, o);
        // bez súboru: „nič“ – krabička sa dozvie, že miesto domácnosti nie je
        let (b, o) = odpoved_krabicke(&d, &ziadost(""));
        assert_eq!(b, kp::MiestoDomacnosti::default().do_bajtov());
        let (o_nic, popis) = o.unwrap();
        assert_eq!(popis, "bez miesta domácnosti");
        assert!(odpoved_krabicke(&d, &ziadost(&o_nic)).0.is_empty(), "rovnaký odtlačok – prázdna odpoveď");
        std::fs::write(d.join(POLOHA), "obec=Trnava sirka=48.37 dlzka=17.58\n").unwrap();
        let (b, o) = odpoved_krabicke(&d, &ziadost(&o_nic));
        let kp::Odpoved::Nove(m, _) = kp::rozober_odpoved(&b).unwrap() else { panic!("bez miesta") };
        let p = m.poloha.unwrap();
        assert_eq!((p.obec.as_str(), p.sirka, p.dlzka), ("Trnava", 48.4, 17.6));
        let (o1, popis) = o.unwrap();
        assert_eq!(popis, "miesto domácnosti áno");
        assert!(odpoved_krabicke(&d, &ziadost(&o1)).0.is_empty());
        // vlastník pripíše nový riadok – iný odtlačok, celé nové miesto
        let mut f = std::fs::OpenOptions::new().append(true).open(d.join(POLOHA)).unwrap();
        std::io::Write::write_all(&mut f, b"obec=Nitra sirka=48.31 dlzka=18.09\n").unwrap();
        let (b, o) = odpoved_krabicke(&d, &ziadost(&o1));
        assert_ne!(o.unwrap().0, o1);
        assert_eq!(kp::MiestoDomacnosti::z_bajtov(&b).unwrap().poloha.unwrap().obec, "Nitra");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    // WebAssembly v CI (wasmtime) nemá zapisovateľný priečinok – skúška len na skutočnom systéme (CI 46416033215)
    #[cfg_attr(target_family = "wasm", ignore)]
    fn najnovsie_z_priecinka() {
        let d = std::env::temp_dir().join(format!("orchidea-pocasie-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join(PRIECINOK)).unwrap();
        std::fs::write(d.join(PRIECINOK).join("2026-11-29.txt"), "# h\n23:45 teraz teplota=-1\n").unwrap();
        std::fs::write(d.join(PRIECINOK).join("2026-11-30.txt"), "# h\n00:15 teraz teplota=-2\nrozbité\n")
            .unwrap();
        let (den, p) = najnovsie(&d).unwrap();
        assert_eq!((den.as_str(), p.cas.as_str(), p.teraz.teplota), ("2026-11-30", "00:15", Some(-2.0)));
        let _ = std::fs::remove_dir_all(&d);
    }
}
