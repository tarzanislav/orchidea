// SPDX-License-Identifier: Apache-2.0
//! Okno skúšky: priehľadná stránka s ovládaním navrchu, film pod ňou.

use crate::{dialog, samo};
use orchidea_media::kontajner;
use orchidea_media::limity::Limity;
use orchidea_media::prehravanie::VolbyPrehravania;
use orchidea_media::stopa::DruhStopy;
use orchidea_media::zdroj::SuborovyZdroj;
use orchidea_prehravanie::citanie::Dopredu;
use orchidea_prehravanie::karta_vie::KartaVie;
use orchidea_prehravanie::meranie::zatazenie;
use orchidea_prehravanie::prehravac::titulky::{je_hore, je_kurzivou, popis};
use orchidea_prehravanie::prehravac::zdrzania::Vynechanie;
use orchidea_prehravanie::prehravac::{Faza, Hlasitost, Povod, Stav};
use orchidea_prehravanie::umiestnenie::{Obdlznik, Tvar};
use orchidea_prehravanie::windows::HWND;
use orchidea_prehravanie::windows::grafika::Grafika;
use orchidea_prehravanie::windows::obrazovka::NaHdr;
use orchidea_prehravanie::windows::plocha::{Plocha, Sposob};
use orchidea_prehravanie::windows::prehravac::{Nastavenie, Prehravac, Prikaz};
use orchidea_prehravanie::windows::zataz::{Skupina, Spotreba};
use orchidea_prehravanie::windows::zataz_karty::ZatazKarty;
use orchidea_prehravanie::windows::zvuk::Rezim;
use serde_json::{Value, json};
use std::error::Error;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Instant;
use tauri::webview::{Color, NewWindowResponse};
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

const OKNO: &str = "hlavne";
/// Ako dlho sa obraz zmenšuje do rohu.
const PRESUN_MS: u32 = 220;

/// Hrajúci film. Poradie je dôležité: prehrávač musí skončiť skôr, ako zanikne plocha.
struct Film {
    prehravac: Prehravac,
    plocha: Arc<Plocha>,
}

pub struct Program {
    film: Mutex<Option<Film>>,
    hlasitost: Mutex<Hlasitost>,
    /// posledný ohlásený stav
    stav: Arc<Mutex<Stav>>,
    skupina: Option<Skupina>,
    zataz: Mutex<Option<(Spotreba, Instant)>>,
    /// počítadlo vyťaženia karty; otvorí sa, až keď sa naň niekto spýta (`Some(None)` = systém ho nemá)
    zataz_karty: Mutex<Option<Option<ZatazKarty>>>,
    /// v čom karta prešla skúškou; kým sa nezistí, dekóduje procesor
    karta: Mutex<KartaVie>,
    na_hdr: NaHdr,
    orezat: bool,
    /// stránka je načítaná a počúva
    pub pripravena: AtomicBool,
    /// obraz je zmenšený v rohu okna
    v_rohu: AtomicBool,
}

fn zamok<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Celé okno, alebo jeho pravý dolný roh (tretina šírky).
fn oblast((sirka, vyska): (u32, u32), v_rohu: bool) -> Option<Obdlznik> {
    if sirka == 0 || vyska == 0 {
        return None;
    }
    if !v_rohu {
        return Some(Obdlznik { x: 0, y: 0, sirka, vyska });
    }
    let (s, v) = ((sirka / 3).max(1), (sirka / 3 * 9 / 16).max(1));
    let od_kraja = |cele: u32, cast: u32, okraj: u32| cele.saturating_sub(cast + okraj).cast_signed();
    // dole ostane miesto na ovládanie
    Some(Obdlznik { x: od_kraja(sirka, s, 32), y: od_kraja(vyska, v, 200), sirka: s, vyska: v })
}

impl Program {
    pub fn prikaz(&self, p: Prikaz) {
        if let Some(f) = zamok(&self.film).as_ref() {
            f.prehravac.prikaz(p);
        }
    }

    pub fn stav(&self) -> Stav {
        zamok(&self.stav).clone()
    }

    /// Priemerná záťaž celého počítača týmto programom od predošlého volania, v percentách: spolu so stránkou a z toho
    /// len stránka.
    pub fn zataz(&self) -> Option<(f64, f64)> {
        let teraz = (self.skupina.as_ref()?.spotreba().ok()?, Instant::now());
        let vlakien = thread::available_parallelism().map_or(1, |x| x.get() as u32);
        let predtym = zamok(&self.zataz).replace(teraz)?;
        let podiel = |s: f64| zatazenie(s, (teraz.1 - predtym.1).as_secs_f64(), vlakien);
        let spolu = teraz.0.procesor_s - predtym.0.procesor_s;
        Some((podiel(spolu), podiel(spolu - (teraz.0.program_s - predtym.0.program_s))))
    }

    /// Pustí súbor; predošlý film skončí. Volať z vlákna okna.
    pub fn pusti(&self, okno: &WebviewWindow, cesta: PathBuf) -> Result<(), Box<dyn Error>> {
        *zamok(&self.film) = None;
        let g = Grafika::nova()?;
        let hwnd = HWND(okno.hwnd()?.0);
        let plocha = Arc::new(Plocha::nova(&g, hwnd, Sposob::Kompozicia, (1280, 720))?);
        let v = okno.inner_size()?;
        self.v_rohu.store(false, Ordering::Relaxed);
        plocha.nastav_oblast(oblast((v.width, v.height), false))?;
        plocha.ukaz(true)?;
        let n = Nastavenie {
            zdroj: Box::new(move |_| {
                let z = SuborovyZdroj::otvor(&cesta).map_err(|e| e.to_string())?;
                Ok(kontajner::otvor(Dopredu::novy(z), Limity::default()).map_err(|e| e.to_string())?)
            }),
            od_ns: 0,
            povod: Povod::Subor,
            hlasitost: *zamok(&self.hlasitost),
            rezim: Rezim::Zdielany,
            volby: VolbyPrehravania::default(),
            titulky: None,
            grafika: g,
            plocha: plocha.clone(),
            karta: *zamok(&self.karta),
            na_hdr: self.na_hdr,
            vystup: None,
            orezat: self.orezat,
            hudba: None,
        };
        let (o, stav) = (okno.clone(), self.stav.clone());
        let prehravac = Prehravac::spusti(n, move |s| {
            if s.karta_zlyhala.is_some() {
                // pri ďalšom spustení programu sa karta vyskúša znova
                let _ = std::fs::remove_file(udaje_programu().join(KARTA));
            }
            let _ = o.eval(format!("stav({})", pre_stranku(&s)));
            *zamok(&stav) = s;
        })?;
        *zamok(&self.film) = Some(Film { prehravac, plocha });
        Ok(())
    }

    fn zmena_okna(&self, rozmer: (u32, u32)) {
        if let Some(f) = zamok(&self.film).as_ref()
            && let Some(o) = oblast(rozmer, self.v_rohu.load(Ordering::Relaxed))
        {
            let _ = f.plocha.nastav_oblast(Some(o));
        }
    }

    fn tvar(&self, tvar: Tvar) {
        if let Some(f) = zamok(&self.film).as_ref() {
            let _ = f.plocha.nastav_tvar(tvar);
        }
    }

    /// Plynulo zmenší obraz do rohu alebo ho vráti na celé okno.
    pub fn do_rohu(&self, okno: &WebviewWindow, ano: bool) {
        self.v_rohu.store(ano, Ordering::Relaxed);
        if let Some(f) = zamok(&self.film).as_ref()
            && let Ok(v) = okno.inner_size()
            && let Some(o) = oblast((v.width, v.height), ano)
        {
            let _ = f.plocha.presun_do(o, PRESUN_MS);
        }
    }
}

/// Miesta, kde obraz niečo vynechal alebo stíchol zvuk, od najnovšieho.
fn miesta(v: &[Vynechanie]) -> Value {
    let miesto = |v: &Vynechanie| {
        json!({
            "poloha_ms": v.poloha_ns / 1_000_000,
            "snimok": v.snimok,
            "dovod": v.dovod.text(),
            "medzera_ms": v.medzera_ms,
        })
    };
    v.iter().rev().map(miesto).collect()
}

fn pre_stranku(s: &Stav) -> Value {
    let faza = match &s.faza {
        Faza::Nic => "nic",
        Faza::Nacitava => "nacitava",
        Faza::Hra => "hra",
        Faza::Pozastavene => "pozastavene",
        Faza::Skoncene => "skoncene",
        Faza::Chyba(_) => "chyba",
    };
    let stopy = |druh, oznacena: Option<usize>| {
        let v = s.stopy.iter().enumerate().filter(move |(_, x)| x.druh == druh).map(move |(i, x)| {
            let kanalov = x.zvuk.map(|z| format!(", {} kan.", z.kanalov)).unwrap_or_default();
            json!({
                "id": i,
                "meno": x.meno.as_ref().or(x.jazyk.as_ref()),
                "podrobnosti": format!("{}{kanalov}", x.kodek.meno()),
                "oznacena": oznacena == Some(i),
            })
        });
        v.collect::<Vec<_>>()
    };
    // titulky, ktoré prehrávač nevie, sa neponúkajú
    let titulky = s.stopy.iter().enumerate().filter_map(|(i, x)| {
        let (podrobnosti, jazyk) = popis(x)?;
        let meno = x.meno.clone().or(jazyk);
        Some(json!({ "id": i, "meno": meno, "podrobnosti": podrobnosti, "oznacena": s.titulky == Some(i) }))
    });
    let texty = s.texty.iter().map(|t| {
        json!({
            "od_ms": t.od_ns / 1_000_000,
            "do_ms": t.do_ns / 1_000_000,
            "text": t.text(),
            "kurziva": je_kurzivou(t),
            "hore": je_hore(t),
        })
    });
    json!({
        "stav": faza,
        "chyba": if let Faza::Chyba(e) = &s.faza { Some(e) } else { None },
        "poloha_ms": s.poloha_ns / 1_000_000,
        "trvanie_ms": s.trvanie_ns.map(|t| t / 1_000_000),
        "zvuky": stopy(DruhStopy::Zvuk, s.zvuk),
        "titulky": titulky.collect::<Vec<_>>(),
        "texty": texty.collect::<Vec<_>>(),
        "obraz": s.obraz.map(|o| o.to_string()).or_else(|| s.video.map(|_| "pripravuje sa".into())),
        "upozornenie": s.upozornenie,
        "zobrazenych": s.pocty.zobrazenych,
        "vynechanych": s.pocty.vynechanych,
        "podteceni": s.pocty.podteceni,
        "skokov": s.pocty.skokov_hodin,
        "dekodovanie_ms": s.pocty.dekodovanie_us as f64 / 1000.0,
        "kreslenie_ms": s.pocty.kreslenie_us as f64 / 1000.0,
        "dekoduje_karta": s.dekoduje_karta,
        "karta_zlyhala": s.karta_zlyhala,
        "vynechania": miesta(&s.vynechania),
        "prerusenia": miesta(&s.prerusenia),
    })
}

/// Príkazy stránky; mená podľa `ROZHRANIE.md`.
#[tauri::command]
fn prehravac(urob: &str, hodnota: Option<f64>, program: State<'_, Program>, okno: WebviewWindow) {
    let h = hodnota.unwrap_or(0.0);
    let ns = (h * 1e6) as i64;
    match urob {
        "prehrat" => {
            let o = okno.clone();
            let _ = okno.run_on_main_thread(move || vyber(&o));
        }
        "pozastavit" => program.prikaz(Prikaz::Pozastav(true)),
        "pokracovat" => program.prikaz(Prikaz::Pozastav(false)),
        "posun_na" => program.prikaz(Prikaz::Posun(ns)),
        "posun_o" => program.prikaz(Prikaz::PosunO(ns)),
        "hlasitost" => {
            let z = Hlasitost::z_posuvnika(h, false);
            *zamok(&program.hlasitost) = z;
            program.prikaz(Prikaz::Hlasitost(z));
        }
        "stopa_zvuku" => program.prikaz(Prikaz::Zvuk(h as usize)),
        "stopa_titulkov" => program.prikaz(Prikaz::Titulky(hodnota.map(|h| h as usize))),
        "stav" => {
            program.pripravena.store(true, Ordering::Relaxed);
            program.prikaz(Prikaz::Stav);
        }
        "pomer" => program.tvar(match h as u32 {
            1 => Tvar::Vyplnit,
            2 => Tvar::Pomer(16, 9),
            3 => Tvar::Pomer(4, 3),
            _ => Tvar::Povodny,
        }),
        "do_rohu" => program.do_rohu(&okno, h > 0.0),
        "cela_obrazovka" => {
            let _ = okno.set_fullscreen(!okno.is_fullscreen().unwrap_or(false));
        }
        _ => {}
    }
}

/// Záťaž procesora a grafickej karty od predošlého pýtania. Beží mimo vlákna okna: prvé otvorenie počítadla trvá.
#[tauri::command(async)]
fn zataz(program: State<'_, Program>) -> Value {
    let karta =
        zamok(&program.zataz_karty).get_or_insert_with(ZatazKarty::nova).as_mut().and_then(|k| k.zmeraj());
    let p = program.zataz();
    json!({
        "procesor": p.map(|p| p.0),
        "stranka": p.map(|p| p.1),
        "kreslenie": karta.map(|k| k.kreslenie),
        "dekodovanie": karta.map(|k| k.dekodovanie),
    })
}

/// Vyskúša na umelých ukážkach dekódovanie všetkými grafickými kartami; stránka dostane výsledky po jednom, na konci
/// `null`.
#[tauri::command]
fn skuska_karty(okno: WebviewWindow) {
    #[cfg(feature = "karta")]
    thread::spawn(move || {
        let vie = orchidea_prehravanie::windows::skuska_karty::vsetky(&udaje_programu().join(KARTA), |r| {
            let dobre = matches!(r.vysledok, orchidea_prehravanie::ukazky::Vysledok::Zhodne { .. });
            let j = json!({
                "karta": r.karta,
                "kariet": r.kariet,
                "meno": r.meno,
                "vysledok": r.vysledok.to_string(),
                "dobre": dobre,
                "ms": r.ms,
            });
            let _ = okno.eval(format!("ukazka({j})"));
        });
        *zamok(&okno.state::<Program>().karta) = vie.vie();
        let _ = okno.eval("ukazka(null)");
    });
    #[cfg(not(feature = "karta"))]
    drop(okno);
}

/// Priečinok s údajmi programu; nič osobné v ňom nie je.
fn udaje_programu() -> PathBuf {
    std::env::temp_dir().join("orchidea-skuska-prehravania")
}
/// Súbor, v ktorom je, čo karta vie.
const KARTA: &str = "karta.txt";

/// Pri štarte zistí, čo smie dekódovať grafická karta. Skúša ju len prvýkrát a po výmene karty alebo ovládača.
#[cfg(feature = "karta")]
fn zisti_kartu(app: AppHandle) {
    thread::spawn(move || {
        let _ = std::fs::create_dir_all(udaje_programu());
        let vie = orchidea_prehravanie::windows::skuska_karty::zisti(&udaje_programu().join(KARTA));
        *zamok(&app.state::<Program>().karta) = vie.vie();
    });
}

fn vyber(okno: &WebviewWindow) {
    let Ok(h) = okno.hwnd() else { return };
    if let Some(cesta) = dialog::vyber_film(HWND(h.0)) {
        pusti(okno, cesta);
    }
}

/// Pustí film a prípadnú chybu ukáže na stránke. Volať z vlákna okna.
pub fn pusti(okno: &WebviewWindow, cesta: PathBuf) {
    let program = okno.state::<Program>();
    if let Err(e) = program.pusti(okno, cesta) {
        let s = Stav { faza: Faza::Chyba(e.to_string()), ..Stav::default() };
        let _ = okno.eval(format!("stav({})", pre_stranku(&s)));
        *zamok(&program.stav) = s;
    }
}

pub fn spusti() {
    // skupina musí vzniknúť skôr, ako program spustí procesy stránky
    let skupina = Skupina::nova().ok();
    let bez_cloveka = samo::Beh::z_prikazu(std::env::args_os().skip(1));
    let v = tauri::Builder::default()
        .manage(Program {
            film: Mutex::new(None),
            hlasitost: Mutex::new(Hlasitost {
                vyrovnat: bez_cloveka.as_ref().is_some_and(|b| b.pruhy),
                ..Hlasitost::default()
            }),
            stav: Arc::default(),
            skupina,
            zataz: Mutex::new(None),
            zataz_karty: Mutex::new(None),
            karta: Mutex::default(),
            orezat: bez_cloveka.as_ref().is_some_and(|b| b.pruhy),
            na_hdr: bez_cloveka.as_ref().map_or(NaHdr::PodlaObrazovky, |b| b.na_hdr),
            pripravena: AtomicBool::new(false),
            v_rohu: AtomicBool::new(false),
        })
        .invoke_handler(tauri::generate_handler![prehravac, zataz, skuska_karty])
        .setup(move |app| {
            #[cfg(feature = "karta")]
            zisti_kartu(app.handle().clone());
            let okno = otvor(app.handle())?;
            if let Some(b) = bez_cloveka {
                thread::spawn(move || {
                    let kod = b.spusti(&okno);
                    okno.app_handle().exit(kod);
                });
            }
            Ok(())
        })
        .run(tauri::generate_context!());
    if v.is_err() {
        std::process::exit(1);
    }
}

fn otvor(app: &AppHandle) -> Result<WebviewWindow, Box<dyn Error>> {
    let okno = WebviewWindowBuilder::new(app, OKNO, WebviewUrl::App("index.html".into()))
        .title("ORCHIDEA – skúška prehrávania")
        .inner_size(1280.0, 760.0)
        .min_inner_size(640.0, 420.0)
        .center()
        // okno je čierne a nepriehľadné, stránka priehľadná: vidno cez ňu film, nikdy nie plochu počítača
        .background_color(Color(0, 0, 0, 0))
        .initialization_script(if cfg!(feature = "karta") { "window.KARTA = true" } else { "" })
        .data_directory(udaje_programu())
        .on_navigation(|u| matches!(u.scheme(), "tauri" | "about") || u.host_str() == Some("tauri.localhost"))
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .build()?;
    let a = app.clone();
    okno.on_window_event(move |u| match u {
        WindowEvent::Resized(v) => a.state::<Program>().zmena_okna((v.width, v.height)),
        // film treba ukončiť, kým okno ešte žije
        WindowEvent::CloseRequested { .. } => *zamok(&a.state::<Program>().film) = None,
        _ => {}
    });
    Ok(okno)
}
