// SPDX-License-Identifier: Apache-2.0
//! Okno skúšky: priehľadná stránka navrchu, plocha obrazu pod ňou.

use crate::priebeh::{self, Nastavenie, Sprava};
use orchidea_prehravanie::umiestnenie::Obdlznik;
use orchidea_prehravanie::windows::cas;
use orchidea_prehravanie::windows::plocha::Plocha;
use orchidea_prehravanie::windows::zataz::Skupina;
use std::error::Error;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::thread;
use tauri::webview::{Color, NewWindowResponse};
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

pub const OKNO: &str = "hlavne";

/// Spoločný stav okna: správy stránky pre priebeh skúšky a plocha obrazu (mení ju len vlákno okna).
pub struct Program {
    spravy: Mutex<Sender<Sprava>>,
    plocha: Mutex<Option<Plocha>>,
}

impl Program {
    fn posli(&self, s: Sprava) {
        let _ = self.spravy.lock().unwrap_or_else(PoisonError::into_inner).send(s);
    }

    /// Vymení plochu; stará sa zruší. Volať z vlákna okna.
    pub fn nastav_plochu(&self, p: Option<Plocha>) {
        *self.plocha.lock().unwrap_or_else(PoisonError::into_inner) = p;
    }

    pub fn umiestni(&self, okno: (u32, u32)) {
        let p = self.plocha.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(p) = p.as_ref()
            && let Some(kam) = Obdlznik::vpisany(p.video(), okno)
        {
            let _ = p.umiestni(kam);
        }
    }
}

/// Hodiny motora pre stránku (ms); podľa nich stránka prepočíta čas kliku.
#[tauri::command]
fn hodiny() -> f64 {
    cas::teraz() * 1000.0
}

/// Klik v čase `kedy` (ms podľa [`hodiny`]).
#[tauri::command]
fn klik(kedy: f64, program: State<'_, Program>) {
    program.posli(Sprava::Klik {
        kedy_s: kedy / 1000.0,
        prisiel_s: cas::teraz(),
        system_ms: cas::od_vstupu_ms(),
    });
}

#[tauri::command]
fn povedz(co: &str, program: State<'_, Program>, okno: WebviewWindow) {
    match co {
        "pripravena" => program.posli(Sprava::Pripravena),
        "zacni" => program.posli(Sprava::Zacni),
        "plynule" => program.posli(Sprava::Odpoved(true)),
        "bliklo" => program.posli(Sprava::Odpoved(false)),
        "cela" => {
            let _ = okno.set_fullscreen(!okno.is_fullscreen().unwrap_or(false));
        }
        "zavri" => program.posli(Sprava::Koniec),
        _ => {}
    }
}

pub fn spusti() {
    // skupina musí vzniknúť skôr, ako program spustí procesy stránky
    let skupina = Skupina::nova();
    let nastavenie = Nastavenie::z_prikazu(std::env::args().skip(1));
    let (posli, prijem) = channel();
    let v = tauri::Builder::default()
        .manage(Program { spravy: Mutex::new(posli), plocha: Mutex::new(None) })
        .invoke_handler(tauri::generate_handler![hodiny, klik, povedz])
        .setup(move |app| {
            let okno = otvor(app.handle())?;
            thread::spawn(move || {
                let kod = priebeh::spusti(&okno, &prijem, skupina, &nastavenie);
                okno.app_handle().exit(kod);
            });
            Ok(())
        })
        .run(tauri::generate_context!());
    if let Err(e) = v {
        let _ = std::fs::write("vysledok-skusky-obrazu.txt", format!("Okno sa nedá otvoriť: {e}\r\n"));
        std::process::exit(1);
    }
}

fn otvor(app: &AppHandle) -> Result<WebviewWindow, Box<dyn Error>> {
    let okno = WebviewWindowBuilder::new(app, OKNO, WebviewUrl::App("index.html".into()))
        .title("ORCHIDEA – skúška obrazu")
        .inner_size(1280.0, 760.0)
        .min_inner_size(640.0, 420.0)
        .center()
        // okno je čierne a nepriehľadné, stránka priehľadná: vidno cez ňu obraz, nikdy nie plochu počítača
        .background_color(Color(0, 0, 0, 0))
        .data_directory(std::env::temp_dir().join("orchidea-skuska-obrazu"))
        .on_navigation(|u| matches!(u.scheme(), "tauri" | "about") || u.host_str() == Some("tauri.localhost"))
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .build()?;
    let a = app.clone();
    okno.on_window_event(move |u| match u {
        WindowEvent::Resized(v) => a.state::<Program>().umiestni((v.width, v.height)),
        WindowEvent::CloseRequested { api, .. } => {
            // najprv sa zapíše, čo sa stihlo zmerať
            api.prevent_close();
            a.state::<Program>().posli(Sprava::Koniec);
        }
        _ => {}
    });
    Ok(okno)
}
