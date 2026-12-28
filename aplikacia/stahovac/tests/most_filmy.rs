//! **Filmy a seriály cez most** proti skúšobnému serveru na 127.0.0.1: kategórie, zoznam po stranách, hľadanie,
//! radenie, detail, označenia, Na stiahnutie a chyby servera. Heslo, meno účtu ani adresa sa nikdy nevrátia.

#![cfg(not(target_family = "wasm"))]

mod skusobny;

use orchidea_media::json::{self, Json};
use orchidea_stahovac::hostitel::Hostitel;
use orchidea_stahovac::rad::stahovac_siete;
use orchidea_stahovac::riadenie::Prostredie;
use orchidea_stahovac::tajne::UloziskoTajnych;
use skusobny::{HESLO, MENO, Odpoved, Poziadavka, Server, T, sluzba};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// 130 vymyslených filmov: každý desiaty má iný rok, posledný nemá rok ani číslo TMDB.
fn filmy() -> String {
    let v: Vec<String> = (0..130)
        .map(|i| {
            let rok = if i == 129 { String::new() } else { format!(r#""year":"{}","#, 1990 + i / 10) };
            format!(
                r#"{{"stream_id":{},"name":"SK | Lipová ulica {i:03}",{rok}"rating":"{}","added":"{}","container_extension":"mkv","category_id":"10","stream_icon":"http://127.0.0.1:9/{MENO}/{HESLO}/{i}.jpg"}}"#,
                1000 + i,
                i % 11,
                1_700_000_000 + (i * 7) % 130,
            )
        })
        .collect();
    format!("[{}]", v.join(","))
}

struct Skuska {
    h: Hostitel,
    d: PathBuf,
    server: Server,
}

impl Skuska {
    fn nova(meno: &str, obsluha: impl Fn(&Poziadavka, usize) -> Odpoved + Send + Sync + 'static) -> Skuska {
        let d = std::env::temp_dir().join(format!("orchidea-filmy-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let nastavenia =
            format!("priecinok={}\nna_stiahnutie={}\n", d.join("videa").display(), d.join("v").display());
        std::fs::write(d.join("nastavenia.txt"), nastavenia).unwrap();
        let p = Prostredie {
            priecinok: d.clone(),
            ucet: None,
            hodiny: || T,
            pasmo_min: 60,
            uloz_ucet: |_, _| Ok(()),
            stahovac: stahovac_siete(),
            vyber_priecinka: false,
            tajne: UloziskoTajnych { uloz: |_, _, _| Ok(()), nacitaj: |_, _| None, zmaz: |_, _| Ok(()) },
            ucty: skusobny::ulozisko_uctov(),
            verejne: skusobny::bez_stranok(),
        };
        let s = Skuska {
            h: Hostitel::spusti(p, None, |_| {}, |_| {}).unwrap(),
            d,
            server: Server::spusti(obsluha),
        };
        assert!(
            s.prikaz(r#"{"prikaz":"vod_kategorie","druh":"film"}"#).kluc("chyba").is_some(),
            "bez účtu nič"
        );
        s.ok(&format!(
            r#"{{"prikaz":"prihlas","server":"{}","meno":"{MENO}","heslo":"{HESLO}"}}"#,
            s.server.adresa()
        ));
        s.cakaj(r#"{"prikaz":"stav"}"#, |o| ano(o, "stanice"));
        s
    }

    fn prikaz(&self, t: &str) -> Json {
        let o = self.h.prikaz(t.into());
        assert!(!o.contains(HESLO) && !o.contains(MENO) && !o.contains("http"), "tajný údaj po {t}: {o}");
        json::rozober(o.as_bytes()).unwrap()
    }

    fn ok(&self, t: &str) -> Json {
        let o = self.prikaz(t);
        assert!(o.kluc("chyba").is_none(), "{t}: {}", o.zapis());
        o.kluc("ok").cloned().unwrap()
    }

    fn cakaj(&self, t: &str, f: impl Fn(&Json) -> bool) -> Json {
        let od = Instant::now();
        loop {
            let o = self.ok(t);
            if f(&o) {
                return o;
            }
            assert!(od.elapsed() < Duration::from_secs(20), "{t}: {}", o.zapis());
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Príkaz filmov, kým sa nedočíta.
    fn hotovo(&self, t: &str) -> Json {
        self.cakaj(t, |o| text(o, "stav") == "hotovo")
    }

    fn poziadaviek(&self, akcia: &str) -> usize {
        self.server.zaznam.lock().unwrap().iter().filter(|p| p.akcia() == Some(akcia)).count()
    }
}

fn ano(j: &Json, k: &str) -> bool {
    j.kluc(k).and_then(Json::logicka).unwrap_or(false)
}

fn text(j: &Json, k: &str) -> String {
    j.kluc(k).and_then(Json::text).unwrap_or_default()
}

fn cislo(j: &Json, k: &str) -> Option<u64> {
    j.kluc(k).and_then(Json::cele)
}

fn pole<'a>(j: &'a Json, k: &str) -> Vec<&'a Json> {
    j.kluc(k).unwrap().prvky()
}

fn nazvy(j: &Json) -> Vec<String> {
    pole(j, "polozky").into_iter().map(|p| text(p, "nazov")).collect()
}

fn zoznam(ostatne: &str) -> String {
    format!(r#"{{"prikaz":"vod_zoznam","druh":"film"{ostatne}}}"#)
}

#[test]
fn filmy_po_stranach() {
    let s = Skuska::nova("strany", |p, n| match p.akcia() {
        Some("get_vod_streams") => Odpoved::json(&filmy()),
        _ => sluzba(p, n),
    });
    let kategorie = r#"{"prikaz":"vod_kategorie","druh":"film"}"#;
    let k = s.hotovo(kategorie);
    let mena: Vec<_> = pole(&k, "kategorie").iter().map(|k| (text(k, "id"), text(k, "meno"))).collect();
    assert_eq!(mena[0], ("10".into(), "Vymyslené filmy".into()));
    assert!(pole(&k, "kategorie")[0].kluc("pocet").is_some_and(|p| p.cele().is_none()), "počet ešte nevie");

    // prvá, druhá a posledná strana; za koncom nič
    let o = s.hotovo(&zoznam(r#","kategoria":"10""#));
    assert_eq!((cislo(&o, "celkom"), nazvy(&o).len()), (Some(130), 60));
    // značka poskytovateľa v názve nie je, celé meno však ostáva dostupné
    assert_eq!(nazvy(&o)[0], "Lipová ulica 000");
    assert_eq!(text(pole(&o, "polozky")[0], "meno_sluzby"), "SK | Lipová ulica 000");
    let o = s.ok(&zoznam(r#","kategoria":"10","od":120,"pocet":60"#));
    assert_eq!((nazvy(&o).len(), nazvy(&o)[0].as_str()), (10, "Lipová ulica 120"));
    assert!(nazvy(&s.ok(&zoznam(r#","kategoria":"10","od":500"#))).is_empty());
    assert_eq!(nazvy(&s.ok(&zoznam(r#","kategoria":"10","pocet":100000"#))).len(), 60, "najviac 60 naraz");
    assert_eq!(cislo(pole(&s.ok(kategorie), "kategorie")[0], "pocet"), Some(130));
    assert_eq!(s.poziadaviek("get_vod_streams"), 1, "ďalšie strany sú z pamäte");

    // hľadanie bez diakritiky, slová v ľubovoľnom poradí
    let o = s.ok(&zoznam(r#","kategoria":"10","hladat":"07 LIPOVA""#));
    assert_eq!(cislo(&o, "celkom"), Some(12), "007, 107 a 070–079");
    assert_eq!(cislo(&s.ok(&zoznam(r#","kategoria":"10","hladat":"nič také""#)), "celkom"), Some(0));

    // radenie
    let prvy = |r: &str| nazvy(&s.ok(&zoznam(&format!(r#","kategoria":"10","radenie":"{r}""#))))[0].clone();
    assert_eq!(prvy("nazov"), "Lipová ulica 000");
    assert_eq!(prvy("rok"), "Lipová ulica 120");
    assert_eq!(prvy("hodnotenie"), "Lipová ulica 010");
    let najnovsi = (0..130).max_by_key(|i| (i * 7) % 130).unwrap();
    assert_eq!(prvy("nove"), format!("Lipová ulica {najnovsi:03}"));

    // adresa plagátu s menom a heslom sa zahodila
    assert!(!ano(pole(&s.ok(&zoznam(r#","kategoria":"10""#)), "polozky")[0], "plagat"));
    assert_eq!(s.ok(r#"{"prikaz":"plagaty","kluce":["f1000","s1","zle"]}"#).zapis(), "{}");
    let _ = std::fs::remove_dir_all(&s.d);
}

#[test]
fn oznacenia_ostanu() {
    let s = Skuska::nova("oznacenia", |p, n| match p.akcia() {
        Some("get_vod_streams") => Odpoved::json(&filmy()),
        _ => sluzba(p, n),
    });
    let oznac = |kluc: &str, co: &str, ano: bool| {
        s.prikaz(&format!(r#"{{"prikaz":"vod_oznac","kluc":"{kluc}","co":"{co}","ano":{ano}}}"#))
    };
    s.hotovo(&zoznam(""));
    let kategoria = |k: &str| nazvy(&s.hotovo(&zoznam(&format!(r#","kategoria":"{k}""#))));
    assert!(kategoria("@oblubene").is_empty() && kategoria("@chcem").is_empty());
    for (k, co) in [("f1005", "oblubene"), ("f1002", "oblubene"), ("f1007", "chcem"), ("f1007", "pozrete")] {
        assert!(oznac(k, co, true).kluc("chyba").is_none(), "{k} {co}");
    }
    assert_eq!(kategoria("@oblubene"), ["Lipová ulica 002", "Lipová ulica 005"], "naposledy pridané prvé");
    assert_eq!(kategoria("@chcem"), ["Lipová ulica 007"]);
    let siedmy = |s: &Skuska| {
        let o = s.ok(&zoznam(r#","hladat":"007""#));
        let p = pole(&o, "polozky")[0];
        (ano(p, "pozrete"), ano(p, "chcem"), ano(p, "oblubene"))
    };
    assert_eq!(siedmy(&s), (true, true, false));
    // hodiny skúšky stoja, zrušenie musí platiť aj v tej istej sekunde
    oznac("f1007", "pozrete", false);
    oznac("f1007", "chcem", false);
    assert_eq!(siedmy(&s), (false, false, false));
    oznac("f1002", "oblubene", false);
    assert_eq!(kategoria("@oblubene"), ["Lipová ulica 005"]);

    // titul bez roka a čísla sa označiť nedá a človek sa dozvie prečo; do Obľúbených ísť môže
    assert!(text(&oznac("f1129", "pozrete", true), "chyba").contains("rok"));
    assert!(oznac("f1129", "oblubene", true).kluc("chyba").is_none());
    for zle in ["", "f", "x5", "f99999", "ľ1", "d77", "r77.x"] {
        assert!(oznac(zle, "pozrete", true).kluc("chyba").is_some(), "{zle}");
    }
    assert!(oznac("f1005", "ine", true).kluc("chyba").is_some());
    let _ = std::fs::remove_dir_all(&s.d);
}

#[test]
fn serial_a_na_stiahnutie() {
    let s = Skuska::nova("serial", sluzba);
    let detail = |k: &str| s.hotovo(&format!(r#"{{"prikaz":"vod_detail","kluc":"{k}"}}"#));
    let stiahni = |k: &str| s.prikaz(&format!(r#"{{"prikaz":"vod_stiahni","kluc":"{k}"}}"#));
    s.hotovo(r#"{"prikaz":"vod_zoznam","druh":"serial"}"#);
    // diely pozná až po otvorení
    assert!(text(&stiahni("d77.9001"), "chyba").contains("otvor"));
    let d = detail("s77");
    assert_eq!((text(&d, "nazov"), pole(&d, "serie").len()), ("Skúšobný seriál".into(), 2));
    let diely = |d: &Json, i: usize| -> Vec<Json> {
        pole(pole(d, "serie")[i], "diely").into_iter().cloned().collect()
    };
    assert_eq!(text(&diely(&d, 0)[1], "nazov"), "Druhý");
    assert_eq!(s.poziadaviek("get_series_info"), 1);

    // séria, ten istý diel druhýkrát, zvyšok seriálu
    let pridane = |k: &str| stiahni(k).kluc("ok").and_then(Json::cele);
    assert_eq!(pridane("r77.1"), Some(2));
    assert_eq!(pridane("d77.9001"), Some(0));
    assert_eq!(pridane("s77"), Some(1));
    let d = detail("s77");
    assert!(diely(&d, 0).iter().chain(&diely(&d, 1)).all(|x| ano(x, "v_rade")));
    let navrh = s.ok(r#"{"prikaz":"stahovanie"}"#);
    assert_eq!((pole(&navrh, "navrh").len(), pole(&navrh, "ulohy").len()), (3, 0), "samo sa nič nesťahuje");

    // diel a celá séria sa označia zvlášť, celý seriál platí pre všetky diely
    let oznac = |kluc: &str, ano: bool| {
        s.ok(&format!(r#"{{"prikaz":"vod_oznac","kluc":"{kluc}","co":"pozrete","ano":{ano}}}"#))
    };
    let pozrete = || -> Vec<bool> {
        let d = detail("s77");
        diely(&d, 0).iter().chain(&diely(&d, 1)).map(|x| ano(x, "pozrete")).collect()
    };
    oznac("d77.9002", true);
    assert_eq!(pozrete(), [false, true, false]);
    oznac("r77.1", true);
    assert_eq!(pozrete(), [true, true, false]);
    oznac("s77", true);
    oznac("d77.9001", false);
    assert_eq!(pozrete(), [false, true, true]);
    assert!(ano(&detail("s77"), "pozrete"));

    // film z detailu
    s.hotovo(&zoznam(""));
    let f = detail("f501");
    assert_eq!((cislo(&f, "rok"), cislo(&f, "dlzka_min"), ano(&f, "v_rade")), (Some(2001), Some(90), false));
    assert_eq!(pridane("f501"), Some(1));
    assert!(ano(&detail("f501"), "v_rade"));
    let _ = std::fs::remove_dir_all(&s.d);
}

#[test]
fn chyba_servera_sa_neopakuje_sama() {
    let pokazeny = Arc::new(AtomicBool::new(true));
    let p2 = pokazeny.clone();
    let s = Skuska::nova("chyba", move |p, n| match p.akcia() {
        Some(a) if p2.load(Ordering::SeqCst) && (a.contains("vod") || a.contains("series")) => {
            Odpoved { stav: 500, ..Odpoved::default() }
        }
        _ => sluzba(p, n),
    });
    let kategorie = r#"{"prikaz":"vod_kategorie","druh":"film""#;
    for (zaciatok, akcia) in [
        (kategorie.to_string(), "get_vod_categories"),
        (r#"{"prikaz":"vod_zoznam","druh":"film""#.into(), "get_vod_streams"),
        (r#"{"prikaz":"vod_detail","kluc":"s77""#.into(), "get_series_info"),
    ] {
        pokazeny.store(true, Ordering::SeqCst);
        let bez = format!("{zaciatok}}}");
        let o = s.cakaj(&bez, |o| text(o, "stav") == "chyba");
        assert!(!text(&o, "chyba").is_empty());
        let n = s.poziadaviek(akcia);
        for _ in 0..5 {
            assert_eq!(text(&s.ok(&bez), "stav"), "chyba");
        }
        assert_eq!(s.poziadaviek(akcia), n, "{akcia}: server sa sám znova nepýta");
        pokazeny.store(false, Ordering::SeqCst);
        assert_eq!(text(&s.ok(&format!(r#"{zaciatok},"znova":true}}"#)), "stav"), "nacitava");
        s.hotovo(&bez);
    }
    let _ = std::fs::remove_dir_all(&s.d);
}
