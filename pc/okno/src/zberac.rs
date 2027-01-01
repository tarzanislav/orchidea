// SPDX-License-Identifier: Apache-2.0
//! **Okno zberača meraní** (H491): druhé okno toho istého programu, spúšťa sa `ORCHIDEA.exe --zberac` alebo
//! z Nastavení, a len na počítači, kde je zberač nastavený. Beží ako samostatný proces: s účtom, sťahovaním ani
//! prehrávačom nemá nič spoločné a zatvára sa nezávisle od programu.
//!
//! Údaje číta motor `aplikacia/zberac-okno`; tu sú len dialógy, Prieskumník a samotest.

use crate::{kontext, postav, rozmery, system, zlyhanie};
use orchidea_media::json::Json;
use orchidea_zberac_okno::system::{System, Zberac};
use orchidea_zberac_okno::{Most, nastavenie, ukazka};
use sklenik_merania::cas::unix_s;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Manager, WebviewWindow, WindowEvent};

const NAZOV: &str = "ORCHIDEA – Zberač";
const OKNO: &str = "zberac";
const NENASTAVENY: &str = "Zberač na tomto počítači nie je nastavený.";

/// Pre hlavné okno: je zberač na tomto počítači? S `urob: "otvor"` jeho okno otvorí.
pub fn ponuka(j: &Json) -> Result<Json, String> {
    let je = nastavenie::nastaveny().is_some();
    if j.kluc("urob").and_then(Json::text).as_deref() == Some("otvor") {
        if !je {
            return Err(NENASTAVENY.into());
        }
        std::env::current_exe()
            .and_then(|p| std::process::Command::new(p).arg("--zberac").spawn())
            .map_err(|e| format!("Okno zberača sa nepodarilo otvoriť ({}).", e.kind()))?;
    }
    Ok(je.into())
}

struct Okno {
    most: Most,
    /// koľko príkazov stránky motor vybavil (samotest)
    prikazov: AtomicU32,
}

/// Príkaz stránky zberača. Kým je okno zmenšené na lište, nič sa nečíta.
#[tauri::command]
async fn zberac(prikaz: String, okno: WebviewWindow) -> Result<String, String> {
    let v = tauri::async_runtime::spawn_blocking(move || {
        if prikaz.contains(r#""obnov""#) && okno.is_minimized().unwrap_or(false) {
            return r#"{"ok":null}"#.into();
        }
        let o = okno.state::<Okno>();
        let v = o.most.prikaz(&prikaz);
        o.prikazov.fetch_add(1, Ordering::Relaxed);
        v
    });
    v.await.map_err(|e| e.to_string())
}

/// Dialógy patria vláknu okna, stránka na ne čaká vo vlastnom.
struct Dialogy(AppHandle);

impl Dialogy {
    fn vo_vlakne_okna<T: Send + 'static>(
        &self,
        f: impl FnOnce(Option<&WebviewWindow>) -> T + Send + 'static,
    ) -> Option<T> {
        let (tx, rx) = mpsc::channel();
        let app = self.0.clone();
        self.0
            .run_on_main_thread(move || {
                let _ = tx.send(f(app.get_webview_window(OKNO).as_ref()));
            })
            .ok()?;
        rx.recv().ok()
    }
}

impl System for Dialogy {
    fn ukaz(&self, co: &Path) {
        let co = co.to_path_buf();
        self.vo_vlakne_okna(move |o| system::ukaz_subor(o, &co));
    }

    fn poznamky(&self, subor: &Path) {
        system::poznamky(subor);
    }

    fn uloz_ako(&self, meno: &str, druh: &str, pripona: &str) -> Option<PathBuf> {
        let (meno, druh, pripona) = (meno.to_string(), druh.to_string(), pripona.to_string());
        self.vo_vlakne_okna(move |o| system::uloz_ako(o, &meno, (&druh, &pripona)))?
    }

    fn vyber_priecinok(&self, zaciatok: &Path) -> Option<PathBuf> {
        let z = zaciatok.to_path_buf();
        self.vo_vlakne_okna(move |o| system::vyber_merania(o, &z))?
    }

    fn volne_miesto(&self, kde: &Path) -> Option<u64> {
        system::VOLNE_MIESTO.and_then(|f| f(kde))
    }

    fn zberac(&self) -> Box<dyn Zberac> {
        system::zberac()
    }
}

/// `volby` sú parametre za `--zberac`: nič, alebo `--samotest <výsledok>`.
pub fn spusti(mut volby: impl Iterator<Item = String>) {
    let samotest =
        (volby.next().as_deref() == Some("--samotest")).then(|| volby.next()).flatten().map(PathBuf::from);
    if !system::smie_bezat_zberac(NAZOV) {
        return;
    }
    let app = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![zberac, crate::okno])
        .setup(move |app| {
            if let Err(e) = priprav(app.handle(), samotest) {
                zlyhanie(&*e);
            }
            Ok(())
        })
        .build(kontext());
    match app {
        Ok(app) => app.run(|_, _| {}),
        Err(e) => zlyhanie(&e),
    }
}

fn priprav(app: &AppHandle, samotest: Option<PathBuf>) -> Result<(), Box<dyn Error>> {
    let system = Arc::new(Dialogy(app.clone()));
    let (nastavenia, most) = if let Some(v) = &samotest {
        let u = ukazka::vytvor(&v.with_extension("ukazka"), ukazka::Scena::Bezny)?;
        (u.nastavenia.clone(), Most::novy(u.nastavenia, Box::new(|| ukazka::TERAZ), system))
    } else {
        let Some(n) = nastavenie::nastaveny() else {
            system::sprava(NENASTAVENY);
            app.exit(1);
            return Ok(());
        };
        (n.clone(), Most::novy(n, Box::new(unix_s), system))
    };
    app.manage(Okno { most, prikazov: AtomicU32::new(0) });
    let okno = postav(app, OKNO, "zberac.html", NAZOV, (1280.0, 800.0), (1000.0, 640.0), true)?;
    let pamat = nastavenia.join("zberac-okno.txt");
    rozmery::obnov(&okno, &pamat);
    let zdroj = okno.clone();
    okno.on_window_event(move |u| {
        if matches!(u, WindowEvent::CloseRequested { .. }) {
            rozmery::uloz(&zdroj, &pamat);
        }
    });
    if let Some(v) = samotest {
        let app = app.clone();
        thread::spawn(move || skontroluj(&app, &v));
    }
    Ok(())
}

/// Samotest v CI: stránka sa v skutočnom okne načíta a sama sa pýta motora; potom je čas na snímku.
fn skontroluj(app: &AppHandle, vysledok: &Path) {
    let o = app.state::<Okno>();
    let n = || o.prikazov.load(Ordering::Relaxed);
    for _ in 0..160 {
        thread::sleep(Duration::from_millis(250));
        if n() >= 2 {
            break;
        }
    }
    let ok = n() >= 2;
    let slovo = if ok { "ok" } else { "chyba" };
    let _ = std::fs::write(vysledok, format!("samotest: {slovo} (príkazov {})\n", n()));
    thread::sleep(Duration::from_secs(8));
    app.exit(i32::from(!ok));
}
