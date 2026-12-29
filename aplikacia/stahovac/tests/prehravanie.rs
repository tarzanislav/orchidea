//! **Zdroje pre prehrávač** proti skúšobnému serveru na 127.0.0.1: film a diel z IPTV, stiahnutý súbor, prednosť pred
//! sťahovaním z toho istého účtu, zapamätané miesto a chyby servera.

#![cfg(not(target_family = "wasm"))]

mod skusobny;

use lyra_stiahnutie::{DruhMkv, PopisStopy, VolbyMkv, ZapisovacMkv};
use orchidea_media::json::{self, Json};
use orchidea_media::kontajner::{Kontajner, Posun, otvor};
use orchidea_media::{Limity, PametovyZdroj, SuborovyZdroj};
use orchidea_stahovac::hostitel::Hostitel;
use orchidea_stahovac::prehravanie::{Chvila, Dielo, Zdroj};
use orchidea_stahovac::rad::stahovac_siete;
use orchidea_stahovac::riadenie::Prostredie;
use orchidea_stahovac::tajne::UloziskoTajnych;
use skusobny::{HESLO, MENO, Odpoved, Poziadavka, Server, T, sluzba};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

const DLZKA_S: i64 = 120;
const OTVOR_FILM: &str = r#"{"druh":"film","kluc":"f1001"}"#;

/// Dve minúty vymysleného filmu, vyše 4 MB: číta sa po častiach.
fn mkv() -> &'static [u8] {
    static MKV: OnceLock<Vec<u8>> = OnceLock::new();
    MKV.get_or_init(|| {
        let mut v = PopisStopy::novy(DruhMkv::Video, "V_MPEG4/ISO/AVC");
        v.privatne = vec![1, 0x64, 0, 0x28, 0xFF, 0xE1, 0, 4, 0x67, 0x64, 0, 0x28, 1, 0, 3, 0x68, 0xEE, 0x3C];
        (v.sirka, v.vyska, v.predvolene_trvanie_ns) = (Some(320), Some(240), Some(40_000_000));
        let volby = VolbyMkv { zrno_uid: 77, ..VolbyMkv::default() };
        let mut z = ZapisovacMkv::novy(Cursor::new(Vec::new()), volby, vec![v]).unwrap();
        for i in 0..DLZKA_S * 25 {
            let kluc = i % 50 == 0;
            let mut b = vec![(i % 251) as u8; 1500];
            b[..5].copy_from_slice(&[0, 0, 5, 220, if kluc { 0x65 } else { 0x41 }]);
            z.zapis_blok(0, i * 40, None, kluc, &b).unwrap();
        }
        z.dokonci().unwrap().into_inner()
    })
}

fn filmy() -> String {
    let film = |id: u32, meno: &str, rok: &str| {
        format!(
            r#"{{"stream_id":{id},"name":"SK | {meno}",{rok}"container_extension":"mkv","category_id":"10"}}"#
        )
    };
    let v = [
        film(1001, "Lipová ulica", r#""year":"1999","#),
        film(1002, "Javorová ulica", r#""year":"2005","#),
        film(1003, "Zmazaný film", ""),
        film(1004, "Obsadený účet", ""),
        film(1005, "Nie je film", ""),
    ];
    format!("[{}]", v.join(","))
}

/// Súbor od pozície podľa poľa `Range`.
fn po_castiach(p: &Poziadavka, d: &[u8]) -> Odpoved {
    let Some(r) = p.range.as_deref().and_then(|r| r.strip_prefix("bytes=")) else {
        return Odpoved { stav: 200, telo: d.to_vec(), ..Odpoved::default() };
    };
    let (od, po) = r.split_once('-').unwrap();
    let od: usize = od.parse().unwrap();
    let po = po.parse().unwrap_or(d.len() - 1).min(d.len() - 1);
    Odpoved { stav: 206, telo: d[od..=po].to_vec(), ..Odpoved::default() }
        .s("Content-Range", &format!("bytes {od}-{po}/{}", d.len()))
}

struct Skuska {
    h: Hostitel,
    d: PathBuf,
    server: Server,
    /// server film 1002 začne posielať, až keď sa to vypne
    zdrzat: Arc<AtomicBool>,
}

fn spusti(d: &Path) -> Hostitel {
    let p = Prostredie {
        priecinok: d.into(),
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
    Hostitel::spusti(p, None, |_| {}, |_| {}).unwrap()
}

impl Skuska {
    fn nova(meno: &str) -> Skuska {
        let d = std::env::temp_dir().join(format!("orchidea-prehravanie-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let nastavenia =
            format!("priecinok={}\nna_stiahnutie={}\n", d.join("videa").display(), d.join("v").display());
        std::fs::write(d.join("nastavenia.txt"), nastavenia).unwrap();
        let zdrzat = Arc::new(AtomicBool::new(false));
        let z = zdrzat.clone();
        let server = Server::spusti(move |p, n| match p.cesta.rsplit('/').next().unwrap_or_default() {
            "1002.mkv" => {
                while z.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(5));
                }
                po_castiach(p, mkv())
            }
            "1001.mkv" | "9001.mkv" => po_castiach(p, mkv()),
            "1004.mkv" => Odpoved { stav: 403, ..Odpoved::default() },
            "1005.mkv" => Odpoved { stav: 200, telo: b"<html>".to_vec(), ..Odpoved::default() },
            _ if p.akcia() == Some("get_vod_streams") => Odpoved::json(&filmy()),
            _ => sluzba(p, n),
        });
        let s = Skuska { h: spusti(&d), d, server, zdrzat };
        s.prihlas();
        s
    }

    fn prihlas(&self) {
        self.ok(&format!(
            r#"{{"prikaz":"prihlas","server":"{}","meno":"{MENO}","heslo":"{HESLO}"}}"#,
            self.server.adresa()
        ));
        self.cakaj(r#"{"prikaz":"stav"}"#, |o| ano(o, "stanice"));
        self.cakaj(r#"{"prikaz":"vod_kategorie","druh":"film"}"#, |o| !ano(o, "nacitava"));
        self.cakaj(r#"{"prikaz":"vod_zoznam","druh":"film"}"#, |o| !ano(o, "nacitava"));
    }

    fn ok(&self, t: &str) -> Json {
        let o = json::rozober(self.h.prikaz(t.into()).as_bytes()).unwrap();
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
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn otvor(&self, co: &str) -> Dielo {
        self.h.otvor(co.into()).unwrap()
    }

    /// Stav prvej úlohy radu a či sťahovanie čaká na prehrávač.
    fn cakaj_ulohu(&self, stav: &str, na_prehravac: bool) -> Json {
        self.cakaj(r#"{"prikaz":"stahovanie"}"#, |o| {
            let u = o.kluc("ulohy").unwrap().prvky();
            u.first().is_some_and(|u| text(u, "stav") == stav) && ano(o, "caka_na_prehravac") == na_prehravac
        })
    }

    fn film(&self, kluc: &str) -> Json {
        let o = self.ok(r#"{"prikaz":"vod_zoznam","druh":"film"}"#);
        o.kluc("polozky").unwrap().prvky().into_iter().find(|p| text(p, "kluc") == kluc).cloned().unwrap()
    }

    fn poziadaviek(&self, subor: &str) -> usize {
        self.server.poziadavky().iter().filter(|p| p.cesta.ends_with(subor)).count()
    }

    fn uprac(self) {
        self.h.ukonci();
        let _ = std::fs::remove_dir_all(&self.d);
    }
}

fn ano(j: &Json, k: &str) -> bool {
    j.kluc(k).and_then(Json::logicka).unwrap_or(false)
}

fn text(j: &Json, k: &str) -> String {
    j.kluc(k).and_then(Json::text).unwrap_or_default()
}

fn zo_siete(d: &Dielo) -> Result<Box<dyn Kontajner>, String> {
    match &d.zdroj {
        Zdroj::Siet(f) => f(),
        z => panic!("má byť zo siete: {z:?}"),
    }
}

/// Všetky pakety do konca: čas a údaje.
fn precitaj(k: &mut dyn Kontajner) -> Vec<(Option<i64>, Vec<u8>)> {
    let od = Instant::now();
    let mut v = Vec::new();
    loop {
        match k.dalsi_paket().unwrap() {
            Some(p) => v.push((p.pts, p.data.to_vec())),
            None if !k.caka_na_udaje() => return v,
            None => std::thread::sleep(Duration::from_millis(5)),
        }
        assert!(od.elapsed() < Duration::from_secs(20), "neskončilo");
    }
}

fn z_pamate() -> Box<dyn Kontajner> {
    otvor(PametovyZdroj::novy(mkv().to_vec()), Limity::default()).unwrap()
}

#[test]
fn film_ma_prednost_pred_stahovanim() {
    let s = Skuska::nova("prednost");
    s.zdrzat.store(true, Ordering::SeqCst);
    s.ok(r#"{"prikaz":"vod_stiahni","kluc":"f1002"}"#);
    let sonda = |o: &Json| o.kluc("navrh").unwrap().prvky().len() == 1;
    let o = s.cakaj(r#"{"prikaz":"stahovanie"}"#, sonda);
    let kluc = text(o.kluc("navrh").unwrap().prvky()[0], "kluc");
    s.ok(&format!(r#"{{"prikaz":"navrh","urob":"stiahnut","kluc":"{kluc}"}}"#));
    s.server.prudov_najviac.store(0, Ordering::SeqCst);

    // sťahovanie práve čaká na server; otvorenie filmu počká, kým sa jeho spojenie zavrie
    let d = s.otvor(OTVOR_FILM);
    assert_eq!((d.nazov.as_str(), d.podnazov.as_deref(), d.od_ms), ("Lipová ulica", Some("1999"), 0));
    let zdrzat = s.zdrzat.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        zdrzat.store(false, Ordering::SeqCst);
    });
    let mut k = zo_siete(&d).unwrap();
    assert_eq!(s.poziadaviek("1001.mkv").min(1), 1);
    assert_eq!(k.trvanie_ns(), z_pamate().trvanie_ns());
    assert!(precitaj(&mut *k) == precitaj(&mut *z_pamate()), "zo siete to isté ako z pamäte");
    // posun dozadu, potom nové otvorenie (iný zvukový výstup)
    k.posun(60_000_000_000, Posun::Presny).unwrap();
    let po = precitaj(&mut *k);
    assert_eq!(po.len(), (DLZKA_S as usize - 60) * 25);
    drop(k);
    let mut k = zo_siete(&d).unwrap();
    assert!(k.dalsi_paket().is_ok());
    // kým sa pozerá, sťahovanie čaká a človek to vie
    let u = s.cakaj_ulohu("caka", true);
    assert!(!u.zapis().contains(HESLO));
    assert_eq!(s.server.prudov_najviac.load(Ordering::SeqCst), 1, "účet má naraz jediné spojenie");

    // po zavretí sa samo dokončí
    drop(k);
    drop(d);
    s.cakaj_ulohu("hotova", false);
    assert_eq!(s.server.prudov_najviac.load(Ordering::SeqCst), 1);

    // stiahnutý film sa hrá z disku, server sa naň nepýta
    let predtym = s.poziadaviek("1002.mkv");
    let d = s.otvor(r#"{"druh":"film","kluc":"f1002"}"#);
    let Zdroj::Subor(c) = &d.zdroj else { panic!("má byť z disku") };
    let k = otvor(SuborovyZdroj::otvor(c).unwrap(), Limity::default()).unwrap();
    assert_eq!(k.stopy().len(), 1);
    let id = s.ok(r#"{"prikaz":"stahovanie"}"#).kluc("ulohy").unwrap().prvky()[0].kluc("id").unwrap().zapis();
    let co = format!(r#"{{"druh":"stiahnute","id":{id}}}"#);
    let d2 = s.otvor(&co);
    assert_eq!((d2.nazov.as_str(), d2.podnazov.as_deref()), ("Javorová ulica", Some("2005")));
    assert!(matches!(&d2.zdroj, Zdroj::Subor(x) if x == c));
    assert_eq!(s.poziadaviek("1002.mkv"), predtym);
    std::fs::remove_file(c).unwrap();
    assert!(s.h.otvor(co).unwrap_err().contains("presunutý alebo zmazaný"));
    assert!(
        matches!(s.otvor(r#"{"druh":"film","kluc":"f1002"}"#).zdroj, Zdroj::Siet(_)),
        "zmazaný znova zo siete"
    );
    s.uprac();
}

#[test]
fn miesto_a_pozrete() {
    let mut s = Skuska::nova("miesto");
    let dlzka = Some(DLZKA_S as u64 * 1000);
    let znova = |s: &Skuska| s.otvor(OTVOR_FILM).od_ms;
    let d = s.otvor(OTVOR_FILM);
    d.pozeranie.miesto(20_000, dlzka, Chvila::Stoji);
    assert_eq!(znova(&s), 0, "kratšie pozretie sa nepamätá");
    d.pozeranie.miesto(70_000, dlzka, Chvila::Hra);
    d.pozeranie.miesto(71_500, dlzka, Chvila::Hra);
    assert_eq!(znova(&s), 71_500);
    d.pozeranie.miesto(72_250, dlzka, Chvila::Stoji);
    d.pozeranie.miesto(10_000, dlzka, Chvila::Stoji);
    drop(d);
    assert_eq!(znova(&s), 72_250);
    let podiel = |s: &Skuska| s.film("f1001").kluc("rozpozerane").unwrap().zapis();
    assert!(podiel(&s).starts_with("0.6"), "{}", podiel(&s));

    // po novom spustení programu
    s.h.ukonci();
    s.h = spusti(&s.d);
    s.prihlas();
    assert_eq!(znova(&s), 72_250);
    // na inom počítači sa pozeralo ďalej: platí novší spoločný stav
    let c = s.d.join("v").join("stav-titulov-vecernica.json");
    let kedy = T + 100;
    let stav = format!(
        r#"{{"format":"stav-titulov","verzia":1,"program":"vecernica","zariadenie":"v1v1v1v1","tituly":[{{"druh":"film","klucTitulu":"lipova ulica|1999","nazov":"Lipová ulica","rok":1999,"rozpozerane":{{"podiel":0.75,"dlzka":120,"zmenene":{kedy}}}}}]}}"#
    );
    std::fs::write(&c, stav).unwrap();
    let od = Instant::now();
    while znova(&s) != 90_000 {
        assert!(od.elapsed() < Duration::from_secs(30), "{}", znova(&s));
        std::thread::sleep(Duration::from_millis(50));
        s.ok(r#"{"prikaz":"stav"}"#);
    }

    // po 90 % je pozretý a nabudúce začne od začiatku
    let d = s.otvor(OTVOR_FILM);
    d.pozeranie.miesto(109_000, dlzka, Chvila::Hra);
    d.pozeranie.miesto(119_000, dlzka, Chvila::Stoji);
    assert_eq!(znova(&s), 0);
    let f = s.film("f1001");
    assert!(ano(&f, "pozrete") && f.kluc("rozpozerane").unwrap().zapis() == "null", "{}", f.zapis());
    // znova rozpozeraný pozretý film pokračuje
    d.pozeranie.miesto(65_000, dlzka, Chvila::Stoji);
    assert_eq!(znova(&s), 65_000);

    // diel seriálu; bez roka by stav nebolo k čomu priradiť, miesto však platí
    let co = r#"{"druh":"diel","kluc":"d77.9001"}"#;
    assert!(s.h.otvor(co.into()).unwrap_err().contains("otvor seriál"));
    s.cakaj(r#"{"prikaz":"vod_detail","kluc":"s77"}"#, |o| !ano(o, "nacitava"));
    let d = s.otvor(co);
    assert_eq!(
        (d.nazov.as_str(), d.podnazov.as_deref()),
        ("Skúšobný seriál", Some("1. séria, 1. diel · Pilot"))
    );
    assert_eq!(precitaj(&mut *zo_siete(&d).unwrap()).len(), DLZKA_S as usize * 25);
    d.pozeranie.miesto(80_000, dlzka, Chvila::Stoji);
    assert_eq!(s.otvor(co).od_ms, 80_000);
    assert_eq!(s.otvor(r#"{"druh":"diel","kluc":"d77.9002"}"#).od_ms, 0);
    s.uprac();
}

#[test]
fn chyby_a_prerusenie() {
    let s = Skuska::nova("chyby");
    let chyba = |id: u32| zo_siete(&s.otvor(&format!(r#"{{"druh":"film","kluc":"f{id}"}}"#))).unwrap_err();
    assert_eq!(chyba(1003), "Server tento titul už nemá.");
    assert!(chyba(1004).contains("na inom zariadení"));
    assert!(chyba(1005).contains("Skús to o chvíľu znova") || chyba(1005).contains("už nemá"));
    for co in ["", "{}", r#"{"druh":"film","kluc":"x"}"#, r#"{"druh":"film","kluc":"s77"}"#] {
        assert!(s.h.otvor(co.into()).is_err(), "{co}");
    }
    assert!(s.h.otvor(r#"{"druh":"film","kluc":"f9"}"#.into()).unwrap_err().contains("už nie je"));

    // server neodpovedá a človek prehrávanie zavrie
    s.zdrzat.store(true, Ordering::SeqCst);
    let d = s.otvor(r#"{"druh":"film","kluc":"f1002"}"#);
    let Dielo { zdroj, pozeranie, .. } = d;
    let od = Instant::now();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        drop(pozeranie);
    });
    let Zdroj::Siet(f) = zdroj else { panic!() };
    assert_eq!(f().unwrap_err(), "Prehrávanie je zrušené.");
    assert!(od.elapsed() < Duration::from_secs(2));
    drop(f);
    // ďalší film sa otvorí, až keď sa predošlé spojenie zavrie
    let d = s.otvor(OTVOR_FILM);
    let zdrzat = s.zdrzat.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        zdrzat.store(false, Ordering::SeqCst);
    });
    s.server.prudov_najviac.store(0, Ordering::SeqCst);
    zo_siete(&d).unwrap();
    assert_eq!(s.server.prudov_najviac.load(Ordering::SeqCst), 1);
    s.uprac();
}
