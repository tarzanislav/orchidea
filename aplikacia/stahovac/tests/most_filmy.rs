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

/// 130 vymyslených filmov: každých desať má iný rok, posledný nemá rok ani číslo TMDB. Každý desiaty je v kategórii 11.
fn filmy() -> String {
    let v: Vec<String> = (0..130)
        .map(|i| {
            let rok = if i == 129 { String::new() } else { format!(r#""year":"{}","#, 1990 + i / 10) };
            format!(
                r#"{{"stream_id":{},"name":"SK | Lipová ulica {i:03}",{rok}"rating":"{}","added":"{}","container_extension":"mkv","category_id":"{}","stream_icon":"http://127.0.0.1:9/{MENO}/{HESLO}/{i}.jpg"}}"#,
                1000 + i,
                i % 11,
                1_700_000_000 + (i * 7) % 130,
                10 + i32::from(i % 10 == 9),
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
            testovaci: false,
        };
        let s = Skuska {
            h: Hostitel::spusti(p, skusobny::bez_prepnutia(), None, |_| {}, |_| {}).unwrap(),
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
        self.cakaj(t, |o| o.kluc("nacitava").is_some() && !ano(o, "nacitava"))
    }

    /// Príkaz filmov, kým neskončí chybou.
    fn chyba(&self, t: &str) -> String {
        let od = Instant::now();
        loop {
            let o = self.prikaz(t);
            if o.kluc("chyba").is_some() {
                return text(&o, "chyba");
            }
            assert!(od.elapsed() < Duration::from_secs(20), "{t}: {}", o.zapis());
            std::thread::sleep(Duration::from_millis(20));
        }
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
    // rozhranie ukáže karty Filmy a Seriály, len keď ich účet má
    s.cakaj(r#"{"prikaz":"stav"}"#, |o| ano(o, "vod"));
    let k = s.hotovo(kategorie);
    let mena: Vec<_> = pole(&k, "kategorie").iter().map(|k| (text(k, "id"), text(k, "meno"))).collect();
    assert_eq!(mena, [("10".into(), "Vymyslené filmy".into()), ("11".to_string(), "Druhá".to_string())]);
    assert!(pole(&k, "kategorie")[0].kluc("pocet").is_some_and(|p| p.cele().is_none()), "počet ešte nevie");

    // príkaz nečaká na server
    let o = s.ok(&zoznam(""));
    assert!(ano(&o, "nacitava") && nazvy(&o).is_empty());
    // prvá, druhá a posledná strana; za koncom nič
    let o = s.hotovo(&zoznam(""));
    assert_eq!((cislo(&o, "celkom"), nazvy(&o).len()), (Some(130), 60));
    assert_eq!(nazvy(&o)[0], "Lipová ulica 000", "značka poskytovateľa v názve nie je");
    let o = s.ok(&zoznam(r#","od":120,"pocet":60"#));
    assert_eq!((nazvy(&o).len(), nazvy(&o)[0].as_str()), (10, "Lipová ulica 120"));
    assert!(nazvy(&s.ok(&zoznam(r#","od":500"#))).is_empty());
    assert_eq!(nazvy(&s.ok(&zoznam(r#","pocet":100000"#))).len(), 60, "najviac 60 naraz");

    // kategórie aj počty sú z toho istého zoznamu, servera sa už nepýta
    let k = s.ok(kategorie);
    let pocty: Vec<_> = pole(&k, "kategorie").iter().map(|k| cislo(k, "pocet")).collect();
    assert_eq!((cislo(&k, "vsetky"), pocty), (Some(130), vec![Some(117), Some(13)]));
    let o = s.ok(&zoznam(r#","kategoria":"11""#));
    assert_eq!((cislo(&o, "celkom"), nazvy(&o)[1].as_str()), (Some(13), "Lipová ulica 019"));
    assert_eq!(cislo(&s.ok(&zoznam(r#","kategoria":"nie je""#)), "celkom"), Some(0));
    assert_eq!(s.poziadaviek("get_vod_streams"), 1);

    // hľadanie bez diakritiky, slová v ľubovoľnom poradí
    assert_eq!(cislo(&s.ok(&zoznam(r#","hladat":"07 LIPOVA""#)), "celkom"), Some(12), "007, 107, 070–079");
    assert_eq!(cislo(&s.ok(&zoznam(r#","hladat":"nič také""#)), "celkom"), Some(0));

    // radenie
    let prvy = |r: &str| nazvy(&s.ok(&zoznam(&format!(r#","radenie":"{r}""#))))[0].clone();
    assert_eq!(prvy("nazov"), "Lipová ulica 000");
    assert_eq!(prvy("rok"), "Lipová ulica 120");
    assert_eq!(prvy("hodnotenie"), "Lipová ulica 010");
    let najnovsi = (0..130).max_by_key(|i| (i * 7) % 130).unwrap();
    assert_eq!(prvy("pridane"), format!("Lipová ulica {najnovsi:03}"));
    let najstarsi = (0..130).min_by_key(|i| (i * 7) % 130).unwrap();
    assert_eq!(prvy("pridane-"), format!("Lipová ulica {najstarsi:03}"));
    assert_eq!(prvy("nazov-"), "Lipová ulica 129");
    assert_ne!(prvy("rok-"), prvy("rok"));
    assert_ne!(prvy("hodnotenie-"), prvy("hodnotenie"));
    let o = s.ok(&zoznam(r#","radenie":"nazov""#));
    assert_eq!(o.kluc("pismena").map(Json::zapis).as_deref(), Some(r#"[["L",0]]"#));

    // adresa plagátu s menom a heslom sa zahodila
    assert!(!ano(pole(&s.ok(&zoznam("")), "polozky")[0], "plagat"));
    assert_eq!(s.ok(r#"{"prikaz":"plagaty","kluce":["f1000","s1","zle"]}"#).zapis(), "{}");
    let _ = std::fs::remove_dir_all(&s.d);
}

#[test]
fn sluzba_bez_celeho_zoznamu() {
    // celý zoznam odmietne, zoznam kategórie dá
    let s = Skuska::nova("kategoria", |p, n| match p.akcia() {
        Some("get_vod_streams") if !p.otazka.contains_key("category_id") => {
            Odpoved { stav: 500, ..Odpoved::default() }
        }
        Some("get_vod_streams") => Odpoved::json(&filmy()),
        _ => sluzba(p, n),
    });
    assert!(!s.chyba(&zoznam("")).is_empty());
    let o = s.hotovo(&zoznam(r#","kategoria":"10""#));
    assert_eq!(cislo(&o, "celkom"), Some(130), "čo služba do kategórie dala, to platí");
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
    let moje = |k: &str| nazvy(&s.hotovo(&zoznam(&format!(r#","kategoria":null,"moje":"{k}""#))));
    let pocty = || {
        let k = s.ok(r#"{"prikaz":"vod_kategorie","druh":"film"}"#);
        (cislo(&k, "oblubene").unwrap(), cislo(&k, "chcem").unwrap(), cislo(&k, "rozpozerane").unwrap())
    };
    assert_eq!(pocty(), (0, 0, 0));
    for (k, co) in [("f1005", "oblubene"), ("f1002", "oblubene"), ("f1007", "chcem"), ("f1007", "pozrete")] {
        assert!(oznac(k, co, true).kluc("chyba").is_none(), "{k} {co}");
    }
    assert_eq!(moje("oblubene").len(), 2);
    assert_eq!(moje("chcem"), ["Lipová ulica 007"]);
    assert!(moje("rozpozerane").is_empty());
    assert_eq!(pocty(), (2, 1, 0));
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
    assert_eq!(moje("oblubene"), ["Lipová ulica 005"]);
    assert_eq!(pocty(), (1, 0, 0));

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
    let stiahni =
        |k: &str, ano: bool| s.prikaz(&format!(r#"{{"prikaz":"vod_stiahni","kluc":"{k}","ano":{ano}}}"#));
    s.hotovo(r#"{"prikaz":"vod_zoznam","druh":"serial"}"#);
    // diely pozná až po otvorení
    assert!(text(&stiahni("d77.9001", true), "chyba").contains("otvor"));
    let d = detail("s77");
    assert_eq!((text(&d, "nazov"), pole(&d, "serie").len()), ("Skúšobný seriál".into(), 2));
    let diely =
        |d: &Json| -> Vec<Json> { pole(d, "serie").iter().flat_map(|s| pole(s, "diely")).cloned().collect() };
    assert_eq!((text(&diely(&d)[1], "nazov"), cislo(&diely(&d)[1], "cislo")), ("Druhý".into(), Some(2)));
    assert_eq!(s.poziadaviek("get_series_info"), 1);

    // séria, ten istý diel druhýkrát, zvyšok seriálu
    let pridane = |k: &str| stiahni(k, true).kluc("ok").and_then(Json::cele);
    let stavy = || diely(&detail("s77")).iter().map(|x| text(x, "stav")).collect::<Vec<_>>();
    assert_eq!(pridane("r77.1"), Some(2));
    assert_eq!(stavy(), ["front", "front", "nic"]);
    assert_eq!(pridane("d77.9001"), Some(0));
    assert_eq!(pridane("s77"), Some(1));
    let navrh = s.ok(r#"{"prikaz":"stahovanie"}"#);
    assert_eq!((pole(&navrh, "navrh").len(), pole(&navrh, "ulohy").len()), (3, 0), "samo sa nič nesťahuje");
    // odobratie dielu a série
    stiahni("d77.9003", false);
    assert_eq!(stavy(), ["front", "front", "nic"]);
    stiahni("r77.1", false);
    assert_eq!(stavy(), ["nic", "nic", "nic"]);

    // diel a celá séria sa označia zvlášť, celý seriál platí pre všetky diely
    let oznac = |kluc: &str, ano: bool| {
        s.ok(&format!(r#"{{"prikaz":"vod_oznac","kluc":"{kluc}","co":"pozrete","ano":{ano}}}"#))
    };
    let pozrete = || diely(&detail("s77")).iter().map(|x| ano(x, "pozrete")).collect::<Vec<_>>();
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
    assert_eq!(
        (cislo(&f, "rok"), cislo(&f, "dlzka_s"), text(&f, "stav")),
        (Some(2001), Some(5400), "nic".into())
    );
    assert!(pole(&f, "herci").is_empty() && pole(&f, "serie").is_empty());
    assert_eq!(pridane("f501"), Some(1));
    assert_eq!(text(&detail("f501"), "stav"), "front");
    stiahni("f501", false);
    assert_eq!(text(&detail("f501"), "stav"), "nic");
    let _ = std::fs::remove_dir_all(&s.d);
}

#[test]
fn obrazky_sa_pytaju_raz() {
    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 1, 2, 3];
    // obrázky sú na tom istom vymyslenom serveri, adresu dostane až po spustení
    let port = Arc::new(std::sync::atomic::AtomicU16::new(0));
    let p2 = port.clone();
    let s = Skuska::nova("obrazky", move |p, n| {
        let a = format!("http://127.0.0.1:{}", p2.load(Ordering::SeqCst));
        match (p.akcia(), p.cesta.as_str()) {
            (Some("get_vod_streams"), _) => Odpoved::json(&format!(
                r#"[{{"stream_id":1,"name":"Prvý","year":"2001","stream_icon":"{a}/plagat.png"}},{{"stream_id":2,"name":"Druhý","year":"2002","stream_icon":"{a}/nie-je.png"}}]"#
            )),
            (Some("get_vod_info"), _) => Odpoved::json(&format!(
                r#"{{"info":{{"cast":"Adam Nikto, Eva Lipová","country":"Slovensko","o_name":"First","backdrop_path":["{a}/pozadie.png"]}},"movie_data":{{"stream_id":1,"name":"Prvý","year":"2001"}}}}"#
            )),
            (_, "/plagat.png" | "/pozadie.png") => {
                Odpoved { stav: 200, telo: PNG.into(), ..Odpoved::default() }
            }
            (_, c) if c.ends_with(".png") => Odpoved { stav: 404, ..Odpoved::default() },
            _ => sluzba(p, n),
        }
    });
    port.store(s.server.adresa().rsplit(':').next().unwrap().parse().unwrap(), Ordering::SeqCst);
    s.hotovo(&zoznam(""));
    let plagaty = r#"{"prikaz":"plagaty","kluce":["f1","f2"]}"#;
    let o = s.cakaj(plagaty, |o| o.kluc("f1").is_some());
    assert!(text(&o, "f1").starts_with("data:image/png;base64,") && o.kluc("f2").is_none());
    let pozadie = r#"{"prikaz":"vod_pozadie","kluc":"f1"}"#;
    assert!(s.ok(pozadie).kluc("obrazok").is_some_and(|o| o.text().is_none()), "detail ešte nepozná");
    let d = s.hotovo(r#"{"prikaz":"vod_detail","kluc":"f1"}"#);
    assert_eq!(
        (text(&d, "povodny"), text(&d, "krajina"), pole(&d, "herci").len()),
        ("First".into(), "Slovensko".into(), 2)
    );
    assert!(ano(&d, "pozadie") && ano(&d, "plagat"));
    s.ok(pozadie);
    // nový zoznam plagátov pozadie otvoreného detailu nezahodí
    s.ok(plagaty);
    let o = s.hotovo(pozadie);
    assert!(text(&o, "obrazok").starts_with("data:image/png"));
    for _ in 0..5 {
        s.ok(plagaty);
        std::thread::sleep(Duration::from_millis(30));
    }
    let kolko = |c: &str| s.server.zaznam.lock().unwrap().iter().filter(|p| p.cesta == c).count();
    assert_eq!((kolko("/plagat.png"), kolko("/nie-je.png"), kolko("/pozadie.png")), (1, 1, 1));

    // karta vo fronte bez kľúča TMDB: čo o filme vie zoznam zo servera, s tým istým plagátom
    s.ok(r#"{"prikaz":"vod_stiahni","kluc":"f1"}"#);
    let o = s.ok(r#"{"prikaz":"stahovanie"}"#);
    let k = pole(&o, "navrh")[0].kluc("karta").unwrap().clone();
    assert!(cislo(&k, "rok") == Some(2001) && ano(&k, "plagat"), "{}", k.zapis());
    let o = s.ok(r#"{"prikaz":"karty_obrazky","kluce":["vod:film:1","vod:film:2"]}"#);
    assert!(text(&o, "vod:film:1").starts_with("data:image/png"), "{}", o.zapis());
    assert_eq!(kolko("/plagat.png"), 1);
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
    // karty ostanú, chybu ukáže stránka s tlačidlom Skúsiť znova
    s.cakaj(r#"{"prikaz":"stav"}"#, |o| ano(o, "vod"));
    let kategorie = r#"{"prikaz":"vod_kategorie","druh":"film"}"#;
    assert!(pole(&s.hotovo(kategorie), "kategorie").is_empty());
    let n = s.poziadaviek("get_vod_categories");
    s.hotovo(kategorie);
    assert_eq!(s.poziadaviek("get_vod_categories"), n);
    for (zaciatok, akcia) in [
        (r#"{"prikaz":"vod_zoznam","druh":"film""#, "get_vod_streams"),
        (r#"{"prikaz":"vod_detail","kluc":"s77""#, "get_series_info"),
    ] {
        pokazeny.store(true, Ordering::SeqCst);
        let bez = format!("{zaciatok}}}");
        assert!(!s.chyba(&bez).is_empty());
        let n = s.poziadaviek(akcia);
        for _ in 0..5 {
            assert!(!s.chyba(&bez).is_empty());
        }
        assert_eq!(s.poziadaviek(akcia), n, "{akcia}: server sa sám znova nepýta");
        pokazeny.store(false, Ordering::SeqCst);
        assert!(ano(&s.ok(&format!(r#"{zaciatok},"znova":true}}"#)), "nacitava"));
        s.hotovo(&bez);
    }
    let k = s.cakaj(r#"{"prikaz":"vod_kategorie","druh":"film","znova":true}"#, |o| {
        !pole(o, "kategorie").is_empty()
    });
    assert!(!ano(&k, "nacitava"));
    let _ = std::fs::remove_dir_all(&s.d);
}

#[test]
fn co_prave_bezi() {
    let s = Skuska::nova("bezi", |p, n| match p.akcia() {
        Some("get_short_epg") if p.otazka["stream_id"] == "42" => Odpoved::json(&format!(
            r#"{{"epg_listings":[{{"title":"Teraz","start_timestamp":"{}","stop_timestamp":"{}"}},{{"title":"Potom","start_timestamp":"{}","stop_timestamp":"{}"}}]}}"#,
            T - 600,
            T + 600,
            T + 600,
            T + 4200
        )),
        Some("get_short_epg") => Odpoved::json(r#"{"epg_listings":[]}"#),
        _ => sluzba(p, n),
    });
    let st = s.ok(r#"{"prikaz":"stanice"}"#);
    let kluce: Vec<String> =
        pole(&st, "stanice").iter().map(|x| format!(r#""{}""#, text(x, "kluc"))).collect();
    assert!(kluce.len() > 1);
    let t = format!(r#"{{"prikaz":"prave_bezi","stanice":[{},"neznáma"]}}"#, kluce.join(","));
    assert!(pole(&s.ok(&t), "stanice").iter().all(|x| ano(x, "nacitava")), "príkaz na server nečaká");
    let o = s.cakaj(&t, |o| pole(o, "stanice").iter().all(|x| !ano(x, "nacitava")));
    let v = pole(&o, "stanice");
    assert_eq!(v.len(), kluce.len());
    let bezi = v.iter().find(|x| x.kluc("teraz").is_some_and(|t| t.kluc("nazov").is_some())).unwrap();
    assert_eq!(text(bezi.kluc("teraz").unwrap(), "nazov"), "Teraz");
    assert_eq!(text(bezi.kluc("dalej").unwrap(), "nazov"), "Potom");
    assert_eq!(v.iter().filter(|x| text(x.kluc("teraz").unwrap(), "nazov").is_empty()).count(), v.len() - 1);
    for _ in 0..5 {
        s.ok(&t);
    }
    assert_eq!(s.poziadaviek("get_short_epg"), kluce.len(), "každá stanica raz");
    let _ = std::fs::remove_dir_all(&s.d);
}

#[test]
fn na_zhliadnutie() {
    let s = Skuska::nova("zhliadnutie", sluzba);
    let st = text(pole(&s.ok(r#"{"prikaz":"stanice"}"#), "stanice")[0], "kluc");
    let program = |den: i64| {
        let t = format!(r#"{{"prikaz":"program","stanice":["{st}"],"den":{den}}}"#);
        s.cakaj(&t, |o| pole(o, "stanice")[0].kluc("relacie").is_some_and(|r| matches!(r, Json::Pole(_))))
    };
    let relacie = |den: i64| -> Vec<(i64, String, bool)> {
        let o = program(den);
        let v = pole(pole(&o, "stanice")[0], "relacie");
        v.iter().map(|r| (cislo(r, "od").unwrap() as i64, text(r, "nazov"), ano(r, "zhliadnut"))).collect()
    };
    let (den, r) = [-1, 0].into_iter().map(|d| (d, relacie(d))).find(|x| !x.1.is_empty()).unwrap();
    let zhliadnut = |od: i64, ano: bool| {
        s.prikaz(&format!(r#"{{"prikaz":"zhliadnut","stanica":"{st}","od":{od},"ano":{ano}}}"#))
    };
    let zoznam = || {
        let o = s.ok(r#"{"prikaz":"na_zhliadnutie"}"#);
        pole(&o, "polozky").iter().map(|p| (text(p, "nazov"), text(p, "kedy"))).collect::<Vec<_>>()
    };
    assert!(zoznam().is_empty());
    assert!(zhliadnut(r[0].0, true).kluc("chyba").is_none());
    zhliadnut(r[0].0, true);
    assert_eq!(zoznam(), [(r[0].1.clone(), "archiv".to_string())], "raz, a dá sa prehrať z archívu");
    assert!(relacie(den)[0].2);
    // nič sa nesťahuje ani nečaká na stiahnutie
    let stav = s.ok(r#"{"prikaz":"stav"}"#);
    assert_eq!(
        (cislo(&stav, "zhliadnutie"), cislo(&stav, "navrh"), cislo(&stav, "v_rade")),
        (Some(1), Some(0), Some(0))
    );
    assert!(s.d.join("na-zhliadnutie.json").is_file());
    assert!(zhliadnut(123, true).kluc("chyba").is_some(), "neznáma relácia");
    zhliadnut(r[0].0, false);
    assert!(zoznam().is_empty() && !relacie(den)[0].2);
    let _ = std::fs::remove_dir_all(&s.d);
}
