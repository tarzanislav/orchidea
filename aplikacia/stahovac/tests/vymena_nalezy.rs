//! Nálezy nezávislej kontroly synchronizácie cez web (28. 12. 2026) s celým programom: každý má skúšku, že je
//! opravený. Služba beží len v pamäti, všetky mená sú vymyslené.

mod skusobny;
#[path = "../../../vymena/tests/sluzba/mod.rs"]
mod sluzba;

use orchidea_stahovac::poverenie::Spolocna;
use orchidea_stahovac::riadenie::{Prostredie, Riadenie};
use orchidea_stahovac::tajne::UloziskoTajnych;
use orchidea_stahovac::ucet::Ucet;
use orchidea_vymena::{Klient, Kluce, Kolo, Odpoved, Okolie, Sluzba, Stav, Tajomstvo, Volanie, Zrusenie};
use skusobny::{HESLO, MENO, T};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

/// Jedna služba v pamäti na každú adresu, aby si skúšky neprekážali.
static SERVERY: LazyLock<Mutex<HashMap<String, sluzba::Server>>> = LazyLock::new(Default::default);
static VOLANI: AtomicI64 = AtomicI64::new(0);
static TAJNE: LazyLock<Mutex<HashMap<(PathBuf, String), String>>> = LazyLock::new(Default::default);
static CAS: AtomicI64 = AtomicI64::new(T);

struct Spojenie(String);
impl Sluzba for Spojenie {
    fn volaj(&mut self, v: &Volanie<'_>) -> Option<Odpoved> {
        VOLANI.fetch_add(1, Ordering::Relaxed);
        SERVERY.lock().unwrap().entry(self.0.clone()).or_default().volaj(v)
    }
}
fn siet(adresa: &str) -> Box<dyn Sluzba + Send> {
    Box::new(Spojenie(adresa.into()))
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
const BEZ_SPOLOCNEJ: Spolocna = Spolocna { uloz: |_| Ok(()), nacitaj: || None, zmaz: || Ok(()) };

struct Pocitac {
    app: PathBuf,
    iptv: skusobny::Server,
}

fn film(nazov: &str, stav: &str) -> String {
    let kluc = nazov.to_lowercase();
    format!(r#"{{"druh":"film","klucTitulu":"{kluc}|2012","nazov":"{nazov}","rok":2012,{stav}}}"#)
}

impl Pocitac {
    fn novy(meno: &str, zariadenie: &str, tituly: &str) -> Pocitac {
        let d = std::env::temp_dir().join(format!("orchidea-kontrola-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let app = d.join("app");
        std::fs::create_dir_all(app.join("pamat")).unwrap();
        let cesty = format!(
            "priecinok={}\nna_stiahnutie={}\n",
            d.join("videa").display(),
            d.join("Na stiahnutie").display()
        );
        std::fs::write(app.join("nastavenia.txt"), cesty).unwrap();
        let p = Pocitac { app, iptv: skusobny::Server::spusti(skusobny::sluzba) };
        p.zapis_tituly(zariadenie, tituly);
        p
    }

    fn subor_titulov(&self) -> PathBuf {
        self.app.join("pamat/stav-titulov.json")
    }

    fn zapis_tituly(&self, zariadenie: &str, tituly: &str) {
        let stav = format!(
            r#"{{"format":"stav-titulov","verzia":1,"program":"orchidea","zariadenie":"{zariadenie}","tituly":[{tituly}]}}"#
        );
        std::fs::write(self.subor_titulov(), stav).unwrap();
    }

    /// Program bez jediného kroku.
    fn otvor(&self) -> Riadenie {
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
        r.vymena().nastav_siet(siet, BEZ_SPOLOCNEJ);
        r.zapni_pc(None);
        r
    }

    fn spusti(&self) -> Riadenie {
        let mut r = self.otvor();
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

/// Jedno celé kolo na želanie človeka, o 400 sekúnd neskôr (odstup zápisov titulov je 300).
fn kolo(r: &mut Riadenie) {
    let volani = VOLANI.load(Ordering::Relaxed);
    CAS.fetch_add(400, Ordering::Relaxed);
    let od = Instant::now();
    while r.vymena().klient().is_none() {
        r.aktivovane();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(r.most(r#"{"prikaz":"vymena","urob":"teraz"}"#).contains("ok"));
    while VOLANI.load(Ordering::Relaxed) == volani || r.vymena().klient().is_none() {
        assert!(od.elapsed() < Duration::from_secs(20), "kolo sa neskončilo");
        r.aktivovane();
        std::thread::sleep(Duration::from_millis(5));
    }
    r.aktivovane();
}

fn zaloz(r: &mut Riadenie, adresa: &str) -> String {
    let o = r.most(&format!(r#"{{"prikaz":"vymena","urob":"zaloz","a":"{adresa}","b":"spravny"}}"#));
    assert!(o.contains("ok"), "{o}");
    cakaj(r, NASTAVENIA, r#""stav":"hotova""#);
    let t = r.most(r#"{"prikaz":"vymena","urob":"pozvanka"}"#);
    t.strip_prefix(r#"{"ok":""#).unwrap().strip_suffix(r#""}"#).unwrap().to_string()
}

struct Citatel;
impl Okolie for Citatel {
    fn teraz(&self) -> i64 {
        CAS.load(Ordering::Relaxed)
    }
    fn nahoda(&mut self, b: &mut [u8]) -> bool {
        b.copy_from_slice(&orchidea_siet::http::nahoda_jadra(b.len()).unwrap());
        true
    }
    fn uloz(&mut self, _: &Stav) {}
}

/// Všetko, čo je práve na serveri, očami nového počítača s pozvánkou.
fn na_serveri(adresa: &str, pozvanka: &str) -> String {
    let kod = pozvanka.split(' ').nth(1).unwrap();
    let kluce = Kluce::z_tajomstva(&Tajomstvo::z_kodu(kod).unwrap());
    let mut k = Klient::novy(kluce, "citatel1", Stav::default());
    assert_eq!(k.kolo(&mut Spojenie(adresa.into()), &mut Citatel, false), Kolo::Hotovo);
    k.cudzie().collect::<Vec<_>>().join("\n")
}

/// N4 s celým programom: súbor so stavom titulov sa nedá prečítať. Program si dá nové označenie a svoje údaje si
/// vezme z uloženého stavu výmeny, aj čo je stiahnuté.
#[test]
fn n4_poskodeny_stav_titulov_sa_obnovi() {
    const ADRESA: &str = "https://n4.priklad.test";
    let stav = r#""stiahnute":{"ano":true,"zmenene":50},"pozrete":{"ano":true,"zmenene":60}"#;
    let a = Pocitac::novy("n4", "aaaa1111", &film("Neskorá relácia", stav));
    let mut r = a.spusti();
    let pozvanka = zaloz(&mut r, ADRESA);
    kolo(&mut r);
    assert!(na_serveri(ADRESA, &pozvanka).contains("Neskorá relácia"), "na serveri je");
    let stav_vymeny = std::fs::read_to_string(a.app.join("pamat/vymena.json")).unwrap();
    assert!(stav_vymeny.contains("Neskorá relácia"), "aj v uloženom stave výmeny je");
    r.pri_zatvoreni();
    drop(r);

    // výpadok prúdu: súbor má správne meno, ale nie obsah
    std::fs::write(a.subor_titulov(), "").unwrap();
    let mut r = a.spusti();
    for _ in 0..3 {
        kolo(&mut r);
    }
    r.pri_zatvoreni();
    drop(r);
    let server = na_serveri(ADRESA, &pozvanka);
    let stav_vymeny = std::fs::read_to_string(a.app.join("pamat/vymena.json")).unwrap();
    let tituly = std::fs::read_to_string(a.subor_titulov()).unwrap_or_default();
    for (kde, t) in [("server", server), ("stav výmeny", stav_vymeny.replace('\\', "")), ("počítač", tituly)]
    {
        assert_eq!(t.matches("Neskorá relácia").count(), 1, "{kde}: {t}");
        assert!(t.contains("stiahnute") && t.contains("pozrete") && !t.contains("aaaa1111"), "{kde}: {t}");
    }
    let _ = std::fs::remove_dir_all(a.app.parent().unwrap());
}

/// N8: počítač obnovený zo zálohy. Program pri prvom kole dostane zo servera svoj novší záznam a spojí ho so
/// stavom v pamäti. Človek okno hneď zatvorí; spojený stav musí byť na disku skôr, než ho klient pošle na server.
#[test]
fn n8_zatvorenie_hned_po_spojeni_nic_nestrati() {
    const ADRESA: &str = "https://n8.priklad.test";
    let x = film("Prvý film", r#""stiahnute":{"ano":true,"zmenene":50}"#);
    let y = film("Druhý film", r#""pozrete":{"ano":true,"zmenene":70}"#);
    let z = film("Tretí film", r#""stiahnute":{"ano":true,"zmenene":80}"#);
    let a = Pocitac::novy("n8", "aaaa1111", &x);
    let mut r = a.spusti();
    let pozvanka = zaloz(&mut r, ADRESA);
    kolo(&mut r);
    r.pri_zatvoreni();
    drop(r);

    // záloha počítača
    let zaloha: Vec<(PathBuf, Vec<u8>)> = std::fs::read_dir(a.app.join("pamat"))
        .unwrap()
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| (e.path(), std::fs::read(e.path()).unwrap()))
        .collect();

    // po zálohe pribudne „pozreté“ a dostane sa na server
    a.zapis_tituly("aaaa1111", &format!("{x},{y}"));
    let mut r = a.spusti();
    kolo(&mut r);
    kolo(&mut r);
    assert!(r.vymena().klient().unwrap().odoslane());
    r.pri_zatvoreni();
    drop(r);
    assert!(na_serveri(ADRESA, &pozvanka).contains("Druhý film"));

    // obnova zo zálohy; kým sa program prvý raz spojí, pribudne ešte jedna zmena
    for (c, b) in &zaloha {
        std::fs::write(c, b).unwrap();
    }
    a.zapis_tituly("aaaa1111", &format!("{x},{z}"));
    CAS.fetch_add(400, Ordering::Relaxed);
    let mut r = a.otvor();
    let (od, mut bezalo) = (Instant::now(), false);
    loop {
        r.aktivovane();
        let caka = r.vymena().klient().is_none();
        if bezalo && !caka {
            break;
        }
        bezalo |= caka;
        assert!(od.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(5));
    }
    // prvé kolo skončilo a program novší záznam práve spojil; človek zatvára okno
    r.pri_zatvoreni();
    drop(r);
    let po_zatvoreni = na_serveri(ADRESA, &pozvanka);
    assert!(po_zatvoreni.contains("Druhý film") && po_zatvoreni.contains("Tretí film"), "{po_zatvoreni}");
    let na_disku = std::fs::read_to_string(a.subor_titulov()).unwrap();
    assert!(na_disku.contains("Druhý film") && na_disku.contains("Tretí film"));

    let mut r = a.spusti();
    for _ in 0..3 {
        kolo(&mut r);
    }
    assert!(r.vymena().klient().unwrap().odoslane());
    r.pri_zatvoreni();
    drop(r);
    let server = na_serveri(ADRESA, &pozvanka);
    let na_disku = std::fs::read_to_string(a.subor_titulov()).unwrap();
    assert!(server.contains("Tretí film"));
    assert!(server.contains("Druhý film") && na_disku.contains("Druhý film"));
    let _ = std::fs::remove_dir_all(a.app.parent().unwrap());
}

/// N2 s celým programom: odpoveď na založenie sa stratí. Druhý pokus, aj po novom spustení, použije to isté
/// tajomstvo, takže na serveri neostane domácnosť bez majiteľa.
#[test]
fn n2_stratena_odpoved_pri_zalozeni_a_druhy_pokus() {
    const ADRESA: &str = "https://n2.priklad.test";
    let a = Pocitac::novy("n2", "aaaa1111", "");
    let mut r = a.spusti();
    SERVERY.lock().unwrap().entry(ADRESA.into()).or_default().strat_odpoved = true;
    let o = r.most(&format!(r#"{{"prikaz":"vymena","urob":"zaloz","a":"{ADRESA}","b":"spravny"}}"#));
    assert!(o.contains("ok"), "{o}");
    let od = Instant::now();
    while r.vymena().zapnuta() {
        r.aktivovane();
        assert!(od.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(r);
    let pristup = || SERVERY.lock().unwrap().get(ADRESA).unwrap().pristup.clone();
    let prvy = pristup();
    assert!(!prvy.is_empty(), "domácnosť na serveri vznikla");
    let mut r = a.spusti();
    let pozvanka = zaloz(&mut r, ADRESA);
    let kod = pozvanka.split(' ').nth(1).unwrap();
    assert_eq!(Kluce::z_tajomstva(&Tajomstvo::z_kodu(kod).unwrap()).pristup(), prvy);
    let tajne =
        TAJNE.lock().unwrap().keys().filter(|k| k.0 == a.app).map(|k| k.1.clone()).collect::<Vec<_>>();
    assert_eq!(tajne, ["vymena"], "rozpracované založenie je zabudnuté");
    let _ = std::fs::remove_dir_all(a.app.parent().unwrap());
}

/// N9: synchronizácia je zastavená (domácnosť zrušili z iného počítača). Nastavenia to ukazujú
/// aj po novom spustení programu.
#[test]
fn n9_zastavena_synchronizacia_po_novom_spusteni() {
    const ADRESA: &str = "https://n9.priklad.test";
    let a = Pocitac::novy("n9", "aaaa1111", "");
    let mut r = a.spusti();
    let pozvanka = zaloz(&mut r, ADRESA);
    let kod = pozvanka.split(' ').nth(1).unwrap();
    let mut iny =
        Klient::novy(Kluce::z_tajomstva(&Tajomstvo::z_kodu(kod).unwrap()), "bbbb2222", Stav::default());
    assert_eq!(iny.zrus_domacnost(&mut Spojenie(ADRESA.into())), Zrusenie::Hotovo);
    kolo(&mut r);
    cakaj(&mut r, NASTAVENIA, r#""stav":"zrusena""#);
    r.pri_zatvoreni();
    drop(r);

    let mut r = a.spusti();
    for _ in 0..50 {
        CAS.fetch_add(3600, Ordering::Relaxed);
        r.aktivovane();
        assert!(r.vymena().klient().is_some(), "zrušenej domácnosti sa program už nepýta");
        std::thread::sleep(Duration::from_millis(5));
    }
    let n = r.most(NASTAVENIA);
    assert!(n.contains(r#""stav":"zrusena""#), "{n}");
    let _ = std::fs::remove_dir_all(a.app.parent().unwrap());
}

/// Nález spoločnej skúšky s Večernicou (29. 12. 2026): druhá zmena titulu hneď po prvej odišla až po piatich minútach,
/// aj keď človek dal Zosúladiť teraz.
#[test]
fn zosuladit_teraz_necaka_na_odstup() {
    const ADRESA: &str = "https://teraz.priklad.test";
    let a = Pocitac::novy("teraz", "aaaa1111", "");
    let mut r = a.spusti();
    cakaj(&mut r, r#"{"prikaz":"vod_zoznam","druh":"film"}"#, "Prvý film");
    let pozvanka = zaloz(&mut r, ADRESA);
    for (ano, treba) in [(true, r#""pozrete":{"ano":true"#), (false, r#""pozrete":{"ano":false"#)] {
        r.most(&format!(r#"{{"prikaz":"vod_oznac","kluc":"f501","co":"pozrete","ano":{ano}}}"#));
        let od = Instant::now();
        // čas programu stojí, odstup teda nikdy neuplynie
        while !na_serveri(ADRESA, &pozvanka).contains(treba) {
            assert!(od.elapsed() < Duration::from_secs(10), "zmena neodišla");
            r.most(r#"{"prikaz":"vymena","urob":"teraz"}"#);
            r.spracuj();
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    r.pri_zatvoreni();
}
