// SPDX-License-Identifier: Apache-2.0
//! Hudba celou cestou v skutočnom čase: súbory na disku, knižnica a rad v motore, riadenie, slučka prehrávača, dekodéry
//! a úprava zvuku. Náhradný je len výstup: pamätá si vzorky a hrá ich podľa hodín počítača.
#![allow(clippy::unwrap_used, clippy::panic)]

use super::super::prikazy::Kde;
use super::*;
use orchidea_media::json::rozober;
use orchidea_media::r5::{
    FormatVzoriekHdmi, MeranieZvuku, NastavenieHdmi, PaketVidea, SchopnostiHdmi, ZvukHdmi,
};
use orchidea_prehravanie::prehravac::Slucka;
use orchidea_prehravanie::vystup::{ChybaZvuku, Dekoder, Platno, Prud, Ukazane, Zvukovka};
use orchidea_stahovac::hostitel::Hostitel;
use orchidea_stahovac::riadenie::{Prostredie, ZiadostOkna};
use orchidea_stahovac::{rad, tajne, ucty_stahovania};
use std::f64::consts::{PI, TAU};
use std::sync::OnceLock;

/// Čo zaznelo v jednom prúde; po posune sa začína nový.
#[derive(Default)]
struct Nahravka {
    hz: u32,
    data: Vec<[f64; 2]>,
    zahrane: usize,
    podteceni: u32,
    /// kedy a od ktorého rámca hrá
    hra: Option<(Instant, usize)>,
}

impl Nahravka {
    fn zahrane(&mut self) -> usize {
        if let Some((od, ramec)) = self.hra {
            let t = (od.elapsed().as_secs_f64() * f64::from(self.hz)) as usize;
            self.zahrane = self.zahrane.max((ramec + t).min(self.data.len()));
        }
        self.zahrane
    }
}

type Nahravky = Arc<Mutex<Vec<Nahravka>>>;

struct Vystupy {
    zaciatok: Instant,
    nahravky: Nahravky,
}

struct Prudik {
    zaciatok: Instant,
    nahravky: Nahravky,
    i: usize,
}

impl Prudik {
    fn s<T>(&self, f: impl FnOnce(&mut Nahravka) -> T) -> T {
        f(&mut zamok(&self.nahravky)[self.i])
    }
}

impl Prud for Prudik {
    fn zapis_hdmi(&mut self, z: &ZvukHdmi, od: usize) -> Result<usize, ChybaZvuku> {
        Ok(self.s(|n| {
            let zahrane = n.zahrane();
            let plne = n.data.len() - zahrane;
            let kolko = (z.ramcov - od).min((n.hz as usize / 2).saturating_sub(plne));
            if n.hra.is_some() && plne == 0 && kolko > 0 {
                n.podteceni += 1;
                n.hra = Some((Instant::now(), zahrane));
            }
            let x = |b: &[u8]| f64::from(i32::from_le_bytes(b.try_into().unwrap())) / 2f64.powi(31);
            let ramce = z.data[od * 8..(od + kolko) * 8].chunks(8);
            n.data.extend(ramce.map(|r| [x(&r[..4]), x(&r[4..])]));
            kolko
        }))
    }
    fn rozbehni(&mut self) -> Result<(), ChybaZvuku> {
        self.s(|n| n.hra = Some((Instant::now(), 0)));
        Ok(())
    }
    fn cakanie(&self) -> Result<Duration, ChybaZvuku> {
        Ok(self.s(|n| {
            let navyse = (n.data.len() - n.zahrane()).saturating_sub(n.hz as usize / 4);
            Duration::from_secs_f64(navyse as f64 / f64::from(n.hz)).max(Duration::from_millis(5))
        }))
    }
    fn meranie(&self) -> Result<MeranieZvuku, ChybaZvuku> {
        let monotonny_ns = self.zaciatok.elapsed().as_nanos() as i64;
        Ok(self.s(|n| MeranieZvuku {
            oneskorenie_ramcov: (n.data.len() - n.zahrane()) as u64,
            odovzdanych_ramcov: n.data.len() as u64,
            monotonny_ns,
        }))
    }
    fn pauza(&mut self, ano: bool) -> Result<(), ChybaZvuku> {
        self.s(|n| {
            let zahrane = n.zahrane();
            n.hra = (!ano && zahrane > 0).then(|| (Instant::now(), zahrane));
        });
        Ok(())
    }
    fn zahod(&mut self) -> Result<(), ChybaZvuku> {
        let hz = self.s(|n| {
            let zahrane = n.zahrane();
            n.data.truncate(zahrane);
            n.hra = None;
            n.hz
        });
        let mut v = zamok(&self.nahravky);
        v.push(Nahravka { hz, ..Nahravka::default() });
        self.i = v.len() - 1;
        Ok(())
    }
    fn podteceni(&self) -> u32 {
        self.s(|n| n.podteceni)
    }
    fn hlasitost(&mut self, _: f32) -> Result<(), ChybaZvuku> {
        Ok(())
    }
}

impl Zvukovka for Vystupy {
    fn najdi(&mut self) -> Result<SchopnostiHdmi, ChybaZvuku> {
        Ok(SchopnostiHdmi {
            formaty: vec![FormatVzoriekHdmi::S32Le, FormatVzoriekHdmi::S16Le],
            max_kanalov: 2,
            max_bitov: 24,
            ..SchopnostiHdmi::default()
        })
    }
    fn otvor(&mut self, n: &NastavenieHdmi) -> Result<Box<dyn Prud>, ChybaZvuku> {
        let mut v = zamok(&self.nahravky);
        v.push(Nahravka { hz: n.frekvencia, ..Nahravka::default() });
        let (nahravky, i) = (self.nahravky.clone(), v.len() - 1);
        Ok(Box::new(Prudik { zaciatok: self.zaciatok, nahravky, i }))
    }
    fn zmenila_sa(&self) -> bool {
        false
    }
}

/// Hudba obraz nemá, tieto dva sa nikdy nepoužijú.
struct BezObrazu;

impl Dekoder for BezObrazu {
    type Snimka = ();
    fn volno(&self) -> bool {
        false
    }
    fn posli(&mut self, _: PaketVidea, _: bool) {}
    fn vezmi(&mut self) -> Option<(u64, ())> {
        None
    }
    fn koniec(&mut self) {}
    fn dokoncil(&self) -> bool {
        true
    }
    fn posun(&mut self) {}
    fn ponahla(&mut self, _: bool) {}
    fn praca(&self) -> (u64, u64) {
        (0, 0)
    }
    fn zlyhal(&self) -> Option<String> {
        None
    }
}

impl Platno<()> for BezObrazu {
    fn ukaz(&mut self, (): &()) -> Result<Ukazane, String> {
        Ok(Ukazane::Cela)
    }
}

/// Prehrávač na vlastnom vlákne, tak ako vo Windows, len bez obrazu.
struct Pocitac {
    nahravky: Nahravky,
}

struct Beziaci(Option<Sender<Povel>>, Option<thread::JoinHandle<()>>);

impl Hra for Beziaci {
    fn prikaz(&self, p: Povel) {
        let _ = self.0.as_ref().unwrap().send(p);
    }
    fn poloha_ns(&self) -> i64 {
        0
    }
}

impl Drop for Beziaci {
    fn drop(&mut self) {
        self.0 = None;
        self.1.take().unwrap().join().unwrap();
    }
}

impl System for Pocitac {
    fn pusti(&self, z: Zadanie, hlas: Hlas) -> Result<Box<dyn Hra>, String> {
        let (posli, prijmi) = channel::<Povel>();
        let nahravky = self.nahravky.clone();
        let vlakno = thread::spawn(move || {
            let zaciatok = Instant::now();
            let teraz = || zaciatok.elapsed().as_nanos() as i64;
            let mut s: Slucka<BezObrazu, _> = Slucka::nova(
                z.zdroj,
                Box::new(Vystupy { zaciatok, nahravky }),
                Box::new(|_, _| Err("bez obrazu".into())),
                BezObrazu,
                Default::default(),
            );
            s.nastav_hlasitost(z.hlasitost);
            s.nastav_povod(z.povod);
            s.nastav_hudbu(z.hudba.unwrap());
            s.zacni(z.od_ns, teraz());
            let mut naposledy = Stav::default();
            loop {
                let c = s.krok(teraz(), None);
                let stav = s.stav(teraz());
                if stav.ine(&naposledy) {
                    hlas(stav.clone());
                }
                naposledy = stav;
                let p = match c.najviac {
                    Some(d) => prijmi.recv_timeout(d),
                    None => prijmi.recv().map_err(RecvTimeoutError::from),
                };
                match p {
                    Ok(Povel::Pozastav(ano)) => s.pozastav(ano, teraz()),
                    Ok(Povel::Posun(na)) => s.posun(na, teraz()),
                    Ok(Povel::ZvukHudby(z)) => s.nastav_zvuk_hudby(z),
                    Ok(Povel::Dalsia(n)) => s.dalsia(n),
                    Ok(Povel::DalsiaZnova) => s.dalsia_znova(teraz()),
                    Ok(Povel::BezDalsej) => s.bez_dalsej(teraz()),
                    Err(RecvTimeoutError::Disconnected) => return,
                    _ => {}
                }
            }
        });
        Ok(Box::new(Beziaci(Some(posli), Some(vlakno))))
    }
    fn zhasni(&self) {}
    fn umiestni(&self, _: Kde, _: u32) {}
    fn tvar(&self, _: Tvar) {}
    fn cela_obrazovka(&self, _: bool) -> bool {
        false
    }
    fn vystupy_zvuku(&self) -> Result<Vec<Vystup>, String> {
        Ok(Vec::new())
    }
}

struct Program {
    r: Arc<Riadic>,
    h: Hostitel,
    d: PathBuf,
    nahravky: Nahravky,
    /// udalosti pre stránku a kedy prišli
    udalosti: Arc<Mutex<Vec<(Instant, Json)>>>,
}

macro_rules! ton {
    ($f:literal) => {
        ($f, include_bytes!(concat!("../../../../media/tests/data/spoj/ton-", $f)).as_slice())
    };
}

/// Dvojice súborov, v ktorých tón cez hranicu pokračuje.
const SUBORY: [(&str, &[u8]); 7] = [
    ton!("a.flac"),
    ton!("b.flac"),
    ton!("a.mp3"),
    ton!("b.mp3"),
    ton!("a.m4a"),
    ton!("b.m4a"),
    ton!("a.opus"),
];
const N: [usize; 2] = [35_077, 37_011];

impl Program {
    fn novy(meno: &str) -> Self {
        let d = std::env::temp_dir().join(format!("orchidea-okno-hudba-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("program")).unwrap();
        std::fs::create_dir_all(d.join("Hudba")).unwrap();
        for (f, data) in SUBORY {
            std::fs::write(d.join("Hudba").join(f.replace('.', "-") + "." + &f[2..]), data).unwrap();
        }
        let p = Prostredie {
            priecinok: d.join("program"),
            ucet: None,
            hodiny: || 1_800_000_000,
            pasmo_min: 60,
            uloz_ucet: |_, _| Ok(()),
            stahovac: rad::stahovac_siete(),
            vyber_priecinka: false,
            tajne: tajne::DPAPI,
            ucty: ucty_stahovania::DPAPI,
            verejne: Box::new(|_| Err("bez siete".into())),
            testovaci: false,
        };
        let riadic: Arc<OnceLock<Arc<Riadic>>> = Arc::default();
        let ciel = riadic.clone();
        // rovnako ako v main.rs, len bez okna
        let ziadost = move |z| {
            let Some(r) = ciel.get() else { return };
            match z {
                ZiadostOkna::Prehraj(co) => {
                    let j = format!(r#"{{"urob":"prehrat","co":{co}}}"#);
                    r.prikaz(&rozober(j.as_bytes()).unwrap()).unwrap();
                }
                ZiadostOkna::ZmenaRadu => r.zmena_radu(),
                ZiadostOkna::ZvukHudby(vyrovnat, ladenie) => r.zvuk_hudby(vyrovnat, ladenie),
                ZiadostOkna::Vizualizer(ano) => r.vizualizer(ano),
                _ => {}
            }
        };
        let h = Hostitel::spusti(p, Box::new(|_| Err("nie".into())), None, |_| {}, ziadost).unwrap();
        let (nahravky, udalosti) = (Nahravky::default(), Arc::<Mutex<Vec<_>>>::default());
        let (u, otvor) = (udalosti.clone(), h.clone());
        let r = Arc::new(Riadic::spusti(
            Arc::new(Pocitac { nahravky: nahravky.clone() }),
            Box::new(move |co, plati| otvor.otvor(co, plati)),
            move |t| zamok(&u).push((Instant::now(), rozober(t.as_bytes()).unwrap())),
            d.join("prehravac.txt"),
        ));
        assert!(riadic.set(r.clone()).is_ok());
        h.vybrana_hudba(d.join("Hudba"));
        let p = Self { r, h, d, nahravky, udalosti };
        p.cakaj("knižnica", || {
            p.ok("ly_kniznica", "").zapis().contains(r#""stav":"hotova","nacitava":false"#)
        });
        p
    }

    fn cakaj(&self, co: &str, mut f: impl FnMut() -> bool) {
        let od = Instant::now();
        while !f() {
            assert!(od.elapsed() < Duration::from_secs(20), "nedočkal som sa: {co}");
            thread::sleep(Duration::from_millis(3));
        }
    }

    fn ok(&self, prikaz: &str, zvysok: &str) -> Json {
        let ciarka = if zvysok.is_empty() { "" } else { "," };
        let o = self.h.prikaz(format!(r#"{{"prikaz":"{prikaz}"{ciarka}{zvysok}}}"#));
        rozober(o.as_bytes()).unwrap().kluc("ok").unwrap_or_else(|| panic!("{o}")).clone()
    }

    /// Kľúče skladieb podľa mien súborov.
    fn kluce(&self, mena: &[&str]) -> String {
        let v = self.ok("ly_skladby", r#""co":{"druh":"skladby"}"#);
        let najdi = |m: &&str| {
            let m = m.replace('.', "-");
            let mut s = v.kluc("polozky").unwrap().prvky().into_iter();
            let s = s.find(|s| s.kluc("nazov").and_then(Json::text).is_some_and(|n| n.contains(&m)));
            format!(
                "\"{}\"",
                s.unwrap_or_else(|| panic!("{m}: {}", v.zapis())).kluc("kluc").unwrap().text().unwrap()
            )
        };
        format!(
            r#""co":{{"druh":"kluce","kluce":[{}]}}"#,
            mena.iter().map(najdi).collect::<Vec<_>>().join(",")
        )
    }

    fn hraj(&self, mena: &[&str]) {
        self.ok("ly_prehrat", &self.kluce(mena));
    }

    fn stav(&self) -> String {
        self.r.prikaz(&rozober(b"{}").unwrap()).unwrap().kluc("stav").unwrap().text().unwrap()
    }

    fn nazov(&self) -> String {
        self.r.prikaz(&rozober(b"{}").unwrap()).unwrap().kluc("nazov").unwrap().text().unwrap()
    }

    fn urob(&self, t: &str) {
        self.r.prikaz(&rozober(format!("{{{t}}}").as_bytes()).unwrap()).unwrap();
    }

    fn zahranych(&self) -> usize {
        zamok(&self.nahravky).last().map_or(0, |n| n.data.len())
    }

    /// Udalosti prehrávača, v ktorých sa zmenil názov.
    fn prepnutia(&self) -> Vec<Json> {
        let mut v: Vec<Json> = Vec::new();
        let u = zamok(&self.udalosti);
        for p in u.iter().filter_map(|(_, j)| j.kluc("prehravac")) {
            let nazov = |j: &Json| j.kluc("nazov").and_then(Json::text).filter(|n| !n.is_empty());
            if nazov(p).is_some() && v.last().is_none_or(|x| nazov(x) != nazov(p)) {
                v.push(p.clone());
            }
        }
        v
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        self.r.ukonci();
        self.h.ukonci();
        let _ = std::fs::remove_dir_all(&self.d);
    }
}

fn odchylka(v: &[[f64; 2]]) -> f64 {
    let krok = TAU * 441.7 / 44_100.0;
    let zaciatok = v[0][0].atan2(v[0][1]);
    let o = |(i, [l, p]): (usize, &[f64; 2])| {
        ((l.atan2(*p) - zaciatok - krok * i as f64 + PI).rem_euclid(TAU) - PI).abs()
    };
    v.iter().enumerate().map(o).fold(0.0, f64::max)
}

fn cislo(j: &Json, k: &str) -> i64 {
    j.kluc(k).and_then(Json::cele_so_znamienkom).unwrap_or(-1)
}

/// Šesť skladieb v troch formátoch za sebou: jeden výstup bez jedinej vzorky navyše a stránka vidí každý prechod naraz.
#[test]
fn rad_bez_medzier() {
    let p = Program::novy("rad");
    p.ok("ly_zvuk", r#""vyrovnat":false"#);
    p.hraj(&["a.flac", "b.flac", "a.mp3", "b.mp3", "a.m4a", "b.m4a"]);
    p.cakaj("koniec", || p.stav() == "skoncene");
    let v = zamok(&p.nahravky);
    assert_eq!((v.len(), v[0].podteceni), (1, 0), "jeden výstup od začiatku do konca");
    let spolu = N[0] + N[1];
    assert_eq!(v[0].data.len(), 3 * spolu);
    for (i, (meno, najviac)) in [("FLAC", 0.001), ("MP3", 0.2), ("M4A", 0.3)].into_iter().enumerate() {
        let o = odchylka(&v[0].data[i * spolu + 1_500..(i + 1) * spolu - 1_500]);
        println!("{meno} celou cestou: odchýlka fázy na spoji {o:.4} rad");
        assert!(o < najviac, "{meno}: {o}");
    }
    let u = p.prepnutia();
    assert_eq!(u.len(), 6, "šesť názvov");
    for (i, x) in u.iter().enumerate().skip(1) {
        let (poloha, trvanie) = (cislo(x, "poloha_ms"), cislo(x, "trvanie_ms"));
        assert!((0..60).contains(&poloha), "{i}: názov, poloha a dĺžka idú spolu: {}", x.zapis());
        assert!((trvanie - (N[i % 2] * 1000 / 44_100) as i64).abs() <= 1, "{i}: {trvanie}");
        assert_eq!(x.kluc("stav").and_then(Json::text).as_deref(), Some("hra"));
    }
    let hra = p.ok("ly_hra", "");
    assert_eq!((cislo(&hra, "poradie"), cislo(&hra, "celkom")), (6, 6));
    assert_eq!(cislo(&p.ok("ly_skladby", r#""co":{"druh":"naposledy"}"#), "celkom"), 6);
}

/// Človek zaradí inú skladbu, keď je pôvodná ďalšia už pripravená aj keď je v zásobníku.
#[test]
fn zmena_radu_tesne_pred_koncom() {
    for pred_koncom in [18_000, 9_000] {
        let p = Program::novy("zmena");
        p.ok("ly_zvuk", r#""vyrovnat":false"#);
        let ina = p.kluce(&["b.flac"]);
        p.hraj(&["a.flac", "a.mp3"]);
        // v zásobníku je pol sekundy, začiatok ďalšej teda pribudne v druhej polovici skladby
        p.cakaj("pred koncom", || {
            let mut v = zamok(&p.nahravky);
            v.last_mut().is_some_and(|n| n.data.len() > N[0] && n.zahrane() + pred_koncom >= N[0])
        });
        p.ok("ly_zarad", &format!(r#"{ina},"kam":"dalsie""#));
        p.cakaj("koniec", || p.stav() == "skoncene");
        let mena: Vec<_> = p.prepnutia().iter().map(|x| x.kluc("nazov").unwrap().text().unwrap()).collect();
        assert_eq!(mena, ["a-flac", "b-flac", "a-mp3"]);
        let v = zamok(&p.nahravky);
        let prudy: Vec<_> = v.iter().map(|n| (n.data.len(), n.podteceni)).collect();
        assert_eq!(v.len(), 2, "zásobník sa naplnil znova: {prudy:?}");
        let zaznelo: usize = v[0].data.len();
        let zvysok = v[1].data.len();
        // koniec prvej sa doplní od miesta, kde sa hralo
        let ma_byt = N[0] + N[1] + N[0];
        assert!((zaznelo + zvysok).abs_diff(ma_byt) < 1_500, "{} oproti {ma_byt}", zaznelo + zvysok);
        assert!(zaznelo < N[0], "zo starej ďalšej nezaznela ani vzorka");
        let po_b = N[0] - zaznelo + N[1];
        assert!(odchylka(&v[1].data[..po_b - 3_000]) < 0.001, "za prvou ide hneď nová");
    }
}

/// Časovač „po tejto skladbe“, iná frekvencia, ďalšia a koniec radu.
#[test]
fn casovac_a_ina_frekvencia() {
    let p = Program::novy("casovac");
    p.hraj(&["a.flac", "a.opus", "b.flac"]);
    p.cakaj("druhá", || p.nazov() == "a-opus");
    p.urob(r#""urob":"vypnut_o","po_dieli":true"#);
    p.cakaj("koniec", || p.stav() == "skoncene");
    thread::sleep(Duration::from_millis(200));
    assert_eq!((p.stav().as_str(), p.nazov().as_str()), ("skoncene", "a-opus"), "ďalej sa už nehrá");
    let v: Vec<_> = zamok(&p.nahravky).iter().map(|n| (n.hz, n.data.len())).filter(|n| n.1 > 0).collect();
    assert_eq!(v, [(44_100, N[0]), (48_000, 38_077)], "každá frekvencia má vlastný výstup");
    assert!(cislo(&p.ok("ly_hra", ""), "poradie") == 2);
    p.urob(r#""urob":"dalsi""#);
    p.cakaj("tretia", || p.nazov() == "b-flac" && p.stav() == "hra");
}

/// Stĺpce chodia, len kým ich stránka chce a hudba hrá.
#[test]
fn vizualizer_a_ladenie() {
    let p = Program::novy("viz");
    let snimok = || {
        let mut u = zamok(&p.udalosti);
        let n = u.iter().filter(|(_, j)| j.kluc("vizualizer").is_some()).count();
        u.clear();
        n
    };
    p.hraj(&["a.flac", "b.flac", "a.flac", "b.flac", "a.flac", "b.flac"]);
    p.cakaj("hrá", || p.zahranych() > 20_000);
    thread::sleep(Duration::from_millis(200));
    assert_eq!(snimok(), 0);
    p.ok("ly_vizualizer", r#""ano":true"#);
    thread::sleep(Duration::from_millis(1_500));
    {
        let u = zamok(&p.udalosti);
        let v = u.iter().rev().find_map(|(_, j)| j.kluc("vizualizer")).unwrap().prvky();
        let v: Vec<u64> = v.into_iter().map(|x| x.cele().unwrap()).collect();
        assert_eq!(v.len(), 48);
        let naj = (0..48).max_by_key(|i| v[*i]).unwrap();
        assert!((17..=21).contains(&naj) && v[naj] > 100, "tón 440 Hz: {v:?}");
    }
    let n = snimok();
    assert!((15..=46).contains(&n), "za sekundu a pol, prvú polovicu ešte hrá starý zásobník: {n}");
    p.ok("ly_zvuk", r#""ladenie":true"#);
    p.urob(r#""urob":"pozastavit""#);
    p.cakaj("pauza", || p.stav() == "pozastavene");
    thread::sleep(Duration::from_millis(60));
    snimok();
    thread::sleep(Duration::from_millis(300));
    assert_eq!(snimok(), 0, "v pauze nič nechodí");
    p.urob(r#""urob":"pokracovat""#);
    thread::sleep(Duration::from_millis(400));
    assert!(snimok() > 5);
    p.ok("ly_vizualizer", r#""ano":false"#);
    thread::sleep(Duration::from_millis(60));
    snimok();
    thread::sleep(Duration::from_millis(200));
    assert_eq!(snimok(), 0);
    assert_eq!(zamok(&p.nahravky).iter().map(|n| n.podteceni).sum::<u32>(), 0);
}
