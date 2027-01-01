// SPDX-License-Identifier: Apache-2.0
//! Motor nad vymyslenými vydaniami; strážca sa tu nespúšťa (na to je `strazca/skusky.rs` a CI vo Windows).

use super::*;
use crate::siet::Cast;
use crate::sklad::skusky::{Docasny, vydanie as nove_vydanie};
use crate::{ODINSTALATOR, PROGRAM};
use orchidea_kryptografia::dvojpodpis::{SKUSOBNE_KLUCE, SKUSOBNE_SEMENO, TajneKluce};
use orchidea_media::json::rozober;
use std::collections::HashMap;
use std::fs;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Väčší ako niekoľko kusov, aby bolo čo prerušiť.
fn data() -> Vec<u8> {
    (0..KUS * 5 + 77).map(|i| (i * 31 % 251) as u8).collect()
}

fn podpisane(cas: u64) -> Vec<u8> {
    podpisane_pre(false, cas)
}

fn podpisane_pre(skuska: bool, cas: u64) -> Vec<u8> {
    type Podpisane = HashMap<(bool, u64), Vec<u8>>;
    static P: Mutex<Option<Podpisane>> = Mutex::new(None);
    let mut p = P.lock().unwrap();
    p.get_or_insert_default()
        .entry((skuska, cas))
        .or_insert_with(|| {
            let t = TajneKluce::z_nahody(&SKUSOBNE_SEMENO);
            let v = Vydanie { skuska, ..nove_vydanie(cas, &data()) };
            vydanie::podpis(&t, &v, &[1; 16]).unwrap().into_bytes()
        })
        .clone()
}

#[derive(Default)]
struct Server {
    stav: Mutex<Option<Vec<u8>>>,
    instalator: Mutex<Vec<u8>>,
    /// bez siete
    dole: AtomicBool,
    /// prvé stiahnutie skončí po toľkých bajtoch (0 = celé)
    utne: AtomicUsize,
    nevie_rozsah: AtomicBool,
    ziadosti: Mutex<Vec<String>>,
}

struct Siet(Arc<Server>);

impl Zdroj for Siet {
    fn maly(&self, znacka: &str, subor: &str, _: usize) -> Result<Option<Vec<u8>>, String> {
        self.0.ziadosti.lock().unwrap().push(format!("{znacka}/{subor}"));
        if self.0.dole.load(Ordering::Relaxed) {
            Err("x".into())
        } else {
            Ok(self.0.stav.lock().unwrap().clone())
        }
    }

    fn velky(&self, znacka: &str, subor: &str, od: u64) -> Result<Cast, String> {
        self.0.ziadosti.lock().unwrap().push(format!("{znacka}/{subor} {od}"));
        let od = if self.0.nevie_rozsah.load(Ordering::Relaxed) { 0 } else { od };
        let mut d = self.0.instalator.lock().unwrap()[od as usize..].to_vec();
        let utne = self.0.utne.swap(0, Ordering::Relaxed);
        if utne > 0 {
            d.truncate(utne);
        }
        Ok(Cast { od, telo: Box::new(std::io::Cursor::new(d)) })
    }
}

struct Dom {
    _d: Docasny,
    koren: PathBuf,
    exe: PathBuf,
    server: Arc<Server>,
    ticho: Arc<AtomicBool>,
}

impl Dom {
    fn novy(nainstalovany: bool) -> Dom {
        let d = Docasny::novy();
        let p = d.0.join("Program");
        fs::create_dir_all(&p).unwrap();
        fs::write(p.join(PROGRAM), b"program 1000").unwrap();
        if nainstalovany {
            fs::write(p.join(ODINSTALATOR), b"u").unwrap();
        }
        let server = Arc::new(Server::default());
        *server.stav.lock().unwrap() = Some(podpisane(2000));
        *server.instalator.lock().unwrap() = data();
        let (koren, exe) = (d.0.join("a"), p.join(PROGRAM));
        Dom { _d: d, koren, exe, server, ticho: Arc::new(AtomicBool::new(true)) }
    }

    /// Motor bez samočinnej kontroly; tú skúška pýta príkazom.
    fn motor(&self) -> Motor {
        let t = self.ticho.clone();
        let m = Motor::spusti(Nastavenie {
            koren: self.koren.clone(),
            exe: self.exe.clone(),
            verzia: Verzia { cas: 1000, commit: "aaaaaaa" },
            kluce: &SKUSOBNE_KLUCE,
            zdroj: Box::new(Siet(self.server.clone())),
            ticho: Box::new(move |_| t.load(Ordering::Relaxed)),
            udalost: Box::new(|_| {}),
            casy: Casy {
                po_spusteni: Duration::from_secs(3600),
                ticho: Duration::from_millis(5),
                rychlost: u64::MAX,
            },
        });
        cakaj(|| m.s.v().nas);
        m
    }

    fn zaznam(&self) -> Zaznam {
        Zaznam::nacitaj(&self.koren)
    }

    fn sklad(&self) -> Sklad {
        Sklad::novy(self.koren.clone())
    }
}

fn cakaj(f: impl Fn() -> bool) {
    let od = Instant::now();
    while !f() {
        assert!(od.elapsed() < Duration::from_secs(20), "nedočkal som sa");
        std::thread::sleep(Duration::from_millis(3));
    }
}

fn povedz(m: &Motor, t: &str) -> Result<String, String> {
    match m.prikaz(&rozober(t.as_bytes()).unwrap())? {
        Odpoved::Stav(j) => Ok(j.zapis()),
        Odpoved::Zavri => Ok("zavri".into()),
    }
}

/// Stav, na ktorom sa motor po kontrole ustáli.
fn skontroluj(m: &Motor) -> String {
    let pocet = || m.s.v().stav.clone();
    m.s.zmen(|v| v.stav = Stav::Necinne);
    povedz(m, r#"{"urob":"skontroluj"}"#).unwrap();
    // žiadosť sa vybavuje v inom vlákne: najprv musí začať
    let od = Instant::now();
    while pocet() == Stav::Necinne && od.elapsed() < Duration::from_millis(400) {
        std::thread::sleep(Duration::from_millis(1));
    }
    cakaj(|| !matches!(pocet(), Stav::Kontroluje | Stav::Caka(_) | Stav::Stahuje(_)));
    stav(m)
}

fn stav(m: &Motor) -> String {
    let j = rozober(povedz(m, "{}").unwrap().as_bytes()).unwrap();
    j.kluc("stav").and_then(Json::text).unwrap()
}

#[test]
fn stiahne_a_pripravi() {
    let d = Dom::novy(true);
    let m = d.motor();
    assert_eq!(stav(&m), "nekontrolovane");
    assert!(povedz(&m, r#"{"urob":"nainstaluj"}"#).is_err());
    assert_eq!(skontroluj(&m), "pripravene");
    let z = d.zaznam();
    assert_eq!((z.faza, z.ciel, z.najvyssi), (Faza::Pripravene, 2000, 2000));
    assert_eq!(fs::read(d.sklad().instalator()).unwrap(), data());
    assert_eq!(
        *d.server.ziadosti.lock().unwrap(),
        ["windows-stabilne/stav-windows.txt", "windows-stabilne/ORCHIDEA-instalator-abc1234.exe 0"]
    );
    // druhá kontrola už nesťahuje
    assert_eq!(skontroluj(&m), "pripravene");
    assert_eq!(d.server.ziadosti.lock().unwrap().len(), 3);
    // prehráva sa: teraz nie
    d.ticho.store(false, Ordering::Relaxed);
    assert!(povedz(&m, r#"{"urob":"nainstaluj"}"#).unwrap_err().contains("prehrávanie"));
    // po novom spustení programu ostáva pripravená
    drop(m);
    assert_eq!(stav(&d.motor()), "pripravene");
}

#[test]
fn nic_nove() {
    let d = Dom::novy(true);
    let m = d.motor();
    for s in [None, Some(podpisane(1000)), Some(podpisane(900))] {
        *d.server.stav.lock().unwrap() = s;
        assert_eq!(skontroluj(&m), "najnovsia");
        assert!(!d.sklad().instalator().exists());
    }
    // vydanie stiahnuté z ponuky sa zahodí, aj keď už bolo pripravené
    *d.server.stav.lock().unwrap() = Some(podpisane(2000));
    assert_eq!(skontroluj(&m), "pripravene");
    *d.server.stav.lock().unwrap() = None;
    assert_eq!(skontroluj(&m), "najnovsia");
    assert!(!d.sklad().instalator().exists() && d.zaznam().faza == Faza::Ziadna);
    // starší podpísaný stav ako už prijatý neplatí
    *d.server.stav.lock().unwrap() = Some(podpisane(1900));
    assert_eq!(skontroluj(&m), "najnovsia");
    assert_eq!(d.zaznam().najvyssi, 2000);
}

#[test]
fn zly_podpis_a_subor() {
    let d = Dom::novy(true);
    let m = d.motor();
    let mut zly = podpisane(2000);
    zly[30] ^= 1;
    *d.server.stav.lock().unwrap() = Some(zly);
    assert_eq!(skontroluj(&m), "chyba");
    assert!(povedz(&m, "{}").unwrap().contains("platný podpis"));
    assert_eq!((d.server.ziadosti.lock().unwrap().len(), d.zaznam().najvyssi), (1, 0), "nič nesťahuje");

    *d.server.stav.lock().unwrap() = Some(podpisane(2000));
    let mut iny = data();
    iny[1000] ^= 1;
    *d.server.instalator.lock().unwrap() = iny;
    assert_eq!(skontroluj(&m), "chyba");
    assert!(!d.sklad().instalator().exists() && !d.sklad().stahovane().exists());
    // dlhší súbor: nad podpísanú veľkosť sa nečíta a začiatok sedí
    *d.server.instalator.lock().unwrap() = [data(), vec![0; KUS * 3]].concat();
    assert_eq!(skontroluj(&m), "pripravene");
    assert_eq!(fs::metadata(d.sklad().instalator()).unwrap().len(), data().len() as u64);
}

#[test]
fn vypadok_a_nadviazanie() {
    for nevie_rozsah in [false, true] {
        let d = Dom::novy(true);
        d.server.nevie_rozsah.store(nevie_rozsah, Ordering::Relaxed);
        d.server.utne.store(KUS * 2, Ordering::Relaxed);
        let m = d.motor();
        assert_eq!(skontroluj(&m), "chyba");
        assert_eq!(fs::metadata(d.sklad().stahovane()).unwrap().len(), KUS as u64 * 2);
        // aj po novom spustení programu
        drop(m);
        let m = d.motor();
        assert_eq!(skontroluj(&m), "pripravene");
        assert_eq!(fs::read(d.sklad().instalator()).unwrap(), data());
        let z = d.server.ziadosti.lock().unwrap().last().unwrap().clone();
        assert!(z.ends_with(&format!(" {}", KUS * 2)), "{z}");
    }
    // bez siete; predošlý stav ostáva a záznam sa nemení
    let d = Dom::novy(true);
    d.server.dole.store(true, Ordering::Relaxed);
    let m = d.motor();
    assert_eq!(skontroluj(&m), "chyba");
    assert_eq!(d.zaznam().kontrola, 0);
    // časť iného vydania sa nenadviaže
    d.server.dole.store(false, Ordering::Relaxed);
    fs::create_dir_all(&d.koren).unwrap();
    fs::write(d.sklad().vydanie(), podpisane(1900)).unwrap();
    fs::write(d.sklad().stahovane(), vec![9; KUS]).unwrap();
    assert_eq!(skontroluj(&m), "pripravene");
}

#[test]
fn pocka_kym_sa_dohra() {
    let d = Dom::novy(true);
    d.ticho.store(false, Ordering::Relaxed);
    let m = d.motor();
    povedz(&m, r#"{"urob":"skontroluj"}"#).unwrap();
    cakaj(|| stav(&m) == "caka");
    std::thread::sleep(Duration::from_millis(40));
    assert_eq!(d.server.ziadosti.lock().unwrap().len(), 1, "kým sa prehráva, nesťahuje");
    d.ticho.store(true, Ordering::Relaxed);
    cakaj(|| stav(&m) == "pripravene");
}

#[test]
fn bez_instalatora_len_povie() {
    let d = Dom::novy(false);
    let m = d.motor();
    assert_eq!(skontroluj(&m), "rucne");
    assert_eq!(d.server.ziadosti.lock().unwrap().len(), 1);
    assert!(!d.koren.join(crate::zaznam::SUBOR).exists(), "záznam nainštalovaného programu sa nemení");
}

/// Po troch dňoch čakania sa to povie a pamätá sa to aj cez zavretie programu.
#[test]
fn caka_uz_dlho() {
    let d = Dom::novy(true);
    fs::create_dir_all(&d.koren).unwrap();
    d.ticho.store(false, Ordering::Relaxed);
    Zaznam { caka_od: crate::teraz() - DLHO + 2, ..Zaznam::default() }.uloz(&d.koren).unwrap();
    let m = d.motor();
    povedz(&m, r#"{"urob":"skontroluj"}"#).unwrap();
    cakaj(|| stav(&m) == "caka");
    cakaj(|| povedz(&m, "{}").unwrap().contains(r#""dlho":true"#));
    assert!(povedz(&m, "{}").unwrap().contains("niekoľko dní"));
    d.ticho.store(true, Ordering::Relaxed);
    cakaj(|| stav(&m) == "pripravene");
    assert_eq!(d.zaznam().caka_od, 0);
}

/// Skúšobné vydanie na stabilnom kanáli neplatí a vyššie číslo skúšobnej verzie stabilnú neblokuje.
#[test]
fn skusobne_a_stabilne() {
    let d = Dom::novy(true);
    let m = d.motor();
    *d.server.stav.lock().unwrap() = Some(podpisane_pre(true, 3000));
    assert_eq!(skontroluj(&m), "chyba");
    assert_eq!((d.zaznam().najvyssi, d.zaznam().najvyssi_skuska), (0, 0));
    m.s.zmen(|v| v.zaznam.skuska = true);
    assert_eq!(skontroluj(&m), "pripravene");
    assert_eq!((d.zaznam().ciel, d.zaznam().najvyssi_skuska), (3000, 3000));
    // späť na stabilné: pripravená skúšobná sa zahodí a ponúkne sa stabilná
    *d.server.stav.lock().unwrap() = Some(podpisane(2000));
    m.s.zmen(|v| v.zaznam.skuska = false);
    assert_eq!(skontroluj(&m), "pripravene");
    assert_eq!((d.zaznam().ciel, d.zaznam().najvyssi), (2000, 2000));
}

/// Verzia, ktorú sa nedarilo nainštalovať, sa sama pár dní neskúša; človek smie.
#[test]
fn odlozena_verzia() {
    let d = Dom::novy(true);
    fs::create_dir_all(&d.koren).unwrap();
    Zaznam { odklad: Some((2000, crate::teraz() + 1000)), ..Zaznam::default() }.uloz(&d.koren).unwrap();
    let m = d.motor();
    assert!(m.s.skontroluj(false).is_ok());
    assert_eq!((stav(&m).as_str(), d.server.ziadosti.lock().unwrap().len()), ("chyba", 1));
    assert_eq!(skontroluj(&m), "pripravene");
    assert_eq!(d.zaznam().odklad, None);
    // odklad vypršal
    let d = Dom::novy(true);
    fs::create_dir_all(&d.koren).unwrap();
    Zaznam { odklad: Some((2000, 1)), ..Zaznam::default() }.uloz(&d.koren).unwrap();
    let m = d.motor();
    assert!(m.s.skontroluj(false).is_ok());
    assert_eq!(stav(&m), "pripravene");
}

/// Kým strážca čaká na koniec programu, vlákno spí; keď to strážca vzdá, program pokračuje.
#[test]
#[cfg(target_os = "linux")]
fn strazca_to_vzdal() {
    let d = Dom::novy(true);
    let m = d.motor();
    assert_eq!(skontroluj(&m), "pripravene");
    // „program“, ktorý sa ohlási ako strážca a o chvíľu skončí
    fs::write(&d.exe, "#!/bin/sh\necho pripraveny\nsleep 1\n").unwrap();
    let mut prava = fs::metadata(&d.exe).unwrap().permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut prava, 0o755);
    fs::set_permissions(&d.exe, prava).unwrap();
    assert_eq!(povedz(&m, r#"{"urob":"nainstaluj"}"#).unwrap(), "zavri");
    assert_eq!(stav(&m), "instaluje");
    assert!(m.s.skontroluj(false).is_err(), "kontrola počas inštalácie nesmie ísť hneď znova");
    cakaj(|| stav(&m) == "pripravene");
    assert!(povedz(&m, "{}").unwrap().contains(r#""druh":"nepodarilo""#));
    assert_eq!(d.zaznam().faza, Faza::Pripravene);
}

#[test]
fn vypinac_a_kanal() {
    let d = Dom::novy(true);
    let m = d.motor();
    let t = povedz(&m, r#"{"urob":"zapnute","ano":false}"#).unwrap();
    assert!(t.contains(r#""zapnute":false"#) && !d.zaznam().zapnute);
    assert!(d.server.ziadosti.lock().unwrap().is_empty());
    povedz(&m, r#"{"urob":"skusobne","ano":true}"#).unwrap();
    cakaj(|| stav(&m) == "pripravene");
    assert!(
        d.server.ziadosti.lock().unwrap()[0].starts_with("windows-skuska/"),
        "stabilné vydanie platí aj tu"
    );
    assert!(d.zaznam().skuska);
    // vypnuté: pri zavretí sa nič nespustí
    m.pri_zavreti();
    assert!(!d.exe.with_file_name(KOPIA).exists());
    for zle in [r#"{"urob":"zapnute"}"#, r#"{"urob":"vrat"}"#, r#"{"urob":"ine"}"#] {
        assert!(povedz(&m, zle).is_err(), "{zle}");
    }
}

/// Kópia, ktorá sa nedá spustiť (tu obyčajný text, v skutočnosti zásah antivírusu): program ostáva a povie to.
#[test]
fn zablokovana_kopia() {
    let d = Dom::novy(true);
    let m = d.motor();
    assert_eq!(skontroluj(&m), "pripravene");
    assert!(povedz(&m, r#"{"urob":"nainstaluj"}"#).unwrap_err().contains("antivírus"));
    assert_eq!(stav(&m), "pripravene");
    assert_eq!(fs::read(&d.exe).unwrap(), b"program 1000");
    m.pri_zavreti();
    let z = d.zaznam();
    assert_eq!((z.vysledok, z.pokusy), (Some(Vysledok::Zablokovane), 1));
    let m = d.motor();
    assert!(povedz(&m, "{}").unwrap().contains(r#""oznam":{"druh":"zablokovane""#));
    assert!(povedz(&m, r#"{"urob":"precitane"}"#).unwrap().contains(r#""oznam":null"#));
}

#[test]
fn zaciatok_programu() {
    let d = Dom::novy(true);
    assert_eq!(zaciatok(&d.koren, &d.exe, 1000), Zaciatok::Pokracuj);
    assert!(!d.koren.exists(), "obyčajné spustenie nič nezapisuje");
    let s = d.sklad();
    s.zaloz().unwrap();
    let zamok = s.zamkni().unwrap().unwrap();
    assert_eq!(zaciatok(&d.koren, &d.exe, 1000), Zaciatok::Skonci);
    assert!(s.ziadost().exists());
    // nová verzia počas skúšky potvrdí, že žije
    potvrd(&s, 2000);
    assert_eq!(fs::read_to_string(s.zije()).unwrap(), "2000\n");
    drop(zamok);
    // po skúške bez okna sa počítajú spustenia, potvrdenie ich uzavrie
    Zaznam { faza: Faza::PrveSpustenie, ciel: 1000, ..Zaznam::default() }.uloz(&d.koren).unwrap();
    assert_eq!(zaciatok(&d.koren, &d.exe, 1000), Zaciatok::Pokracuj);
    assert_eq!(d.zaznam().starty, 1);
    d.motor().zijem();
    assert_eq!(d.zaznam().faza, Faza::Ziadna);
}
