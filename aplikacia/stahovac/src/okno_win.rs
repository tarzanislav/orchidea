//! **Okno ORCHIDEA pre Windows** (H469, H486) – vlastné väzby na user32, gdi32, shell32, kernel32 a ole32
//! (`extern "system"`, žiadne cudzie knižnice), podľa vzoru okna Pohľadu (`pohlad/src/okno_win.rs`).
//!
//! **H486: klasická aplikácia Windows** – okno len prekladá správy myši a klávesnice (obrazové body, kódy
//! virtual-key) pre vrstvu PC riadenia ([`Riadenie::pc_mys`], [`Riadenie::pc_klaves`], [`Riadenie::pc_znak`]) a
//! ukazuje jej obraz v mierke monitora (`SetDIBitsToDevice`, HiDPI podľa `GetDpiForWindow`). Rozloženie, ciele
//! myši, rolovanie a polia na písanie sú v `riadenie::pc` so skúškami na Linuxe.
//!
//! **Chladné:** slučka `GetMessageW` spí, kým nepríde správa; kreslí sa len pri `WM_PAINT` po zmene. Vlákna na
//! pozadí (katalóg, sťahovanie) zobudia okno správou `WM_HOTOVE` (`PostMessageW`) – pokrok sťahovania najviac
//! 2× za sekundu. Jediný časovač je jednorazový (bublina nad prvkom).
//!
//! Myš: prejdenie zvýrazní, klik vyberie / stlačí (`SetCapture` počas držania), dvojklik (`CS_DBLCLKS`) otvorí,
//! pravé tlačidlo = ponuka, koliesko a Shift+koliesko (aj vodorovné koliesko) rolujú, kurzor ruka / textový
//! (`WM_SETCURSOR`), odchod myši z okna (`TrackMouseEvent`). Klávesnica: Tab, šípky, Enter, Esc, Ctrl+F, F5,
//! v poliach Ctrl+A/C/V/X (schránka `CF_UNICODETEXT`), F11 = celá obrazovka.

#![allow(unsafe_code)]

use crate::riadenie::pc::{Akcia, Fokus, KurzorPc, MysPc, geometria, vk};
use crate::riadenie::{Prostredie, Riadenie, ZiadostOkna};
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

/// MINMAXINFO (najmenšia veľkosť okna).
#[repr(C)]
struct MinMaxInfo {
    rezerva: [i32; 2],
    najvacsie: [i32; 2],
    poloha_najvacsieho: [i32; 2],
    najmensie_tahanim: [i32; 2],
    najvacsie_tahanim: [i32; 2],
}

/// TRACKMOUSEEVENT (odchod myši z okna).
#[repr(C)]
struct SledovanieMysi {
    velkost: u32,
    priznaky: u32,
    hwnd: Hwnd,
    cas: u32,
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
    fn SetCursor(kurzor: isize) -> isize;
    fn SetCapture(h: Hwnd) -> Hwnd;
    fn ReleaseCapture() -> i32;
    fn TrackMouseEvent(t: *mut SledovanieMysi) -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, h: isize) -> isize;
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
    fn GlobalAlloc(priznaky: u32, bajtov: usize) -> isize;
    fn GlobalFree(h: isize) -> isize;
    fn GetDiskFreeSpaceExW(
        cesta: *const u16,
        volne: *mut u64,
        celkom: *mut u64,
        volne_celkom: *mut u64,
    ) -> i32;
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
const WM_SETCURSOR: u32 = 0x0020;
const WM_GETMINMAXINFO: u32 = 0x0024;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_MOUSEHWHEEL: u32 = 0x020E;
const WM_MOUSELEAVE: u32 = 0x02A3;
const HTCLIENT: isize = 1;
const MK_SHIFT: usize = 0x0004;
const TME_LEAVE: u32 = 0x0002;
const CS_DBLCLKS: u32 = 0x0008;
const GMEM_MOVEABLE: u32 = 0x0002;
const IDC_IBEAM: usize = 32513;
const IDC_HAND: usize = 32649;
const VK_SHIFT: i32 = 0x10;
const VK_MENU: i32 = 0x12;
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
/// samotest v CI: kroky po 500 ms (klik do poľa, písanie, Tab, snímka)
const CASOVAC_SAMOTESTU: usize = 2;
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
    /// odchod myši z okna sa sleduje (TrackMouseEvent – jednorazovo, obnoví sa pri ďalšom pohybe)
    sledujem: bool,
    samotest: Option<Samotest>,
}

/// Samotest okna v CI (`--samotest <snímka.png>`): skutočné správy Windows cez slučku okna.
struct Samotest {
    snimka: PathBuf,
    krok: u32,
    kod: i32,
}

fn lparam_bodu(x: f32, y: f32) -> isize {
    (((y as i32 as isize) & 0xFFFF) << 16) | ((x as i32 as isize) & 0xFFFF)
}

/// Krok samotestu: 1 = klik myšou do poľa Server (prvé spustenie – formulár prihlásenia), 2 = písanie, Tab
/// a písanie do poľa Meno, 3 = kontrola polí, snímka do PNG a zatvorenie okna (heslo sa nepíše ani nevypisuje).
fn samotest_krok(hwnd: Hwnd) {
    let krok = s_stavom(|s| {
        s.samotest.as_mut().map(|t| {
            t.krok += 1;
            t.krok
        })
    });
    let Some(krok) = krok.flatten() else { return };
    let mierka = mierka_okna(hwnd);
    match krok {
        1 => {
            let pole =
                s_stavom(|s| s.riadenie.pc().and_then(|p| p.snimka().najdi(&Akcia::Pole(0)).map(|c| c.obd)));
            if let Some(o) = pole.flatten() {
                let lp = lparam_bodu((o.x + 20.0) * mierka, (o.y + o.h / 2.0) * mierka);
                // SAFETY: správy pre okno tohto vlákna (spracuje ich slučka správ)
                unsafe {
                    PostMessageW(hwnd, WM_MOUSEMOVE, 0, lp);
                    PostMessageW(hwnd, WM_LBUTTONDOWN, 1, lp);
                    PostMessageW(hwnd, WM_LBUTTONUP, 0, lp);
                }
            }
        }
        2 => {
            // SAFETY: správy pre okno tohto vlákna
            unsafe {
                for c in "http://a.b".chars() {
                    PostMessageW(hwnd, WM_CHAR, c as usize, 0);
                }
                PostMessageW(hwnd, WM_KEYDOWN, vk::TAB as usize, 0);
                for c in "meno".chars() {
                    PostMessageW(hwnd, WM_CHAR, c as usize, 0);
                }
            }
        }
        _ => {
            let mut r = Rect::default();
            // SAFETY: platné okno tohto vlákna
            unsafe { GetClientRect(hwnd, &mut r) };
            let (w, h) = ((r.r - r.l).max(1) as f32 / mierka, (r.b - r.t).max(1) as f32 / mierka);
            s_stavom(|s| {
                let polia = s.riadenie.pc().map(|p| p.polia_formulara()).unwrap_or_default();
                let fokus = s.riadenie.pc().map(|p| p.fokus());
                let server = polia.first().cloned().unwrap_or_default();
                let meno = polia.get(1).cloned().unwrap_or_default();
                println!("samotest: mierka {mierka}, server „{server}“, meno „{meno}“, fokus {fokus:?}");
                let ok = server == "http://a.b" && meno == "meno" && fokus == Some(Fokus::Formular(1));
                let snimka = s.samotest.as_ref().map(|t| t.snimka.clone());
                let png = snimka.is_some_and(|c| s.riadenie.pc_kresli(w, h, mierka).uloz_png(&c).is_ok());
                println!("samotest: {}", if ok && png { "ok" } else { "CHYBA" });
                if let Some(t) = s.samotest.as_mut() {
                    t.kod = if ok && png { 0 } else { 3 };
                }
            });
            // SAFETY: časovač a okno tohto vlákna
            unsafe {
                KillTimer(hwnd, CASOVAC_SAMOTESTU);
                DestroyWindow(hwnd);
            }
        }
    }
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

/// Text do schránky (Ctrl+C, Kopírovať názov).
fn nastav_schranku(hwnd: Hwnd, text: &str) {
    let t: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    // SAFETY: schránka sa otvorí a vždy zavrie; pamäť GlobalAlloc má presne dĺžku reťazca UTF-16 s nulou,
    // po úspešnom SetClipboardData patrí schránke (inak sa uvoľní)
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return;
        }
        EmptyClipboard();
        let h = GlobalAlloc(GMEM_MOVEABLE, t.len() * 2);
        if h != 0 {
            let p = GlobalLock(h) as *mut u16;
            if p.is_null() {
                GlobalFree(h);
            } else {
                std::ptr::copy_nonoverlapping(t.as_ptr(), p, t.len());
                GlobalUnlock(h);
                if SetClipboardData(CF_UNICODETEXT, h) == 0 {
                    GlobalFree(h);
                }
            }
        }
        CloseClipboard();
    }
}

/// Voľné miesto na disku priečinka (stavový riadok).
pub fn volne_miesto(cesta: &Path) -> Option<u64> {
    let c = w(&cesta.display().to_string());
    let (mut volne, mut celkom, mut volne_celkom) = (0u64, 0u64, 0u64);
    // SAFETY: cesta je UTF-16 zakončená nulou; výstupy sú platné ukazovatele na u64
    let ok = unsafe { GetDiskFreeSpaceExW(c.as_ptr(), &mut volne, &mut celkom, &mut volne_celkom) };
    (ok != 0).then_some(volne)
}

/// Systémový kurzor pre tvar z riadenia.
fn kurzor_systemu(k: KurzorPc) -> isize {
    let id = match k {
        KurzorPc::Sipka => IDC_ARROW,
        KurzorPc::Ruka => IDC_HAND,
        KurzorPc::Text => IDC_IBEAM,
    };
    // SAFETY: systémový kurzor (inštancia 0, číslo IDC_*)
    unsafe { LoadCursorW(0, id as *const u16) }
}

/// Mierka monitora okna (DPI / 96).
fn mierka_okna(hwnd: Hwnd) -> f32 {
    // SAFETY: platné okno tohto vlákna
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 }
}

/// Prieskumník s označeným súborom; priečinok (alebo priečinok súboru, ktorý už nie je) sa len otvorí.
pub fn ukaz_subor(hwnd: Hwnd, subor: &Path) {
    let otvor = w("open");
    // SAFETY: všetky reťazce sú UTF-16 zakončené nulou a žijú počas volania
    unsafe {
        if subor.is_dir() {
            let p = w(&subor.display().to_string());
            ShellExecuteW(hwnd, otvor.as_ptr(), p.as_ptr(), std::ptr::null(), std::ptr::null(), 1);
        } else if subor.exists() {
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

/// Otázka pri výbere priečinka sťahovania.
pub const KAM_STAHOVAT: &str = "Vyber priečinok, kam sa budú sťahovať filmy, seriály a relácie";

/// Otázka pri výbere priečinka s hudbou.
pub const KDE_JE_HUDBA: &str = "Vyber priečinok s hudbou. Súbory ostanú na mieste.";

/// Výber priečinka (dialóg Windows) s otázkou `nadpis`.
pub fn vyber_priecinok(hwnd: Hwnd, zaciatok: &Path, nadpis: &str) -> Option<PathBuf> {
    let titulok = w(nadpis);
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
            ZiadostOkna::Kopiruj(t) => nastav_schranku(hwnd, &t),
            ZiadostOkna::VyberPriecinok(p) => {
                if let Some(novy) = vyber_priecinok(hwnd, &p, KAM_STAHOVAT) {
                    s_stavom(|s| {
                        s.riadenie.vybrany_priecinok(novy);
                        po_zmene(s);
                    });
                }
            }
            // LÝRA je len v novom okne
            ZiadostOkna::VyberHudbu(_)
            | ZiadostOkna::Prehraj(_)
            | ZiadostOkna::ZmenaRadu
            | ZiadostOkna::ZvukHudby(..)
            | ZiadostOkna::Vizualizer(_) => {}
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
        let mierka = mierka_okna(hwnd);
        s_stavom(|s| {
            let obraz = s.riadenie.pc_obraz(sirka, vyska, mierka);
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
        WM_TIMER if wp == CASOVAC_SAMOTESTU => {
            samotest_krok(hwnd);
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
            let kod = wp as u32;
            if kod == vk::F11 {
                s_stavom(prepni_celu_obrazovku);
                return 0;
            }
            if m == WM_SYSKEYDOWN {
                // Alt+F4 a ponuka okna ostávajú systému
                // SAFETY: rovnaké parametre ako od systému
                return unsafe { DefWindowProcW(hwnd, m, wp, lp) };
            }
            // SAFETY: stav klávesov tohto vlákna; AltGr (Ctrl+Alt) nie je skratka Ctrl
            let (ctrl, shift) = unsafe {
                (GetKeyState(VK_CONTROL) < 0 && GetKeyState(VK_MENU) >= 0, GetKeyState(VK_SHIFT) < 0)
            };
            let pise = s_stavom(|s| s.riadenie.pc_pise()).unwrap_or(false);
            let vloz = if ctrl && kod == u32::from(b'V') && pise { schranka(hwnd) } else { None };
            s_stavom(|s| {
                match &vloz {
                    Some(t) => s.riadenie.pc_vloz(t),
                    None => s.riadenie.pc_klaves(kod, shift, ctrl),
                };
                po_zmene(s);
            });
            0
        }
        WM_CHAR => {
            // písmená do poľa (aj AltGr – @, €); riadiace znaky (Ctrl+písmeno, Backspace) rieši WM_KEYDOWN
            if let Some(c) = char::from_u32(wp as u32).filter(|c| !c.is_control()) {
                s_stavom(|s| {
                    s.riadenie.pc_znak(c);
                    po_zmene(s);
                });
            }
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = xy(lp);
            s_stavom(|s| {
                if !s.sledujem {
                    let mut t = SledovanieMysi {
                        velkost: std::mem::size_of::<SledovanieMysi>() as u32,
                        priznaky: TME_LEAVE,
                        hwnd: s.hwnd,
                        cas: 0,
                    };
                    // SAFETY: štruktúra TRACKMOUSEEVENT so správnou veľkosťou, okno tohto vlákna
                    s.sledujem = unsafe { TrackMouseEvent(&mut t) } != 0;
                }
                s.riadenie.pc_mys(MysPc::Pohyb { x: x as f32, y: y as f32 });
                // WM_SETCURSOR prišlo pred týmto pohybom – tvar podľa novej polohy hneď
                // SAFETY: systémový kurzor
                unsafe { SetCursor(kurzor_systemu(s.riadenie.pc_kurzor())) };
                po_zmene(s);
            });
            0
        }
        WM_MOUSELEAVE => {
            s_stavom(|s| {
                s.sledujem = false;
                s.riadenie.pc_mys(MysPc::Opustenie);
                po_zmene(s);
            });
            0
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let (x, y) = xy(lp);
            let (x, y) = (x as f32, y as f32);
            // SAFETY: okno tohto vlákna – ťahanie (posuvník, výber textu) aj mimo okna
            unsafe { SetCapture(hwnd) };
            let mys = if m == WM_LBUTTONDOWN {
                MysPc::Stlacenie { x, y, shift: wp & MK_SHIFT != 0 }
            } else {
                MysPc::Dvojklik { x, y }
            };
            s_stavom(|s| {
                s.riadenie.pc_mys(mys);
                po_zmene(s);
            });
            0
        }
        WM_LBUTTONUP => {
            // SAFETY: uvoľnenie zachytenia myši tohto vlákna
            unsafe { ReleaseCapture() };
            let (x, y) = xy(lp);
            s_stavom(|s| {
                s.riadenie.pc_mys(MysPc::Pustenie { x: x as f32, y: y as f32 });
                po_zmene(s);
            });
            0
        }
        WM_RBUTTONUP => {
            let (x, y) = xy(lp);
            s_stavom(|s| {
                s.riadenie.pc_mys(MysPc::Prave { x: x as f32, y: y as f32 });
                po_zmene(s);
            });
            0
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let delta = ((wp >> 16) as u16 as i16) as f32 / 120.0;
            let mut bod = [xy(lp).0, xy(lp).1];
            // SAFETY: bod je pole dvoch i32 (POINT)
            unsafe { ScreenToClient(hwnd, &mut bod) };
            // zvislé koliesko: kladné = od seba = hore; vodorovné: kladné = doprava
            let (zarezy, vodorovne) =
                if m == WM_MOUSEWHEEL { (-delta, wp & MK_SHIFT != 0) } else { (delta, true) };
            if zarezy != 0.0 {
                s_stavom(|s| {
                    s.riadenie.pc_mys(MysPc::Koliesko {
                        x: bod[0] as f32,
                        y: bod[1] as f32,
                        zarezy,
                        vodorovne,
                    });
                    po_zmene(s);
                });
            }
            0
        }
        WM_SETCURSOR if (lp & 0xFFFF) == HTCLIENT => {
            // v ploche okna tvar podľa prvku pod myšou (inak by Windows vrátil kurzor triedy – šípku)
            match s_stavom(|s| s.riadenie.pc_kurzor()) {
                Some(k) => {
                    // SAFETY: systémový kurzor
                    unsafe { SetCursor(kurzor_systemu(k)) };
                    1
                }
                // SAFETY: rovnaké parametre ako od systému
                None => unsafe { DefWindowProcW(hwnd, m, wp, lp) },
            }
        }
        WM_GETMINMAXINFO => {
            let mierka = mierka_okna(hwnd);
            let mut r = Rect {
                l: 0,
                t: 0,
                r: (geometria::NAJMENSIE.0 * mierka) as i32,
                b: (geometria::NAJMENSIE.1 * mierka) as i32,
            };
            // SAFETY: lParam WM_GETMINMAXINFO je ukazovateľ na MINMAXINFO platný počas správy
            unsafe {
                AdjustWindowRectEx(&mut r, WS_OVERLAPPEDWINDOW, 0, 0);
                let mm = &mut *(lp as *mut MinMaxInfo);
                mm.najmensie_tahanim = [r.r - r.l, r.b - r.t];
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
pub fn spusti(p: Prostredie) -> i32 {
    spusti_s(p, None)
}

/// Samotest okna (CI): otvorí okno, myšou klikne do poľa, napíše text, uloží snímku a zavrie sa; kód 0 = v poriadku.
pub fn samotest(p: Prostredie, snimka: &Path) -> i32 {
    spusti_s(p, Some(snimka.to_path_buf()))
}

fn spusti_s(mut p: Prostredie, samotest: Option<PathBuf>) -> i32 {
    // SAFETY: vytvorenie triedy a okna, slučka správ v tomto vlákne; všetky reťazce žijú počas volaní
    unsafe {
        SetProcessDpiAwarenessContext(-4);
        // výber priečinka v novom vzhľade potrebuje COM v tomto vlákne
        CoInitializeEx(std::ptr::null(), 2);
        let inst = GetModuleHandleW(std::ptr::null());
        let trieda = w("Orchidea");
        let wc = WndClassExW {
            cb_size: std::mem::size_of::<WndClassExW>() as u32,
            styl: CS_DBLCLKS,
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
        let mut riadenie = Riadenie::nova(p, zobud);
        // H486: klasická aplikácia Windows (myš, panel sekcií, polia) – nie obrazovky TV
        riadenie.zapni_pc(Some(volne_miesto));
        STAV.with(|s| {
            *s.borrow_mut() = Some(Stav {
                hwnd,
                riadenie,
                titulok: String::new(),
                cela_obrazovka: None,
                pokoj: None,
                sledujem: false,
                samotest: samotest.map(|snimka| Samotest { snimka, krok: 0, kod: 4 }),
            })
        });
        s_stavom(po_zmene);
        ShowWindow(hwnd, 5);
        UpdateWindow(hwnd);
        if s_stavom(|s| s.samotest.is_some()).unwrap_or(false) {
            SetTimer(hwnd, CASOVAC_SAMOTESTU, 500, std::ptr::null());
        }
        let mut msg = Msg::default();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let stav = STAV.with(|s| s.borrow_mut().take());
        stav.and_then(|s| s.samotest).map_or(0, |t| t.kod)
    }
}
