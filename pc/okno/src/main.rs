// SPDX-License-Identifier: Apache-2.0
//! ORCHIDEA pre Windows: okno, v ktorom beží stránka z `pc/rozhranie`, nad motorom `aplikacia/stahovac`.
//!
//! Stránka je súčasťou programu, nič nesťahuje z internetu a k systému nemá prístup – vie len poslať príkaz motoru
//! (`most`) a čakať na jeho udalosti (`udalost`). Heslo ani kľúče z motora do stránky nejdú.

#![cfg_attr(windows, windows_subsystem = "windows")]
#![deny(unsafe_code)]

mod rozmery;
mod system;

use orchidea_stahovac::hostitel::{Hostitel, prostredie};
use orchidea_stahovac::riadenie::ZiadostOkna;
use std::error::Error;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::Duration;
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{AppHandle, Manager, RunEvent, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

/// Názov okna (podľa neho sa pozná už spustený program).
const NAZOV: &str = "ORCHIDEA";
const NAZOV_SKUSKY: &str = "ORCHIDEA – skúšobné údaje";
const OKNO: &str = "hlavne";
/// Čakanie stránky na udalosť; potom sa spýta znova.
const CAKANIE: Duration = Duration::from_secs(20);

/// Udalosti motora, na ktoré stránka čaká.
#[derive(Default)]
struct Udalosti {
    rad: Mutex<Vec<String>>,
    nova: Condvar,
}

impl Udalosti {
    fn pridaj(&self, t: String) {
        self.rad.lock().unwrap_or_else(PoisonError::into_inner).push(t);
        self.nova.notify_all();
    }

    fn vezmi(&self) -> String {
        let q = self.rad.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut q, _) = self
            .nova
            .wait_timeout_while(q, CAKANIE, |q| q.is_empty())
            .unwrap_or_else(PoisonError::into_inner);
        format!("[{}]", std::mem::take(&mut *q).join(","))
    }
}

struct Program {
    hostitel: Hostitel,
    udalosti: Arc<Udalosti>,
    /// koľko príkazov stránky motor vybavil (samotest)
    prikazov: AtomicU32,
}

#[tauri::command]
async fn most(prikaz: String, program: State<'_, Program>) -> Result<String, String> {
    program.prikazov.fetch_add(1, Ordering::Relaxed);
    let h = program.hostitel.clone();
    tauri::async_runtime::spawn_blocking(move || h.prikaz(prikaz)).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn udalost(program: State<'_, Program>) -> Result<String, String> {
    let u = program.udalosti.clone();
    tauri::async_runtime::spawn_blocking(move || u.vezmi()).await.map_err(|e| e.to_string())
}

/// Okno nemá rám Windows, jeho úlohu má horný pás stránky. Stránka vie len tieto štyri úkony, nič viac z okna.
#[tauri::command]
fn okno(urob: &str, okno: WebviewWindow) -> Result<(), String> {
    match urob {
        "tahaj" => okno.start_dragging(),
        "mensie" => okno.minimize(),
        "cele" if okno.is_maximized().unwrap_or(false) => okno.unmaximize(),
        "cele" => okno.maximize(),
        // rovnaká cesta ako Alt+F4: najprv sa uložia rozmery okna
        "zavri" => okno.close(),
        _ => return Err(format!("Neznámy úkon okna: {urob}")),
    }
    .map_err(|e| e.to_string())
}

fn nazov() -> &'static str {
    if orchidea_stahovac::system::skuska() { NAZOV_SKUSKY } else { NAZOV }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let volba = args.next();
    if volba.as_deref() == Some("--skuska") {
        orchidea_stahovac::system::zapni_skusku();
    }
    if !system::smie_bezat(nazov()) {
        return;
    }
    let samotest = (volba.as_deref() == Some("--samotest")).then(|| args.next()).flatten();
    let app = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![most, udalost, okno])
        .setup(move |app| {
            // chybu odtiaľto by Tauri ohlásilo tam, kde ju pri programe s oknom nik neuvidí
            if let Err(e) = priprav(app.handle(), samotest.map(PathBuf::from)) {
                zlyhanie(&*e);
            }
            Ok(())
        })
        .build(tauri::generate_context!());
    match app {
        Ok(app) => app.run(|app, u| {
            if matches!(u, RunEvent::Exit)
                && let Some(p) = app.try_state::<Program>()
            {
                p.hostitel.ukonci();
            }
        }),
        Err(e) => zlyhanie(&e),
    }
}

fn zlyhanie(e: &dyn Error) -> ! {
    system::sprava(&format!(
        "ORCHIDEA sa nedá spustiť.\n\n{e}\n\nNajčastejšie pomôže znova spustiť jej inštalátor, doplní aj súčasť Windows menom WebView2."
    ));
    std::process::exit(1)
}

fn priprav(app: &AppHandle, samotest: Option<PathBuf>) -> Result<(), Box<dyn Error>> {
    let mut p = prostredie().ok_or("Nepoznám priečinok pre nastavenia (chýba premenná APPDATA).")?;
    if samotest.is_some() {
        p.verejne = Box::new(vymyslena_stranka);
    }
    let pamat = p.priecinok.join("okno.txt");
    let udalosti = Arc::new(Udalosti::default());
    // žiadosti motora na okno (dialóg, Prieskumník) vybaví hlavné vlákno
    let ciel: Arc<OnceLock<Hostitel>> = Arc::default();
    let (u, a, c) = (udalosti.clone(), app.clone(), ciel.clone());
    let hostitel = Hostitel::spusti(
        p,
        system::VOLNE_MIESTO,
        move |t| u.pridaj(t),
        move |z| {
            let (app, ciel) = (a.clone(), c.clone());
            let _ = a.run_on_main_thread(move || ziadost(&app, z, ciel.get()));
        },
    )?;
    let _ = ciel.set(hostitel.clone());
    app.manage(Program { hostitel, udalosti, prikazov: AtomicU32::new(0) });
    otvor(app, pamat)?;
    if let Some(subor) = samotest {
        spusti_samotest(app.clone(), subor);
    }
    Ok(())
}

fn ziadost(app: &AppHandle, z: ZiadostOkna, hostitel: Option<&Hostitel>) {
    let okno = app.get_webview_window(OKNO);
    match z {
        ZiadostOkna::UkazSubor(p) => system::ukaz_subor(okno.as_ref(), &p),
        ZiadostOkna::VyberPriecinok(p) => {
            if let (Some(novy), Some(h)) = (system::vyber_priecinok(okno.as_ref(), &p), hostitel) {
                h.vybrany_priecinok(novy);
            }
        }
        // kopírovanie robí stránka sama
        ZiadostOkna::Kopiruj(_) => {}
    }
}

fn otvor(app: &AppHandle, pamat: PathBuf) -> Result<(), Box<dyn Error>> {
    let okno = WebviewWindowBuilder::new(app, OKNO, WebviewUrl::App("program.html".into()))
        .title(nazov())
        .inner_size(1480.0, 900.0)
        .min_inner_size(820.0, 560.0)
        .center()
        // rám je v stránke podľa návrhu; meniť veľkosť za okraj a prichytiť okno (Win + šípky) ide ďalej
        .decorations(false)
        .shadow(true)
        .visible(false)
        .disable_drag_drop_handler()
        // stránka nikam neodchádza – je len v programe
        .on_navigation(|u| matches!(u.scheme(), "tauri" | "about") || u.host_str() == Some("tauri.localhost"))
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_page_load(|okno, stav| {
            if stav.event() == PageLoadEvent::Finished {
                let _ = okno.show();
            }
        })
        .build()?;
    rozmery::obnov(&okno, &pamat);
    // keby sa stránka nenačítala, prázdne okno je zrozumiteľnejšie než žiadne
    let zaloha = okno.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(4));
        let _ = zaloha.show();
    });
    let zdroj = okno.clone();
    okno.on_window_event(move |u| {
        if matches!(u, WindowEvent::CloseRequested { .. }) {
            rozmery::uloz(&zdroj, &pamat);
        }
    });
    Ok(())
}

/// Samotest nikdy nesťahuje skutočný program staníc: jedna stránka s vymyslenými reláciami, ostatné mlčia.
fn vymyslena_stranka(adresa: &str) -> Result<(u16, String), String> {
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

/// Samotest v CI (`--samotest <súbor>`): stránka sa v skutočnom okne načíta, spýta sa motora a bez IPTV ukáže program
/// zo stránok staníc (vymyslených); výsledok do súboru, okno ostane chvíľu otvorené na snímku.
fn spusti_samotest(app: AppHandle, subor: PathBuf) {
    thread::spawn(move || {
        let (mut n, mut program) = (0, false);
        for _ in 0..160 {
            thread::sleep(Duration::from_millis(250));
            let p = app.state::<Program>();
            n = p.prikazov.load(Ordering::Relaxed);
            program = p.hostitel.prikaz(r#"{"prikaz":"stav"}"#.into()).contains(r#""stanice":true"#);
            if n >= 2 && program {
                break;
            }
        }
        let ok = n >= 2 && program;
        let slovo = if ok { "ok" } else { "chyba" };
        let _ =
            std::fs::write(&subor, format!("samotest: {slovo} (príkazov {n}, program bez IPTV {program})\n"));
        thread::sleep(Duration::from_secs(8));
        app.exit(i32::from(!ok));
    });
}
