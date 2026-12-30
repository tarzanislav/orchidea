// SPDX-License-Identifier: Apache-2.0
//! Beh bez človeka (CI): pustí súbor, pozastaví, posunie, dohrá a zapíše, čo sa dialo.

use crate::okno::{Program, pusti};
use orchidea_media::stopa::DruhStopy;
use orchidea_prehravanie::prehravac::{Faza, Stav};
use orchidea_prehravanie::vystup::Farby;
use orchidea_prehravanie::windows::budik::Zvonec;
use orchidea_prehravanie::windows::grafika::Grafika;
use orchidea_prehravanie::windows::obrazovka::NaHdr;
use orchidea_prehravanie::windows::prehravac::Prikaz;
use std::ffi::OsString;
use std::fmt::Write;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::thread::sleep;
use std::time::{Duration, Instant};
use tauri::{Manager, WebviewWindow};

const MS: i64 = 1_000_000;

pub struct Beh {
    subor: PathBuf,
    vysledok: PathBuf,
    pub na_hdr: NaHdr,
    /// film s čiernymi pruhmi a tichým zvukom: orezať a vyrovnať
    pub pruhy: bool,
}

impl Beh {
    /// `--sam <súbor> <výsledok>`; `--sam-hdr` kreslí film v HDR, akoby mala obrazovka zapnuté HDR s jasom 600 cd/m²,
    /// `--sam-pruhy` oreže čierne pruhy filmu 1920 × 800 a vyrovná hlasitosť.
    pub fn z_prikazu(mut a: impl Iterator<Item = OsString>) -> Option<Self> {
        let (na_hdr, pruhy) = match a.next()?.to_str()? {
            "--sam" => (NaHdr::PodlaObrazovky, false),
            "--sam-pruhy" => (NaHdr::PodlaObrazovky, true),
            "--sam-hdr" => (NaHdr::Vzdy(600), false),
            _ => return None,
        };
        Some(Self { subor: a.next()?.into(), vysledok: a.next()?.into(), na_hdr, pruhy })
    }

    /// Vráti návratový kód programu: 0 = všetko podľa očakávania.
    pub fn spusti(&self, okno: &WebviewWindow) -> i32 {
        let mut zapis = String::new();
        let v = self.prejdi(okno, &mut zapis);
        let _ = match &v {
            Ok(()) => writeln!(zapis, "VÝSLEDOK: v poriadku"),
            Err(e) => writeln!(zapis, "VÝSLEDOK: {e}"),
        };
        let _ = std::fs::write(&self.vysledok, zapis);
        i32::from(v.is_err())
    }

    fn prejdi(&self, okno: &WebviewWindow, zapis: &mut String) -> Result<(), String> {
        let p = okno.state::<Program>();
        let od = Instant::now();
        while !p.pripravena.load(Ordering::Relaxed) {
            if od.elapsed() > Duration::from_secs(30) {
                return Err("stránka sa nenačítala".into());
            }
            sleep(Duration::from_millis(50));
        }
        let _ = writeln!(zapis, "stránka po {} ms", od.elapsed().as_millis());
        let mut kresli_procesor = false;
        if let Ok(g) = Grafika::nova() {
            kresli_procesor = g.softverova;
            let kresli = if g.softverova { "procesor" } else { "grafická karta" };
            let hlasi = Zvonec::novy().and_then(|z| z.pri_strate(&g)).is_ok();
            let _ = writeln!(zapis, "kreslí: {kresli}, stratu karty systém ohlási: {hlasi}");
        }
        let (o, cesta, od) = (okno.clone(), self.subor.clone(), Instant::now());
        okno.run_on_main_thread(move || pusti(&o, cesta)).map_err(|e| e.to_string())?;
        cakaj(&p, 15, |s| s.faza == Faza::Hra)?;
        let _ = writeln!(zapis, "hrá po {} ms", od.elapsed().as_millis());
        // prvé titulky, ak ich film má
        let s = p.stav();
        let titulky = s.stopy.iter().position(|x| x.druh == DruhStopy::Titulky);
        p.prikaz(Prikaz::Titulky(titulky));
        p.zataz();
        sleep(Duration::from_millis(1_500));
        let texty: Vec<String> = teraz(&p).texty.iter().map(|t| t.text()).collect();
        let _ = writeln!(zapis, "titulky: {texty:?}");
        if titulky.is_some() && texty.is_empty() {
            return Err("titulky sa neukázali".into());
        }
        // znamenie pre ci.ps1, že sa môže pozrieť na obrazovku
        let _ = std::fs::write(self.vysledok.with_extension("hra"), "");
        sleep(Duration::from_millis(3_400));
        let s = teraz(&p);
        let (spolu, stranka) = p.zataz().unwrap_or((-1.0, -1.0));
        let _ = writeln!(
            zapis,
            "po 5 s: {} ms, {:?}, procesor {spolu:.1} %, z toho stránka {stranka:.1} %",
            s.poloha_ns / MS,
            s.pocty,
        );
        let _ = writeln!(zapis, "práca prehrávača: {:?}", s.praca);
        if (s.poloha_ns - 5_000 * MS).abs() > 400 * MS {
            return Err(format!("po 5 s je film na {} ms", s.poloha_ns / MS));
        }

        // prevod HDR kreslí v CI procesor: 1 až 22 ms na snímku podľa stroja, ktorý sa pridelí (30. 12. 2026)
        let hdr_procesorom = kresli_procesor && s.obraz.is_some_and(|o| o.farby != Farby::Bezne);
        if s.pocty.vynechanych * 10 > s.pocty.zobrazenych && !hdr_procesorom {
            return Err("film vynecháva priveľa snímok".into());
        }

        // ťahanie za okraj okna nesmie obraz zdržať
        for i in 0..24_u32 {
            let _ = okno.set_size(tauri::LogicalSize::new(900 + i % 12 * 30, 560 + i % 12 * 16));
            sleep(Duration::from_millis(40));
        }
        let _ = okno.set_size(tauri::LogicalSize::new(1280, 760));
        let v = teraz(&p).pocty;
        let _ = writeln!(
            zapis,
            "zmena veľkosti okna: vynechaných {}, neprijatých {}",
            v.vynechanych - s.pocty.vynechanych,
            v.neprijatych - s.pocty.neprijatych
        );

        p.prikaz(Prikaz::Pozastav(true));
        cakaj(&p, 2, |s| s.faza == Faza::Pozastavene)?;
        let stoji = teraz(&p);
        p.zataz();
        sleep(Duration::from_secs(4));
        let po = teraz(&p);
        let _ = writeln!(zapis, "pozastavené: procesor {:.2} %", p.zataz().map_or(-1.0, |z| z.0));
        if (stoji.poloha_ns, stoji.pocty.zobrazenych) != (po.poloha_ns, po.pocty.zobrazenych) {
            return Err("pozastavený film sa hýbe".into());
        }

        let ciel = s.trvanie_ns.unwrap_or(0) - 4_000 * MS;
        let (od, videl) = (Instant::now(), po.pocty.zobrazenych);
        p.prikaz(Prikaz::Posun(ciel));
        cakaj(&p, 5, |s| s.faza == Faza::Pozastavene && s.pocty.zobrazenych == videl + 1)?;
        let _ = writeln!(zapis, "posun v pauze ukázal snímku po {} ms", od.elapsed().as_millis());
        strih(&p, ciel, zapis)?;
        // obraz sa musí vrátiť, aj keď ho treba vytvoriť znova (reštart ovládača karty) – v pauze aj počas filmu
        for pauza in [true, false] {
            p.prikaz(Prikaz::Pozastav(pauza));
            let (od, pred) = (Instant::now(), teraz(&p).pocty);
            p.prikaz(Prikaz::ObnovObraz);
            cakaj(&p, 5, |s| {
                s.pocty.obnov_obrazu > pred.obnov_obrazu && s.pocty.zobrazenych > pred.zobrazenych
            })?;
            let _ =
                writeln!(zapis, "obraz vytvorený znova za {} ms (pauza: {pauza})", od.elapsed().as_millis());
        }
        let _ = okno.set_fullscreen(true);
        sleep(Duration::from_secs(1));
        let _ = okno.set_fullscreen(false);
        sleep(Duration::from_millis(300));
        p.do_rohu(okno, true);
        sleep(Duration::from_millis(700));
        let _ = std::fs::write(self.vysledok.with_extension("roh"), "");
        cakaj(&p, 10, |s| s.faza == Faza::Skoncene)?;
        let s = teraz(&p);
        let _ = writeln!(
            zapis,
            "koniec: {} ms, {:?}, upozornenie {:?}",
            s.poloha_ns / MS,
            s.pocty,
            s.upozornenie
        );
        let _ = writeln!(zapis, "vynechania: {:?}", s.vynechania);
        let _ = writeln!(zapis, "dekóduje karta: {}, zlyhala: {:?}", s.dekoduje_karta, s.karta_zlyhala);
        let _ = writeln!(zapis, "obraz: {}", s.obraz.map(|o| o.to_string()).unwrap_or_default());
        if self.pruhy && s.obraz.and_then(|o| o.orezany) != Some((1920, 800)) {
            return Err("čierne pruhy sa neorezali".into());
        }
        if matches!(self.na_hdr, NaHdr::Vzdy(_)) {
            match s.obraz {
                Some(o) if o.farby == Farby::Bezne => return Err("film nebol rozpoznaný ako HDR".into()),
                Some(o) if o.na_hdr.is_none() => return Err("reťaz snímok HDR neprijala".into()),
                _ => {}
            }
        }
        Ok(())
    }
}

/// Krok o snímku a prehratie úseku v pozastavenom filme s 25 snímkami za sekundu; nakoniec sa vráti na `ciel`.
fn strih(p: &Program, ciel: i64, zapis: &mut String) -> Result<(), String> {
    let mut snimka = teraz(p).snimka_ns.ok_or("pozastavený film nepovie, ktorú snímku ukazuje")?;
    for o in [1, 1, -1, -1, -1, 1, 10] {
        let (od, ma_byt) = (Instant::now(), snimka + i64::from(o) * 40 * MS);
        p.prikaz(Prikaz::Krok(o));
        let sedi = |s: &Stav| s.snimka_ns.is_some_and(|n| (n - ma_byt).abs() <= MS);
        cakaj(p, 20, |s| s.faza == Faza::Pozastavene && sedi(s)).map_err(|e| {
            let s = p.stav();
            let ukazuje = (s.snimka_ns.map(|n| n / MS), s.poloha_ns / MS, s.praca.krokov);
            format!("krok {o} z {} na {} ms ukazuje {ukazuje:?}: {e}", snimka / MS, ma_byt / MS)
        })?;
        snimka = p.stav().snimka_ns.unwrap_or(ma_byt);
        let _ = writeln!(zapis, "krok {o}: snímka {} ms, trval {} ms", snimka / MS, od.elapsed().as_millis());
    }
    // koniec na hranici snímky, ako ho pošle editor
    let po = snimka + 1_600 * MS;
    p.prikaz(Prikaz::Usek(ciel + 1_000 * MS, po));
    cakaj(p, 20, |s| s.faza == Faza::Pozastavene && s.snimka_ns.is_some_and(|n| n > po - 200 * MS))?;
    sleep(Duration::from_millis(100));
    let posledna = teraz(p).snimka_ns.unwrap_or(0);
    let _ = writeln!(zapis, "úsek skončil na snímke {} ms, koniec {} ms", posledna / MS, po / MS);
    if !(po - 41 * MS..po).contains(&posledna) {
        return Err("úsek neskončil na svojej poslednej snímke".into());
    }
    p.prikaz(Prikaz::Posun(ciel));
    cakaj(p, 20, |s| s.faza == Faza::Pozastavene && s.snimka_ns.is_some_and(|n| n < po - 1_000 * MS))
}

/// Čerstvý stav (prehrávač ho ohlási na požiadanie).
fn teraz(p: &Program) -> Stav {
    p.prikaz(Prikaz::Stav);
    sleep(Duration::from_millis(100));
    p.stav()
}

fn cakaj(p: &Program, najviac_s: u64, dost: impl Fn(&Stav) -> bool) -> Result<(), String> {
    let od = Instant::now();
    loop {
        let s = p.stav();
        if dost(&s) {
            return Ok(());
        }
        if let Faza::Chyba(e) = s.faza {
            return Err(e);
        }
        if od.elapsed() > Duration::from_secs(najviac_s) {
            return Err(format!("po {najviac_s} s je stav {:?}, {:?}", s.faza, s.pocty));
        }
        p.prikaz(Prikaz::Stav);
        sleep(Duration::from_millis(20));
    }
}
