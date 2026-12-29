// SPDX-License-Identifier: Apache-2.0
//! Riadenie prehrávača s umelým obrazom a zvukom.
#![allow(clippy::unwrap_used)]

use super::super::prikazy::{Kde, Pomer};
use super::*;
use orchidea_media::json::rozober;
use orchidea_prehravanie::umiestnenie::Obdlznik;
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
        let zvuk = (z.zisk * 100.0).round();
        zamok(&self.zapis).push(format!("pusti {:?} od {} zvuk {zvuk}", z.povod, z.od_ns / 1_000_000));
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
        let otvor = move |co: String| {
            zamok(&o).push(co.clone());
            if co.contains("chyba") {
                return Err(ChybaZdroja { text: "Server tento titul už nemá.".into(), znova: false });
            }
            let mut d = Dielo::zo_suboru("Lipová ulica.mkv".into());
            d.od_ms = 5_000;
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
        "Hlasitost(0.0)".into(),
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
    assert_eq!([nacitaj(""), nacitaj("140 0"), nacitaj("x")], [(100.0, false); 3]);
    assert_eq!(Pomer::default().slovo(), "povodny");
}
