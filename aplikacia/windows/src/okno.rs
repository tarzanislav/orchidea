//! Okno aplikácie Orchidea pre Windows – vlastné väzby na user32, gdi32 a kernel32 (ako Pohľad, `pohlad/src/okno_win.rs`).
//!
//! **Chladné:** slučka `GetMessageW` spí, kým nepríde správa. Pracovné vlákna (S3, IPTV) zobudia okno správou
//! `WM_HOTOVE` (`PostMessageW`). Časovače len keď ich jadro chce: pokoj ľavého menu (300 ms po pohybe, jednorazový)
//! a minúta počas párovania. Kreslí sa len pri `WM_PAINT` a len keď jadro povedalo, že sa niečo zmenilo; inak sa do
//! okna skopíruje posledný obraz (`SetDIBitsToDevice`, bez prepočtu).
//!
//! Klávesy: šípky, Enter = OK, Esc = Späť, Backspace = Späť (pri písaní zmaže znak), Page Up/Down, Home/End,
//! kláves Ponuka (Apps) = Ponuka, Domov prehliadača = Domov. Myš: kurzor zameria, ľavé tlačidlo otvorí, koliesko
//! posúva, bočné tlačidlo Späť = Späť.

#![allow(unsafe_code)]

use crate::dpapi::TrezorDpapi;
use orchidea_aplikacia::plocha::Plocha;
use orchidea_aplikacia::praca::Vykonavac;
use orchidea_aplikacia::samotest::{self, Dalej, Samotest};
use orchidea_aplikacia::{Aplikacia, Kluc, MysOkna, Platno, Pracovnik, Tajomstva, UloziskoPriecinka, Vstup};
use std::cell::RefCell;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::Arc;

type Hwnd = isize;

#[repr(C)]
struct WndClassExW {
    cb_size: u32,
    styl: u32,
    proc_: Option<unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize>,
    cls_extra: i32,
    wnd_extra: i32,
    instancia: isize,
    ikona: isize,
    kurzor: isize,
    pozadie: isize,
    menu: *const u16,
    meno_triedy: *const u16,
    ikona_mala: isize,
}

#[repr(C)]
#[derive(Default)]
struct Msg {
    hwnd: Hwnd,
    sprava: u32,
    wparam: usize,
    lparam: isize,
    cas: u32,
    x: i32,
    y: i32,
    sukromne: u32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Rect {
    l: i32,
    t: i32,
    r: i32,
    b: i32,
}

#[repr(C)]
struct PaintStruct {
    hdc: isize,
    zmaz: i32,
    rc: Rect,
    obnov: i32,
    prirastok: i32,
    rezerva: [u8; 32],
}

#[repr(C)]
struct BitmapInfo {
    velkost: u32,
    sirka: i32,
    vyska: i32,
    roviny: u16,
    bitov: u16,
    kompresia: u32,
    velkost_obrazu: u32,
    xppm: i32,
    yppm: i32,
    farieb: u32,
    dolezitych: u32,
    farby: [u32; 1],
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassExW(wc: *const WndClassExW) -> u16;
    fn CreateWindowExW(
        ex: u32,
        trieda: *const u16,
        nazov: *const u16,
        styl: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        rodic: Hwnd,
        id: isize,
        inst: isize,
        param: *mut c_void,
    ) -> Hwnd;
    fn DefWindowProcW(h: Hwnd, m: u32, w: usize, l: isize) -> isize;
    fn GetMessageW(msg: *mut Msg, h: Hwnd, od: u32, po: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn PostQuitMessage(kod: i32);
    fn PostMessageW(h: Hwnd, m: u32, w: usize, l: isize) -> i32;
    fn ShowWindow(h: Hwnd, prikaz: i32) -> i32;
    fn UpdateWindow(h: Hwnd) -> i32;
    fn DestroyWindow(h: Hwnd) -> i32;
    fn SetWindowTextW(h: Hwnd, text: *const u16) -> i32;
    fn LoadCursorW(inst: isize, meno: *const u16) -> isize;
    fn BeginPaint(h: Hwnd, ps: *mut PaintStruct) -> isize;
    fn EndPaint(h: Hwnd, ps: *const PaintStruct) -> i32;
    fn GetClientRect(h: Hwnd, r: *mut Rect) -> i32;
    fn InvalidateRect(h: Hwnd, r: *const Rect, zmaz: i32) -> i32;
    fn SetCapture(h: Hwnd) -> Hwnd;
    fn ReleaseCapture() -> i32;
    fn SetProcessDpiAwarenessContext(k: isize) -> i32;
    fn GetDpiForWindow(h: Hwnd) -> u32;
    fn SetWindowPos(h: Hwnd, za: Hwnd, x: i32, y: i32, w: i32, v: i32, priznaky: u32) -> i32;
    fn SetTimer(h: Hwnd, id: usize, ms: u32, f: *const c_void) -> usize;
    fn KillTimer(h: Hwnd, id: usize) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn SetDIBitsToDevice(
        hdc: isize,
        x: i32,
        y: i32,
        w: u32,
        v: u32,
        sx: i32,
        sy: i32,
        start: u32,
        riadky: u32,
        bity: *const c_void,
        bmi: *const BitmapInfo,
        pouzitie: u32,
    ) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(meno: *const u16) -> isize;
}

const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_KEYDOWN: u32 = 0x0100;
const WM_CHAR: u32 = 0x0102;
const WM_TIMER: u32 = 0x0113;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_XBUTTONDOWN: u32 = 0x020B;
/// Okno sa presunulo na monitor s inou mierkou – lParam: navrhnutý obdĺžnik okna.
const WM_DPICHANGED: u32 = 0x02E0;
/// Výsledok pracovníka je hotový (PostMessageW z pracovného vlákna).
const WM_HOTOVE: u32 = 0x8001;
/// Ďalší krok samotestu.
const WM_SAMOTEST: u32 = 0x8002;
const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const CW_USEDEFAULT: i32 = 0x8000_0000_u32 as i32;
const IDC_ARROW: usize = 32512;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOACTIVATE: u32 = 0x0010;
/// DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2
const DPI_PER_MONITOR_V2: isize = -4;
const CASOVAC_POKOJA: usize = 1;
const CASOVAC_MINUTY: usize = 2;
/// samotest nesmie visieť donekonečna (sieť v CI) – potom kód 5
const CASOVAC_SAMOTESTU: usize = 3;
const LIMIT_SAMOTESTU_MS: u32 = 180_000;

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

struct Stav {
    hwnd: Hwnd,
    app: Aplikacia,
    pracovnik: Pracovnik,
    platno: Platno,
    /// jadro povedalo, že sa obraz zmenil – pri najbližšom WM_PAINT nakresliť
    kreslit: bool,
    plocha: (usize, usize),
    titulok: String,
    samotest: Option<Samotest>,
    /// kód skončeného samotestu (program ho vráti po zatvorení okna)
    kod: Option<i32>,
    pokoj: bool,
    minuta: bool,
}

thread_local! {
    static STAV: RefCell<Option<Stav>> = const { RefCell::new(None) };
}

fn s_stavom<R>(f: impl FnOnce(&mut Stav) -> R) -> Option<R> {
    STAV.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(f)))
}

fn xy(l: isize) -> (f32, f32) {
    ((l & 0xFFFF) as i16 as f32, ((l >> 16) & 0xFFFF) as i16 as f32)
}

/// Kláves Windows (virtuálny kód) → kláves ovládača.
fn kluc_klavesu(vk: usize) -> Option<Kluc> {
    Some(match vk {
        0x25 => Kluc::Vlavo,
        0x26 => Kluc::Hore,
        0x27 => Kluc::Vpravo,
        0x28 => Kluc::Dole,
        0x0D => Kluc::Ok,
        0x1B => Kluc::Spat,
        0x08 => Kluc::Zmaz,
        0x21 => Kluc::StranaHore,
        0x22 => Kluc::StranaDole,
        0x24 => Kluc::Zaciatok,
        0x23 => Kluc::Koniec,
        // Apps (kontextová ponuka) = Ponuka; Domov a Späť prehliadača (multimediálne klávesnice)
        0x5D => Kluc::Ponuka,
        0xAC => Kluc::Domov,
        0xA6 => Kluc::Spat,
        _ => return None,
    })
}

/// Po každom vstupe: úlohy pracovníkovi, časovače podľa jadra, titulok, prekreslenie.
fn po_vstupe(s: &mut Stav, zmena: bool) {
    for u in s.app.vezmi_ulohy() {
        s.pracovnik.posli(u);
    }
    // SAFETY: hwnd je platné okno tohto vlákna
    unsafe {
        match s.app.casovac_pokoja() {
            // jednorazový: po každom pohybe znova od nuly (SetTimer s tým istým číslom ho nahradí)
            Some(ms) if zmena || !s.pokoj => {
                SetTimer(s.hwnd, CASOVAC_POKOJA, ms, std::ptr::null());
                s.pokoj = true;
            }
            Some(_) => {}
            None if s.pokoj => {
                KillTimer(s.hwnd, CASOVAC_POKOJA);
                s.pokoj = false;
            }
            None => {}
        }
        let minuta = s.app.potrebuje_minutu();
        if minuta != s.minuta {
            if minuta {
                SetTimer(s.hwnd, CASOVAC_MINUTY, 60_000, std::ptr::null());
            } else {
                KillTimer(s.hwnd, CASOVAC_MINUTY);
            }
            s.minuta = minuta;
        }
    }
    let t = s.app.titulok();
    if t != s.titulok {
        let tw = w(&t);
        s.titulok = t;
        // SAFETY: reťazec UTF-16 zakončený nulou žije počas volania
        unsafe { SetWindowTextW(s.hwnd, tw.as_ptr()) };
    }
    if zmena {
        s.kreslit = true;
        // SAFETY: platné okno; prekreslenie príde ako WM_PAINT
        unsafe { InvalidateRect(s.hwnd, std::ptr::null(), 0) };
    }
}

fn vstup(s: &mut Stav, v: Vstup) {
    let z = s.app.vstup(v);
    po_vstupe(s, z);
}

/// Krok samotestu: keď pracovník nepracuje, ďalší krok; po poslednom snímka a koniec.
fn samotest_krok(s: &mut Stav) {
    let Some(mut t) = s.samotest.take() else { return };
    let plocha = Plocha::nova(s.plocha.0, s.plocha.1);
    match t.krok(&s.app, plocha) {
        Dalej::Cakaj => {}
        Dalej::Vstupy(v) => {
            let mut z = false;
            for x in v {
                z |= s.app.vstup(x);
            }
            po_vstupe(s, z);
            // SAFETY: platné okno
            unsafe { PostMessageW(s.hwnd, WM_SAMOTEST, 0, 0) };
        }
        Dalej::Koniec => {
            s.kod = Some(t.dokonci(&mut s.app, &mut s.platno));
            // SAFETY: platné okno
            unsafe { PostMessageW(s.hwnd, WM_CLOSE, 0, 0) };
            return;
        }
    }
    s.samotest = Some(t);
}

unsafe extern "system" fn wnd_proc(hwnd: Hwnd, m: u32, wp: usize, lp: isize) -> isize {
    match m {
        WM_HOTOVE => {
            s_stavom(|s| {
                let mut z = false;
                for v in s.pracovnik.vysledky() {
                    z |= s.app.vstup(Vstup::Vysledok(v));
                }
                po_vstupe(s, z);
                samotest_krok(s);
            });
            0
        }
        WM_SAMOTEST => {
            s_stavom(samotest_krok);
            0
        }
        WM_SIZE => {
            let (sirka, vyska) = ((lp & 0xFFFF) as usize, ((lp >> 16) & 0xFFFF) as usize);
            // minimalizované okno (0 × 0) – nič nekresliť
            if sirka > 0 && vyska > 0 {
                s_stavom(|s| {
                    s.plocha = (sirka, vyska);
                    vstup(s, Vstup::Velkost { sirka, vyska });
                });
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps = PaintStruct {
                hdc: 0,
                zmaz: 0,
                rc: Rect::default(),
                obnov: 0,
                prirastok: 0,
                rezerva: [0; 32],
            };
            // SAFETY: BeginPaint/EndPaint v páre; bity plátna žijú počas SetDIBitsToDevice
            unsafe {
                let hdc = BeginPaint(hwnd, &mut ps);
                s_stavom(|s| {
                    if s.kreslit || (s.platno.sirka, s.platno.vyska) != s.plocha {
                        s.app.vykresli(&mut s.platno);
                        s.kreslit = false;
                    }
                    let (pw, ph) = (s.platno.sirka, s.platno.vyska);
                    let bmi = BitmapInfo {
                        velkost: 40,
                        sirka: pw as i32,
                        vyska: -(ph as i32),
                        roviny: 1,
                        bitov: 32,
                        kompresia: 0,
                        velkost_obrazu: 0,
                        xppm: 0,
                        yppm: 0,
                        farieb: 0,
                        dolezitych: 0,
                        farby: [0],
                    };
                    // 0x00RRGGBB je v pamäti little-endian B, G, R, 0 – presne 32-bitový DIB
                    SetDIBitsToDevice(
                        hdc,
                        0,
                        0,
                        pw as u32,
                        ph as u32,
                        0,
                        0,
                        0,
                        ph as u32,
                        s.platno.body.as_ptr() as *const c_void,
                        &bmi,
                        0,
                    );
                });
                EndPaint(hwnd, &ps);
            }
            0
        }
        WM_TIMER => {
            match wp {
                CASOVAC_POKOJA => {
                    s_stavom(|s| {
                        // SAFETY: platné okno – jednorazový časovač
                        unsafe { KillTimer(s.hwnd, CASOVAC_POKOJA) };
                        s.pokoj = false;
                        vstup(s, Vstup::Pokoj);
                    });
                }
                CASOVAC_MINUTY => {
                    s_stavom(|s| vstup(s, Vstup::Minuta));
                }
                CASOVAC_SAMOTESTU => {
                    s_stavom(|s| {
                        if s.samotest.take().is_some() {
                            s.kod = Some(5);
                        }
                        // SAFETY: platné okno
                        unsafe { PostMessageW(s.hwnd, WM_CLOSE, 0, 0) };
                    });
                }
                _ => {}
            }
            0
        }
        WM_KEYDOWN => {
            if let Some(k) = kluc_klavesu(wp) {
                s_stavom(|s| vstup(s, Vstup::Kluc(k)));
            }
            0
        }
        WM_CHAR => {
            // riadiace znaky (Enter, Esc, Backspace, Tab) už prišli ako WM_KEYDOWN
            if let Some(c) = char::from_u32(wp as u32).filter(|c| !c.is_control()) {
                s_stavom(|s| vstup(s, Vstup::Znak(c)));
            }
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = xy(lp);
            s_stavom(|s| vstup(s, Vstup::Mys(MysOkna::Pohyb { x, y })));
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = xy(lp);
            // SAFETY: platné okno
            unsafe { SetCapture(hwnd) };
            s_stavom(|s| vstup(s, Vstup::Mys(MysOkna::Stlacenie { x, y })));
            0
        }
        WM_LBUTTONUP => {
            // SAFETY: bez parametrov
            unsafe { ReleaseCapture() };
            let (x, y) = xy(lp);
            s_stavom(|s| vstup(s, Vstup::Mys(MysOkna::Pustenie { x, y })));
            0
        }
        WM_MOUSEWHEEL => {
            // kladné od používateľa = nahor; jadro chce kladné nadol
            let zarezy = -(((wp >> 16) as u16 as i16) as i32) / 120;
            if zarezy != 0 {
                s_stavom(|s| vstup(s, Vstup::Mys(MysOkna::Koliesko { riadky: zarezy })));
            }
            0
        }
        WM_XBUTTONDOWN => {
            // bočné tlačidlo 1 (XBUTTON1) = Späť
            if (wp >> 16) & 0xFFFF == 1 {
                s_stavom(|s| vstup(s, Vstup::Kluc(Kluc::Spat)));
            }
            1
        }
        WM_DPICHANGED => {
            // presun na monitor s inou mierkou: navrhnutý rozmer okna (príde WM_SIZE – mierka sa prepočíta)
            // SAFETY: lParam WM_DPICHANGED je ukazovateľ na RECT platný počas spracovania správy
            let r = unsafe { *(lp as *const Rect) };
            // SAFETY: platné okno; mimo požičania stavu (WM_SIZE príde hneď)
            unsafe { SetWindowPos(hwnd, 0, r.l, r.t, r.r - r.l, r.b - r.t, SWP_NOZORDER | SWP_NOACTIVATE) };
            0
        }
        WM_CLOSE => {
            // SAFETY: platné okno
            unsafe { DestroyWindow(hwnd) };
            0
        }
        WM_DESTROY => {
            // SAFETY: bez parametrov
            unsafe { PostQuitMessage(0) };
            0
        }
        // SAFETY: rovnaké parametre ako od systému
        _ => unsafe { DefWindowProcW(hwnd, m, wp, lp) },
    }
}

/// Priečinok nastavení: `%APPDATA%\Orchidea`, inak vedľa programu.
fn priecinok_nastaveni() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(|a| PathBuf::from(a).join("Orchidea"))
        .or_else(|| std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("Orchidea"))))
        .unwrap_or_else(|| PathBuf::from("Orchidea"))
}

/// Spustí okno. `argumenty`: nič, alebo `--samotest <výstup.png> [kroky …]`.
pub fn spusti(argumenty: &[String]) -> i32 {
    let samotest = match samotest::argumenty(argumenty) {
        Ok(t) => t,
        Err(_) => return 64,
    };
    // samotest overí aj trezor: zamknuté nesmie byť čitateľné a musí sa dať odomknúť
    if samotest.is_some() && !crate::dpapi::skuska() {
        return 4;
    }
    let ulozisko = Arc::new(UloziskoPriecinka::novy(priecinok_nastaveni()));
    let tajomstva = Tajomstva::nove(ulozisko, Arc::new(TrezorDpapi));
    // SAFETY: volania WinAPI s platnými parametrami; reťazce UTF-16 žijú počas volaní
    unsafe {
        SetProcessDpiAwarenessContext(DPI_PER_MONITOR_V2);
        let inst = GetModuleHandleW(std::ptr::null());
        let trieda = w("OrchideaAplikacia");
        let wc = WndClassExW {
            cb_size: std::mem::size_of::<WndClassExW>() as u32,
            styl: 0,
            proc_: Some(wnd_proc),
            cls_extra: 0,
            wnd_extra: 0,
            instancia: inst,
            ikona: 0,
            kurzor: LoadCursorW(0, IDC_ARROW as *const u16),
            pozadie: 0,
            menu: std::ptr::null(),
            meno_triedy: trieda.as_ptr(),
            ikona_mala: 0,
        };
        RegisterClassExW(&wc);
        let nazov = w("Orchidea");
        let hwnd = CreateWindowExW(
            0,
            trieda.as_ptr(),
            nazov.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1280,
            760,
            0,
            0,
            inst,
            std::ptr::null_mut(),
        );
        if hwnd == 0 {
            return 1;
        }
        // okno 1280 × 760 bodov prostredia (pri mierke 150 % viac obrazových bodov)
        let dpi = GetDpiForWindow(hwnd);
        let mierka = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
        if mierka != 1.0 {
            SetWindowPos(
                hwnd,
                0,
                0,
                0,
                (1280.0 * mierka).round() as i32,
                (760.0 * mierka).round() as i32,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        let mut r = Rect::default();
        GetClientRect(hwnd, &mut r);
        let plocha = ((r.r - r.l).max(1) as usize, (r.b - r.t).max(1) as usize);
        let ciel = hwnd;
        // pracovné vlákna zobudia okno správou (žiadny časovač)
        // (uzáver je v bloku unsafe) PostMessageW smie volať ktorékoľvek vlákno; neplatné okno správu len zahodí
        let zobud: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            PostMessageW(ciel, WM_HOTOVE, 0, 0);
        });
        let t2 = tajomstva.clone();
        let pracovnik = Pracovnik::spusti(
            move || {
                let mut v = Vykonavac::cez_siet(t2.clone());
                v.meno_zariadenia = "Orchidea – Windows".into();
                v
            },
            zobud,
        );
        let mut app = Aplikacia::nova(tajomstva, plocha.0, plocha.1);
        // verzia ako dátum a čas zostavenia (CI: ORCHIDEA_VERZIA), inak verzia balíka
        app.verzia = match option_env!("ORCHIDEA_VERZIA") {
            Some(v) if !v.trim().is_empty() => v.trim().to_string(),
            _ => format!("{} (vývoj)", env!("CARGO_PKG_VERSION")),
        };
        let je_samotest = samotest.is_some();
        STAV.with(|s| {
            *s.borrow_mut() = Some(Stav {
                hwnd,
                app,
                pracovnik,
                platno: Platno::nove(1, 1, 0),
                kreslit: true,
                plocha,
                titulok: String::new(),
                samotest,
                kod: None,
                pokoj: false,
                minuta: false,
            })
        });
        s_stavom(|s| po_vstupe(s, true));
        ShowWindow(hwnd, 5);
        UpdateWindow(hwnd);
        if je_samotest {
            SetTimer(hwnd, CASOVAC_SAMOTESTU, LIMIT_SAMOTESTU_MS, std::ptr::null());
            PostMessageW(hwnd, WM_SAMOTEST, 0, 0);
        }
        let mut msg = Msg::default();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        // samotest, ktorý sa neskončil (okno zavreté inak) = 1
        let kod = s_stavom(|s| s.kod.unwrap_or(if s.samotest.is_some() { 1 } else { 0 })).unwrap_or(0);
        STAV.with(|s| s.borrow_mut().take());
        kod
    }
}
