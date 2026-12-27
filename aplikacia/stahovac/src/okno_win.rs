//! **Okno ORCHIDEA pre Windows** (H469) – vlastné väzby na user32, gdi32, shell32, kernel32 a ole32
//! (`extern "system"`, žiadne cudzie knižnice), podľa vzoru okna Pohľadu (`pohlad/src/okno_win.rs`).
//!
//! Okno samo nič nepočíta: klávesy a myš podáva [`Riadenie`] a ukazuje jeho obraz (`SetDIBitsToDevice`).
//! **Chladné:** slučka `GetMessageW` spí, kým nepríde správa; kreslí sa len pri `WM_PAINT` po zmene. Vlákna na
//! pozadí (katalóg, sťahovanie) zobudia okno správou `WM_HOTOVE` (`PostMessageW`) – pokrok sťahovania najviac
//! 2× za sekundu. Jediný časovač je jednorazový pokoj ľavého menu (menu bez OK).
//!
//! Ovládanie: šípky, Enter = OK, Esc / Backspace = Späť, Home = Domov IPTV, Page Up / Down, Tab = ☰, písmená
//! do polí (Ctrl+V vloží text zo schránky – adresa servera, heslo), F11 = celá obrazovka; myš: pohyb a klik
//! v Živej TV, koliesko posúva.

#![allow(unsafe_code)]

use crate::klavesy;
use crate::riadenie::{MysOkna, Prostredie, Riadenie, ZiadostOkna};
use std::cell::RefCell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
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

#[repr(C)]
#[derive(Default)]
struct MonitorInfo {
    velkost: u32,
    monitor: Rect,
    praca: Rect,
    priznaky: u32,
}

/// Výber priečinka (shell32, BROWSEINFOW).
#[repr(C)]
struct VyberPriecinkaW {
    vlastnik: Hwnd,
    koren: *const c_void,
    meno: *mut u16,
    titulok: *const u16,
    priznaky: u32,
    spatne_volanie: Option<unsafe extern "system" fn(Hwnd, u32, isize, isize) -> i32>,
    data: isize,
    obrazok: i32,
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
    fn SendMessageW(h: Hwnd, m: u32, w: usize, l: isize) -> isize;
    fn GetKeyState(vk: i32) -> i16;
    fn ShowWindow(h: Hwnd, prikaz: i32) -> i32;
    fn UpdateWindow(h: Hwnd) -> i32;
    fn DestroyWindow(h: Hwnd) -> i32;
    fn SetWindowTextW(h: Hwnd, text: *const u16) -> i32;
    fn LoadCursorW(inst: isize, meno: *const u16) -> isize;
    fn BeginPaint(h: Hwnd, ps: *mut PaintStruct) -> isize;
    fn EndPaint(h: Hwnd, ps: *const PaintStruct) -> i32;
    fn GetClientRect(h: Hwnd, r: *mut Rect) -> i32;
    fn InvalidateRect(h: Hwnd, r: *const Rect, zmaz: i32) -> i32;
    fn ScreenToClient(h: Hwnd, p: *mut [i32; 2]) -> i32;
    fn SetProcessDpiAwarenessContext(k: isize) -> i32;
    fn GetDpiForWindow(h: Hwnd) -> u32;
    fn GetWindowLongPtrW(h: Hwnd, index: i32) -> isize;
    fn SetWindowLongPtrW(h: Hwnd, index: i32, hodnota: isize) -> isize;
    fn SetWindowPos(h: Hwnd, za: Hwnd, x: i32, y: i32, w: i32, v: i32, priznaky: u32) -> i32;
    fn GetWindowRect(h: Hwnd, r: *mut Rect) -> i32;
    fn AdjustWindowRectEx(r: *mut Rect, styl: u32, menu: i32, ex: u32) -> i32;
    fn MonitorFromWindow(h: Hwnd, priznaky: u32) -> isize;
    fn GetMonitorInfoW(m: isize, info: *mut MonitorInfo) -> i32;
    fn SetTimer(h: Hwnd, id: usize, ms: u32, f: *const c_void) -> usize;
    fn KillTimer(h: Hwnd, id: usize) -> i32;
    fn OpenClipboard(h: Hwnd) -> i32;
    fn GetClipboardData(format: u32) -> isize;
    fn CloseClipboard() -> i32;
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

#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteW(
        h: Hwnd,
        operacia: *const u16,
        subor: *const u16,
        parametre: *const u16,
        priecinok: *const u16,
        zobrazit: i32,
    ) -> isize;
    fn SHBrowseForFolderW(b: *const VyberPriecinkaW) -> *mut c_void;
    fn SHGetPathFromIDListW(pidl: *const c_void, cesta: *mut u16) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(meno: *const u16) -> isize;
    fn GlobalLock(h: isize) -> *mut c_void;
    fn GlobalUnlock(h: isize) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(rezerva: *const c_void, model: u32) -> i32;
    fn CoTaskMemFree(p: *mut c_void);
}

const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_ACTIVATE: u32 = 0x0006;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_KEYDOWN: u32 = 0x0100;
const WM_CHAR: u32 = 0x0102;
const WM_SYSKEYDOWN: u32 = 0x0104;
const WM_TIMER: u32 = 0x0113;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_DPICHANGED: u32 = 0x02E0;
/// vlákno na pozadí dokončilo prácu (odpoveď katalógu, pokrok sťahovania)
const WM_HOTOVE: u32 = 0x8001;
const GWL_STYLE: i32 = -16;
const WS_POPUP: u32 = 0x8000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const CW_USEDEFAULT: i32 = 0x8000_0000_u32 as i32;
const SWP_FRAMECHANGED: u32 = 0x0020;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOACTIVATE: u32 = 0x0010;
const MONITOR_DEFAULTTONEAREST: u32 = 2;
const IDC_ARROW: usize = 32512;
const CF_UNICODETEXT: u32 = 13;
const VK_CONTROL: i32 = 0x11;
const CASOVAC_POKOJA: usize = 1;
const BIF_RETURNONLYFSDIRS: u32 = 0x1;
const BIF_NEWDIALOGSTYLE: u32 = 0x40;
const BFFM_INITIALIZED: u32 = 1;
const BFFM_SETSELECTIONW: u32 = 0x0467;
/// Veľkosť okna pri štarte (body pri 100 %).
const SIRKA: i32 = 1280;
const VYSKA: i32 = 720;

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn z_utf16(b: &[u16]) -> String {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf16_lossy(&b[..n])
}

struct Stav {
    hwnd: Hwnd,
    riadenie: Riadenie,
    titulok: String,
    /// celá obrazovka: pôvodný štýl a poloha okna
    cela_obrazovka: Option<(isize, Rect)>,
    pokoj: Option<u32>,
}

thread_local! {
    static STAV: RefCell<Option<Stav>> = const { RefCell::new(None) };
}

fn s_stavom<R>(f: impl FnOnce(&mut Stav) -> R) -> Option<R> {
    STAV.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(f)))
}

fn xy(l: isize) -> (i32, i32) {
    ((l & 0xFFFF) as i16 as i32, ((l >> 16) & 0xFFFF) as i16 as i32)
}

/// Po zmene stavu: titulok, prekreslenie, časovač pokoja.
fn po_zmene(s: &mut Stav) {
    let t = s.riadenie.titulok();
    if t != s.titulok {
        let tw = w(&t);
        // SAFETY: hwnd je okno tohto vlákna, text je zakončený nulou
        unsafe { SetWindowTextW(s.hwnd, tw.as_ptr()) };
        s.titulok = t;
    }
    if s.riadenie.zmena() {
        // SAFETY: platné okno; celá plocha
        unsafe { InvalidateRect(s.hwnd, std::ptr::null(), 0) };
    }
    let pokoj = s.riadenie.pokoj_ms();
    if pokoj != s.pokoj {
        // SAFETY: časovač tohto okna; jednorazový (zruší sa v WM_TIMER)
        unsafe {
            KillTimer(s.hwnd, CASOVAC_POKOJA);
            if let Some(ms) = pokoj {
                SetTimer(s.hwnd, CASOVAC_POKOJA, ms, std::ptr::null());
            }
        }
        s.pokoj = pokoj;
    }
}

/// Celá obrazovka zap/vyp (F11).
fn prepni_celu_obrazovku(s: &mut Stav) {
    // SAFETY: volania na okno tohto vlákna so štruktúrami správneho rozloženia
    unsafe {
        match s.cela_obrazovka.take() {
            None => {
                let styl = GetWindowLongPtrW(s.hwnd, GWL_STYLE);
                let mut r = Rect::default();
                GetWindowRect(s.hwnd, &mut r);
                let mut mi =
                    MonitorInfo { velkost: std::mem::size_of::<MonitorInfo>() as u32, ..Default::default() };
                GetMonitorInfoW(MonitorFromWindow(s.hwnd, MONITOR_DEFAULTTONEAREST), &mut mi);
                SetWindowLongPtrW(s.hwnd, GWL_STYLE, (WS_POPUP | WS_VISIBLE) as isize);
                let m = mi.monitor;
                SetWindowPos(s.hwnd, 0, m.l, m.t, m.r - m.l, m.b - m.t, SWP_FRAMECHANGED | SWP_NOZORDER);
                s.cela_obrazovka = Some((styl, r));
            }
            Some((styl, r)) => {
                SetWindowLongPtrW(s.hwnd, GWL_STYLE, styl);
                SetWindowPos(s.hwnd, 0, r.l, r.t, r.r - r.l, r.b - r.t, SWP_FRAMECHANGED | SWP_NOZORDER);
            }
        }
    }
}

/// Text zo schránky (Ctrl+V).
fn schranka(hwnd: Hwnd) -> Option<String> {
    // SAFETY: schránka sa otvorí a vždy zavrie; pamäť CF_UNICODETEXT je reťazec UTF-16 zakončený nulou,
    // ktorý patrí schránke (len sa prečíta medzi GlobalLock a GlobalUnlock)
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return None;
        }
        let h = GetClipboardData(CF_UNICODETEXT);
        let mut text = None;
        if h != 0 {
            let p = GlobalLock(h) as *const u16;
            if !p.is_null() {
                let mut n = 0usize;
                while n < 1 << 16 && *p.add(n) != 0 {
                    n += 1;
                }
                text = Some(String::from_utf16_lossy(std::slice::from_raw_parts(p, n)));
                GlobalUnlock(h);
            }
        }
        CloseClipboard();
        text
    }
}

/// Prieskumník s označeným súborom (alebo priečinok, keď súbor už nie je).
fn ukaz_subor(hwnd: Hwnd, subor: &Path) {
    let otvor = w("open");
    // SAFETY: všetky reťazce sú UTF-16 zakončené nulou a žijú počas volania
    unsafe {
        if subor.exists() {
            let prieskumnik = w("explorer.exe");
            let par = w(&format!("/select,\"{}\"", subor.display()));
            ShellExecuteW(hwnd, otvor.as_ptr(), prieskumnik.as_ptr(), par.as_ptr(), std::ptr::null(), 1);
        } else if let Some(p) = subor.parent() {
            let p = w(&p.display().to_string());
            ShellExecuteW(hwnd, otvor.as_ptr(), p.as_ptr(), std::ptr::null(), std::ptr::null(), 1);
        }
    }
}

unsafe extern "system" fn vyber_priecinka_init(hwnd: Hwnd, m: u32, _lp: isize, data: isize) -> i32 {
    if m == BFFM_INITIALIZED && data != 0 {
        // SAFETY: data je reťazec UTF-16 zakončený nulou, žije počas dialógu
        unsafe { SendMessageW(hwnd, BFFM_SETSELECTIONW, 1, data) };
    }
    0
}

/// Výber priečinka sťahovania (dialóg Windows).
fn vyber_priecinok(hwnd: Hwnd, zaciatok: &Path) -> Option<PathBuf> {
    let titulok = w("Vyber priečinok, kam sa budú sťahovať filmy, seriály a relácie");
    let z = w(&zaciatok.display().to_string());
    let mut meno = vec![0u16; 260];
    let b = VyberPriecinkaW {
        vlastnik: hwnd,
        koren: std::ptr::null(),
        meno: meno.as_mut_ptr(),
        titulok: titulok.as_ptr(),
        priznaky: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
        spatne_volanie: Some(vyber_priecinka_init),
        data: z.as_ptr() as isize,
        obrazok: 0,
    };
    // SAFETY: štruktúra má rozloženie BROWSEINFOW; vrátený zoznam ID sa uvoľní cez CoTaskMemFree
    unsafe {
        let pidl = SHBrowseForFolderW(&b);
        if pidl.is_null() {
            return None;
        }
        let mut cesta = vec![0u16; 32768];
        let ok = SHGetPathFromIDListW(pidl, cesta.as_mut_ptr());
        CoTaskMemFree(pidl);
        (ok != 0).then(|| PathBuf::from(z_utf16(&cesta)))
    }
}

/// Žiadosti riadenia na okno – mimo požičania stavu (dialóg má vlastnú slučku správ).
fn vybav_ziadosti(hwnd: Hwnd) {
    while let Some(z) = s_stavom(|s| s.riadenie.vezmi_ziadost()).flatten() {
        match z {
            ZiadostOkna::UkazSubor(p) => ukaz_subor(hwnd, &p),
            ZiadostOkna::VyberPriecinok(p) => {
                if let Some(novy) = vyber_priecinok(hwnd, &p) {
                    s_stavom(|s| {
                        s.riadenie.vybrany_priecinok(novy);
                        po_zmene(s);
                    });
                }
            }
        }
    }
}

fn kreslenie(hwnd: Hwnd) {
    let mut ps =
        PaintStruct { hdc: 0, zmaz: 0, rc: Rect::default(), obnov: 0, prirastok: 0, rezerva: [0; 32] };
    // SAFETY: BeginPaint/EndPaint v páre na okne tohto vlákna; obraz žije počas SetDIBitsToDevice
    unsafe {
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut r = Rect::default();
        GetClientRect(hwnd, &mut r);
        let (sirka, vyska) = ((r.r - r.l).max(1) as usize, (r.b - r.t).max(1) as usize);
        s_stavom(|s| {
            let obraz = s.riadenie.obraz(sirka, vyska);
            let bmi = BitmapInfo {
                velkost: 40,
                sirka: sirka as i32,
                vyska: -(vyska as i32),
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
            // 0xRRGGBB v pamäti (little-endian) = B, G, R, 0 – presne 32-bitový DIB
            SetDIBitsToDevice(
                hdc,
                0,
                0,
                sirka as u32,
                vyska as u32,
                0,
                0,
                0,
                vyska as u32,
                obraz.as_ptr() as *const c_void,
                &bmi,
                0,
            );
        });
        EndPaint(hwnd, &ps);
    }
}

unsafe extern "system" fn wnd_proc(hwnd: Hwnd, m: u32, wp: usize, lp: isize) -> isize {
    let v = match m {
        WM_HOTOVE => {
            s_stavom(|s| {
                s.riadenie.spracuj();
                po_zmene(s);
            });
            0
        }
        WM_ACTIVATE => {
            // H476b: okno je aktívne – nové výbery z Večernice (bez časovača naprázdno)
            if wp & 0xFFFF != 0 {
                s_stavom(|s| {
                    s.riadenie.aktivovane();
                    po_zmene(s);
                });
            }
            // SAFETY: rovnaké parametre ako od systému (predvolené spracovanie – zameranie klávesnice)
            unsafe { DefWindowProcW(hwnd, m, wp, lp) }
        }
        WM_SIZE => {
            // SAFETY: platné okno
            unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            kreslenie(hwnd);
            0
        }
        WM_TIMER if wp == CASOVAC_POKOJA => {
            // SAFETY: časovač tohto okna
            unsafe { KillTimer(hwnd, CASOVAC_POKOJA) };
            s_stavom(|s| {
                s.pokoj = None;
                s.riadenie.pokoj();
                po_zmene(s);
            });
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let vk = wp as u32;
            // SAFETY: stav klávesu Ctrl tohto vlákna
            let ctrl = unsafe { GetKeyState(VK_CONTROL) } < 0;
            if vk == klavesy::VK_F11 {
                s_stavom(prepni_celu_obrazovku);
                return 0;
            }
            if m == WM_SYSKEYDOWN {
                // Alt+F4 a ponuka okna ostávajú systému
                // SAFETY: rovnaké parametre ako od systému
                return unsafe { DefWindowProcW(hwnd, m, wp, lp) };
            }
            let pise = s_stavom(|s| s.riadenie.pise()).unwrap_or(false);
            let klucy = if ctrl && vk == u32::from(b'V') && pise {
                schranka(hwnd).map(|t| klavesy::znaky_zo_schranky(&t)).unwrap_or_default()
            } else {
                klavesy::z_klavesu(vk, pise, ctrl)
            };
            s_stavom(|s| {
                for k in klucy {
                    s.riadenie.kluc(k);
                }
                po_zmene(s);
            });
            0
        }
        WM_CHAR => {
            // SAFETY: stav klávesu Ctrl tohto vlákna
            let ctrl = unsafe { GetKeyState(VK_CONTROL) } < 0;
            if let Some(k) = char::from_u32(wp as u32).and_then(klavesy::kluc_zo_znaku).filter(|_| !ctrl) {
                s_stavom(|s| {
                    s.riadenie.kluc(k);
                    po_zmene(s);
                });
            }
            0
        }
        WM_MOUSEMOVE | WM_LBUTTONDOWN => {
            let (x, y) = xy(lp);
            let (x, y) = (x as f32, y as f32);
            let mys = if m == WM_MOUSEMOVE { MysOkna::Pohyb { x, y } } else { MysOkna::Klik { x, y } };
            s_stavom(|s| {
                s.riadenie.mys(mys);
                po_zmene(s);
            });
            0
        }
        WM_MOUSEWHEEL => {
            let zarezy = ((wp >> 16) as u16 as i16) as i32 / 120;
            let mut bod = [xy(lp).0, xy(lp).1];
            // SAFETY: bod je pole dvoch i32 (POINT)
            unsafe { ScreenToClient(hwnd, &mut bod) };
            if zarezy != 0 {
                s_stavom(|s| {
                    s.riadenie.mys(MysOkna::Koliesko(-zarezy));
                    po_zmene(s);
                });
            }
            0
        }
        WM_DPICHANGED => {
            // SAFETY: lParam WM_DPICHANGED je ukazovateľ na navrhnutý obdĺžnik okna
            let r = unsafe { &*(lp as *const Rect) };
            unsafe { SetWindowPos(hwnd, 0, r.l, r.t, r.r - r.l, r.b - r.t, SWP_NOZORDER | SWP_NOACTIVATE) };
            0
        }
        WM_CLOSE => {
            // sťahovanie sa zastaví a zapíše stav – pokračuje sa pri ďalšom spustení
            s_stavom(|s| s.riadenie.pri_zatvoreni());
            // SAFETY: okno tohto vlákna
            unsafe { DestroyWindow(hwnd) };
            0
        }
        WM_DESTROY => {
            // SAFETY: koniec slučky správ
            unsafe { PostQuitMessage(0) };
            0
        }
        // SAFETY: rovnaké parametre ako od systému
        _ => unsafe { DefWindowProcW(hwnd, m, wp, lp) },
    };
    if !matches!(m, WM_PAINT | WM_DESTROY | WM_CLOSE) {
        vybav_ziadosti(hwnd);
    }
    v
}

/// Spustí okno nad prostredím (účet, priečinky); vráti kód ukončenia.
pub fn spusti(mut p: Prostredie) -> i32 {
    // SAFETY: vytvorenie triedy a okna, slučka správ v tomto vlákne; všetky reťazce žijú počas volaní
    unsafe {
        SetProcessDpiAwarenessContext(-4);
        // výber priečinka v novom vzhľade potrebuje COM v tomto vlákne
        CoInitializeEx(std::ptr::null(), 2);
        let inst = GetModuleHandleW(std::ptr::null());
        let trieda = w("Orchidea");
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
        let nazov = w("ORCHIDEA");
        let hwnd = CreateWindowExW(
            0,
            trieda.as_ptr(),
            nazov.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            SIRKA,
            VYSKA,
            0,
            0,
            inst,
            std::ptr::null_mut(),
        );
        if hwnd == 0 {
            return 1;
        }
        // vnútro okna 1280 × 720 bodov × mierka monitora (HiDPI)
        let dpi = GetDpiForWindow(hwnd);
        let mierka = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
        let mut r = Rect { l: 0, t: 0, r: (SIRKA as f32 * mierka) as i32, b: (VYSKA as f32 * mierka) as i32 };
        AdjustWindowRectEx(&mut r, WS_OVERLAPPEDWINDOW, 0, 0);
        SetWindowPos(hwnd, 0, 0, 0, r.r - r.l, r.b - r.t, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        // vlákna na pozadí zobudia okno správou (žiadny časovač)
        let ciel = hwnd;
        let zobud: crate::pracovnik::Zobud = Arc::new(move || {
            PostMessageW(ciel, WM_HOTOVE, 0, 0);
        });
        p.vyber_priecinka = true;
        let riadenie = Riadenie::nova(p, zobud);
        STAV.with(|s| {
            *s.borrow_mut() =
                Some(Stav { hwnd, riadenie, titulok: String::new(), cela_obrazovka: None, pokoj: None })
        });
        s_stavom(po_zmene);
        ShowWindow(hwnd, 5);
        UpdateWindow(hwnd);
        let mut msg = Msg::default();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        STAV.with(|s| s.borrow_mut().take());
        0
    }
}
