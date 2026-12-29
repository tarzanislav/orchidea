//! Synchronizácia dvoch počítačov s ORCHIDEOU a jedného s Večernicou cez skúšobnú službu: založenie, pozvánka, stav
//! titulov, moje stanice, odporúčania, nové spustenie, výpadok, pozvánka od iného programu na tom istom počítači,
//! skopírovaný disk a zmazanie všetkého. Všetky mená sú vymyslené.
//!
//! **Proti skutočnej službe** (repozitár tarzanislav/vymena spustený na tomto počítači):
//! `VYMENA_SLUZBA=http://127.0.0.1:8787 VYMENA_KOD=<zakladací kód> cargo test -p orchidea-stahovac --test vymena --
//! --include-ignored --test-threads 1`. Bez premenných beží služba v pamäti.

mod skusobny;
#[path = "../../../vymena/tests/sluzba/mod.rs"]
mod sluzba;

use orchidea_media::json::{self, Json};
use orchidea_stahovac::katalog_stanic::{SUBOR_CASU, SUBOR_KATALOGU};
use orchidea_stahovac::poverenie::Spolocna;
use orchidea_stahovac::riadenie::{Prostredie, Riadenie};
use orchidea_stahovac::tajne::UloziskoTajnych;
use orchidea_stahovac::ucet::Ucet;
use orchidea_vymena::{
    Klient, Kluce, Kolo, Metoda, Odpoved, Okolie, Sluzba, Stav, Tajomstvo, Volanie, Zrusenie,
};
use skusobny::{HESLO, MENO, T, den};
use sluzba::nahoda;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

static SERVER: LazyLock<Mutex<Stred>> = LazyLock::new(|| {
    let sluzba: Box<dyn Sluzba + Send> = match skutocna() {
        Some((adresa, _)) => orchidea_stahovac::vymena::web(&adresa),
        None => Box::<sluzba::Server>::default(),
    };
    Mutex::new(Stred { sluzba, volani: 0, bez_siete: false, pristup: String::new(), obaly: BTreeMap::new() })
});
static TAJNE: LazyLock<Mutex<HashMap<(PathBuf, String), String>>> = LazyLock::new(Default::default);
static SPOLOCNA: Mutex<Option<String>> = Mutex::new(None);
static CAS: AtomicI64 = AtomicI64::new(T);
const ADRESA: &str = "https://vymena.priklad.test";

/// Adresa a zakladací kód skutočnej služby na tomto počítači.
fn skutocna() -> Option<(String, String)> {
    Some((std::env::var("VYMENA_SLUZBA").ok()?, std::env::var("VYMENA_KOD").ok()?))
}

/// Medzi programami a službou: počíta volania, vie sa odpojiť a pamätá si, čo je na serveri.
struct Stred {
    sluzba: Box<dyn Sluzba + Send>,
    volani: usize,
    bez_siete: bool,
    pristup: String,
    obaly: BTreeMap<String, String>,
}

impl Sluzba for Stred {
    fn volaj(&mut self, v: &Volanie<'_>) -> Option<Odpoved> {
        self.volani += 1;
        if self.bez_siete {
            return None;
        }
        self.pristup.clone_from(&v.pristup);
        let o = self.sluzba.volaj(v)?;
        match (v.metoda, v.telo) {
            (Metoda::Put, Some(t)) if o.stav == 200 => drop(self.obaly.insert(v.cesta.clone(), t.into())),
            (Metoda::Delete, _) if o.stav == 200 => drop(self.obaly.remove(&v.cesta)),
            _ => {}
        }
        Some(o)
    }
}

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

const SPOLOCNE: Spolocna = Spolocna {
    uloz: |t| {
        *SPOLOCNA.lock().unwrap() = Some(t.into());
        Ok(())
    },
    nacitaj: || SPOLOCNA.lock().unwrap().clone(),
    zmaz: || {
        *SPOLOCNA.lock().unwrap() = None;
        Ok(())
    },
};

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
        // katalóg staníc je uložený, aby ho program nesťahoval; stanicu sk.neznama v ňom nemá
        let katalog = r#"{"format":"katalog-stanic","verzia":1,"stanice":[{"id":"sk.archivna","nazov":"Stanica s archívom","krajina":"SK","plati":["SK"]}]}"#;
        std::fs::write(app.join("pamat").join(SUBOR_KATALOGU), katalog).unwrap();
        std::fs::write(app.join("pamat").join(SUBOR_CASU), T.to_string()).unwrap();
        Pocitac { app, iptv: skusobny::Server::spusti(skusobny::sluzba) }
    }

    fn spusti(&self) -> Riadenie {
        let p = Prostredie {
            priecinok: self.app.clone(),
            ucet: Some(Ucet::novy(&self.iptv.adresa(), MENO, HESLO).unwrap()),
            hodiny: || CAS.load(Ordering::Relaxed),
            pasmo_min: 60,
            uloz_ucet: |_, _| Ok(()),
            stahovac: Box::new(|_, _, _, _, _| panic!("z webu sa nikdy nič nesťahuje")),
            vyber_priecinka: false,
            tajne: UloziskoTajnych { uloz: uloz_t, nacitaj: nacitaj_t, zmaz: zmaz_t },
            ucty: skusobny::ulozisko_uctov(),
            verejne: skusobny::bez_stranok(),
            testovaci: false,
        };
        let mut r = Riadenie::nova(p, Arc::new(|| {}));
        r.vymena().nastav_siet(siet, SPOLOCNE);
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

struct Vecernica;
impl Okolie for Vecernica {
    fn teraz(&self) -> i64 {
        T
    }
    fn nahoda(&mut self, b: &mut [u8]) -> bool {
        b.copy_from_slice(&orchidea_siet::http::nahoda_jadra(b.len()).unwrap());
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
    assert!(ra.most(NASTAVENIA).contains(r#""vymena":{"stav":"vypnuta""#), "predvolene vypnutá");

    let spravny = skutocna().map_or("spravny".to_string(), |s| s.1);
    // založenie: zlá adresa, zlý kód, potom správny; pozvánka sa ukáže až keď platí
    let zaloz = |r: &mut Riadenie, adresa: &str, kod: &str| {
        r.most(&format!(r#"{{"prikaz":"vymena","urob":"zaloz","a":"{adresa}","b":"{kod}"}}"#))
    };
    let pozvanka = r#"{"prikaz":"vymena","urob":"pozvanka"}"#;
    assert!(zaloz(&mut ra, "http://vymena.priklad.test", &spravny).contains("https://"));
    assert!(zaloz(&mut ra, ADRESA, "zly").contains("ok"));
    assert_eq!(ra.most(pozvanka), r#"{"ok":null}"#);
    cakaj(&mut ra, NASTAVENIA, r#""vymena":{"stav":"vypnuta""#);
    assert_eq!(*SPOLOCNA.lock().unwrap(), None, "nepotvrdená pozvánka sa neponúka");
    assert!(TAJNE.lock().unwrap().is_empty(), "nepotvrdené tajomstvo sa neukladá");
    assert!(zaloz(&mut ra, &format!("{ADRESA}/"), &spravny).contains("ok"));
    cakaj(&mut ra, NASTAVENIA, r#""stav":"hotova""#);
    assert!(zaloz(&mut ra, ADRESA, &spravny).contains("už zapnutá"));
    // najprv sa len číta (nesmie to byť testovacia domácnosť), svoje údaje pošle až ďalšie kolo
    kolo(&mut ra);
    let text = ra.most(pozvanka);
    let text = text.strip_prefix(r#"{"ok":""#).unwrap().strip_suffix(r#""}"#).unwrap().to_string();
    assert!(text.starts_with(&format!("{ADRESA} ")), "{text}");

    // druhý počítač: preklep, cudzí kód, potom pozvánka
    let pripoj =
        |r: &mut Riadenie, t: &str| r.most(&format!(r#"{{"prikaz":"vymena","urob":"pripoj","a":"{t}"}}"#));
    assert!(pripoj(&mut rb, &text[..text.len() - 1]).contains("preklep"));
    assert!(pripoj(&mut rb, &format!("{ADRESA} {}", Tajomstvo::nove([9; 16]).kod())).contains("ok"));
    cakaj(&mut rb, NASTAVENIA, r#""vymena":{"stav":"vypnuta""#);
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
    let mut o = Vecernica;
    let hlava = r#""verzia":1,"program":"vecernica","zariadenie":"cccc3333""#;
    let pozrete = film(r#""pozrete":{"ano":true,"zmenene":70}"#);
    v.nastav("t", &format!(r#"{{"format":"stav-titulov",{hlava},"tituly":[{pozrete}]}}"#), 0, &mut o)
        .unwrap();
    let st = [("sk.archivna", "Stanica s archívom"), ("sk.neznama", "Neznáma")]
        .map(|(id, n)| format!(r#"{{"stanica":"{id}","idStanice":"{id}","nazovStanice":"{n}"}}"#))
        .join(",");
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
    // prevzatý zoznam druhý počítač znova neposiela; bez stanice, ktorú nepozná, by ju zmazal prvému
    kolo(&mut rb);
    kolo(&mut ra);
    cakaj(&mut ra, r#"{"prikaz":"stav"}"#, r#""moje_stanice":"42""#);
    let pamat = std::fs::read_to_string(a.app.join("pamat/moje-stanice.txt")).unwrap();
    assert!(pamat.contains("sk.neznama"), "{pamat}");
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
    let obaly = SERVER.lock().unwrap().obaly.clone();
    assert_eq!(obaly.len(), 4);
    assert!(obaly.values().all(|z| z.starts_with("T1Yx") && z.len() == 5503));

    // iný program na tom istom počítači: pozvánku nájde, pripojí sa až po áno a na odmietnutú sa už nepýta
    assert_eq!(SPOLOCNA.lock().unwrap().as_deref(), Some(text.as_str()));
    let c = Pocitac::novy("c", "dddd4444", "");
    let mut rc = c.spusti();
    assert_eq!(ra.vymena().ponuka(), None, "zapnutá sa nepýta");
    assert_eq!(rc.vymena().ponuka().as_deref(), Some(ADRESA));
    assert!(rc.most(r#"{"prikaz":"vymena","urob":"nechcem"}"#).contains("ok"));
    assert_eq!(rc.vymena().ponuka(), None);
    let ina = format!("{ADRESA} {}", Tajomstvo::nove([7; 16]).kod());
    *SPOLOCNA.lock().unwrap() = Some(ina.clone());
    assert!(rc.vymena().ponuka().is_some(), "iná pozvánka je nová otázka");
    *SPOLOCNA.lock().unwrap() = Some(text.clone());
    assert!(rc.most(r#"{"prikaz":"vymena","urob":"prijmi"}"#).contains("ok"));
    cakaj(&mut rc, NASTAVENIA, r#""stav":"hotova""#);
    *SPOLOCNA.lock().unwrap() = Some(ina.clone());
    let odpoj = |r: &mut Riadenie| {
        let od = Instant::now();
        while !r.most(r#"{"prikaz":"vymena","urob":"odpoj"}"#).contains("ok") {
            assert!(od.elapsed() < Duration::from_secs(20));
            r.aktivovane();
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    odpoj(&mut rc);
    assert_eq!(*SPOLOCNA.lock().unwrap(), Some(ina), "cudzia pozvánka ostane");
    *SPOLOCNA.lock().unwrap() = Some(text.clone());
    drop(rc);

    // skopírovaný disk druhého počítača: na každom sa stiahne niečo iné a do pár kôl má každý svoje označenie
    rb.pri_zatvoreni();
    drop(rb);
    let kopia = Pocitac::novy("kopia", "bbbb2222", "");
    for s in subory(&b.app.join("pamat")) {
        std::fs::copy(&s, kopia.app.join("pamat").join(s.file_name().unwrap())).unwrap();
    }
    uloz_t(&kopia.app, "vymena", &text).unwrap();
    let oznacenie = |p: &Pocitac| {
        let t = std::fs::read_to_string(p.app.join("pamat/stav-titulov.json")).unwrap();
        json::rozober(t.as_bytes()).unwrap().kluc("zariadenie").and_then(Json::text).unwrap()
    };
    assert_eq!(oznacenie(&b), oznacenie(&kopia));
    let mut kol = 0;
    while oznacenie(&b) == oznacenie(&kopia) {
        for (i, p) in [&b, &kopia].into_iter().enumerate() {
            CAS.fetch_add(400, Ordering::Relaxed);
            let c = p.app.join("pamat/stav-titulov.json");
            let nazov = format!("Vymyslený film {kol}{i}");
            let film = format!(
                r#""tituly":[{{"druh":"film","nazov":"{nazov}","klucTitulu":"{}|2020","rok":2020,"stiahnute":{{"ano":true,"zmenene":{}}}}},"#,
                nazov.to_lowercase().replace('ý', "y"),
                CAS.load(Ordering::Relaxed)
            );
            let t = std::fs::read_to_string(&c).unwrap();
            assert!(t.contains(r#""tituly":["#));
            let t = t.replacen(r#""tituly":["#, &film, 1).replace("},]", "}]").replace("}},\n]", "}}\n]");
            json::rozober(t.as_bytes()).unwrap();
            std::fs::write(&c, t).unwrap();
            let mut r = p.spusti();
            kolo(&mut r);
            kolo(&mut r);
            r.pri_zatvoreni();
        }
        kol += 1;
        assert!(kol < 6, "kópia sa nenašla");
    }
    program(&kopia);
    let (mut rb, mut rk) = (b.spusti(), kopia.spusti());
    println!("skopírovaný počítač dostal nové označenie po {kol} zmenách");
    for _ in 0..3 {
        for r in [&mut rb, &mut rk] {
            CAS.fetch_add(400, Ordering::Relaxed);
            kolo(r);
        }
    }
    let o = (oznacenie(&b), oznacenie(&kopia));
    assert!(o.0 != o.1 && rb.vymena().klient().unwrap().odoslane());
    assert!(rk.vymena().klient().unwrap().odoslane());
    cakaj(&mut rb, den_programu, r#""stiahnute_inde":true,"pozrete":true"#);
    cakaj(&mut rk, den_programu, r#""stiahnute_inde":true,"pozrete":true"#);
    odpoj(&mut rk);
    *SPOLOCNA.lock().unwrap() = Some(text.clone());

    // zmazanie všetkého: prvý sa vypne, druhý sa to dozvie a údaje mu ostanú
    kolo(&mut ra);
    assert!(ra.most(r#"{"prikaz":"vymena","urob":"zmaz"}"#).contains("ok"));
    cakaj(&mut ra, NASTAVENIA, r#""vymena":{"stav":"vypnuta""#);
    kolo(&mut rb);
    cakaj(&mut rb, NASTAVENIA, r#""stav":"zrusena""#);
    assert!(rb.most(den_programu).contains(r#""stiahnute_inde":true,"pozrete":true"#));
    assert!(rb.most(r#"{"prikaz":"vymena","urob":"odpoj"}"#).contains("ok"));
    // videné z iných počítačov ostane, stiahnuté inde už nie
    cakaj(&mut rb, den_programu, r#""stiahnute_inde":false,"pozrete":true"#);
    assert!(TAJNE.lock().unwrap().is_empty());
    assert_eq!(*SPOLOCNA.lock().unwrap(), None, "zrušená domácnosť sa už neponúka");
    for p in [&a, &b, &c, &kopia] {
        let _ = std::fs::remove_dir_all(p.app.parent().unwrap());
    }
}

fn subory(d: &Path) -> Vec<PathBuf> {
    let v = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path());
    v.flat_map(|p| if p.is_dir() { subory(&p) } else { vec![p] }).collect()
}

/// Skutočná služba s poruchami podľa želania.
struct Skutocna {
    web: Box<dyn Sluzba + Send>,
    kluce: Kluce,
    strat_odpoved: bool,
    bez_siete: bool,
    dalej: Option<Odpoved>,
}

impl Sluzba for Skutocna {
    fn volaj(&mut self, v: &Volanie<'_>) -> Option<Odpoved> {
        if self.bez_siete {
            return None;
        }
        if let Some(o) = self.dalej.take() {
            return Some(o);
        }
        let o = self.web.volaj(v);
        if std::mem::take(&mut self.strat_odpoved) { None } else { o }
    }
}

impl Skutocna {
    fn get(&mut self, cesta: String) -> Odpoved {
        let v =
            Volanie { metoda: Metoda::Get, cesta, pristup: self.kluce.pristup(), hlavicka: None, telo: None };
        self.web.volaj(&v).expect("služba beží")
    }
}

impl nahoda::Skuska for Skutocna {
    fn poruchy(&mut self, strat_odpoved: bool, bez_siete: bool, dalej: Option<Odpoved>) {
        (self.strat_odpoved, self.bez_siete, self.dalej) = (strat_odpoved, bez_siete, dalej);
    }
    // obnova databázy sa skúša zvlášť, chce nové spustenie služby
    fn zalohuj(&mut self) {}
    fn obnov(&mut self) {}
    /// Plánovač o 91 dní zmaže všetky neobnovené záznamy, o ďalších 92 na ich mená zabudne.
    fn zabudni(&mut self) {
        let teraz = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
        for dni in [91, 183] {
            let cas = teraz + dni * 86_400_000;
            assert_eq!(self.get(format!("/cdn-cgi/handler/scheduled?time={cas}")).stav, 200);
        }
    }
    fn zaznamov(&mut self) -> usize {
        let (mut od, mut spolu) = (0, 0);
        loop {
            let o = self.get(format!("/zmeny?od={od}&vsetko=1"));
            let j = json::rozober(o.telo.as_bytes()).unwrap();
            spolu += j.kluc("zaznamy").unwrap().prvky().len();
            od = j.kluc("cislo").and_then(Json::cele).unwrap();
            if j.kluc("dalsie").and_then(Json::logicka) != Some(true) {
                return spolu;
            }
        }
    }
}

/// Náhodné priebehy proti skutočnej službe, každý vo vlastnej domácnosti, ktorá sa potom zruší.
#[test]
#[ignore = "chce spustenú službu (VYMENA_SLUZBA, VYMENA_KOD)"]
fn nahodne_vypadky_so_skutocnou_sluzbou() {
    let (adresa, kod) = skutocna().expect("VYMENA_SLUZBA a VYMENA_KOD");
    let behov = std::env::var("ORCHIDEA_BEHOV").ok().and_then(|b| b.parse().ok()).unwrap_or(20);
    for beh in 0..behov {
        let t: [u8; 16] = orchidea_siet::http::nahoda_jadra(16).unwrap().try_into().unwrap();
        let kluce = || Kluce::z_tajomstva(&Tajomstvo::nove(t));
        let web = || orchidea_stahovac::vymena::web(&adresa);
        let mut spravca = Klient::novy(kluce(), "", Stav::default());
        assert_eq!(spravca.zaloz(web().as_mut(), &kod), orchidea_vymena::Zalozenie::Hotovo);
        assert_eq!(spravca.zaloz(web().as_mut(), &kod), orchidea_vymena::Zalozenie::Hotovo, "opakované");
        let mut s =
            Skutocna { web: web(), kluce: kluce(), strat_odpoved: false, bez_siete: false, dalej: None };
        nahoda::beh(beh, 150, &kluce, &mut s);
        assert_eq!(spravca.zrus_domacnost(web().as_mut()), Zrusenie::Hotovo);
        assert_eq!(s.get("/zmeny?od=0&vsetko=1".into()).stav, 410);
    }
}

/// Veľká domácnosť: 5 000 titulov v dávkach a sto malých záznamov, viac strán naraz.
#[test]
#[ignore = "chce spustenú službu (VYMENA_SLUZBA, VYMENA_KOD)"]
fn velka_domacnost_so_skutocnou_sluzbou() {
    use orchidea_tvprogram::stav_titulov::{Subor, Znacka};
    let (adresa, kod) = skutocna().expect("VYMENA_SLUZBA a VYMENA_KOD");
    let t: [u8; 16] = orchidea_siet::http::nahoda_jadra(16).unwrap().try_into().unwrap();
    let klient = |z: &str| Klient::novy(Kluce::z_tajomstva(&Tajomstvo::nove(t)), z, Stav::default());
    let mut web = orchidea_stahovac::vymena::web(&adresa);
    let (mut a, mut b, mut o) = (klient("aaaa1111"), klient("bbbb2222"), Vecernica);
    assert_eq!(a.zaloz(web.as_mut(), &kod), orchidea_vymena::Zalozenie::Hotovo);
    let znacka = Some(Znacka { ano: true, zmenene: 1_798_390_800 });
    let tituly = (0..5000).map(|i| orchidea_tvprogram::stav_titulov::StavTitulu {
        nazov: Some(format!("Vymyslený film s poriadne dlhým názvom číslo {i}")),
        povodny: Some(format!("An Invented Film With A Rather Long Title Number {i}")),
        rok: Some(1950 + i % 70),
        pozrete: znacka,
        chcem: znacka,
        stiahnute: znacka,
        ..Default::default()
    });
    let nas = Subor {
        zariadenie: "aaaa1111".into(),
        program: Some("orchidea".into()),
        tituly: tituly.map(|t| t.s_klucom()).collect(),
    };
    let davky = nas.davky(&[]);
    for (nazov, obsah) in &davky {
        a.nastav(nazov, obsah, 300, &mut o).unwrap();
    }
    for i in 0..100 {
        a.nastav(&format!("maly-{i}"), &format!(r#"{{"format":"skuska","n":{i}}}"#), 0, &mut o).unwrap();
    }
    assert_eq!(a.kolo(web.as_mut(), &mut o, false), Kolo::Hotovo);
    assert!(a.odoslane());
    assert_eq!(b.kolo(web.as_mut(), &mut o, false), Kolo::Hotovo);
    let mut ma: Vec<&str> = davky.iter().map(|d| d.1.as_str()).collect();
    let mut prislo: Vec<&str> = b.cudzie().filter(|t| t.contains("stav-titulov")).collect();
    ma.sort_unstable();
    prislo.sort_unstable();
    assert!(ma == prislo && b.cudzie().count() == davky.len() + 100, "{} dávok", davky.len());
    let bajtov: usize = ma.iter().map(|t| t.len()).sum();
    println!("dávok {}, spolu {} KiB", davky.len(), bajtov / 1024);
    assert_eq!(a.zrus_domacnost(web.as_mut()), Zrusenie::Hotovo);
}

/// Obnova databázy zo zálohy po fázach; medzi nimi skript službu zastaví a vymení jej databázu. Po fáze 1 sa databáza
/// odloží, po fáze 2 sa vráti.
#[test]
#[ignore = "chce spustenú službu a premenné VYMENA_FAZA, VYMENA_PRIECINOK"]
fn obnova_databazy_skutocnej_sluzby() {
    let (Ok(faza), Ok(d)) = (std::env::var("VYMENA_FAZA"), std::env::var("VYMENA_PRIECINOK")) else { return };
    let d = Path::new(&d);
    let (adresa, kod) = skutocna().expect("VYMENA_SLUZBA a VYMENA_KOD");
    let mut web = orchidea_stahovac::vymena::web(&adresa);
    struct Pocitac<'a>(&'a Path, &'static str, i64);
    impl Okolie for Pocitac<'_> {
        fn teraz(&self) -> i64 {
            self.2
        }
        fn nahoda(&mut self, b: &mut [u8]) -> bool {
            b.copy_from_slice(&orchidea_siet::http::nahoda_jadra(b.len()).unwrap());
            true
        }
        fn uloz(&mut self, s: &Stav) {
            std::fs::write(self.0.join(self.1), s.zapis()).unwrap();
        }
    }
    let tajomstvo = d.join("tajomstvo");
    if faza == "1" {
        let t = Tajomstvo::nove(orchidea_siet::http::nahoda_jadra(16).unwrap().try_into().unwrap());
        std::fs::write(&tajomstvo, t.kod()).unwrap();
    }
    let t = Tajomstvo::z_kodu(&std::fs::read_to_string(&tajomstvo).unwrap()).unwrap();
    let klient = |z: &'static str| {
        let stav = std::fs::read_to_string(d.join(z)).ok().and_then(|t| Stav::citaj(&t)).unwrap_or_default();
        Klient::novy(Kluce::z_tajomstva(&t), "", stav)
    };
    let (mut a, mut b) = (klient("a"), klient("b"));
    let cas = T + 3600 * faza.parse::<i64>().unwrap();
    let (mut oa, mut ob) = (Pocitac(d, "a", cas), Pocitac(d, "b", cas));
    let obsah = |kto: &str, n: u32| format!(r#"{{"format":"skuska","kto":"{kto}","n":{n}}}"#);
    let cudzie = |k: &Klient| {
        let mut v: Vec<String> = k.cudzie().map(String::from).collect();
        v.sort();
        v
    };
    match faza.as_str() {
        "1" => {
            assert_eq!(a.zaloz(web.as_mut(), &kod), orchidea_vymena::Zalozenie::Hotovo);
            a.nastav("x", &obsah("a", 1), 0, &mut oa).unwrap();
            a.nastav("stary", &obsah("a", 2), 0, &mut oa).unwrap();
            a.kolo(web.as_mut(), &mut oa, false);
            b.kolo(web.as_mut(), &mut ob, false);
        }
        "2" => {
            a.nastav("x", &obsah("a", 3), 0, &mut oa).unwrap();
            a.nastav("y", &obsah("a", 4), 0, &mut oa).unwrap();
            a.zmaz("stary");
            a.kolo(web.as_mut(), &mut oa, false);
            a.kolo(web.as_mut(), &mut oa, false);
            b.kolo(web.as_mut(), &mut ob, false);
            assert_eq!(cudzie(&b), [obsah("a", 3), obsah("a", 4)]);
        }
        "3" => {
            // b má vyššie číslo, než server pozná: načíta všetko, staršie neprijme a zmazaný sa zatiaľ vráti (odstráni
            // ho a, keď sa o obnove dozvie); potom b čísla dobehne
            b.kolo(web.as_mut(), &mut ob, false);
            assert_eq!(cudzie(&b), [obsah("a", 2), obsah("a", 3)]);
            for n in 0..9 {
                b.nastav(&format!("b{n}"), &obsah("b", n), 0, &mut ob).unwrap();
            }
            b.kolo(web.as_mut(), &mut ob, false);
            a.kolo(web.as_mut(), &mut oa, false);
            assert!(a.odoslane(), "a ešte o obnove nevie");
            oa.2 += 86_400;
            a.kolo(web.as_mut(), &mut oa, false);
            b.kolo(web.as_mut(), &mut ob, false);
            assert_eq!(cudzie(&b), [obsah("a", 3), obsah("a", 4)]);
            assert_eq!(a.cudzie().count(), 9);
            assert_eq!(a.zrus_domacnost(web.as_mut()), Zrusenie::Hotovo);
        }
        f => panic!("neznáma fáza {f}"),
    }
}
