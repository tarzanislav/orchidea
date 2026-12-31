// SPDX-License-Identifier: Apache-2.0
//! Riadenie prehrávača s umelým obrazom a zvukom.
#![allow(clippy::unwrap_used)]

use super::super::prikazy::{Kde, Pomer};
use super::*;
use orchidea_jadro::Zlomok;
use orchidea_media::json::rozober;
use orchidea_media::kontajner::Kapitola;
use orchidea_media::stopa::{Kodek, Stopa};
use orchidea_prehravanie::prehravac::kapitoly::Kapitoly;
use orchidea_prehravanie::umiestnenie::Obdlznik;
use orchidea_stahovac::prehravanie::Sused;
use std::path::Path;
use std::sync::mpsc::Sender;

/// Čo riadenie od obrazu a prehrávača chcelo, v poradí.
type Zapis = Arc<Mutex<Vec<String>>>;

struct Umely {
    zapis: Zapis,
    /// tadiaľ skúška hovorí za slučku prehrávača
    hlasy: Sender<Hlas>,
}

struct Slucka(Zapis);

impl Hra for Slucka {
    fn prikaz(&self, p: Povel) {
        zamok(&self.0).push(format!("{p:?}"));
    }
    fn poloha_ns(&self) -> i64 {
        61_000_000_000
    }
}

impl Drop for Slucka {
    fn drop(&mut self) {
        zamok(&self.0).push("koniec".into());
    }
}

impl System for Umely {
    fn pusti(&self, z: Zadanie, hlas: Hlas) -> Result<Box<dyn Hra>, String> {
        let zvuk = (z.hlasitost.zisk * 100.0).round();
        let mut t = format!("pusti {:?} od {} zvuk {zvuk}", z.povod, z.od_ns / 1_000_000);
        if z.hlasitost.vyrovnat {
            t += " vyrovnaný";
        }
        if z.orezat {
            t += " bez pruhov";
        }
        if let Some(v) = z.vystup {
            t += &format!(" do {v}");
        }
        zamok(&self.zapis).push(t);
        self.hlasy.send(hlas).unwrap();
        Ok(Box::new(Slucka(self.zapis.clone())))
    }
    fn zhasni(&self) {
        zamok(&self.zapis).push("zhasni".into());
    }
    fn umiestni(&self, kde: Kde, za_ms: u32) {
        zamok(&self.zapis).push(format!("{kde:?} {za_ms}"));
    }
    fn tvar(&self, t: Tvar) {
        if t != Tvar::Povodny {
            zamok(&self.zapis).push(format!("{t:?}"));
        }
    }
    fn cela_obrazovka(&self, ano: bool) -> bool {
        ano
    }
    fn vystupy_zvuku(&self) -> Result<Vec<Vystup>, String> {
        Ok(vec![Vystup { id: "{a}".into(), meno: "Slúchadlá".into(), predvoleny: true }])
    }
}

struct Skuska {
    r: Riadic,
    zapis: Zapis,
    hlasy: Receiver<Hlas>,
    udalosti: Arc<Mutex<Vec<String>>>,
    otvorene: Arc<Mutex<Vec<String>>>,
    pamat: PathBuf,
}

impl Skuska {
    fn nova(meno: &str) -> Self {
        let pamat = std::env::temp_dir().join(format!("orchidea-okno-{meno}-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&pamat);
        Self::s_pamatou(&pamat)
    }

    fn s_pamatou(pamat: &Path) -> Self {
        let (zapis, otvorene): (Zapis, Zapis) = Default::default();
        let udalosti: Zapis = Arc::default();
        let (hlasy, prijmi) = channel();
        let (o, u) = (otvorene.clone(), udalosti.clone());
        let otvor = move |co: String, _: &dyn Fn() -> bool| {
            zamok(&o).push(co.clone());
            if co.contains("chyba") {
                return Err(ChybaZdroja { text: "Server tento titul už nemá.".into(), znova: false });
            }
            let mut d = Dielo::zo_suboru("Lipová ulica.mkv".into());
            d.od_ms = 5_000;
            if let Some((_, n)) = co.split_once("d7.") {
                let n: u32 = n.trim_end_matches("\"}").parse().unwrap();
                let sused = |n| Sused {
                    nazov: format!("{n}. diel"),
                    co: format!(r#"{{"druh":"diel","kluc":"d7.{n}"}}"#),
                };
                (d.nazov, d.podnazov) = ("Linka".into(), Some(sused(n).nazov));
                (d.predosly, d.dalsi) = ((n > 1).then(|| sused(n - 1)), (n < 3).then(|| sused(n + 1)));
            }
            if co.contains(r#""rad""#) || co.contains("skladba") {
                // rad troch skladieb; druhá sa nedá prehrať, po tretej je koniec
                let cislo = |x: &str| co.contains(x);
                let n = match () {
                    () if cislo("dohrala1") => 2,
                    () if cislo("nejde2") => 3,
                    () if cislo("dohrala3") => {
                        return Err(ChybaZdroja { text: String::new(), znova: false });
                    }
                    () => 1,
                };
                let krok = |k: &str| format!(r#"{{"druh":"rad","krok":"{k}"}}"#);
                d.nazov = format!("Skladba {n}");
                d.od_ms = 0;
                d.co = Some(format!(r#"{{"druh":"skladba","kluc":"s{n}"}}"#));
                d.predosly = Some(Sused { nazov: String::new(), co: krok("predosla") });
                (d.po_konci, d.po_chybe) =
                    (Some(krok(&format!("dohrala{n}"))), Some(krok(&format!("nejde{n}"))));
                return Ok(d);
            }
            if co.contains("kn_") {
                (d.uvod, d.zaver) = (Some((30_000, 90_000)), Some((3_400_000, 3_600_000)));
            }
            if co.contains("relacia") {
                (d.od_ms, d.pozeranie.co.cast_ms) = (300_000, Some((300_000, 2_100_000)));
                return Ok(d);
            }
            if co.contains("stanica") {
                d.zdroj =
                    Zdroj::Zive(Box::new(|_| Err(ChybaZdroja { text: "skúška".into(), znova: true })));
            }
            Ok(d)
        };
        let r = Riadic::spusti(
            Arc::new(Umely { zapis: zapis.clone(), hlasy }),
            Box::new(otvor),
            move |t| zamok(&u).push(t),
            pamat.into(),
        );
        Self { r, zapis, hlasy: prijmi, udalosti, otvorene, pamat: pamat.into() }
    }

    fn povedz(&self, urob: &str) -> Json {
        self.r.prikaz(&rozober(format!("{{{urob}}}").as_bytes()).unwrap()).unwrap()
    }

    fn pusti(&self, co: &str) -> Hlas {
        self.povedz(&format!(r#""urob":"prehrat","co":{co}"#));
        self.hlasy.recv_timeout(Duration::from_secs(5)).unwrap()
    }

    fn stav(&self, kluc: &str) -> String {
        self.povedz("").kluc(kluc).unwrap().zapis()
    }

    /// Čo sa stalo od minula; počká, kým vlákno vybaví všetko poslané.
    fn stalo_sa(&self) -> Vec<String> {
        let mut pocet = usize::MAX;
        loop {
            thread::sleep(Duration::from_millis(40));
            let v = zamok(&self.zapis).len();
            if v == pocet {
                return std::mem::take(&mut zamok(&self.zapis));
            }
            pocet = v;
        }
    }
}

impl Drop for Skuska {
    fn drop(&mut self) {
        self.r.ukonci();
        let _ = std::fs::remove_file(&self.pamat);
    }
}

fn hlasenie(faza: Faza) -> Stav {
    Stav {
        faza,
        trvanie_ns: Some(3_600_000_000_000),
        poloha_ns: 60_000_000_000,
        da_sa_znova: true,
        ..Stav::default()
    }
}

const FILM: &str = r#"{"druh":"film","kluc":"f1"}"#;

/// Záznam z archívu má pred reláciou kúsok vysielania navyše; stránka počíta od začiatku relácie.
#[test]
fn relacia_od_zvoleneho_miesta() {
    let s = Skuska::nova("relacia");
    let _ = s.pusti(r#"{"druh":"relacia","stanica":"x1","od":1000,"do":2800}"#);
    assert_eq!(s.stav("relacia"), r#"{"od_ms":300000,"do_ms":2100000}"#);
    assert!(
        zamok(&s.zapis).iter().any(|z| z.contains("od 300000 ")),
        "bez miesta sa hrá od začiatku relácie"
    );
    let _ = s.pusti(r#"{"druh":"relacia","stanica":"x1","od":1000,"do":2800},"od_relacie_ms":60000"#);
    assert!(zamok(&s.zapis).iter().any(|z| z.contains("od 360000 ")));
    let _ = s.pusti(r#"{"druh":"film","kluc":"f1"}"#);
    assert_eq!(s.stav("relacia"), "null");
}

#[test]
fn film_od_kliku_po_koniec() {
    let s = Skuska::nova("film");
    s.povedz(r#""urob":"hlasitost","hodnota":50"#);
    let hlas = s.pusti(FILM);
    assert_eq!(s.stalo_sa(), ["pusti Subor od 5000 zvuk 13"]);
    assert_eq!((s.stav("stav"), s.stav("nazov")), (r#""nacitava""#.into(), r#""Lipová ulica""#.into()));
    hlas(hlasenie(Faza::Hra));
    assert_eq!(
        (s.stav("stav"), s.stav("trvanie_ms"), s.stav("co")),
        (r#""hra""#.into(), "3600000".into(), FILM.into())
    );
    // poloha beží aj medzi hláseniami slučky
    thread::sleep(Duration::from_millis(30));
    assert!((60_030..61_000).contains(&s.stav("poloha_ms").parse::<i64>().unwrap()));
    s.povedz(r#""urob":"posun","o_ms":-10000"#);
    s.povedz(r#""urob":"stopa","druh":"zvuk","id":2"#);
    s.povedz(r#""urob":"stlmit""#);
    s.povedz(r#""urob":"plocha","kde":{"x":1,"y":2,"sirka":30,"vyska":40},"za_ms":220"#);
    s.povedz(r#""urob":"pomer","hodnota":"4:3""#);
    let o = Obdlznik { x: 1, y: 2, sirka: 30, vyska: 40 };
    let cakane = [
        "PosunO(-10000000000)".to_string(),
        "Zvuk(2)".into(),
        "Hlasitost(Hlasitost { zisk: 0.0, zosilnit_db: 0.0, vyrovnat: false })".into(),
        format!("Miesto({o:?}) 220"),
        "Pomer(4, 3)".into(),
    ];
    assert_eq!(s.stalo_sa(), cakane);
    assert_eq!(
        (s.stav("stlmene"), s.stav("hlasitost"), s.stav("pomer")),
        ("true".into(), "50".into(), r#""4:3""#.into())
    );
    // po konci sa všetko uvoľní, stránka vidí koniec ďalej a Prehrať začne od začiatku
    hlas(hlasenie(Faza::Skoncene));
    assert_eq!(s.stalo_sa(), ["koniec", "zhasni"]);
    assert_eq!(s.stav("stav"), r#""skoncene""#);
    s.povedz(r#""urob":"pokracovat""#);
    drop(s.hlasy.recv_timeout(Duration::from_secs(5)).unwrap());
    assert_eq!(s.stalo_sa(), ["pusti Subor od 0 zvuk 0"]);
    // čo povie slučka skončeného diela, už neplatí
    hlas(hlasenie(Faza::Hra));
    assert_eq!((s.stav("stav"), s.stav("pomer")), (r#""nacitava""#.into(), r#""povodny""#.into()));
    s.povedz(r#""urob":"zastavit""#);
    assert_eq!(s.stalo_sa(), ["koniec", "zhasni"]);
    assert_eq!((s.stav("stav"), s.stav("co")), (r#""nic""#.into(), "null".into()));
    assert!(zamok(&s.udalosti).iter().all(|u| u.starts_with(crate::STAV_PREHRAVACA)));
}

#[test]
fn strih_po_snimkach() {
    let s = Skuska::nova("strih");
    let hlas = s.pusti(r#"{"druh":"stiahnute","id":7}"#);
    hlas(hlasenie(Faza::Hra));
    assert_eq!(s.stav("snimka_od_ms"), "null");
    hlas(Stav { snimka_ns: Some(59_958_333_333), ..hlasenie(Faza::Pozastavene) });
    assert_eq!(s.stav("snimka_od_ms"), "59958");
    s.stalo_sa();
    s.povedz(r#""urob":"krok","o":-1"#);
    s.povedz(r#""urob":"usek","od_ms":1000,"do_ms":2500"#);
    assert_eq!(s.stalo_sa(), ["Krok(-1)", "Usek(1000000000, 2500000000)"]);
    // po konci je súbor zavretý, krok späť a úsek ho otvoria znova
    for (urob, ma_byt) in [
        (r#""urob":"krok","o":-1"#, ["pusti Subor od 3600000 zvuk 100", "Krok(-1)"]),
        (
            r#""urob":"usek","od_ms":1000,"do_ms":2500"#,
            ["pusti Subor od 1000 zvuk 100", "Usek(1000000000, 2500000000)"],
        ),
    ] {
        s.povedz(r#""urob":"zastavit""#);
        // zastavenie tesne pred ďalším dielom o ňom nesmie zabudnúť
        let hlas = s.pusti(r#"{"druh":"stiahnute","id":7}"#);
        hlas(hlasenie(Faza::Hra));
        hlas(hlasenie(Faza::Skoncene));
        s.stalo_sa();
        s.povedz(urob);
        assert_eq!(s.stalo_sa(), ma_byt);
        drop(s.hlasy.recv_timeout(Duration::from_secs(5)).unwrap());
    }
    // stanicu krok znova neotvorí
    let hlas = s.pusti(r#"{"druh":"stanica","kluc":"s1"}"#);
    hlas(hlasenie(Faza::Hra));
    hlas(hlasenie(Faza::Skoncene));
    s.stalo_sa();
    s.povedz(r#""urob":"krok","o":-1"#);
    assert_eq!(s.stalo_sa(), [""; 0]);
}

/// Desať staníc rýchlo po sebe: server dostane len prvú a tú, na ktorej človek ostal.
#[test]
fn prepinanie_stanic_server_nezatazi() {
    let s = Skuska::nova("stanice");
    let prva = s.pusti(r#"{"druh":"stanica","kluc":"x0"}"#);
    for i in 1..=10 {
        s.povedz(&format!(r#""urob":"prehrat","co":{{"druh":"stanica","kluc":"x{i}"}}"#));
        thread::sleep(Duration::from_millis(15));
    }
    drop(s.hlasy.recv_timeout(Duration::from_secs(5)).unwrap());
    prva(hlasenie(Faza::Hra));
    let otvorene = zamok(&s.otvorene).clone();
    assert!(otvorene.len() == 2 && otvorene[1].contains("x10"), "{otvorene:?}");
    assert_eq!((s.stav("zivo"), s.stav("stav")), ("true".into(), r#""nacitava""#.into()));
    assert_eq!(s.stalo_sa(), ["pusti Zive od 0 zvuk 100", "koniec", "zhasni", "pusti Zive od 0 zvuk 100"]);
}

/// To isté pri titule z Kinovny: server nepripravuje prúd pre každý z desiatich klikov.
#[test]
fn klikanie_server_kinovny_nezatazi() {
    let s = Skuska::nova("klikanie");
    drop(s.pusti(r#"{"druh":"kn_film","kluc":"f0"}"#));
    for i in 1..=10 {
        s.povedz(&format!(r#""urob":"prehrat","co":{{"druh":"kn_diel","kluc":"d1.{i}"}}"#));
        thread::sleep(Duration::from_millis(15));
    }
    drop(s.dalsi_hlas());
    let otvorene = zamok(&s.otvorene).clone();
    assert!(otvorene.len() == 2 && otvorene[1].contains("d1.10"), "{otvorene:?}");
}

#[test]
fn chyba_je_veta_a_da_sa_skusit_znova() {
    let s = Skuska::nova("chyba");
    s.povedz(r#""urob":"prehrat","co":{"druh":"film","kluc":"chyba"}"#);
    s.stalo_sa();
    assert_eq!(s.stav("chyba"), r#"{"text":"Server tento titul už nemá.","znova":false}"#);
    // chyba uprostred filmu: miesto a dĺžka ostanú, spojenie aj karta sa uvoľnia
    let hlas = s.pusti(FILM);
    hlas(hlasenie(Faza::Hra));
    hlas(Stav { faza: Faza::Chyba("spojenie sa prerušilo".into()), da_sa_znova: true, ..Stav::default() });
    assert_eq!(s.stalo_sa()[1..], ["koniec", "zhasni"]);
    assert_eq!(
        (s.stav("chyba"), s.stav("stav")),
        (r#"{"text":"spojenie sa prerušilo","znova":true}"#.into(), r#""chyba""#.into())
    );
    s.povedz(r#""urob":"pokracovat""#);
    drop(s.hlasy.recv_timeout(Duration::from_secs(5)).unwrap());
    assert_eq!(s.stalo_sa(), ["pusti Subor od 5000 zvuk 100"], "miesto pozná motor");
}

#[test]
fn hlasitost_prezije_zatvorenie_programu() {
    let s = Skuska::nova("pamat");
    s.povedz(r#""urob":"hlasitost","hodnota":35"#);
    s.povedz(r#""urob":"stlmit","ano":true"#);
    s.r.ukonci();
    let dalsi = Skuska::s_pamatou(&s.pamat);
    assert_eq!((dalsi.stav("hlasitost"), dalsi.stav("stlmene")), ("35".into(), "true".into()));
    // posuvník stlmenie zruší
    dalsi.povedz(r#""urob":"hlasitost","hodnota":36"#);
    dalsi.stalo_sa();
    assert_eq!(dalsi.stav("stlmene"), "false");
    assert_eq!(["", "240 0", "x"].map(Zvyky::nacitaj), [(); 3].map(|()| Zvyky::default()));
    assert_eq!(Pomer::default().slovo(), "povodny");
}

#[test]
fn zvyky_platia_hned_aj_nabuduce() {
    let s = Skuska::nova("zvyky");
    let predvolene = ["vyrovnanie", "orezanie", "vystup"].map(|k| s.stav(k));
    assert_eq!(predvolene, ["false", "false", "null"], "kým si to človek nezapne, nič nepribudne");
    drop(s.pusti(r#"{"druh":"subor"}"#));
    s.povedz(r#""urob":"vyrovnanie""#);
    s.povedz(r#""urob":"orezanie""#);
    s.povedz(r#""urob":"vystup","id":"{b}""#);
    s.povedz(r#""urob":"hlasitost","hodnota":150"#);
    s.r.ukonci();
    let povely = s.stalo_sa().join("\n");
    for ma in [
        "zosilnit_db: 0.0, vyrovnat: true",
        "Orezat(true)",
        "Vystup(Some(\"{b}\"))",
        "zisk: 1.0, zosilnit_db: 6.0",
    ] {
        assert!(povely.contains(ma), "{ma}: {povely}");
    }
    let dalsi = Skuska::s_pamatou(&s.pamat);
    drop(dalsi.pusti(r#"{"druh":"subor"}"#));
    assert_eq!(dalsi.stalo_sa(), ["pusti Subor od 5000 zvuk 100 vyrovnaný bez pruhov do {b}"]);
    assert_eq!((dalsi.stav("hlasitost"), dalsi.stav("vystup")), ("150".into(), r#""{b}""#.into()));
    let v = dalsi.povedz(r#""urob":"vystupy""#).zapis();
    assert_eq!(v, r#"{"vystupy":[{"id":"{a}","meno":"Slúchadlá","predvoleny":true}]}"#);
}

const DIEL: &str = r#"{"druh":"diel","kluc":"d7.1"}"#;

impl Skuska {
    fn dalsi_hlas(&self) -> Hlas {
        self.hlasy.recv_timeout(Duration::from_secs(5)).unwrap()
    }

    fn odmietne(&self, urob: &str) -> String {
        self.r.prikaz(&rozober(format!("{{{urob}}}").as_bytes()).unwrap()).unwrap_err()
    }
}

#[test]
fn dalsi_a_predosly_diel() {
    let s = Skuska::nova("diely");
    assert_eq!(s.odmietne(r#""urob":"dalsi""#), "Ďalší diel nie je.");
    drop(s.pusti(DIEL));
    s.stalo_sa();
    assert_eq!((s.stav("predosly"), s.stav("dalsi")), ("null".into(), r#"{"nazov":"2. diel"}"#.into()));
    s.povedz(r#""urob":"dalsi""#);
    drop(s.dalsi_hlas());
    assert_eq!(s.stalo_sa(), ["koniec", "zhasni", "pusti Subor od 5000 zvuk 100"], "miesto pozná motor");
    assert_eq!((s.stav("podnazov"), s.stav("co")), (r#""2. diel""#.into(), DIEL.replace("7.1", "7.2")));
    s.povedz(r#""urob":"dalsi""#);
    drop(s.dalsi_hlas());
    s.stalo_sa();
    assert_eq!((s.stav("dalsi"), s.stav("predosly")), ("null".into(), r#"{"nazov":"2. diel"}"#.into()));
    // film po seriáli susedov nemá
    drop(s.pusti(FILM));
    s.stalo_sa();
    assert_eq!((s.stav("dalsi"), s.stav("predosly")), ("null".into(), "null".into()));
    assert_eq!(s.odmietne(r#""urob":"predosly""#), "Predošlý diel nie je.");
}

#[test]
fn casovac_prehravanie_vypne() {
    let s = Skuska::nova("casovac");
    let hlas = s.pusti(DIEL);
    hlas(hlasenie(Faza::Hra));
    s.povedz(r#""urob":"vypnut_o","min":30"#);
    s.stalo_sa();
    assert_eq!(s.stav("vypnut_o"), r#"{"zostava_min":30,"po_dieli":false}"#);
    // platí aj po prechode na iné dielo
    s.povedz(r#""urob":"dalsi""#);
    let hlas = s.dalsi_hlas();
    hlas(hlasenie(Faza::Hra));
    s.stalo_sa();
    assert_eq!(s.stav("vypnut_o"), r#"{"zostava_min":30,"po_dieli":false}"#);
    zamok(&s.r.spolocne.ohlasene).vypnut = Some(Vypnut::O(Instant::now() + Duration::from_millis(60)));
    s.povedz(r#""urob":"stlmit","ano":false"#);
    thread::sleep(Duration::from_millis(100));
    assert_eq!(s.stalo_sa()[1..], ["koniec", "zhasni"]);
    assert_eq!((s.stav("stav"), s.stav("vypnut_o")), (r#""nic""#.into(), "null".into()));
    // zrušený časovač nič nevypne
    drop(s.pusti(DIEL));
    s.povedz(r#""urob":"vypnut_o","min":1"#);
    s.povedz(r#""urob":"vypnut_o","min":null"#);
    s.stalo_sa();
    assert_eq!((s.stav("stav"), s.stav("vypnut_o")), (r#""nacitava""#.into(), "null".into()));
}

#[test]
fn vypnut_po_diele() {
    let s = Skuska::nova("po-diele");
    let po_diele = r#"{"zostava_min":null,"po_dieli":true}"#;
    let hlas = s.pusti(DIEL);
    s.povedz(r#""urob":"vypnut_o","po_dieli":true"#);
    hlas(hlasenie(Faza::Hra));
    hlas(hlasenie(Faza::Skoncene));
    s.stalo_sa();
    // stránka vidí, že ďalší diel sama pustiť nemá, a to dovtedy, kým si ho človek nepustí
    assert_eq!((s.stav("stav"), s.stav("vypnut_o")), (r#""skoncene""#.into(), po_diele.into()));
    s.povedz(r#""urob":"dalsi""#);
    drop(s.dalsi_hlas());
    assert_eq!(s.stav("vypnut_o"), "null");
    // prechod uprostred dielu: platí pre ten, ktorý hrá; zastavenie ho zruší
    s.povedz(r#""urob":"vypnut_o","po_dieli":true"#);
    s.stalo_sa();
    s.povedz(r#""urob":"dalsi""#);
    drop(s.dalsi_hlas());
    assert_eq!(s.stav("vypnut_o"), po_diele);
    s.povedz(r#""urob":"zastavit""#);
    s.stalo_sa();
    assert_eq!(s.stav("vypnut_o"), "null");
}

#[test]
fn zostavajuce_minuty() {
    let t = Instant::now();
    let z = |s: u64| Vypnut::O(t + Duration::from_secs(s)).zostava(t).unwrap();
    let s = Duration::from_secs;
    assert_eq!(
        [z(0), z(1), z(60), z(61), z(1_800)],
        [(0, s(0)), (1, s(1)), (1, s(60)), (2, s(1)), (30, s(60))]
    );
    assert_eq!(Vypnut::PoDieli.zostava(t), None);
}

#[test]
fn kapitoly_v_stave() {
    let s = Skuska::nova("kapitoly");
    let hlas = s.pusti(FILM);
    let k = [(0, Some("Intro")), (60, None), (3_000, Some("Credits"))];
    let k = k.map(|(od, n)| Kapitola { od_ns: od * 1_000_000_000, nazov: n.map(String::from) });
    let kapitoly = Arc::new(Kapitoly::nove(&k, 0, hlasenie(Faza::Hra).trvanie_ns));
    hlas(Stav { kapitoly, ..hlasenie(Faza::Hra) });
    let cakane = r#"[{"od_ms":0,"nazov":"Intro"},{"od_ms":60000,"nazov":"Kapitola 2"},{"od_ms":3000000,"nazov":"Credits"}]"#;
    assert_eq!(s.stav("kapitoly"), cakane);
    assert_eq!(s.stav("uvod"), r#"{"od_ms":0,"do_ms":60000}"#);
    assert_eq!(s.stav("zaver"), r#"{"od_ms":3000000,"do_ms":3600000}"#);
    // po konci časová os ostane
    hlas(hlasenie(Faza::Skoncene));
    assert_eq!(s.stav("kapitoly"), cakane);
}

/// Úvod a záver od servera majú prednosť pred kapitolami súboru.
#[test]
fn uvod_od_servera() {
    let s = Skuska::nova("uvod");
    let hlas = s.pusti(r#"{"druh":"kn_diel","kluc":"ds1.e1"}"#);
    let k = [(0, Some("Intro")), (60, None)];
    let k = k.map(|(od, n)| Kapitola { od_ns: od * 1_000_000_000, nazov: n.map(String::from) });
    let kapitoly = Arc::new(Kapitoly::nove(&k, 0, hlasenie(Faza::Hra).trvanie_ns));
    hlas(Stav { kapitoly, ..hlasenie(Faza::Hra) });
    assert_eq!(s.stav("uvod"), r#"{"od_ms":30000,"do_ms":90000}"#);
    assert_eq!(s.stav("zaver"), r#"{"od_ms":3400000,"do_ms":3600000}"#);
}

/// Jazyk teletextu je v popise jeho strán, nie pri stope.
#[test]
fn titulky_k_zvuku_aj_z_teletextu() {
    let ns = Zlomok::novy(1, 90_000).unwrap();
    let mut stopy =
        vec![Stopa::nova(1, Kodek::Ac3, ns), Stopa::nova(2, Kodek::Neznamy("teletext".into()), ns)];
    stopy[0].jazyk = Some("eng".into());
    stopy[1].konfiguracia = b"slk\x10\x88".to_vec();
    let vyber = |stopy: &[Stopa], kedy| titulky_same(vec!["slk".into()], kedy)(stopy, Some(0));
    assert_eq!(vyber(&stopy, KedyTitulky::KedTreba), Some(Some(1)));
    assert_eq!(vyber(&stopy, KedyTitulky::Nikdy), Some(None));
    stopy[0].jazyk = Some("slk".into());
    assert_eq!(vyber(&stopy, KedyTitulky::KedTreba), Some(None));
    assert_eq!(vyber(&stopy, KedyTitulky::Vzdy), Some(Some(1)));
}

/// Rad skladieb ide ďalej bez stránky, skladbu, ktorá nejde, preskočí a po poslednej skončí bez chyby.
#[test]
fn rad_skladieb_ide_sam() {
    let s = Skuska::nova("rad");
    let dalsia = || s.hlasy.recv_timeout(Duration::from_secs(5)).unwrap();
    let hlas = s.pusti(r#"{"druh":"skladba","kluc":"s1"}"#);
    hlas(hlasenie(Faza::Hra));
    hlas(hlasenie(Faza::Skoncene));
    let druha = dalsia();
    assert_eq!(
        (s.stav("nazov"), s.stav("co")),
        (r#""Skladba 2""#.into(), r#"{"druh":"skladba","kluc":"s2"}"#.into())
    );
    druha(Stav { faza: Faza::Chyba("poškodená".into()), ..Stav::default() });
    let tretia = dalsia();
    assert_eq!((s.stav("nazov"), s.stav("stav")), (r#""Skladba 3""#.into(), r#""nacitava""#.into()));
    tretia(hlasenie(Faza::Hra));
    // Predošlá povie, kde skladba práve je; kým sa otvorí, stránka vidí tú, čo hrala
    s.povedz(r#""urob":"predosly""#);
    let znova = dalsia();
    let posledne = zamok(&s.otvorene).last().unwrap().clone();
    assert!(posledne.contains(r#""krok":"predosla","poloha_ms":60"#), "{posledne}");
    drop(znova);
    // koniec radu nie je chyba
    let tretia = s.pusti(r#"{"druh":"rad","krok":"nejde2"}"#);
    tretia(hlasenie(Faza::Hra));
    tretia(hlasenie(Faza::Skoncene));
    let od = Instant::now();
    while zamok(&s.otvorene).last().is_none_or(|o| !o.contains("dohrala3")) {
        assert!(od.elapsed() < Duration::from_secs(5));
        thread::sleep(Duration::from_millis(5));
    }
    thread::sleep(Duration::from_millis(30));
    assert_eq!((s.stav("stav"), s.stav("nazov")), (r#""skoncene""#.into(), r#""Skladba 3""#.into()));
    // „po tejto skladbe vypnúť“ rad zastaví
    let prva = s.pusti(r#"{"druh":"skladba","kluc":"s1"}"#);
    prva(hlasenie(Faza::Hra));
    s.povedz(r#""urob":"vypnut_o","po_dieli":true"#);
    s.stalo_sa();
    prva(hlasenie(Faza::Skoncene));
    assert_eq!(s.stalo_sa(), ["koniec", "zhasni"]);
    assert!(s.hlasy.recv_timeout(Duration::from_millis(100)).is_err());
}
