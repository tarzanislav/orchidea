// SPDX-License-Identifier: Apache-2.0
//! **Samotest v CI** (`--samotest <výsledok> [film]`): stránka sa v skutočnom okne načíta, spýta sa motora a bez IPTV
//! ukáže program zo stránok staníc (vymyslených). S filmom vyskúša aj prehrávač: príkazy posiela cez stránku, ako
//! človek. Pri každom kroku, ktorý sa oplatí odfotiť, založí vedľa výsledku súbor so znamením.

use crate::Program;
use orchidea_media::json::{Json, rozober};
use std::fmt::Write;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, WebviewWindow};

/// Odkaz na film samotestu; stránka ho nepozná.
pub const DIELO: &str = r#""druh":"samotest""#;

#[derive(Debug, Clone)]
pub struct Samotest {
    vysledok: PathBuf,
    film: Option<PathBuf>,
}

/// Samotest nikdy nesťahuje skutočný program staníc: jedna stránka s vymyslenými reláciami, ostatné mlčia.
pub fn vymyslena_stranka(adresa: &str) -> Result<(u16, String), String> {
    let den =
        adresa.split_once("joj.sk").and_then(|(_, a)| a.split_once("date=")).ok_or("v samoteste nie")?.1;
    let v: Vec<_> = (0..23)
        .map(|h| {
            format!(
                r#"{{"title":"Vymyslená relácia {h}","description":"Skúšobný opis.","start_at":"{den}T{h:02}:00:00Z","end_at":"{den}T{:02}:00:00Z"}}"#,
                h + 1
            )
        })
        .collect();
    Ok((200, format!(r#"{{"1":[{0}],"2":[{0}],"3":[{0}]}}"#, v.join(","))))
}

fn spi(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

impl Samotest {
    pub fn z_volieb(mut v: impl Iterator<Item = String>) -> Option<Self> {
        Some(Self { vysledok: v.next()?.into(), film: v.next().map(PathBuf::from) })
    }

    pub fn film(&self) -> Option<PathBuf> {
        self.film.clone()
    }

    pub fn spusti(self, app: AppHandle) {
        thread::spawn(move || {
            let (mut n, mut program) = (0, false);
            for _ in 0..160 {
                spi(250);
                let p = app.state::<Program>();
                n = p.prikazov.load(Ordering::Relaxed);
                program = p.hostitel.prikaz(r#"{"prikaz":"stav"}"#.into()).contains(r#""stanice":true"#);
                if n >= 2 && program {
                    break;
                }
            }
            let mut ok = n >= 2 && program;
            let mut t = format!("príkazov {n}, program bez IPTV {program}\n");
            if self.film.is_some() {
                let v = app.get_webview_window(crate::OKNO).ok_or("okno chýba".to_string());
                match v.and_then(|okno| self.prehravac(&app, &okno, &mut t)) {
                    Ok(()) => {}
                    Err(e) => {
                        ok = false;
                        let _ = writeln!(t, "prehrávač: {e}");
                    }
                }
            }
            let slovo = if ok { "ok" } else { "chyba" };
            let _ = std::fs::write(&self.vysledok, format!("samotest: {slovo} ({t})\n"));
            spi(8_000);
            app.exit(i32::from(!ok));
        });
    }

    fn znamenie(&self, meno: &str) {
        let _ = std::fs::write(self.vysledok.with_extension(meno), "");
        spi(2_500);
    }

    fn prehravac(&self, app: &AppHandle, okno: &WebviewWindow, t: &mut String) -> Result<(), String> {
        // ovládanie nad obrazom kreslí stránka až neskôr; tu ju stačí spriehľadniť
        let js =
            "for (const x of [document.documentElement, document.body]) x.style.background = 'transparent';
            document.getElementById('app').style.opacity = 0.35";
        okno.eval(js).map_err(|e| e.to_string())?;
        let posli = |urob: &str| {
            let js = format!(
                "window.__TAURI__.core.invoke('most', {{ prikaz: JSON.stringify({{ prikaz: 'prehravac', {urob} }}) }})"
            );
            okno.eval(js).map_err(|e| e.to_string())
        };
        let otazka = |urob: &str| -> Result<Json, String> {
            let p = format!(r#"{{"prikaz":"prehravac"{urob}}}"#);
            let o = app.state::<Program>().pre_prehravac(&p).ok_or("prehrávač neodpovedá")?;
            let j = rozober(o.as_bytes()).map_err(|_| "neplatná odpoveď")?;
            j.kluc("ok").cloned().ok_or(o)
        };
        let text = |j: &Json, k: &str| j.kluc(k).and_then(Json::text).unwrap_or_default();
        let cakaj = |co: &str| -> Result<u128, String> {
            let od = Instant::now();
            while od.elapsed() < Duration::from_secs(20) {
                let s = otazka("")?;
                if text(&s, "stav") == co {
                    return Ok(od.elapsed().as_millis());
                }
                spi(5);
            }
            Err(format!("čakal som na „{co}“, je {}", otazka("")?.zapis()))
        };
        let poloha = || otazka("").map(|s| s.kluc("poloha_ms").and_then(Json::cele).unwrap_or(0));
        let pusti = format!("urob: 'prehrat', co: {{ {DIELO} }}");
        posli(&pusti)?;
        let _ = writeln!(t, "hrá po {} ms", cakaj("hra")?);
        self.znamenie("hra");
        posli("urob: 'cela_obrazovka', ano: true")?;
        self.znamenie("cela");
        let (v, m) = (okno.inner_size(), okno.current_monitor());
        let cela = v.ok().zip(m.ok().flatten()).is_some_and(|(v, m)| v == *m.size());
        let _ = writeln!(t, "celá obrazovka: {cela}, stav {}", text(&otazka("")?, "cela_obrazovka"));
        posli("urob: 'cela_obrazovka', ano: false")?;
        spi(1_000);
        posli("urob: 'plocha', kde: { x: 60, y: 200, sirka: 640, vyska: 360 }, za_ms: 220")?;
        self.znamenie("miesto");
        posli("urob: 'plocha', kde: 'okno'")?;
        posli("urob: 'posun', na_ms: 3000")?;
        spi(700);
        posli("urob: 'pozastavit'")?;
        cakaj("pozastavene")?;
        let p = poloha()?;
        spi(500);
        let stoji = poloha()? == p && (3_000..5_000).contains(&p);
        let _ = writeln!(t, "posun a pauza: {p} ms, stojí {stoji}");
        posli("urob: 'hlasitost', hodnota: 40")?;
        posli("urob: 'pokracovat'")?;
        cakaj("hra")?;
        spi(1_500);
        let _ = writeln!(t, "stav {}\núdaje {}", otazka("")?.zapis(), otazka(r#","urob":"udaje""#)?.zapis());
        // ďalšie dielo sa pustí, kým prvé ešte hrá
        posli(&pusti)?;
        cakaj("nacitava")?;
        let _ = writeln!(t, "prepnutie: hrá po {} ms", cakaj("hra")?);
        posli("urob: 'zastavit'")?;
        cakaj("nic")?;
        // po zastavení nesmie ostať nič, čo by bralo procesor alebo obraz
        self.znamenie("koniec");
        if cela && stoji { Ok(()) } else { Err("celá obrazovka alebo pauza nesedí".into()) }
    }
}
