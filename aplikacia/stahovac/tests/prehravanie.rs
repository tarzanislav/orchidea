//! **Zdroje pre prehrávač** proti skúšobnému serveru na 127.0.0.1: film a diel z IPTV, stiahnutý súbor, živá stanica,
//! archív, jazyk zvuku, prednosť pred sťahovaním z toho istého účtu, zapamätané miesto a chyby servera.

#![cfg(not(target_family = "wasm"))]

mod skusobny;

use lyra_stiahnutie::{DruhMkv, PopisStopy, VolbyMkv, ZapisovacMkv};
use orchidea_media::json::{self, Json};
use orchidea_media::kontajner::{Kontajner, Posun, otvor};
use orchidea_media::stopa::DruhStopy;
use orchidea_media::{Limity, PametovyZdroj, SuborovyZdroj};
use orchidea_stahovac::hostitel::Hostitel;
use orchidea_stahovac::prehravanie::{Chvila, ChybaZdroja, Dielo, Zdroj, uprednostni};
use orchidea_stahovac::rad::stahovac_siete;
use orchidea_stahovac::riadenie::Prostredie;
use orchidea_stahovac::tajne::UloziskoTajnych;
use skusobny::{HESLO, MENO, Odpoved, Poziadavka, Server, T, den, sluzba, vysielanie};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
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

const ZIADNA: Odpoved = Odpoved { stav: 404, hlavicky: Vec::new(), telo: Vec::new(), odrezat_po: None };

fn telo(telo: Vec<u8>) -> Odpoved {
    Odpoved { stav: 200, telo, ..Odpoved::default() }
}

/// Stanica 42 dáva súvislý prúd, 43 len HLS s tromi jazykmi. Archív stanice 42 je zoznam HLS aj na adrese `.ts` a server
/// číta začiatok o hodinu inak, než tvrdí pri prihlásení.
fn vysiela(p: &Poziadavka) -> Odpoved {
    let casti: Vec<&str> = p.cesta.trim_start_matches('/').split('/').collect();
    match casti.as_slice() {
        ["live", MENO, HESLO, "42.ts"] => telo(vysielanie::prud(6)),
        ["live", MENO, HESLO, "43.m3u8"] => telo(vysielanie::hlavny("/hls")),
        ["timeshift", MENO, HESLO, "75", start, "42.ts"] => {
            let (d, c) = start.split_once(':').unwrap();
            let (h, m) = c.split_once('-').unwrap();
            let h = h.parse::<u32>().unwrap() - 2;
            telo(vysielanie::hlavny(&format!("/hls/archiv-{d}T{h:02}:{m}:00Z")))
        }
        _ => ZIADNA,
    }
}

struct Skuska {
    h: Hostitel,
    d: PathBuf,
    server: Server,
    /// server film 1002 začne posielať, až keď sa to vypne
    zdrzat: Arc<AtomicBool>,
}

/// O koľko sekúnd je v skúške Histórie viac ako [`T`].
static NESKOR: AtomicI64 = AtomicI64::new(0);

fn spusti(d: &Path, hodiny: fn() -> i64) -> Hostitel {
    let p = Prostredie {
        priecinok: d.into(),
        ucet: None,
        hodiny,
        pasmo_min: 60,
        uloz_ucet: |_, _| Ok(()),
        stahovac: stahovac_siete(),
        vyber_priecinka: false,
        tajne: UloziskoTajnych { uloz: |_, _, _| Ok(()), nacitaj: |_, _| None, zmaz: |_, _| Ok(()) },
        ucty: skusobny::ulozisko_uctov(),
        verejne: skusobny::bez_stranok(),
        testovaci: false,
    };
    Hostitel::spusti(p, skusobny::bez_prepnutia(), None, |_| {}, |_| {}).unwrap()
}

impl Skuska {
    fn nova(meno: &str) -> Skuska {
        Skuska::s_hodinami(meno, || T)
    }

    fn s_hodinami(meno: &str, hodiny: fn() -> i64) -> Skuska {
        let d = std::env::temp_dir().join(format!("orchidea-prehravanie-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let nastavenia =
            format!("priecinok={}\nna_stiahnutie={}\n", d.join("videa").display(), d.join("v").display());
        std::fs::write(d.join("nastavenia.txt"), nastavenia).unwrap();
        let zdrzat = Arc::new(AtomicBool::new(false));
        let z = zdrzat.clone();
        let server = Server::spusti(move |p, n| match p.cesta.rsplit('/').next().unwrap_or_default() {
            _ if p.cesta.starts_with("/live/") || p.cesta.contains("/timeshift/") => vysiela(p),
            _ if p.cesta.starts_with("/hls/") => {
                // archív nesie čas začiatku v ceste
                let od = p.cesta.strip_prefix("/hls/archiv-").and_then(|c| c.split_once('/')).map(|c| c.0);
                vysielanie::hls(&p.cesta, od).map_or(ZIADNA, telo)
            }
            "1002.mkv" => {
                while z.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(5));
                }
                po_castiach(p, mkv())
            }
            "1001.mkv" | "9001.mkv" | "9002.mkv" => po_castiach(p, mkv()),
            "1004.mkv" => Odpoved { stav: 403, ..Odpoved::default() },
            "1005.mkv" => Odpoved { stav: 200, telo: b"<html>".to_vec(), ..Odpoved::default() },
            _ if p.akcia() == Some("get_vod_streams") => Odpoved::json(&filmy()),
            _ => sluzba(p, n),
        });
        let s = Skuska { h: spusti(&d, hodiny), d, server, zdrzat };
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
        self.h.otvor(co.into(), &|| true).unwrap()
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

fn zo_siete(d: &Dielo) -> Result<Box<dyn Kontajner>, ChybaZdroja> {
    match &d.zdroj {
        Zdroj::Siet(f) | Zdroj::Zive(f) => f(None),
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
    assert!(s.h.otvor(co, &|| true).unwrap_err().text.contains("presunutý alebo zmazaný"));
    assert!(
        matches!(s.otvor(r#"{"druh":"film","kluc":"f1002"}"#).zdroj, Zdroj::Siet(_)),
        "zmazaný znova zo siete"
    );
    s.uprac();
}

/// Po stiahnutom diele ide ďalší stiahnutý, aj bez servera; čo stiahnuté nie je, sa neponúkne.
#[test]
fn dalsi_stiahnuty_diel() {
    let s = Skuska::nova("dalsi");
    s.cakaj(r#"{"prikaz":"vod_zoznam","druh":"serial"}"#, |o| !ano(o, "nacitava"));
    s.cakaj(r#"{"prikaz":"vod_detail","kluc":"s77"}"#, |o| !ano(o, "nacitava"));
    for id in ["9002", "9001"] {
        s.ok(&format!(r#"{{"prikaz":"vod_stiahni","kluc":"d77.{id}"}}"#));
        s.cakaj(r#"{"prikaz":"stahovanie"}"#, |o| o.kluc("navrh").unwrap().zapis().contains(id));
        s.ok(&format!(r#"{{"prikaz":"navrh","urob":"stiahnut","kluc":"vod:diel:{id}"}}"#));
    }
    let hotove = |o: &Json| {
        let u = o.kluc("ulohy").unwrap().prvky();
        u.len() == 2 && u.iter().all(|u| text(u, "stav") == "hotova")
    };
    let o = s.cakaj(r#"{"prikaz":"stahovanie"}"#, hotove);
    let ulohy = o.kluc("ulohy").unwrap().prvky();
    let co = |i: usize| format!(r#"{{"druh":"stiahnute","id":{}}}"#, ulohy[i].kluc("id").unwrap().zapis());
    let (druhy, prvy) = (co(0), co(1));
    let d = s.otvor(&prvy);
    assert_eq!(d.predosly, None);
    let dalsi = d.dalsi.clone().unwrap();
    assert_eq!((dalsi.nazov.as_str(), &dalsi.co), ("1. séria, 2. diel · Druhý", &druhy));
    let d = s.otvor(&dalsi.co);
    assert_eq!((d.predosly.unwrap().co, d.dalsi), (prvy.clone(), None), "druhá séria stiahnutá nie je");
    let Zdroj::Subor(subor) = d.zdroj else { panic!("má byť z disku") };
    std::fs::remove_file(subor).unwrap();
    assert_eq!(s.otvor(&prvy).dalsi, None, "zmazaný súbor sa neponúkne");
    s.uprac();
}

/// Záložka Stiahnuté cez most: údaje pre editor, orezanie, prehratie výsledku a potvrdenie.
#[test]
fn stiahnute_a_orezanie() {
    let s = Skuska::nova("orezanie");
    s.cakaj(r#"{"prikaz":"vod_zoznam","druh":"serial"}"#, |o| !ano(o, "nacitava"));
    s.cakaj(r#"{"prikaz":"vod_detail","kluc":"s77"}"#, |o| !ano(o, "nacitava"));
    s.ok(r#"{"prikaz":"vod_stiahni","kluc":"d77.9001"}"#);
    s.cakaj(r#"{"prikaz":"stahovanie"}"#, |o| o.kluc("navrh").unwrap().zapis().contains("9001"));
    s.ok(r#"{"prikaz":"navrh","urob":"stiahnut","kluc":"vod:diel:9001"}"#);
    const ZOZNAM: &str = r#"{"prikaz":"stiahnute"}"#;
    let strih = |o: &Json| o.prvky().first().map(|p| text(p, "strih"));
    let o = s.cakaj(ZOZNAM, |o| !o.prvky().is_empty());
    let p = &o.prvky()[0];
    let id = p.kluc("id").unwrap().zapis();
    assert_eq!(
        (text(p, "strih").as_str(), p.kluc("trvanie_ms").unwrap().zapis().as_str()),
        ("nic", "120000")
    );
    assert!(p.kluc("bajtov").and_then(Json::cele).unwrap() > 4_000_000, "{}", p.zapis());

    let urob = |u: &str| {
        s.ok(&format!(r#"{{"prikaz":"strih","urob":"{u}","id":{id},"od_ms":20000,"do_ms":50000}}"#))
    };
    assert_eq!(urob("udaje").kluc("do_ms").unwrap().zapis(), "120000");
    urob("orez");
    s.cakaj(ZOZNAM, |o| strih(o).as_deref() == Some("hotovo"));
    let hra = |novy: bool| {
        let d = s.otvor(&format!(r#"{{"druh":"subor","id":{id},"novy":{novy}}}"#));
        let Zdroj::Subor(c) = d.zdroj else { panic!("má byť z disku") };
        c.metadata().unwrap().len()
    };
    let (povodny, novy) = (hra(false), hra(true));
    assert!(novy < povodny / 3, "{novy} z {povodny}");
    urob("dobre");
    let o = s.ok(ZOZNAM);
    assert!(
        ano(o.prvky().first().unwrap(), "orezany") && strih(&o).as_deref() == Some("nic"),
        "{}",
        o.zapis()
    );
    assert_eq!(hra(false), novy);
    // z editora sa miesto nezapamätá, z obyčajného prehrávania áno
    let miesto = |strih: bool| {
        let co = format!(r#"{{"druh":"subor","id":{id},"strih":{strih}}}"#);
        s.otvor(&co).pozeranie.miesto(70_000, Some(120_000), Chvila::Stoji);
        s.otvor(&co).od_ms
    };
    assert_eq!((miesto(true), miesto(false), miesto(true)), (0, 70_000, 0));
    urob("odober");
    assert!(s.ok(ZOZNAM).prvky().is_empty());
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
    s.h = spusti(&s.d, || T);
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
    assert!(s.h.otvor(co.into(), &|| true).unwrap_err().text.contains("otvor seriál"));
    s.cakaj(r#"{"prikaz":"vod_detail","kluc":"s77"}"#, |o| !ano(o, "nacitava"));
    let d = s.otvor(co);
    assert_eq!(
        (d.nazov.as_str(), d.podnazov.as_deref()),
        ("Skúšobný seriál", Some("1. séria, 1. diel · Pilot"))
    );
    // ďalší diel sa dá pustiť priamo jeho odkazom
    assert_eq!(d.predosly, None);
    let dalsi = d.dalsi.clone().unwrap();
    assert_eq!(s.otvor(&dalsi.co).podnazov.as_ref(), Some(&dalsi.nazov));
    assert_eq!(s.otvor(&dalsi.co).predosly.unwrap().co, co);
    assert_eq!(precitaj(&mut *zo_siete(&d).unwrap()).len(), DLZKA_S as usize * 25);
    d.pozeranie.miesto(80_000, dlzka, Chvila::Stoji);
    assert_eq!(s.otvor(co).od_ms, 80_000);
    assert_eq!(s.otvor(r#"{"druh":"diel","kluc":"d77.9002"}"#).od_ms, 0);
    s.uprac();
}

#[test]
fn historia_pozerania() {
    let hodiny = || T + NESKOR.load(Ordering::SeqCst);
    let mut s = Skuska::s_hodinami("historia", hodiny);
    let po = |sekund: i64| NESKOR.fetch_add(sekund, Ordering::SeqCst);
    let stanice = |s: &Skuska| s.ok(r#"{"prikaz":"historia"}"#).zapis();
    let tituly = |s: &Skuska, druh: &str| {
        let t = format!(r#"{{"prikaz":"vod_zoznam","druh":"{druh}","moje":"historia"}}"#);
        let o = s.cakaj(&t, |o| !ano(o, "nacitava"));
        o.kluc("polozky").unwrap().prvky().iter().map(|p| text(p, "kluc")).collect::<Vec<_>>()
    };
    assert_eq!((stanice(&s).as_str(), tituly(&s, "film").len()), ("[]", 0));

    // prepínanie staníc sa nepamätá, stanica pozeraná aspoň minútu áno
    let d = s.otvor(r#"{"druh":"stanica","kluc":"x43"}"#);
    po(20);
    d.pozeranie.miesto(0, None, Chvila::Stoji);
    let d = s.otvor(r#"{"druh":"stanica","kluc":"x42"}"#);
    d.pozeranie.miesto(0, None, Chvila::Hra);
    assert_eq!(stanice(&s), "[]");
    po(60);
    d.pozeranie.miesto(0, None, Chvila::Hra);
    assert_eq!(stanice(&s), r#"["x42"]"#);

    let dlzka = Some(DLZKA_S as u64 * 1000);
    let pozri = |s: &Skuska, co: &str| {
        po(60);
        s.otvor(co).pozeranie.miesto(70_000, dlzka, Chvila::Stoji);
    };
    pozri(&s, r#"{"druh":"film","kluc":"f1002"}"#);
    pozri(&s, OTVOR_FILM);
    s.cakaj(r#"{"prikaz":"vod_detail","kluc":"s77"}"#, |o| !ano(o, "nacitava"));
    pozri(&s, r#"{"druh":"diel","kluc":"d77.9001"}"#);
    let d = s.otvor(r#"{"druh":"stanica","kluc":"x43"}"#);
    po(60);
    d.pozeranie.miesto(0, None, Chvila::Stoji);
    assert_eq!(tituly(&s, "film"), ["f1001", "f1002"], "najnovšie prvé");
    assert_eq!(tituly(&s, "serial"), ["s77"]);
    assert_eq!(stanice(&s), r#"["x43","x42"]"#);
    drop(d);

    // ostane po novom spustení; vymazanie nechá miesto, kde človek skončil
    s.h.ukonci();
    s.h = spusti(&s.d, hodiny);
    s.prihlas();
    assert_eq!((stanice(&s).as_str(), tituly(&s, "film").len()), (r#"["x43","x42"]"#, 2));
    assert_eq!(s.ok(r#"{"prikaz":"historia","urob":"vymazat"}"#).zapis(), "[]");
    assert_eq!((tituly(&s, "film").len(), tituly(&s, "serial").len()), (0, 0));
    assert_eq!(s.otvor(OTVOR_FILM).od_ms, 70_000);
    let t = std::fs::read_to_string(s.d.join("pamat").join("historia.txt")).unwrap();
    assert_eq!(t, "");
    s.uprac();
}

#[test]
fn chyby_a_prerusenie() {
    let s = Skuska::nova("chyby");
    let chyba = |id: u32| zo_siete(&s.otvor(&format!(r#"{{"druh":"film","kluc":"f{id}"}}"#))).unwrap_err();
    // znova skúšať má zmysel, len keď server titul má a účet neodmietol
    let odmietol = "Server prehrávanie odmietol. Možno sa z tohto účtu práve pozerá na inom zariadení.";
    for (id, text) in [(1003, "Server tento titul už nemá."), (1004, odmietol)] {
        assert_eq!(chyba(id), ChybaZdroja { text: text.into(), znova: false });
    }
    let c = chyba(1005);
    assert_eq!(c.znova, c.text.contains("Skús to o chvíľu znova"), "{c:?}");
    for co in ["", "{}", r#"{"druh":"film","kluc":"x"}"#, r#"{"druh":"film","kluc":"s77"}"#] {
        assert!(s.h.otvor(co.into(), &|| true).is_err(), "{co}");
    }
    assert!(
        s.h.otvor(r#"{"druh":"film","kluc":"f9"}"#.into(), &|| true).unwrap_err().text.contains("už nie je")
    );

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
    assert_eq!(f(None).unwrap_err().text, "Prehrávanie je zrušené.");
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

/// Stopy zvuku: index, jazyk, predvolená.
fn zvuky(k: &dyn Kontajner) -> Vec<(usize, String, bool)> {
    let v = k.stopy().iter().enumerate().filter(|(_, s)| s.druh == DruhStopy::Zvuk);
    v.map(|(i, s)| (i, s.jazyk.clone().unwrap_or_default(), s.predvolena)).collect()
}

/// Výplň prvých `n` rámcov zvuku a stopa, ktorej patria.
fn zvuk(k: &mut dyn Kontajner, n: usize) -> (usize, u8) {
    let od = Instant::now();
    let mut v = Vec::new();
    while v.len() < n {
        match k.dalsi_paket().unwrap() {
            Some(p) if k.stopy()[p.stopa].druh == DruhStopy::Zvuk => {
                v.push((p.stopa, *p.data.last().unwrap()))
            }
            Some(_) => {}
            None => std::thread::sleep(Duration::from_millis(5)),
        }
        assert!(od.elapsed() < Duration::from_secs(20), "zvuk nejde");
    }
    assert!(v.iter().all(|x| *x == v[0]), "{v:?}");
    v[0]
}

#[test]
fn zive_stanice_a_jazyk() {
    let s = Skuska::nova("stanice");
    s.server.prudov_najviac.store(0, Ordering::SeqCst);
    let d = s.otvor(r#"{"druh":"stanica","kluc":"x42"}"#);
    assert_eq!((d.nazov.as_str(), d.od_ms), ("Stanica s archívom", 0));
    assert!(matches!(d.zdroj, Zdroj::Zive(_)));
    let mut k = zo_siete(&d).unwrap();
    assert_eq!((k.stopy().len(), k.trvanie_ns()), (2, None));
    assert_eq!(zvuk(&mut *k, 20).1, 0xAA);
    // miesto živej stanice sa nepamätá
    d.pozeranie.miesto(3_600_000, None, Chvila::Stoji);
    assert!(!s.d.join("pamat").join("miesta.txt").exists());
    // iná stanica: predošlé spojenie sa zavrie skôr, než sa otvorí nové
    drop(k);
    drop(d);
    let d = s.otvor(r#"{"druh":"stanica","kluc":"x43"}"#);
    let mut k = zo_siete(&d).unwrap();
    let ponuka =
        |cs: bool, de: bool| vec![(1, "en".into(), false), (2, "cs".into(), cs), (3, "de".into(), de)];
    assert_eq!(zvuky(&*k), ponuka(true, false), "všetky jazyky, predvolená čeština");
    assert_eq!(zvuk(&mut *k, 20), (2, 0xC5));
    drop(k);
    // človek vyberie nemčinu
    let Zdroj::Zive(f) = &d.zdroj else { panic!() };
    let mut k = f(Some(3)).unwrap();
    assert_eq!(zvuky(&*k), ponuka(false, true));
    assert_eq!(zvuk(&mut *k, 20), (3, 0xDE));
    drop(k);
    // ktorá adresa u služby funguje, si program pamätá pre ďalšie stanice
    let zle = s.poziadaviek("43.ts");
    drop(d);
    let d = s.otvor(r#"{"druh":"stanica","kluc":"x43"}"#);
    drop(zo_siete(&d).unwrap());
    assert_eq!((zle, s.poziadaviek("43.ts")), (1, 1));
    assert!(s.h.otvor(r#"{"druh":"stanica","kluc":"x99"}"#.into(), &|| true).is_err());
    s.uprac();
}

#[test]
fn relacia_z_archivu() {
    let s = Skuska::nova("archiv");
    s.cakaj(r#"{"prikaz":"program","stanice":["x42"],"den":-1}"#, |o| o.zapis().contains("Neskorá relácia"));
    s.server.prudov_najviac.store(0, Ordering::SeqCst);
    let od = den(2026, 12, 25) + 19 * 3600;
    let co = format!(r#"{{"druh":"relacia","stanica":"x42","od":{od}}}"#);
    let d = s.otvor(&co);
    assert_eq!(d.podnazov.as_deref(), Some("Stanica s archívom"));
    assert_eq!(d.od_ms, 300_000, "päť minút pred reláciou sa dá vrátiť");
    let mut k = zo_siete(&d).unwrap();
    // server začal o hodinu skôr: posun sa opravil a zapamätal
    let zaciatky = |s: &Skuska| -> Vec<String> {
        let p = s.server.poziadavky();
        p.iter()
            .filter(|p| p.cesta.ends_with("/42.ts"))
            .map(|p| p.cesta.split('/').nth(5).unwrap().into())
            .collect()
    };
    let z = zaciatky(&s);
    assert_eq!(
        (z.first().unwrap().as_str(), z.last().unwrap().as_str()),
        ("2026-12-25:19-55", "2026-12-25:20-55")
    );
    let posun = std::fs::read_to_string(s.d.join("cas-servera.txt")).unwrap();
    assert!(posun.trim().ends_with(" 120") && !posun.contains(HESLO), "{posun}");
    // archív má koniec a dá sa v ňom posúvať
    assert_eq!(k.trvanie_ns(), Some(vysielanie::SEGMENTOV as i64 * 1_000_000_000));
    assert_eq!(zvuk(&mut *k, 20), (2, 0xC5));
    k.posun(k.zaciatok_ns().unwrap_or(0) + 4_000_000_000, Posun::KlucovyPred).unwrap();
    let obraz = precitaj(&mut *k).iter().filter(|p| p.1.len() > 1000).count();
    assert!((25..=50).contains(&obraz), "{obraz}");
    drop(k);
    // ďalšie otvorenie už žiada správny čas a začne tým istým jazykom, ktorý si človek vybral
    let Zdroj::Siet(f) = &d.zdroj else { panic!() };
    let mut k = f(Some(1)).unwrap();
    assert_eq!(zvuk(&mut *k, 20), (1, 0xE7));
    drop(k);
    assert!(zaciatky(&s)[z.len()..].iter().all(|x| x == "2026-12-25:20-55"));
    assert_eq!(s.server.prudov_najviac.load(Ordering::SeqCst), 1);

    // miesto je v celom úseku, pozretá je relácia sama
    d.pozeranie.miesto(900_000, None, Chvila::Stoji);
    assert_eq!(s.otvor(&co).od_ms, 900_000);
    d.pozeranie.miesto(300_000 + 3_300_000, None, Chvila::Stoji);
    assert_eq!(s.otvor(&co).od_ms, 300_000, "po dopozeraní od začiatku");
    let chyba = |co: &str| s.h.otvor(co.into(), &|| true).unwrap_err().text;
    assert!(
        chyba(&format!(r#"{{"druh":"relacia","stanica":"x43","od":{od},"do":{}}}"#, od + 60))
            .contains("nemá archív")
    );
    assert!(
        chyba(&format!(r#"{{"druh":"relacia","stanica":"x42","od":{},"do":{}}}"#, T + 60, T + 120))
            .contains("nezačala")
    );
    let davno = od - 10 * 86_400;
    let stare = format!(r#"{{"druh":"relacia","stanica":"x42","od":{davno},"do":{}}}"#, davno + 60);
    assert!(chyba(&stare).contains("Už nie je v archíve"));
    s.uprac();
}

#[test]
fn predvoleny_jazyk_suboru() {
    let mut stopy: Vec<PopisStopy> = Vec::new();
    for (jazyk, meno, predvolena) in [
        ("eng", None, true),
        ("slk", Some("Komentár režiséra"), false),
        ("cze", None, false),
        ("slk", None, false),
    ] {
        let mut a = PopisStopy::novy(DruhMkv::Zvuk, "A_AC3");
        (a.jazyk, a.meno, a.predvolena) = (Some(jazyk.into()), meno.map(String::from), predvolena);
        (a.frekvencia, a.kanalov) = (Some(48000.0), Some(2));
        stopy.push(a);
    }
    let volby = VolbyMkv { zrno_uid: 77, ..VolbyMkv::default() };
    let mut z = ZapisovacMkv::novy(Cursor::new(Vec::new()), volby, stopy).unwrap();
    for i in 0..4 {
        z.zapis_blok(i, 0, Some(32), true, &[0x0B, 0x77, 1, 2]).unwrap();
    }
    let subor = z.dokonci().unwrap().into_inner();
    let predvolena = |jazyky: &[&str]| {
        let k = otvor(PametovyZdroj::novy(subor.clone()), Limity::default()).unwrap();
        let jazyky: Vec<String> = jazyky.iter().map(|j| j.to_string()).collect();
        let v = zvuky(&*uprednostni(k, &jazyky));
        v.into_iter().filter(|x| x.2).map(|x| x.0).collect::<Vec<_>>()
    };
    assert_eq!(predvolena(&["slk", "ces"]), [3], "nie komentár");
    assert_eq!(predvolena(&["hun", "ces"]), [2]);
    assert_eq!(predvolena(&["hun"]), [0], "ako v súbore");
    assert_eq!(predvolena(&[]), [0]);
}
