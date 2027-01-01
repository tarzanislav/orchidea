// SPDX-License-Identifier: Apache-2.0
//! ORCHIDEA pre Windows: okno, v ktorom beží stránka z `pc/rozhranie`, nad motorom `aplikacia/stahovac`.
//!
//! Stránka je súčasťou programu, nič nesťahuje z internetu a k systému nemá prístup – vie len poslať príkaz motoru
//! (`most`) a čakať na jeho udalosti (`udalost`). Heslo ani kľúče z motora do stránky nejdú.
//!
//! S parametrom `--zberac` je to okno zberača meraní ([`zberac`]); bežný používateľ o ňom nevie.

#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]
#![deny(unsafe_code)]

mod aktualizacia;
mod kontrola;
mod prehravac;
mod rozmery;
mod samotest;
mod system;
mod zberac;

use aktualizacia::Rezim;
use kontrola::Kontrola;
use orchidea_aktualizacia::Motor;
use orchidea_media::json::{self, Json};
use orchidea_stahovac::Ucet;
use orchidea_stahovac::hostitel::{Hostitel, prepni_rezim, prostredie};
use orchidea_stahovac::prehravanie::Dielo;
use orchidea_stahovac::riadenie::ZiadostOkna;
use prehravac::{Obraz, Riadic};
use samotest::Samotest;
use std::error::Error;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::Duration;
use tauri::webview::{Color, NewWindowResponse, PageLoadEvent};
use tauri::{
    AppHandle, Manager, RunEvent, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

/// Názov okna (podľa neho sa pozná už spustený program).
const NAZOV: &str = "ORCHIDEA";
const OKNO: &str = "hlavne";
/// Čakanie stránky na udalosť; potom sa spýta znova.
const CAKANIE: Duration = Duration::from_secs(20);

/// Takto sa začína udalosť prehrávača.
const STAV_PREHRAVACA: &str = r#"{"prehravac":"#;

/// Takto stĺpce vizualizéra.
const VIZUALIZER: &str = r#"{"vizualizer":"#;

/// A takto stav aktualizácie.
const AKTUALIZACIA: &str = r#"{"aktualizacia":"#;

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

    /// Stav prehrávača, aktualizácie alebo stĺpce vizualizéra: staršie, ktoré stránka ešte nedostala, už netreba.
    fn stav(&self, t: String) {
        let druh =
            [VIZUALIZER, AKTUALIZACIA].into_iter().find(|d| t.starts_with(d)).unwrap_or(STAV_PREHRAVACA);
        let mut q = self.rad.lock().unwrap_or_else(PoisonError::into_inner);
        q.retain(|x| !x.starts_with(druh));
        q.push(t);
        drop(q);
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
    /// vznikne hneď po okne
    prehravac: OnceLock<Riadic>,
    kontrola: OnceLock<Kontrola>,
    /// samotest a skúška novej verzie ju nemajú
    aktualizacia: OnceLock<Motor>,
    udalosti: Arc<Udalosti>,
    /// koľko príkazov stránky motor vybavil (samotest)
    prikazov: AtomicU32,
}

impl Program {
    /// Príkazy `prehravac`, `kontrola`, `aktualizacia` a `zberac` nejdú motoru, vybaví ich okno. `None` = iný príkaz.
    fn pre_okno(&self, app: &AppHandle, prikaz: &str) -> Option<String> {
        const NASE: [&str; 4] = [r#""prehravac""#, r#""kontrola""#, r#""zberac""#, r#""aktualizacia""#];
        if !NASE.iter().any(|p| prikaz.contains(p)) {
            return None;
        }
        let j = json::rozober(prikaz.as_bytes()).ok()?;
        let v = match j.kluc("prikaz").and_then(Json::text)?.as_str() {
            "prehravac" => self.prehravac.get().map(|p| p.prikaz(&j)),
            "kontrola" => self.kontrola.get().map(|k| k.prikaz(&j)),
            "aktualizacia" => self.aktualizacia.get().map(|m| aktualizacia::prikaz(app, m, &j)),
            "zberac" => Some(zberac::ponuka(&j)),
            _ => return None,
        };
        let v = v.unwrap_or_else(|| Err("program sa ešte spúšťa".into()));
        let (kluc, v) = v.map_or_else(|e| ("chyba", Json::from(e)), |v| ("ok", v));
        Some(Json::Objekt(vec![(kluc.into(), v)]).zapis())
    }
}

#[tauri::command]
async fn most(prikaz: String, app: AppHandle) -> Result<String, String> {
    app.state::<Program>().prikazov.fetch_add(1, Ordering::Relaxed);
    let v = tauri::async_runtime::spawn_blocking(move || {
        let program = app.state::<Program>();
        if prikaz.contains("testovaci_rezim") {
            // čo hrá, patrí režimu, ktorý sa končí
            program.pre_okno(&app, r#"{"prikaz":"prehravac","urob":"zastavit"}"#);
        }
        program.pre_okno(&app, &prikaz).unwrap_or_else(|| program.hostitel.prikaz(prikaz))
    });
    v.await.map_err(|e| e.to_string())
}

/// Príkazy prehrávača idú po jednom vo vlákne okna: posuvník hlasitosti alebo posunu ich pošle desiatky za sebou a
/// posledný musí platiť. Prehrávač ich len zaradí, okno nečaká.
#[tauri::command]
fn prehravac(prikaz: &str, app: AppHandle, program: State<'_, Program>) -> String {
    program.pre_okno(&app, prikaz).unwrap_or_else(|| r#"{"chyba":"neplatný príkaz"}"#.into())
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

fn main() {
    let mut args = std::env::args().skip(1);
    let volba = args.next();
    if volba.as_deref() == Some("--zberac") {
        zberac::spusti(args);
        return;
    }
    let arg: Vec<String> = std::env::args().skip(1).collect();
    let Some(rezim) = aktualizacia::po_spusteni(&arg) else { return };
    let samotest = (volba.as_deref() == Some("--samotest")).then(|| Samotest::z_volieb(args)).flatten();
    let app = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![most, prehravac, udalost, okno])
        .setup(move |app| {
            // chybu odtiaľto by Tauri ohlásilo tam, kde ju pri programe s oknom nik neuvidí
            if let Err(e) = priprav(app.handle(), samotest, rezim) {
                zlyhanie(&*e);
            }
            Ok(())
        })
        .build(kontext());
    match app {
        Ok(app) => app.run(|app, u| {
            if matches!(u, RunEvent::Exit)
                && let Some(p) = app.try_state::<Program>()
            {
                // najprv prehrávač: motor si od neho ešte vezme miesto
                if let Some(r) = p.prehravac.get() {
                    r.ukonci();
                }
                p.hostitel.ukonci();
                // pripravená nová verzia sa nainštaluje, keď tento proces skončí
                if let Some(m) = p.aktualizacia.get() {
                    m.pri_zavreti();
                }
            }
        }),
        Err(e) => zlyhanie(&e),
    }
}

/// Stránky, ikona a nastavenie okna sú v programe raz, pre obe okná.
fn kontext() -> tauri::Context {
    tauri::generate_context!()
}

fn zlyhanie(e: &dyn Error) -> ! {
    system::sprava(&format!(
        "ORCHIDEA sa nedá spustiť.\n\n{e}\n\nNajčastejšie pomôže znova spustiť jej inštalátor, doplní aj súčasť Windows menom WebView2."
    ));
    std::process::exit(1)
}

fn priprav(app: &AppHandle, samotest: Option<Samotest>, rezim: Rezim) -> Result<(), Box<dyn Error>> {
    let mut p = prostredie().ok_or("Nepoznám priečinok pre nastavenia (chýba premenná APPDATA).")?;
    if samotest.is_some() {
        p.verejne = Box::new(samotest::vymyslena_stranka);
        // vymyslená služba, ktorú pustila skúška
        p.ucet = Ucet::z_prostredia().or(p.ucet);
    }
    if rezim == Rezim::Skuska {
        aktualizacia::skusobne(&mut p)?;
    }
    let priecinok = p.priecinok.clone();
    let udalosti = Arc::new(Udalosti::default());
    // žiadosti motora na okno (dialóg, Prieskumník) vybaví hlavné vlákno
    let ciel: Arc<OnceLock<Hostitel>> = Arc::default();
    let (u, a, c) = (udalosti.clone(), app.clone(), ciel.clone());
    let hostitel = Hostitel::spusti(
        p,
        Box::new(prepni_rezim),
        system::VOLNE_MIESTO,
        move |t| u.pridaj(t),
        move |z| {
            let (app, ciel) = (a.clone(), c.clone());
            let _ = a.run_on_main_thread(move || ziadost(&app, z, ciel.get()));
        },
    )?;
    let _ = ciel.set(hostitel.clone());
    let (h, u, film) = (hostitel.clone(), udalosti.clone(), samotest.as_ref().and_then(Samotest::film));
    app.manage(Program {
        hostitel,
        prehravac: OnceLock::new(),
        kontrola: OnceLock::new(),
        aktualizacia: OnceLock::new(),
        udalosti: udalosti.clone(),
        prikazov: AtomicU32::new(0),
    });
    let okno = otvor(app, priecinok.join("okno.txt"), rezim == Rezim::Bezny)?;
    let otvor_dielo = move |co: String, plati: &dyn Fn() -> bool| match film.clone() {
        Some(f) if co.contains(samotest::DIELO) => Ok(Dielo::zo_suboru(f)),
        _ => h.otvor(co, plati),
    };
    let obraz = Obraz::novy(&okno, &priecinok);
    let zistovac = obraz.zistovac();
    let u3 = udalosti.clone();
    // Nastavenia Windows sa otvárajú z vlákna okna
    let (a, u2) = (app.clone(), udalosti);
    let k = || {
        Kontrola::spusti(
            zistovac,
            Box::new(move |kam| drop(a.run_on_main_thread(move || system::otvor(kam)))),
            move |t| u2.pridaj(t),
            priecinok.join("kontrola.txt"),
        )
    };
    let r = Riadic::spusti(
        Arc::new(obraz),
        Box::new(otvor_dielo),
        move |t| u.stav(t),
        priecinok.join("prehravac.txt"),
    );
    let p = app.state::<Program>();
    let _ = p.prehravac.set(r);
    if rezim == Rezim::Skuska {
        aktualizacia::vyskusaj(app.clone());
        return Ok(());
    }
    let _ = p.kontrola.set(k());
    match samotest {
        Some(s) => s.spusti(app.clone()),
        None => aktualizacia::spusti(app, &p.hostitel, move |t| u3.stav(t)),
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
        ZiadostOkna::VyberHudbu(p) => {
            if let (Some(p), Some(h)) = (system::vyber_hudbu(okno.as_ref(), &p), hostitel) {
                h.vybrana_hudba(p);
            }
        }
        ZiadostOkna::Prehraj(co) => {
            app.state::<Program>()
                .pre_okno(app, &format!(r#"{{"prikaz":"prehravac","urob":"prehrat","co":{co}}}"#));
        }
        ZiadostOkna::ZmenaRadu | ZiadostOkna::ZvukHudby(..) | ZiadostOkna::Vizualizer(_) => {
            let program = app.state::<Program>();
            let Some(p) = program.prehravac.get() else { return };
            match z {
                ZiadostOkna::ZvukHudby(vyrovnat, ladenie) => p.zvuk_hudby(vyrovnat, ladenie),
                ZiadostOkna::Vizualizer(ano) => p.vizualizer(ano),
                _ => p.zmena_radu(),
            }
        }
        // kopírovanie robí stránka sama
        ZiadostOkna::Kopiruj(_) => {}
    }
}

/// Spoločné pre obe okná: bez rámu Windows, stránka len z programu, ukáže sa až načítaná.
fn postav(
    app: &AppHandle,
    meno: &str,
    stranka: &str,
    nazov: &str,
    velkost: (f64, f64),
    najmenej: (f64, f64),
    viditelne: bool,
) -> tauri::Result<WebviewWindow> {
    let okno = WebviewWindowBuilder::new(app, meno, WebviewUrl::App(stranka.into()))
        .title(nazov)
        .inner_size(velkost.0, velkost.1)
        .min_inner_size(najmenej.0, najmenej.1)
        .center()
        // rám je v stránke podľa návrhu; meniť veľkosť za okraj a prichytiť okno (Win + šípky) ide ďalej
        .decorations(false)
        .shadow(true)
        // okno je čierne a nepriehľadné, stránka smie byť priehľadná: vidno cez ňu film, nikdy nie plochu počítača
        .background_color(Color(0, 0, 0, 0))
        .visible(false)
        .disable_drag_drop_handler()
        // stránka nikam neodchádza – je len v programe
        .on_navigation(|u| matches!(u.scheme(), "tauri" | "about") || u.host_str() == Some("tauri.localhost"))
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_page_load(move |okno, stav| {
            if viditelne && stav.event() == PageLoadEvent::Finished {
                let _ = okno.show();
            }
        })
        .build()?;
    if !viditelne {
        return Ok(okno);
    }
    // keby sa stránka nenačítala, prázdne okno je zrozumiteľnejšie než žiadne
    let zaloha = okno.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(4));
        let _ = zaloha.show();
    });
    Ok(okno)
}

fn otvor(app: &AppHandle, pamat: PathBuf, viditelne: bool) -> Result<WebviewWindow, Box<dyn Error>> {
    let okno = postav(app, OKNO, "program.html", NAZOV, (1480.0, 900.0), (820.0, 560.0), viditelne)?;
    rozmery::obnov(&okno, &pamat);
    let zdroj = okno.clone();
    okno.on_window_event(move |u| {
        if matches!(u, WindowEvent::CloseRequested { .. }) {
            rozmery::uloz(&zdroj, &pamat);
            // prehrávač musí skončiť, kým okno ešte žije
            if let Some(r) = zdroj.state::<Program>().prehravac.get() {
                r.ukonci();
            }
        }
    });
    Ok(okno)
}
