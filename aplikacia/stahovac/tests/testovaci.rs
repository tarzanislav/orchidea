//! **Testovací režim**: prepnutie v tom istom okne odpojí všetko skutočné a po vypnutí je späť bez zmeny. Testovacia
//! synchronizácia sa nikdy nespojí so skutočnou. Všetky mená sú vymyslené, služby bežia len v pamäti.

#![cfg(not(target_family = "wasm"))]

mod skusobny;
#[path = "../../../vymena/tests/sluzba/mod.rs"]
mod sluzba;

use orchidea_media::json::{self, Json};
use orchidea_stahovac::hostitel::Hostitel;
use orchidea_stahovac::poverenie::Spolocna;
use orchidea_stahovac::prehravanie::Chvila;
use orchidea_stahovac::riadenie::{Prostredie, Riadenie};
use orchidea_stahovac::tajne::UloziskoTajnych;
use orchidea_stahovac::{Ucet, testovaci};
use orchidea_tvprogram::stanice::KatalogStanic;
use orchidea_vymena::{Odpoved, Sluzba, Volanie};
use skusobny::{HESLO, MENO, Server, sluzba as iptv};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

const KATALOG: &str = r#"{"format":"katalog-stanic","verzia":1,"stanice":[{"id":"sk.jednotka","nazov":"Prvá skúšobná","krajina":"SK","plati":["SK"]},{"id":"sk.dvojka","nazov":"Druhá skúšobná","krajina":"SK","plati":["SK"]}]}"#;

fn priecinok(meno: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("orchidea-testovaci-{meno}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Prostredie podľa toho, či je režim v priečinku `d` zapnutý; ako [`orchidea_stahovac::hostitel::prostredie`].
fn prostredie(d: &Path, server: &str) -> Prostredie {
    orchidea_stahovac::siet::nastav_katalog(KatalogStanic::citaj(KATALOG).unwrap());
    let test = testovaci::je_zapnuty(d);
    let priecinok = if test { d.join(testovaci::PRIECINOK) } else { d.to_path_buf() };
    // katalóg je uložený, aby ho program nesťahoval
    std::fs::create_dir_all(priecinok.join("pamat")).unwrap();
    std::fs::write(priecinok.join("pamat/katalog-stanic.json"), KATALOG).unwrap();
    std::fs::write(priecinok.join("pamat/katalog-stanic.cas"), teraz().to_string()).unwrap();
    Prostredie {
        priecinok,
        ucet: if test { testovaci::ucet() } else { Some(Ucet::novy(server, MENO, HESLO).unwrap()) },
        hodiny: teraz,
        pasmo_min: 60,
        uloz_ucet: |_, _| panic!("účet sa nemení"),
        stahovac: Box::new(|_, _, _, _, _| panic!("nič sa nesťahuje")),
        vyber_priecinka: false,
        tajne: UloziskoTajnych { uloz: uloz_t, nacitaj: nacitaj_t, zmaz: zmaz_t },
        ucty: skusobny::ulozisko_uctov(),
        verejne: skusobny::bez_stranok(),
        testovaci: test,
    }
}

fn teraz() -> i64 {
    orchidea_stahovac::system::teraz()
}

/// Obsah súborov, ktoré patria skutočným údajom.
fn subory(d: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut v = BTreeMap::new();
    for e in std::fs::read_dir(d).unwrap().flatten() {
        let c = e.path();
        if c.is_dir() && c.file_name().unwrap() != testovaci::PRIECINOK {
            v.extend(subory(&c));
        } else if c.is_file() && c.file_name().unwrap() != "testovaci-rezim" {
            v.insert(c.clone(), std::fs::read(c).unwrap());
        }
    }
    v
}

fn ano(o: &Json, k: &str) -> bool {
    matches!(o.kluc(k), Some(Json::Bool(true)))
}

#[test]
fn prepne_a_vrati_sa() {
    let d = priecinok("okno");
    let cesty = format!("priecinok={0}/videa\nna_stiahnutie={0}/na\n", d.display());
    std::fs::write(d.join("nastavenia.txt"), cesty).unwrap();
    let server = Server::spusti(iptv);
    let (d2, adresa) = (d.clone(), server.adresa());
    let prepni = Box::new(move |ano| {
        testovaci::zapni(&d2, ano).map_err(|e| e.to_string())?;
        Ok(prostredie(&d2, &adresa))
    });
    let h = Hostitel::spusti(prostredie(&d, &server.adresa()), prepni, None, |_| {}, |_| {}).unwrap();
    let most = |t: &str| json::rozober(h.prikaz(t.into()).as_bytes()).unwrap();
    let ok = |t: &str| {
        let o = most(t);
        o.kluc("ok").cloned().unwrap_or_else(|| panic!("{t}: {}", o.zapis()))
    };
    let cakaj = |t: &str, f: &dyn Fn(&str) -> bool| {
        let od = Instant::now();
        loop {
            let o = most(t).zapis();
            if f(&o) {
                return o;
            }
            assert!(od.elapsed() < Duration::from_secs(20), "{t}: {o}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let (stav, stanice) = (r#"{"prikaz":"stav"}"#, r#"{"prikaz":"stanice"}"#);
    let filmy = r#"{"prikaz":"vod_zoznam","druh":"film"}"#;
    cakaj(stanice, &|o| o.contains("Stanica s archívom"));
    cakaj(filmy, &|o| o.contains("Prvý film"));
    ok(r#"{"prikaz":"oblubena","stanica":"x42"}"#);
    ok(r#"{"prikaz":"vod_oznac","kluc":"f501","co":"pozrete","ano":true}"#);
    let hral = h.otvor(r#"{"druh":"film","kluc":"f502"}"#.into()).unwrap();
    // nech dobehne, čo má pracovník rozrobené
    std::thread::sleep(Duration::from_millis(700));

    ok(r#"{"prikaz":"testovaci_rezim","ano":true}"#);
    let (pred, poziadaviek) = (subory(&d), server.poziadavky().len());
    assert!(ano(&ok(stav), "testovaci"));
    let o = cakaj(stanice, &|o| o.contains("Prvá skúšobná"));
    assert!(o.contains("Druhá skúšobná") && o.contains("cz.ct2") && !o.contains("archívom"), "{o}");
    let o = cakaj(filmy, &|o| o.contains("Kalná voda"));
    assert_eq!(o.matches(r#""kluc":"f"#).count(), 12);
    assert!(!o.contains(r#""pozrete":true"#), "skutočné označenia tu nie sú");
    // označený film je videný aj v programe, kde ho práve vysielajú
    ok(r#"{"prikaz":"vod_oznac","kluc":"f5","co":"pozrete","ano":true}"#);
    let videny = |o: &str| {
        let i = o.find("Kalná voda").map(|i| &o[i..]).unwrap_or_default();
        i.split(r#""nazov""#).next().is_some_and(|r| r.contains(r#""pozrete":true"#))
    };
    cakaj(r#"{"prikaz":"program","stanice":["x1"],"den":0}"#, &videny);
    for t in [
        r#"{"prikaz":"prihlas","server":"http://a.test","meno":"a","heslo":"b"}"#,
        r#"{"prikaz":"vod_stiahni","kluc":"f1"}"#,
        r#"{"prikaz":"nastav","kluc":"priecinok","hodnota":"/tmp"}"#,
        r#"{"prikaz":"kinovna_sparuj","adresa":"a.test"}"#,
    ] {
        assert!(most(t).zapis().contains("V testovacom režime"), "{t}");
    }
    assert!(h.otvor(r#"{"druh":"stanica","kluc":"x1"}"#.into()).unwrap_err().text.contains("neprehráva"));
    // film, ktorý hral pred prepnutím, svoje miesto do nového režimu nezapíše
    hral.pozeranie.miesto(900_000, Some(5_400_000), Chvila::Stoji);
    ok(r#"{"prikaz":"testovaci_rezim","ano":true}"#);
    std::thread::sleep(Duration::from_millis(700));
    assert!(!ok(filmy).zapis().contains(r#""rozpozerane":0"#));
    assert!(pred == subory(&d), "skutočných údajov sa nedotkol");
    assert_eq!(server.poziadavky().len(), poziadaviek, "skutočnej služby sa nič nepýtal");

    ok(r#"{"prikaz":"testovaci_rezim","ano":false}"#);
    assert!(!ano(&ok(stav), "testovaci"));
    let o = cakaj(stanice, &|o| o.contains("Stanica s archívom"));
    assert!(o.contains(r#""oblubena":true"#) && !o.contains("skúšobná"), "{o}");
    let o = cakaj(filmy, &|o| o.contains("Prvý film"));
    assert!(o.contains(r#""pozrete":true"#) && !o.contains("Kalná voda"), "{o}");
    h.ukonci();
    let _ = std::fs::remove_dir_all(&d);
}

// ---------------------------------------------------------------------------------------------- synchronizácia

type Tajne = HashMap<(PathBuf, String), String>;
static TAJNE: LazyLock<Mutex<Tajne>> = LazyLock::new(Default::default);
static SERVERY: LazyLock<Mutex<HashMap<String, sluzba::Server>>> = LazyLock::new(Default::default);
/// Čo sa komu poslalo: adresa a metóda s cestou.
static VOLANIA: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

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

struct Spojenie(String);
impl Sluzba for Spojenie {
    fn volaj(&mut self, v: &Volanie<'_>) -> Option<Odpoved> {
        VOLANIA.lock().unwrap().push((self.0.clone(), format!("{:?} {}", v.metoda, v.cesta)));
        SERVERY.lock().unwrap().entry(self.0.clone()).or_default().volaj(v)
    }
}
const BEZ_SPOLOCNEJ: Spolocna = Spolocna { uloz: |_| Ok(()), nacitaj: || None, zmaz: || Ok(()) };

fn zapisov(adresa: &str) -> usize {
    VOLANIA.lock().unwrap().iter().filter(|v| v.0 == adresa && v.1.starts_with("Put /zaznam")).count()
}

fn program(meno: &str, server: &Server, test: bool) -> Riadenie {
    let d = priecinok(meno);
    testovaci::zapni(&d, test).unwrap();
    let mut r = Riadenie::nova(prostredie(&d, &server.adresa()), Arc::new(|| {}));
    r.vymena().nastav_siet(|a| Box::new(Spojenie(a.into())), BEZ_SPOLOCNEJ);
    r.zapni_pc(None);
    cakaj(&mut r, r#"{"prikaz":"stanice"}"#, if test { "Prvá skúšobná" } else { "Stanica s arch" });
    let film = if test { "Kalná voda" } else { "Prvý film" };
    cakaj(&mut r, r#"{"prikaz":"vod_zoznam","druh":"film"}"#, film);
    r
}

fn cakaj(r: &mut Riadenie, prikaz: &str, text: &str) -> String {
    let od = Instant::now();
    loop {
        r.vymena().teraz();
        r.aktivovane();
        r.spracuj();
        let o = r.most(prikaz);
        if o.contains(text) {
            return o;
        }
        assert!(od.elapsed() < Duration::from_secs(20), "čakanie na {text}: {o}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

const NASTAVENIA: &str = r#"{"prikaz":"nastavenia"}"#;

fn zaloz(r: &mut Riadenie, adresa: &str) -> String {
    let o = r.most(&format!(r#"{{"prikaz":"vymena","urob":"zaloz","a":"{adresa}","b":"spravny"}}"#));
    assert!(o.contains("ok"), "{o}");
    cakaj(r, NASTAVENIA, r#""stav":"hotova""#);
    let t = r.most(r#"{"prikaz":"vymena","urob":"pozvanka"}"#);
    t.strip_prefix(r#"{"ok":""#).unwrap().strip_suffix(r#""}"#).unwrap().to_string()
}

fn pripoj(r: &mut Riadenie, pozvanka: &str) {
    let o = r.most(&format!(r#"{{"prikaz":"vymena","urob":"pripoj","a":"{pozvanka}"}}"#));
    assert!(o.contains("ok"), "{o}");
}

/// Po dobu `ms` nech program robí, čo chce.
fn bez(r: &mut Riadenie, ms: u64) {
    let od = Instant::now();
    while od.elapsed() < Duration::from_millis(ms) {
        r.vymena().teraz();
        r.aktivovane();
        r.spracuj();
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Večernica na tom istom počítači: v testovacom režime sa programy prepoja samy cez priečinok na disku, bez servera
/// a bez jediného zadaného údaja.
#[test]
fn vecernica_na_tom_istom_pocitaci() {
    let s = Server::spusti(iptv);
    let mut r = program("vecernica", &s, true);
    let spolocny = std::env::temp_dir()
        .join(format!("orchidea-testovaci-vecernica-{}", std::process::id()))
        .join("test/na-stiahnutie");
    assert!(spolocny.is_dir(), "priečinok, ktorý pozná aj Večernica");
    assert!(r.most(NASTAVENIA).contains(r#""vecernica":null"#));

    // čo označí Večernica, je o chvíľu tu
    let zapis = |meno: &str, t: String| std::fs::write(spolocny.join(meno), t).unwrap();
    let kedy = teraz();
    zapis(
        "stav-titulov-vecernica.json",
        format!(
            r#"{{"format":"stav-titulov","verzia":1,"program":"vecernica","zariadenie":"v1v1v1v1","tituly":[{{"druh":"film","klucTitulu":"papierova lod|1994","nazov":"Papierová loď","rok":1994,"pozrete":{{"ano":true,"zmenene":{kedy}}}}}]}}"#
        ),
    );
    zapis(
        "moje-stanice-vecernica.json",
        format!(
            r#"{{"format":"moje-stanice","verzia":1,"zmenene":{kedy},"stanice":[{{"stanica":"b","idStanice":"sk.dvojka","nazovStanice":"Druhá skúšobná"}}]}}"#
        ),
    );
    let o = cakaj(&mut r, r#"{"prikaz":"vod_zoznam","druh":"film"}"#, r#""pozrete":true"#);
    assert_eq!(o.matches(r#""pozrete":true"#).count(), 1);
    cakaj(&mut r, r#"{"prikaz":"stav"}"#, r#""moje_stanice":"2""#);
    assert!(!r.most(NASTAVENIA).contains(r#""vecernica":null"#));

    // a naopak: bez servera, najneskôr o pár sekúnd
    r.most(r#"{"prikaz":"vod_oznac","kluc":"f5","co":"pozrete","ano":true}"#);
    r.most(r#"{"prikaz":"oblubena","stanica":"x1"}"#);
    let od = Instant::now();
    let nase = |m: &str| std::fs::read_to_string(spolocny.join(m)).unwrap_or_default();
    while !(nase("stav-titulov-orchidea.json").contains("Kalná voda")
        && nase("moje-stanice-orchidea.json").contains("sk.jednotka"))
    {
        assert!(od.elapsed() < Duration::from_secs(5), "ORCHIDEA svoje označenia nezapísala");
        r.spracuj();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!r.vymena().zapnuta());
    r.pri_zatvoreni();
}

#[test]
fn dva_testovacie_programy() {
    const ADRESA: &str = "https://dva.priklad.test";
    let s = Server::spusti(iptv);
    let (mut a, mut b) = (program("a", &s, true), program("b", &s, true));
    // film označený ešte pred zapnutím nesmie ísť na server skôr než označenie, že je domácnosť testovacia
    a.most(r#"{"prikaz":"vod_oznac","kluc":"f5","co":"pozrete","ano":true}"#);
    let pozvanka = zaloz(&mut a, ADRESA);
    let od = Instant::now();
    while zapisov(ADRESA) < 2 {
        assert!(od.elapsed() < Duration::from_secs(20));
        bez(&mut a, 50);
    }
    pripoj(&mut b, &pozvanka);
    cakaj(&mut b, r#"{"prikaz":"vod_zoznam","druh":"film"}"#, r#""pozrete":true"#);
    b.most(r#"{"prikaz":"oblubena","stanica":"x2"}"#);
    // priečinok sa prezerá raz za 15 sekúnd a stanice sa posielajú najskôr po desiatich
    let od = Instant::now();
    while !a.most(r#"{"prikaz":"stav"}"#).contains(r#""moje_stanice":"2""#) {
        assert!(od.elapsed() < Duration::from_secs(50), "stanica neprišla");
        bez(&mut b, 20);
        bez(&mut a, 20);
    }
    a.pri_zatvoreni();
    b.pri_zatvoreni();
}

#[test]
fn skutocna_a_testovacia_sa_nespoja() {
    const TESTOVACIA: &str = "https://testovacia.priklad.test";
    const SKUTOCNA: &str = "https://skutocna.priklad.test";
    let s = Server::spusti(iptv);
    let (mut t, mut r) = (program("t", &s, true), program("r", &s, false));
    t.most(r#"{"prikaz":"vod_oznac","kluc":"f5","co":"pozrete","ano":true}"#);
    r.most(r#"{"prikaz":"vod_oznac","kluc":"f501","co":"pozrete","ano":true}"#);
    let pozvanka = zaloz(&mut t, TESTOVACIA);
    while zapisov(TESTOVACIA) < 2 {
        bez(&mut t, 50);
    }

    // obyčajný program pozvánku do testovacej domácnosti odmietne a nič do nej nepošle
    let pred = zapisov(TESTOVACIA);
    bez(&mut t, 100);
    pripoj(&mut r, &pozvanka);
    let od = Instant::now();
    while r.vymena().zapnuta() {
        assert!(od.elapsed() < Duration::from_secs(20), "neodpojil sa");
        bez(&mut r, 20);
    }
    assert_eq!(zapisov(TESTOVACIA), pred);
    let o = r.most(r#"{"prikaz":"vod_zoznam","druh":"film"}"#);
    assert_eq!(o.matches(r#""pozrete":true"#).count(), 1, "vymyslené sa k skutočnému nepridalo");

    // a testovací sa odpojí od skutočnej
    let od = Instant::now();
    while t.vymena().zapnuta() {
        assert!(od.elapsed() < Duration::from_secs(20));
        t.spracuj();
        t.most(r#"{"prikaz":"vymena","urob":"odpoj"}"#);
        std::thread::sleep(Duration::from_millis(10));
    }
    let pozvanka = zaloz(&mut r, SKUTOCNA);
    while zapisov(SKUTOCNA) < 1 {
        bez(&mut r, 50);
    }
    bez(&mut r, 200);
    let pred = zapisov(SKUTOCNA);
    pripoj(&mut t, &pozvanka);
    let od = Instant::now();
    while t.vymena().zapnuta() {
        assert!(od.elapsed() < Duration::from_secs(20), "neodpojil sa");
        bez(&mut t, 20);
    }
    assert_eq!(zapisov(SKUTOCNA), pred, "do skutočnej domácnosti nič neposlal");
    t.pri_zatvoreni();
    r.pri_zatvoreni();
}
