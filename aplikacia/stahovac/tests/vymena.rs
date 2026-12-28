//! Synchronizácia dvoch počítačov s ORCHIDEOU a jedného s Večernicou cez skúšobnú službu: založenie, pozvánka, stav
//! titulov, moje stanice, odporúčania, nové spustenie, výpadok a zmazanie všetkého. Všetky mená sú vymyslené.

mod skusobny;
#[path = "../../../vymena/tests/sluzba/mod.rs"]
mod sluzba;

use orchidea_stahovac::riadenie::{Prostredie, Riadenie};
use orchidea_stahovac::tajne::UloziskoTajnych;
use orchidea_stahovac::ucet::Ucet;
use orchidea_vymena::{Klient, Kluce, Kolo, Odpoved, Okolie, Sluzba, Stav, Tajomstvo, Volanie};
use skusobny::{HESLO, MENO, T, den};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

static SERVER: LazyLock<Mutex<sluzba::Server>> = LazyLock::new(Default::default);
static TAJNE: LazyLock<Mutex<HashMap<(PathBuf, String), String>>> = LazyLock::new(Default::default);
const ADRESA: &str = "https://vymena.priklad.test";

struct Spojenie;
impl Sluzba for Spojenie {
    fn volaj(&mut self, v: &Volanie<'_>) -> Option<Odpoved> {
        SERVER.lock().unwrap().volaj(v)
    }
}
fn siet(adresa: &str) -> Box<dyn Sluzba + Send> {
    assert_eq!(adresa, ADRESA);
    Box::new(Spojenie)
}

fn uloz_t(p: &Path, m: &str, h: &str) -> std::io::Result<()> {
    TAJNE.lock().unwrap().insert((p.into(), m.into()), h.into());
    Ok(())
}
fn nacitaj_t(p: &Path, m: &str) -> Option<String> {
    TAJNE.lock().unwrap().get(&(p.into(), m.into())).cloned()
}
fn zmaz_t(p: &Path, m: &str) -> std::io::Result<()> {
    TAJNE.lock().unwrap().remove(&(p.into(), m.into()));
    Ok(())
}

/// Počítač s ORCHIDEOU; `tituly` je jeho doterajší stav titulov.
struct Pocitac {
    app: PathBuf,
    iptv: skusobny::Server,
}

impl Pocitac {
    fn novy(meno: &str, zariadenie: &str, tituly: &str) -> Pocitac {
        let d = std::env::temp_dir().join(format!("orchidea-vymena-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let app = d.join("app");
        std::fs::create_dir_all(app.join("pamat")).unwrap();
        let cesty = format!(
            "priecinok={}\nna_stiahnutie={}\n",
            d.join("videa").display(),
            d.join("Na stiahnutie").display()
        );
        std::fs::write(app.join("nastavenia.txt"), cesty).unwrap();
        let stav = format!(
            r#"{{"format":"stav-titulov","verzia":1,"program":"orchidea","zariadenie":"{zariadenie}","tituly":[{tituly}]}}"#
        );
        std::fs::write(app.join("pamat/stav-titulov.json"), stav).unwrap();
        Pocitac { app, iptv: skusobny::Server::spusti(skusobny::sluzba) }
    }

    fn spusti(&self) -> Riadenie {
        let p = Prostredie {
            priecinok: self.app.clone(),
            ucet: Some(Ucet::novy(&self.iptv.adresa(), MENO, HESLO).unwrap()),
            hodiny: || T,
            pasmo_min: 60,
            uloz_ucet: |_, _| Ok(()),
            stahovac: Box::new(|_, _, _, _, _| panic!("z webu sa nikdy nič nesťahuje")),
            vyber_priecinka: false,
            tajne: UloziskoTajnych { uloz: uloz_t, nacitaj: nacitaj_t, zmaz: zmaz_t },
            ucty: skusobny::ulozisko_uctov(),
            verejne: skusobny::bez_stranok(),
        };
        let mut r = Riadenie::nova(p, Arc::new(|| {}));
        r.vymena().nastav_siet(siet);
        r.zapni_pc(None);
        cakaj(&mut r, r#"{"prikaz":"stanice"}"#, "Stanica s arch");
        r
    }
}

fn cakaj(r: &mut Riadenie, prikaz: &str, text: &str) {
    let od = Instant::now();
    loop {
        r.aktivovane();
        r.spracuj();
        let o = r.most(prikaz);
        if o.contains(text) {
            return;
        }
        assert!(od.elapsed() < Duration::from_secs(20), "čakanie na {text}: {o}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

const NASTAVENIA: &str = r#"{"prikaz":"nastavenia"}"#;

/// Jedno celé kolo na želanie človeka.
fn kolo(r: &mut Riadenie) {
    let volani = SERVER.lock().unwrap().volani;
    let od = Instant::now();
    while r.vymena().klient().is_none() {
        r.aktivovane();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(r.most(r#"{"prikaz":"vymena","urob":"teraz"}"#).contains("ok"));
    while SERVER.lock().unwrap().volani == volani || r.vymena().klient().is_none() {
        assert!(od.elapsed() < Duration::from_secs(20), "kolo sa neskončilo");
        r.aktivovane();
        std::thread::sleep(Duration::from_millis(5));
    }
}

struct Vecernica(u8);
impl Okolie for Vecernica {
    fn teraz(&self) -> i64 {
        T
    }
    fn nahoda(&mut self, b: &mut [u8]) -> bool {
        b.iter_mut().for_each(|b| {
            self.0 = self.0.wrapping_mul(5).wrapping_add(7);
            *b = self.0;
        });
        true
    }
    fn uloz(&mut self, _: &Stav) {}
}

#[test]
fn tri_pocitace_sa_zosuladia() {
    let film = |stav: &str| {
        format!(
            r#"{{"druh":"film","klucTitulu":"neskora relacia|2012","nazov":"Neskorá relácia","rok":2012,{stav}}}"#
        )
    };
    let a = Pocitac::novy("a", "aaaa1111", &film(r#""stiahnute":{"ano":true,"zmenene":50}"#));
    let b = Pocitac::novy("b", "bbbb2222", "");
    let mut ra = a.spusti();
    let mut rb = b.spusti();
    assert!(ra.most(NASTAVENIA).contains(r#""vymena":null"#), "kým nie je preverená, neponúka sa");

    // založenie: zlá adresa, zlý kód, potom správny; pozvánka sa ukáže až keď platí
    let zaloz = |r: &mut Riadenie, adresa: &str, kod: &str| {
        r.most(&format!(r#"{{"prikaz":"vymena","urob":"zaloz","a":"{adresa}","b":"{kod}"}}"#))
    };
    let pozvanka = r#"{"prikaz":"vymena","urob":"pozvanka"}"#;
    assert!(zaloz(&mut ra, "http://vymena.priklad.test", "spravny").contains("https://"));
    assert!(zaloz(&mut ra, ADRESA, "zly").contains("ok"));
    assert_eq!(ra.most(pozvanka), r#"{"ok":null}"#);
    cakaj(&mut ra, NASTAVENIA, r#""vymena":null"#);
    assert!(TAJNE.lock().unwrap().is_empty(), "nepotvrdené tajomstvo sa neukladá");
    assert!(zaloz(&mut ra, &format!("{ADRESA}/"), "spravny").contains("ok"));
    cakaj(&mut ra, NASTAVENIA, r#""stav":"hotova""#);
    assert!(zaloz(&mut ra, ADRESA, "spravny").contains("už zapnutá"));
    let text = ra.most(pozvanka);
    let text = text.strip_prefix(r#"{"ok":""#).unwrap().strip_suffix(r#""}"#).unwrap().to_string();
    assert!(text.starts_with(&format!("{ADRESA} ")), "{text}");

    // druhý počítač: preklep, cudzí kód, potom pozvánka
    let pripoj =
        |r: &mut Riadenie, t: &str| r.most(&format!(r#"{{"prikaz":"vymena","urob":"pripoj","a":"{t}"}}"#));
    assert!(pripoj(&mut rb, &text[..text.len() - 1]).contains("preklep"));
    assert!(pripoj(&mut rb, &format!("{ADRESA} {}", Tajomstvo::nove([9; 16]).kod())).contains("ok"));
    cakaj(&mut rb, NASTAVENIA, r#""vymena":null"#);
    assert!(pripoj(&mut rb, &text.to_lowercase()).contains("ok"));
    cakaj(&mut rb, NASTAVENIA, r#""stav":"hotova""#);

    // film stiahnutý na prvom počítači je na druhom vidieť ako stiahnutý inde
    let vcera = den(2026, 12, 25) + 20 * 3600;
    let program = |p: &Pocitac| {
        let t = format!(
            r#"{{"format":"program-stanic","verzia":1,"stanice":[{{"id":"a","nazov":"Stanica s archívom"}}],"relacie":[{{"stanica":"a","od":{vcera},"do":{},"nazov":"Neskorá relácia","rok":2012,"druh":"film"}}]}}"#,
            vcera + 5400
        );
        std::fs::write(p.app.parent().unwrap().join("Na stiahnutie/program-vecernica.json"), t).unwrap();
    };
    program(&a);
    program(&b);
    let den_programu = r#"{"prikaz":"program","stanice":["x42"],"den":-1}"#;
    cakaj(&mut ra, den_programu, r#""stiahnute":true,"stiahnute_inde":false,"pozrete":false"#);
    cakaj(&mut rb, den_programu, r#""stiahnute":false,"stiahnute_inde":true,"pozrete":false"#);

    // tretí počítač má Večernicu: pozreté, moje stanice a odporúčania
    let kod = text.split(' ').nth(1).unwrap();
    let mut v =
        Klient::novy(Kluce::z_tajomstva(&Tajomstvo::z_kodu(kod).unwrap()), "cccc3333", Stav::default());
    let mut o = Vecernica(3);
    let hlava = r#""verzia":1,"program":"vecernica","zariadenie":"cccc3333""#;
    let pozrete = film(r#""pozrete":{"ano":true,"zmenene":70}"#);
    v.nastav("t", &format!(r#"{{"format":"stav-titulov",{hlava},"tituly":[{pozrete}]}}"#), 0, &mut o)
        .unwrap();
    let st = r#"{"stanica":"sk.archivna","idStanice":"sk.archivna","nazovStanice":"Stanica s archívom"}"#;
    v.nastav(
        "s",
        &format!(r#"{{"format":"moje-stanice",{hlava},"zmenene":60,"stanice":[{st}]}}"#),
        0,
        &mut o,
    )
    .unwrap();
    let odporucanie = format!(
        r#"{{"stanica":"q","nazovStanice":"Stanica s archívom","od":{},"do":{},"nazov":"Zajtrajšia"}}"#,
        T + 3600,
        T + 7200
    );
    let odporucania = format!(
        r#"{{"format":"odporucania",{hlava},"vytvorene":{T},"zostava":"plagaty","relacie":[{odporucanie}]}}"#
    );
    v.nastav("o", &odporucania, 0, &mut o).unwrap();
    assert_eq!(v.kolo(&mut Spojenie, &mut o, false), Kolo::Hotovo);
    assert_eq!(v.cudzie().count(), 1, "od prvého počítača; druhý nemá čo povedať");
    kolo(&mut rb);
    cakaj(&mut rb, den_programu, r#""stiahnute":false,"stiahnute_inde":true,"pozrete":true"#);
    cakaj(&mut rb, r#"{"prikaz":"stav"}"#, r#""moje_stanice":"42""#);
    cakaj(&mut rb, r#"{"prikaz":"odporucania"}"#, "Zajtrajšia");
    assert!(rb.navrh().is_empty() && rb.rad().snimka().is_empty(), "nič sa samo nesťahuje");

    // nové spustenie: tajomstvo je v úschove, stavy sú hneď aj bez siete
    rb.pri_zatvoreni();
    drop(rb);
    SERVER.lock().unwrap().bez_siete = true;
    let mut rb = b.spusti();
    cakaj(&mut rb, den_programu, r#""stiahnute_inde":true,"pozrete":true"#);
    cakaj(&mut rb, NASTAVENIA, r#""stav":"caka""#);
    SERVER.lock().unwrap().bez_siete = false;

    // v žiadnom súbore nie je kód ani prístup, na serveri nie je čitateľný obsah
    let pristup = SERVER.lock().unwrap().pristup.clone();
    for p in [&a, &b] {
        for s in subory(p.app.parent().unwrap()) {
            let t = String::from_utf8_lossy(&std::fs::read(&s).unwrap()).into_owned();
            assert!(!t.contains(kod) && !t.contains(&pristup) && !t.contains(ADRESA), "{}", s.display());
        }
    }
    let d = SERVER.lock().unwrap().d.clone().unwrap();
    assert_eq!(d.zaznamy.len(), 4);
    assert!(d.zaznamy.values().all(|z| z.1.starts_with("T1Yx") && z.1.len() == 5503));

    // zmazanie všetkého: prvý sa vypne, druhý sa to dozvie a údaje mu ostanú
    kolo(&mut ra);
    assert!(ra.most(r#"{"prikaz":"vymena","urob":"zmaz"}"#).contains("ok"));
    cakaj(&mut ra, NASTAVENIA, r#""vymena":null"#);
    kolo(&mut rb);
    cakaj(&mut rb, NASTAVENIA, r#""stav":"zrusena""#);
    assert!(rb.most(den_programu).contains(r#""stiahnute_inde":true,"pozrete":true"#));
    assert!(rb.most(r#"{"prikaz":"vymena","urob":"odpoj"}"#).contains("ok"));
    cakaj(&mut rb, den_programu, r#""stiahnute_inde":false,"pozrete":false"#);
    assert!(TAJNE.lock().unwrap().is_empty());
    for p in [&a, &b] {
        let _ = std::fs::remove_dir_all(p.app.parent().unwrap());
    }
}

fn subory(d: &Path) -> Vec<PathBuf> {
    let v = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path());
    v.flat_map(|p| if p.is_dir() { subory(&p) } else { vec![p] }).collect()
}
