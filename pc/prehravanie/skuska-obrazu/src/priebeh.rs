// SPDX-License-Identifier: Apache-2.0
//! Priebeh skúšky: kliky, zmeny okna, pokoj, dlhé prehrávanie. Beží na vlastnom vlákne, oknu len posiela pokyny.

use crate::okno::Program;
use crate::vysledok::{Beh, Film, Riadok, Vysledok, json};
use orchidea_prehravanie::meranie::zatazenie;
use orchidea_prehravanie::windows::plocha::{Plocha, Sposob};
use orchidea_prehravanie::windows::premietac::{Meranie, Premietac};
use orchidea_prehravanie::windows::vzor::Vzor;
use orchidea_prehravanie::windows::zataz::{Skupina, Spotreba};
use orchidea_prehravanie::windows::{HWND, bdenie, cas, grafika::Grafika, moznosti};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{Manager, PhysicalSize, WebviewWindow};

pub enum Sprava {
    Pripravena,
    Zacni,
    Klik { kedy_s: f64, prisiel_s: f64, system_ms: Option<u32> },
    Odpoved(bool),
    Koniec,
}

/// Skúška sa skončila skôr (zatvorené okno).
struct Predcasne;

type Krok<T> = Result<T, Predcasne>;

pub struct Nastavenie {
    /// krátky beh bez človeka (CI)
    sam: bool,
    sposoby: Vec<Sposob>,
    kam: Option<PathBuf>,
    pokoj_s: u64,
    film_s: Vec<u64>,
}

const KLIKOV: usize = 10;
/// Snímky majú rozmer Full HD, ako bežné video.
const VIDEO: (u32, u32) = (1920, 1080);

impl Nastavenie {
    /// Bez parametrov plná skúška; `--sam <priečinok>` krátky beh bez človeka.
    pub fn z_prikazu(mut a: impl Iterator<Item = String>) -> Self {
        let mut n = Self {
            sam: false,
            sposoby: vec![Sposob::Kompozicia, Sposob::Podokno],
            kam: None,
            pokoj_s: 60,
            film_s: vec![600, 180],
        };
        if a.next().as_deref() == Some("--sam") {
            n = Self { sam: true, kam: a.next().map(PathBuf::from), pokoj_s: 15, film_s: vec![30, 30], ..n };
        }
        n
    }
}

struct Priebeh<'a> {
    okno: &'a WebviewWindow,
    prijem: &'a Receiver<Sprava>,
    skupina: Option<Skupina>,
    n: &'a Nastavenie,
    g: Grafika,
    vlakien: u32,
    vysledok: Vysledok,
    #[cfg(feature = "oko")]
    oko: crate::oko::Oko,
}

/// Vráti návratový kód programu.
pub fn spusti(
    okno: &WebviewWindow,
    prijem: &Receiver<Sprava>,
    skupina: orchidea_prehravanie::windows::Result<Skupina>,
    n: &Nastavenie,
) -> i32 {
    let vlakien = thread::available_parallelism().map_or(1, |x| x.get() as u32);
    let mut hlavicka = vec![format!("program {}", env!("CARGO_PKG_VERSION"))];
    if let Ok(v) = tauri::webview_version() {
        hlavicka.push(format!("WebView2 {v}"));
    }
    let g = match Grafika::nova() {
        Ok(g) => g,
        Err(e) => {
            hlavicka.push(format!("Direct3D 11 nefunguje: {e}"));
            zapis(n.kam.as_deref(), &Vysledok { hlavicka, ..Vysledok::default() }.text());
            return 2;
        }
    };
    hlavicka.extend(moznosti::opis(&g));
    if let Err(e) = &skupina {
        hlavicka.push(format!("záťaž procesora sa nedá merať: {e}"));
    }
    let mut p = Priebeh {
        okno,
        prijem,
        skupina: skupina.ok(),
        n,
        g,
        vlakien,
        vysledok: Vysledok { hlavicka, vlakien, ..Vysledok::default() },
        #[cfg(feature = "oko")]
        oko: crate::oko::Oko::nove(okno, n.kam.clone()),
    };
    let dokoncene = p.vsetko().is_ok();
    p.plocha_prec();
    if !dokoncene {
        p.vysledok.hlavicka.push("SKÚŠKA SA NEDOKONČILA (okno sa zatvorilo skôr)".into());
    }
    let subor = zapis(n.kam.as_deref(), &p.vysledok.text());
    if dokoncene && !n.sam {
        p.ukaz_vysledok(subor.as_deref());
        // okno ostane otvorené, kým ho človek nezavrie
        while !matches!(prijem.recv(), Ok(Sprava::Koniec) | Err(_)) {}
    }
    i32::from(!dokoncene)
}

/// Súbor vedľa programu; keď sa tam nedá písať, do Dokumentov alebo medzi dočasné súbory.
fn zapis(kam: Option<&Path>, text: &str) -> Option<PathBuf> {
    let vedla = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
    let dokumenty = std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Documents"));
    [kam.map(Path::to_path_buf), vedla, dokumenty, Some(std::env::temp_dir())]
        .into_iter()
        .flatten()
        .map(|p| p.join("vysledok-skusky-obrazu.txt"))
        .find(|p| std::fs::write(p, format!("\u{feff}{text}")).is_ok())
}

impl Priebeh<'_> {
    fn stranka(&self, krok: &str, udaje: &str) {
        let _ = self.okno.eval(format!("krok({}, {udaje})", json(krok)));
    }

    /// Čaká na správu stránky; `None` = čas uplynul.
    fn cakaj(&self, najviac: Duration) -> Krok<Option<Sprava>> {
        match self.prijem.recv_timeout(najviac) {
            Ok(Sprava::Koniec) | Err(RecvTimeoutError::Disconnected) => Err(Predcasne),
            Ok(s) => Ok(Some(s)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
        }
    }

    /// Nechá bežať daný čas; kliky a odpovede medzitým neplatia.
    fn nechaj(&self, ako_dlho: Duration) -> Krok<()> {
        let koniec = Instant::now() + ako_dlho;
        loop {
            let zostava = koniec.saturating_duration_since(Instant::now());
            if zostava.is_zero() {
                return Ok(());
            }
            self.cakaj(zostava)?;
        }
    }

    /// Vykoná prácu na vlákne okna a počká na výsledok.
    fn na_okne<T: Send + 'static>(
        &self,
        praca: impl FnOnce(&WebviewWindow) -> T + Send + 'static,
    ) -> Option<T> {
        let (posli, prijmi) = channel();
        let okno = self.okno.clone();
        self.okno
            .run_on_main_thread(move || {
                let _ = posli.send(praca(&okno));
            })
            .ok()?;
        prijmi.recv_timeout(Duration::from_secs(10)).ok()
    }

    fn plocha_prec(&self) {
        self.na_okne(|o| o.state::<Program>().nastav_plochu(None));
    }

    /// Vytvorí plochu daným spôsobom a premietač so vzorom.
    fn priprav(&self, sposob: Sposob) -> Result<Premietac, String> {
        self.plocha_prec();
        let g = self.g.clone();
        let retaz = self
            .na_okne(move |o| -> Result<_, String> {
                let hwnd: HWND = o.hwnd().map_err(|e| e.to_string())?;
                let p = Plocha::nova(&g, hwnd, sposob, VIDEO).map_err(|e| e.to_string())?;
                p.ukaz(true).map_err(|e| e.to_string())?;
                let retaz = p.retaz();
                let program = o.state::<Program>();
                program.nastav_plochu(Some(p));
                if let Ok(v) = o.inner_size() {
                    program.umiestni((v.width, v.height));
                }
                Ok(retaz)
            })
            .ok_or("okno neodpovedá")??;
        let vzor = Vzor::novy(&self.g, VIDEO).map_err(|e| e.to_string())?;
        Ok(Premietac::spusti(&self.g, retaz, Box::new(vzor)))
    }

    fn vsetko(&mut self) -> Krok<()> {
        // stránka sa načítava; človek potom číta úvod, ako dlho chce
        let mut pripravena = false;
        loop {
            match self.cakaj(Duration::from_secs(30))? {
                Some(Sprava::Pripravena) => {
                    pripravena = true;
                    self.stranka("uvod", "{}");
                    if self.n.sam {
                        break;
                    }
                }
                Some(Sprava::Zacni) => break,
                None if self.n.sam && !pripravena => {
                    self.vysledok.hlavicka.push("stránka sa nenačítala".into());
                    return Err(Predcasne);
                }
                _ => {}
            }
        }
        bdenie::obrazovka(true);
        let v = self.kroky();
        bdenie::obrazovka(false);
        v
    }

    fn kroky(&mut self) -> Krok<()> {
        // 1. to, pri čom treba človeka: kliky a oči
        let spolu = self.n.sposoby.len();
        for (i, &sposob) in self.n.sposoby.iter().enumerate() {
            let mut b = Beh { sposob: nazov(sposob), ..Beh::default() };
            let v = match self.priprav(sposob) {
                Ok(p) => {
                    let v = self.s_clovekom(&p, &mut b, i + 1, spolu);
                    b.chyba = p.chyba();
                    v
                }
                Err(e) => {
                    b.chyba = Some(e);
                    Ok(())
                }
            };
            self.vysledok.behy.push(b);
            v?;
        }
        // 2. pokoj bez obrazu
        self.plocha_prec();
        self.vysledok.pokoj = self.pokoj("bez obrazu")?;
        // 3. dlhé prehrávanie
        for i in 0..spolu {
            if self.vysledok.behy[i].chyba.is_some() {
                continue;
            }
            let sposob = self.n.sposoby[i];
            let film_s = self.n.film_s.get(i).copied().unwrap_or(60);
            match self.priprav(sposob) {
                Ok(p) => {
                    self.film(&p, i, film_s)?;
                    self.vysledok.behy[i].chyba = p.chyba();
                    if i == 0 {
                        // 4. pozastavený obraz ostane stáť
                        p.hraj(false);
                        self.vysledok.pozastavene = self.pokoj("s pozastaveným obrazom")?;
                    }
                }
                Err(e) => self.vysledok.behy[i].chyba = Some(e),
            }
        }
        Ok(())
    }

    fn s_clovekom(&mut self, p: &Premietac, b: &mut Beh, cast: usize, casti: usize) -> Krok<()> {
        p.hraj(true);
        // bez človeka kliká oko skutočnou myšou do stredu okna; keď ho niet, stránka si klikne sama
        let sam = self.n.sam && cfg!(not(feature = "oko"));
        self.stranka(
            "klik",
            &format!("{{cast:{cast},casti:{casti},kolko:{KLIKOV},stred:{},sam:{sam}}}", self.n.sam),
        );
        #[cfg(feature = "oko")]
        {
            self.nechaj(Duration::from_secs(2))?;
            self.oko.snimka(b.sposob);
        }
        let koniec = Instant::now() + Duration::from_secs(if self.n.sam { 40 } else { 180 });
        while b.klik_motor_ms.len() < KLIKOV && Instant::now() < koniec {
            #[cfg(feature = "oko")]
            {
                self.nechaj(Duration::from_millis(300))?;
                self.oko.klikni();
            }
            if let Some(Sprava::Klik { kedy_s, prisiel_s, system_ms }) = self.cakaj(Duration::from_secs(1))? {
                p.klik(kedy_s);
                b.klik_motor_ms.push((prisiel_s - kedy_s) * 1000.0);
                b.klik_system_ms.extend(system_ms.map(f64::from));
            }
        }
        self.nechaj(Duration::from_millis(400))?;
        b.klik_obraz_ms = p.vezmi().kliky_ms;

        self.stranka("okno", &format!("{{cast:{cast},casti:{casti}}}"));
        self.nechaj(Duration::from_millis(1500))?;
        let _ = p.vezmi();
        #[cfg(feature = "oko")]
        self.oko.zacni();
        self.menime_okno()?;
        #[cfg(feature = "oko")]
        {
            let t = self.oko.skonci();
            self.vysledok.hlavicka.push(format!("oko, {}: {t}", b.sposob));
        }
        b.okno = Some(film(p.vezmi(), None));
        self.stranka("otazka", &format!("{{cast:{cast},casti:{casti}}}"));
        if self.n.sam {
            return self.nechaj(Duration::from_secs(1));
        }
        loop {
            if let Some(Sprava::Odpoved(o)) = self.cakaj(Duration::from_secs(5))? {
                b.plynule = Some(o);
                return Ok(());
            }
        }
    }

    /// Okno sa plynule zmenšuje a zväčšuje a trikrát prejde na celú obrazovku a späť.
    fn menime_okno(&self) -> Krok<()> {
        let Ok(zaciatok) = self.okno.inner_size() else { return Ok(()) };
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(6) {
            let f = start.elapsed().as_secs_f64() * std::f64::consts::TAU / 3.0;
            let mierka = 0.8 + 0.2 * f.cos();
            let uprav = |x: u32| (f64::from(x) * mierka).round() as u32;
            let _ = self.okno.set_size(PhysicalSize::new(uprav(zaciatok.width), uprav(zaciatok.height)));
            self.nechaj(Duration::from_millis(16))?;
        }
        let _ = self.okno.set_size(zaciatok);
        self.nechaj(Duration::from_millis(800))?;
        for _ in 0..3 {
            for cela in [true, false] {
                let _ = self.okno.set_fullscreen(cela);
                self.nechaj(Duration::from_millis(1500))?;
            }
        }
        Ok(())
    }

    fn spotreba(&self) -> Option<Spotreba> {
        self.skupina.as_ref()?.spotreba().ok()
    }

    /// Zmeria záťaž procesora za daný čas; percentá celého procesora.
    fn zmeraj(&mut self, ako_dlho: Duration) -> Krok<Option<f64>> {
        let (a, t) = (self.spotreba(), cas::teraz());
        self.nechaj(ako_dlho)?;
        let (b, uplynulo) = (self.spotreba(), cas::teraz() - t);
        Ok(a.zip(b).map(|(a, b)| {
            self.vysledok.procesov = b.procesov;
            zatazenie(b.procesor_s - a.procesor_s, uplynulo, self.vlakien)
        }))
    }

    fn pokoj(&mut self, ako: &str) -> Krok<Option<f64>> {
        self.stranka("pokoj", &format!("{{ako:{},sekund:{}}}", json(ako), self.n.pokoj_s));
        self.nechaj(Duration::from_secs(8))?;
        self.zmeraj(Duration::from_secs(self.n.pokoj_s))
    }

    fn film(&mut self, p: &Premietac, i: usize, sekund: u64) -> Krok<()> {
        p.hraj(true);
        self.stranka("film", &format!("{{cast:{},sekund:{sekund}}}", i + 1));
        // pri druhom prehrávaní ide aj zvuk (ticho): zmerajú sa hodiny zvukovej karty
        let zvuk = (i > 0).then(crate::ticho::Ticho::spusti);
        self.nechaj(Duration::from_secs(3))?;
        let _ = p.vezmi();
        let procesor = self.zmeraj(Duration::from_secs(sekund))?;
        if let Some(z) = zvuk {
            self.vysledok.hlavicka.push(z.skonci());
        }
        self.vysledok.behy[i].film = Some(film(p.vezmi(), procesor));
        Ok(())
    }

    fn ukaz_vysledok(&self, subor: Option<&Path>) {
        let riadok = |r: &Riadok| {
            let p = r.presiel.map_or("null".into(), |p| p.to_string());
            format!("{{nazov:{},hodnota:{},presiel:{p}}}", json(&r.nazov), json(&r.hodnota))
        };
        let behy: Vec<String> = self
            .vysledok
            .behy
            .iter()
            .map(|b| {
                let r: Vec<String> = b.riadky().iter().map(riadok).collect();
                format!("{{nazov:{},riadky:[{}]}}", json(b.sposob), r.join(","))
            })
            .collect();
        let udaje = format!(
            "{{pokoj:{},behy:[{}],text:{},subor:{}}}",
            riadok(&self.vysledok.riadok_pokoja()),
            behy.join(","),
            json(&self.vysledok.text()),
            subor.map_or("null".into(), |s| json(&s.display().to_string()))
        );
        self.stranka("koniec", &udaje);
    }
}

fn nazov(s: Sposob) -> &'static str {
    match s {
        Sposob::Kompozicia => "A (vrstva v okne)",
        Sposob::Podokno => "B (podokno)",
    }
}

fn film(m: Meranie, procesor: Option<f64>) -> Film {
    Film {
        trvanie_s: m.trvanie_s,
        straty: m.straty,
        rytmus: m.rytmus,
        cesty: m.cesty,
        odhad: m.odhad,
        procesor,
    }
}
