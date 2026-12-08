//! Okno zberača meraní pre Windows 11 – päť kariet: **Obrazy kariet a aktualizácie**, **Merania teraz**,
//! **Výsledky meraní**, **Grafy**, **Denník a štatistiky**. Nad kartami pás novej verzie zberača (R272:
//! „Nainštalovať teraz“), dole riadok stavu a prepínač vzhľadu **Tmavý / Svetlý**.
//!
//! Vzhľad (pripomienky vlastníka 29. 11.): tmavý (nočný) režim je predvolený, voľba sa uloží do nastavenia zberača
//! (`zberac.txt`, riadok `tema=tmava|svetla`). Farby sú z témy ORCHIDEE (modul `farby` – rovnaké ako na TV),
//! tmavý titulok okna cez DWM. Tabuľky kreslí Windows, farby a písmo bunky určuje okno (vlastné kreslenie
//! zoznamov a ich hlavičiek), karty, tlačidlá a prepínače kreslí okno samo. Každá krabička má svoju farbu
//! (prúžok na začiatku riadku, štvorček pri mene, farebná hlavička stĺpca), udalosti sú farebné: chyba červeno
//! a tučne, potvrdené a HOTOVÉ zeleno, inštalácia zberača modro, film A6 fialovo. Karta Grafy kreslí kresličom
//! ORCHIDEE do bitmapy (modul `grafy`).
//!
//! Krížik okno len skryje do oblasti oznámení (ikona pri hodinách); zberač beží ďalej vo vláknach. Ponuka ikony:
//! „Otvoriť okno“, „Ukončiť zberač…“ (s potvrdením). Spustenie po prihlásení (`--skryte`) – rovno do oblasti oznámení.
//! Obsah sa obnovuje sám každých 5 s, len kým je okno vidieť; súbory sa čítajú znova len pri zmene veľkosti alebo
//! času. Údaje pripravujú moduly `prehlad`, `farby` a `grafy` (čistá logika, skúšky na Linuxe) – okno ich len ukazuje.
//!
//! Vlastné väzby na user32, gdi32, comctl32, shell32, kernel32, dwmapi a uxtheme (prvky okna Windows – platforma)
//! podľa vzoru ORCHIDEA Zapisovača (`sklenik/sadic/src/okno.rs`). Okno nič nemaže a odosiela len jedno: tlačidlo
//! **Overiť** v okne služby sledovania pozretého (H17) sa na pokyn vlastníka spýta služby, či je token platný. V priečinku
//! MERANIA len číta – zapisuje len súbor spotreby limitu (`_spotreba-limitu.txt`, synchronizácia ho neprenáša)
//! a v priečinku nastavenia riadok `tema=` v `zberac.txt` a nastavenie služby sledovania pozretého
//! (`sledovanie-pozreteho.txt` – tlačidlo **Sledovanie pozretého…** dole a ponuka ikony).
//!
//! Kreslenie (WM_PAINT, WM_DRAWITEM, NM_CUSTOMDRAW, hlavičky) číta len stav vzhľadu `VZHLAD` a obraz grafu `GRAF`,
//! nikdy stav okna `STAV` – Windows posiela správy kreslenia aj počas obnovy obsahu (stav je vtedy požičaný).
//!
//! Skúška v CI: premenná `ZBERAC_SKUSKA_OKNA=<priečinok>` – okno prvého spustenia sa vyplní samo, potom sa prejdú
//! všetky karty aj grafy, vzhľad tmavý a svetlý, uloží sa spotreba, skúsi sa krížik a výsledok sa vypíše (`okno: ✅ …`).

#![allow(unsafe_code)]

use crate::farby::{self, Paleta, Styl, Ton, colorref};
use crate::grafy;
use crate::namaha;
use crate::prehlad::{self, Sledovany};
use orchidea_pismo::Farba;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Instant, SystemTime};

type Hwnd = isize;

#[allow(dead_code)]
#[repr(C)]
struct WndClassExW {
    velkost: u32,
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

#[allow(dead_code)]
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
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
struct Rect {
    l: i32,
    t: i32,
    r: i32,
    b: i32,
}

impl Rect {
    fn obsahuje(&self, x: i32, y: i32) -> bool {
        x >= self.l && x < self.r && y >= self.t && y < self.b
    }
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Bod {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Velkost {
    w: i32,
    h: i32,
}

#[allow(dead_code)]
#[repr(C)]
struct PaintStruct {
    hdc: isize,
    zmaz: i32,
    rc: Rect,
    obnov: i32,
    prirastok: i32,
    rezerva: [u8; 32],
}

impl PaintStruct {
    fn nova() -> PaintStruct {
        PaintStruct { hdc: 0, zmaz: 0, rc: Rect::default(), obnov: 0, prirastok: 0, rezerva: [0; 32] }
    }
}

#[allow(dead_code)]
#[repr(C)]
struct InitCommonControls {
    velkost: u32,
    triedy: u32,
}

#[allow(dead_code)]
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

impl BitmapInfo {
    /// 32-bitová bitmapa zhora nadol (body 0x00RRGGBB = poradie B, G, R v pamäti).
    fn rgb32(sirka: i32, vyska: i32) -> BitmapInfo {
        BitmapInfo {
            velkost: 40,
            sirka,
            vyska: -vyska,
            roviny: 1,
            bitov: 32,
            kompresia: 0,
            velkost_obrazu: 0,
            xppm: 0,
            yppm: 0,
            farieb: 0,
            dolezitych: 0,
            farby: [0],
        }
    }
}

#[allow(dead_code)]
#[repr(C)]
struct IconInfo {
    je_ikona: i32,
    x: u32,
    y: u32,
    maska: isize,
    farba: isize,
}

#[allow(dead_code)]
#[repr(C)]
#[derive(Default)]
struct Guid {
    a: u32,
    b: u16,
    c: u16,
    d: [u8; 8],
}

/// NOTIFYICONDATAW (Windows Vista a novšie, 976 B na x64).
#[allow(dead_code)]
#[repr(C)]
struct NotifyIconDataW {
    velkost: u32,
    hwnd: Hwnd,
    id: u32,
    priznaky: u32,
    sprava: u32,
    ikona: isize,
    tip: [u16; 128],
    stav: u32,
    maska_stavu: u32,
    info: [u16; 256],
    verzia: u32,
    nadpis_info: [u16; 64],
    priznaky_info: u32,
    guid: Guid,
    ikona_bubliny: isize,
}

#[allow(dead_code)]
#[repr(C)]
struct Nmhdr {
    od: Hwnd,
    id: usize,
    kod: u32,
}

/// NMCUSTOMDRAW.
#[allow(dead_code)]
#[repr(C)]
struct NmCustomDraw {
    hdr: Nmhdr,
    stadium: u32,
    hdc: isize,
    rc: Rect,
    polozka: usize,
    stav_polozky: u32,
    param: isize,
}

/// Začiatok NMLVCUSTOMDRAW (ďalšie polia okno nepoužíva).
#[allow(dead_code)]
#[repr(C)]
struct NmLvCustomDraw {
    nmcd: NmCustomDraw,
    farba_textu: u32,
    farba_pozadia: u32,
    podpolozka: i32,
}

/// NMLVGETINFOTIPW.
#[allow(dead_code)]
#[repr(C)]
struct NmLvGetInfoTip {
    hdr: Nmhdr,
    priznaky: u32,
    text: *mut u16,
    max: i32,
    polozka: i32,
    podpolozka: i32,
    param: isize,
}

/// Začiatok NMLVKEYDOWN (kláves hneď za NMHDR).
#[allow(dead_code)]
#[repr(C)]
struct NmLvKeyDown {
    hdr: Nmhdr,
    kluc: u16,
}

#[allow(dead_code)]
#[repr(C)]
struct DrawItemStruct {
    typ: u32,
    id: u32,
    polozka: u32,
    akcia: u32,
    stav: u32,
    hwnd: Hwnd,
    hdc: isize,
    rc: Rect,
    data: usize,
}

#[allow(dead_code)]
#[repr(C)]
struct MeasureItemStruct {
    typ: u32,
    id: u32,
    polozka: u32,
    sirka: u32,
    vyska: u32,
    data: usize,
}

#[allow(dead_code)]
#[repr(C)]
struct LvColumnW {
    maska: u32,
    fmt: i32,
    sirka: i32,
    text: *mut u16,
    max: i32,
    podpolozka: i32,
    obrazok: i32,
    poradie: i32,
    min: i32,
    predvolena: i32,
    idealna: i32,
}

#[allow(dead_code)]
#[repr(C)]
struct LvItemW {
    maska: u32,
    polozka: i32,
    podpolozka: i32,
    stav: u32,
    maska_stavu: u32,
    text: *mut u16,
    max: i32,
    obrazok: i32,
    param: isize,
    odsadenie: i32,
    skupina: i32,
    stlpcov: u32,
    stlpce: *mut u32,
    formaty: *mut i32,
    skupina2: i32,
}

#[allow(dead_code)]
#[repr(C)]
struct MinMaxInfo {
    rezerva: Bod,
    max_velkost: Bod,
    max_poloha: Bod,
    min_sledovanie: Bod,
    max_sledovanie: Bod,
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
    fn CallWindowProcW(povodna: isize, h: Hwnd, m: u32, w: usize, l: isize) -> isize;
    fn SetWindowLongPtrW(h: Hwnd, index: i32, hodnota: isize) -> isize;
    fn GetMessageW(msg: *mut Msg, h: Hwnd, od: u32, po: u32) -> i32;
    fn IsDialogMessageW(h: Hwnd, msg: *mut Msg) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn PostQuitMessage(kod: i32);
    fn SendMessageW(h: Hwnd, m: u32, w: usize, l: isize) -> isize;
    fn PostMessageW(h: Hwnd, m: u32, w: usize, l: isize) -> i32;
    fn ShowWindow(h: Hwnd, prikaz: i32) -> i32;
    fn IsWindowVisible(h: Hwnd) -> i32;
    fn IsIconic(h: Hwnd) -> i32;
    fn SetForegroundWindow(h: Hwnd) -> i32;
    fn AllowSetForegroundWindow(proces: u32) -> i32;
    fn DestroyWindow(h: Hwnd) -> i32;
    fn MessageBoxW(h: Hwnd, text: *const u16, nadpis: *const u16, typ: u32) -> i32;
    fn SetWindowTextW(h: Hwnd, text: *const u16) -> i32;
    fn GetWindowTextW(h: Hwnd, buf: *mut u16, max: i32) -> i32;
    fn GetWindowTextLengthW(h: Hwnd) -> i32;
    fn GetDlgItem(h: Hwnd, id: i32) -> Hwnd;
    fn GetDlgCtrlID(h: Hwnd) -> i32;
    fn GetParent(h: Hwnd) -> Hwnd;
    fn EnableWindow(h: Hwnd, zapni: i32) -> i32;
    fn LoadCursorW(inst: isize, meno: *const u16) -> isize;
    fn BeginPaint(h: Hwnd, ps: *mut PaintStruct) -> isize;
    fn EndPaint(h: Hwnd, ps: *const PaintStruct) -> i32;
    fn FillRect(hdc: isize, r: *const Rect, stetec: isize) -> i32;
    fn FrameRect(hdc: isize, r: *const Rect, stetec: isize) -> i32;
    fn DrawTextW(hdc: isize, text: *const u16, n: i32, r: *mut Rect, format: u32) -> i32;
    fn GetDC(h: Hwnd) -> isize;
    fn ReleaseDC(h: Hwnd, hdc: isize) -> i32;
    fn GetClientRect(h: Hwnd, r: *mut Rect) -> i32;
    fn InvalidateRect(h: Hwnd, r: *const Rect, zmaz: i32) -> i32;
    fn RedrawWindow(h: Hwnd, r: *const Rect, oblast: isize, priznaky: u32) -> i32;
    fn SetProcessDpiAwarenessContext(k: isize) -> i32;
    fn GetDpiForWindow(h: Hwnd) -> u32;
    fn GetDpiForSystem() -> u32;
    fn GetSystemMetricsForDpi(index: i32, dpi: u32) -> i32;
    fn AdjustWindowRectExForDpi(r: *mut Rect, styl: u32, menu: i32, ex: u32, dpi: u32) -> i32;
    fn SetWindowPos(h: Hwnd, za: Hwnd, x: i32, y: i32, w: i32, v: i32, priznaky: u32) -> i32;
    fn MoveWindow(h: Hwnd, x: i32, y: i32, w: i32, v: i32, prekresli: i32) -> i32;
    fn SetTimer(h: Hwnd, id: usize, ms: u32, f: *const c_void) -> usize;
    fn KillTimer(h: Hwnd, id: usize) -> i32;
    fn GetKeyState(kluc: i32) -> i16;
    fn FindWindowW(trieda: *const u16, nazov: *const u16) -> Hwnd;
    fn RegisterWindowMessageW(meno: *const u16) -> u32;
    fn CreatePopupMenu() -> isize;
    fn AppendMenuW(menu: isize, priznaky: u32, id: usize, text: *const u16) -> i32;
    fn SetMenuDefaultItem(menu: isize, polozka: u32, podla_polohy: u32) -> i32;
    fn TrackPopupMenu(
        menu: isize,
        priznaky: u32,
        x: i32,
        y: i32,
        rezerva: i32,
        h: Hwnd,
        r: *const Rect,
    ) -> i32;
    fn DestroyMenu(menu: isize) -> i32;
    fn GetCursorPos(b: *mut Bod) -> i32;
    fn CreateIconIndirect(i: *const IconInfo) -> isize;
    fn DestroyIcon(i: isize) -> i32;
    fn OpenClipboard(h: Hwnd) -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, h: isize) -> isize;
    fn CloseClipboard() -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateFontW(
        v: i32,
        s: i32,
        esc: i32,
        ori: i32,
        hrubka: i32,
        kurziva: u32,
        podciarknute: u32,
        preciarknute: u32,
        sada: u32,
        presnost: u32,
        orez: u32,
        kvalita: u32,
        rodina: u32,
        meno: *const u16,
    ) -> isize;
    fn DeleteObject(o: isize) -> i32;
    fn SelectObject(hdc: isize, o: isize) -> isize;
    fn CreateDIBSection(
        hdc: isize,
        bmi: *const BitmapInfo,
        pouzitie: u32,
        bity: *mut *mut c_void,
        sekcia: isize,
        posun: u32,
    ) -> isize;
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
    fn CreateBitmap(w: i32, h: i32, roviny: u32, bitov: u32, data: *const c_void) -> isize;
    fn CreateSolidBrush(farba: u32) -> isize;
    fn SetTextColor(hdc: isize, farba: u32) -> u32;
    fn SetBkColor(hdc: isize, farba: u32) -> u32;
    fn SetBkMode(hdc: isize, rezim: i32) -> i32;
    fn GetTextExtentPoint32W(hdc: isize, text: *const u16, n: i32, v: *mut Velkost) -> i32;
}

#[link(name = "comctl32")]
unsafe extern "system" {
    fn InitCommonControlsEx(i: *const InitCommonControls) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn Shell_NotifyIconW(sprava: u32, data: *const NotifyIconDataW) -> i32;
    fn ShellExecuteW(
        h: Hwnd,
        operacia: *const u16,
        subor: *const u16,
        parametre: *const u16,
        priecinok: *const u16,
        zobraz: i32,
    ) -> isize;
}

/// Dialóg „Uložiť ako“ (comdlg32, OPENFILENAMEW) – export zostáv (vlastník 29. 11.: export do PDF, Excelu, Wordu).
#[repr(C)]
struct OpenFileNameW {
    velkost: u32,
    vlastnik: Hwnd,
    instancia: isize,
    filter: *const u16,
    vlastny_filter: *mut u16,
    max_vlastny: u32,
    index_filtra: u32,
    subor: *mut u16,
    max_subor: u32,
    nazov_suboru: *mut u16,
    max_nazov: u32,
    pociatocny: *const u16,
    nadpis: *const u16,
    priznaky: u32,
    posun_suboru: u16,
    posun_pripony: u16,
    pripona: *const u16,
    data: isize,
    hak: *const std::ffi::c_void,
    sablona: *const u16,
    rezerva_ptr: *mut std::ffi::c_void,
    rezerva: u32,
    priznaky_ex: u32,
}

#[link(name = "comdlg32")]
unsafe extern "system" {
    fn GetSaveFileNameW(o: *mut OpenFileNameW) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(meno: *const u16) -> isize;
    fn GetStdHandle(ktory: u32) -> isize;
    fn SetStdHandle(ktory: u32, h: isize) -> i32;
    fn AttachConsole(proces: u32) -> i32;
    fn CreateFileW(
        meno: *const u16,
        pristup: u32,
        zdielanie: u32,
        sa: *mut c_void,
        vytvorenie: u32,
        priznaky: u32,
        vzor: isize,
    ) -> isize;
    fn GlobalAlloc(priznaky: u32, bajtov: usize) -> isize;
    fn GlobalLock(h: isize) -> *mut c_void;
    fn GlobalUnlock(h: isize) -> i32;
    fn GlobalFree(h: isize) -> isize;
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(h: Hwnd, atribut: u32, hodnota: *const c_void, velkost: u32) -> i32;
}

#[link(name = "uxtheme")]
unsafe extern "system" {
    fn SetWindowTheme(h: Hwnd, aplikacia: *const u16, zoznam: *const u16) -> i32;
}

// štýly a správy Windows
const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const WS_CAPTION: u32 = 0x00C0_0000;
const WS_SYSMENU: u32 = 0x0008_0000;
const WS_CLIPCHILDREN: u32 = 0x0200_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_TABSTOP: u32 = 0x0001_0000;
const WS_GROUP: u32 = 0x0002_0000;
const WS_VSCROLL: u32 = 0x0020_0000;
const WS_HSCROLL: u32 = 0x0010_0000;
const WS_EX_CLIENTEDGE: u32 = 0x200;
const WS_EX_CONTROLPARENT: u32 = 0x1_0000;
const ES_MULTILINE: u32 = 0x4;
const ES_AUTOVSCROLL: u32 = 0x40;
const ES_AUTOHSCROLL: u32 = 0x80;
const ES_READONLY: u32 = 0x800;
const ES_NUMBER: u32 = 0x2000;
const ES_PASSWORD: u32 = 0x20;
const SS_NOPREFIX: u32 = 0x80;
const SS_ENDELLIPSIS: u32 = 0x4000;
const SS_OWNERDRAW: u32 = 0xD;
const BS_DEFPUSHBUTTON: u32 = 0x1;
const BS_OWNERDRAW: u32 = 0xB;
const CBS_DROPDOWNLIST: u32 = 0x3;
const CBS_OWNERDRAWFIXED: u32 = 0x10;
const CBS_HASSTRINGS: u32 = 0x200;
const LVS_REPORT: u32 = 0x1;
const LVS_SINGLESEL: u32 = 0x4;
const LVS_SHOWSELALWAYS: u32 = 0x8;
const LVS_NOSORTHEADER: u32 = 0x8000;
const CW_USEDEFAULT: i32 = 0x8000_0000u32 as i32;
const WM_DESTROY: u32 = 0x2;
const WM_SIZE: u32 = 0x5;
const WM_SETREDRAW: u32 = 0xB;
const WM_PAINT: u32 = 0xF;
const WM_CLOSE: u32 = 0x10;
const WM_ERASEBKGND: u32 = 0x14;
const WM_GETMINMAXINFO: u32 = 0x24;
const WM_DRAWITEM: u32 = 0x2B;
const WM_MEASUREITEM: u32 = 0x2C;
const WM_SETFONT: u32 = 0x30;
const WM_NOTIFY: u32 = 0x4E;
const WM_CONTEXTMENU: u32 = 0x7B;
const WM_SETICON: u32 = 0x80;
const WM_KEYDOWN: u32 = 0x100;
const WM_COMMAND: u32 = 0x111;
const WM_TIMER: u32 = 0x113;
const WM_CTLCOLOREDIT: u32 = 0x133;
const WM_CTLCOLORLISTBOX: u32 = 0x134;
const WM_CTLCOLORSTATIC: u32 = 0x138;
const WM_LBUTTONDOWN: u32 = 0x201;
const WM_LBUTTONUP: u32 = 0x202;
const WM_LBUTTONDBLCLK: u32 = 0x203;
const WM_RBUTTONUP: u32 = 0x205;
const WM_DPICHANGED: u32 = 0x2E0;
const WM_APP: u32 = 0x8000;
/// Správa od ikony v oblasti oznámení.
const WM_IKONA: u32 = WM_APP + 1;
/// Druhé spustenie zberača: ukáž okno.
const WM_UKAZ: u32 = WM_APP + 2;
/// Skúška okna v CI.
const WM_SKUSKA: u32 = WM_APP + 3;
/// Nakresliť graf znova (zmena veľkosti, údajov, vzhľadu).
const WM_GRAF: u32 = WM_APP + 4;
/// H17: výsledok tlačidla Overiť z vlákna (WPARAM = `sledovanie::Overenie::cislo`)
const WM_OVERENE: u32 = WM_APP + 5;
const EM_LIMITTEXT: u32 = 0xC5;
const EM_SETCUEBANNER: u32 = 0x1501;
const EN_CHANGE: usize = 0x300;
const BN_DOUBLECLICKED: usize = 5;
const CB_ADDSTRING: u32 = 0x143;
const CB_GETCURSEL: u32 = 0x147;
const CB_RESETCONTENT: u32 = 0x14B;
const CB_SETCURSEL: u32 = 0x14E;
const LVM_GETBKCOLOR: u32 = 0x1000;
const LVM_SETBKCOLOR: u32 = 0x1001;
const LVM_GETITEMCOUNT: u32 = 0x1004;
const LVM_DELETEALLITEMS: u32 = 0x1009;
const LVM_GETNEXTITEM: u32 = 0x100C;
const LVM_GETITEMRECT: u32 = 0x100E;
const LVM_ENSUREVISIBLE: u32 = 0x1013;
const LVM_DELETECOLUMN: u32 = 0x101C;
const LVM_SETCOLUMNWIDTH: u32 = 0x101E;
const LVM_GETHEADER: u32 = 0x101F;
const LVM_SETTEXTCOLOR: u32 = 0x1024;
const LVM_SETTEXTBKCOLOR: u32 = 0x1026;
const LVM_SETITEMSTATE: u32 = 0x102B;
const LVM_GETITEMSTATE: u32 = 0x102C;
const LVM_SETEXTENDEDLISTVIEWSTYLE: u32 = 0x1036;
const LVM_INSERTITEMW: u32 = 0x104D;
const LVM_INSERTCOLUMNW: u32 = 0x1061;
const LVM_GETITEMTEXTW: u32 = 0x1073;
const LVM_SETITEMTEXTW: u32 = 0x1074;
const LVIF_TEXT: u32 = 0x1;
const LVIF_STATE: u32 = 0x8;
const LVIS_SELECTED: u32 = 0x2;
const LVNI_SELECTED: usize = 0x2;
const LVCF_FMT: u32 = 0x1;
const LVCF_WIDTH: u32 = 0x2;
const LVCF_TEXT: u32 = 0x4;
const LVCF_SUBITEM: u32 = 0x8;
const LVS_EX_FULLROWSELECT: isize = 0x20;
const LVS_EX_INFOTIP: isize = 0x400;
const LVS_EX_LABELTIP: isize = 0x4000;
const LVS_EX_DOUBLEBUFFER: isize = 0x1_0000;
const LVIR_BOUNDS: i32 = 0;
const HDM_GETITEMCOUNT: u32 = 0x1200;
const HDM_GETITEMRECT: u32 = 0x1207;
const NM_DBLCLK: u32 = -3i32 as u32;
const NM_CUSTOMDRAW: u32 = -12i32 as u32;
const LVN_KEYDOWN: u32 = -155i32 as u32;
const LVN_GETINFOTIPW: u32 = -158i32 as u32;
const CDDS_PREPAINT: u32 = 0x1;
const CDDS_ITEMPREPAINT: u32 = 0x1_0001;
const CDDS_ITEMPOSTPAINT: u32 = 0x1_0002;
const CDDS_SUBITEM: u32 = 0x2_0000;
const CDRF_DODEFAULT: isize = 0;
const CDRF_NEWFONT: isize = 0x2;
const CDRF_NOTIFYPOSTPAINT: isize = 0x10;
const CDRF_NOTIFYITEMDRAW: isize = 0x20;
const CDRF_NOTIFYSUBITEMDRAW: isize = 0x20;
const CDIS_SELECTED: u32 = 0x1;
const CDIS_FOCUS: u32 = 0x10;
const ODT_COMBOBOX: u32 = 3;
const ODT_BUTTON: u32 = 4;
const ODT_STATIC: u32 = 5;
const ODS_SELECTED: u32 = 0x1;
const ODS_DISABLED: u32 = 0x4;
const ODS_FOCUS: u32 = 0x10;
const DT_CENTER: u32 = 0x1;
const DT_VCENTER: u32 = 0x4;
const DT_SINGLELINE: u32 = 0x20;
const DT_NOPREFIX: u32 = 0x800;
const DT_END_ELLIPSIS: u32 = 0x8000;
const RDW_INVALIDATE: u32 = 0x1;
const RDW_ERASE: u32 = 0x4;
const RDW_ALLCHILDREN: u32 = 0x80;
const RDW_FRAME: u32 = 0x400;
const GWLP_WNDPROC: i32 = -4;
const CF_UNICODETEXT: u32 = 13;
const GMEM_MOVEABLE: u32 = 0x2;
const VK_TAB: usize = 0x9;
const VK_SHIFT: i32 = 0x10;
const VK_CONTROL: i32 = 0x11;
const VK_PRIOR: usize = 0x21;
const VK_NEXT: usize = 0x22;
/// DWMWA_USE_IMMERSIVE_DARK_MODE (Windows 10 20H1 a novšie; staršie 19).
const DWMWA_TMAVY_TITULOK: u32 = 20;
const NIM_ADD: u32 = 0;
const NIM_MODIFY: u32 = 1;
const NIM_DELETE: u32 = 2;
const NIF_MESSAGE: u32 = 0x1;
const NIF_ICON: u32 = 0x2;
const NIF_TIP: u32 = 0x4;
const NIF_INFO: u32 = 0x10;
const NIIF_INFO: u32 = 0x1;
const TPM_RIGHTBUTTON: u32 = 0x2;
const TPM_NONOTIFY: u32 = 0x80;
const TPM_RETURNCMD: u32 = 0x100;
const MF_STRING: u32 = 0x0;
const MF_SEPARATOR: u32 = 0x800;
const SW_HIDE: i32 = 0;
const SW_SHOW: i32 = 5;
const SW_RESTORE: i32 = 9;
const SW_SHOWNORMAL: i32 = 1;
const SWP_NOZORDER: u32 = 0x4;
const SWP_NOACTIVATE: u32 = 0x10;
const MB_OK: u32 = 0x0;
const MB_YESNO: u32 = 0x4;
const MB_ICONERROR: u32 = 0x10;
const MB_ICONWARNING: u32 = 0x30;
const MB_DEFBUTTON2: u32 = 0x100;
const MB_SETFOREGROUND: u32 = 0x1_0000;
const IDOK: i32 = 1;
const IDCANCEL: i32 = 2;
const IDYES: i32 = 6;
const COLOR_WINDOW: i32 = 5;
const SM_CXICON: i32 = 11;
const SM_CXSMICON: i32 = 49;

// prvky okna – stále viditeľné
const ID_PAS_TEXT: i32 = 101;
const ID_PAS_RADA: i32 = 102;
const ID_PAS_TLACIDLO: i32 = 103;
const ID_STAV: i32 = 104;
const ID_TEMA_TMAVA: i32 = 106;
const ID_TEMA_SVETLA: i32 = 107;
const ID_EXPORT: i32 = 108;
/// H17: okno služby sledovania pozretého
const ID_SLEDOVANIE: i32 = 109;
// karta 1 – Obrazy kariet a aktualizácie
const ID_K1_NADPIS: i32 = 110;
const ID_K1_KARTY: i32 = 111;
const ID_K1_NADPIS2: i32 = 112;
const ID_K1_TERAZ: i32 = 113;
const ID_K1_AKT: i32 = 114;
// karta 2 – Merania teraz
const ID_K2_NADPIS: i32 = 120;
const ID_K2_MERANIA: i32 = 121;
// karta 3 – Výsledky meraní
const ID_K3_NADPIS: i32 = 130;
const ID_K3_VYSLEDKY: i32 = 131;
const ID_K3_POPIS: i32 = 132;
const ID_K3_VYBER: i32 = 133;
const ID_K3_OTVOR: i32 = 134;
const ID_K3_NADPIS2: i32 = 135;
const ID_K3_HLASENIA: i32 = 136;
const ID_K3_POZNAMKA: i32 = 137;
// karta Denník a štatistiky
const ID_K4_ZBERAC: i32 = 140;
const ID_K4_SERVER: i32 = 141;
const ID_K4_HLADAJ_POPIS: i32 = 142;
const ID_K4_HLADAJ: i32 = 143;
const ID_K4_DENNIK: i32 = 144;
const ID_K4_NADPIS_STAT: i32 = 145;
const ID_K4_STAT: i32 = 146;
const ID_K4_DNES: i32 = 147;
const ID_K4_NADPIS_SP: i32 = 148;
const ID_K4_SP_POPIS: i32 = 149;
const ID_K4_SP_POLE: i32 = 150;
const ID_K4_SP_PERCENTO: i32 = 151;
const ID_K4_SP_ULOZ: i32 = 152;
const ID_K4_SP_ZOZNAM: i32 = 153;
// karta 4 – Grafy: prepínače (161 + poradie v `grafy::DRUHY`) a plocha grafu
const ID_K5_DRUH: i32 = 161;
const ID_K5_GRAF: i32 = 170;
// karta Server zberača: zhrnutie, námaha činností, súvislosti, graf 24 h
const ID_K6_NADPIS: i32 = 180;
const ID_K6_ZHRNUTIE: i32 = 181;
const ID_K6_NADPIS_NAM: i32 = 182;
const ID_K6_NAMAHA: i32 = 183;
const ID_K6_NADPIS_SUV: i32 = 184;
const ID_K6_SUVIS: i32 = 185;
const ID_K6_GRAF: i32 = 186;
// karta Prehľad (R276 – vlastník 29. 11.: počasie, dátum, čas, súhrn čo sa urobilo a čo sa chystá)
const ID_K0_DATUM: i32 = 200;
const ID_K0_NADPIS_POC: i32 = 201;
const ID_K0_POCASIE: i32 = 202;
const ID_K0_ZDROJ: i32 = 203;
const ID_K0_NADPIS_DNES: i32 = 204;
const ID_K0_DNES: i32 = 205;
const ID_K0_NADPIS_PLAN: i32 = 206;
const ID_K0_PLAN: i32 = 207;
// H91: ako krabičky naozaj bežia (posledné prehrávanie, rýchlosť, stav – modul `beh`)
const ID_K0_NADPIS_BEH: i32 = 208;
const ID_K0_BEH: i32 = 209;
// ponuka ikony
const PONUKA_OTVOR: i32 = 1;
const PONUKA_KONIEC: i32 = 2;
const PONUKA_SLEDOVANIE: i32 = 3;
// H17: prvky okna služby sledovania pozretého
const ID_SL_INFO: i32 = 30;
const ID_SL_ADRESA_POPIS: i32 = 31;
const ID_SL_ADRESA: i32 = 32;
const ID_SL_TOKEN_POPIS: i32 = 33;
const ID_SL_TOKEN: i32 = 34;
const ID_SL_STAV: i32 = 35;
const ID_SL_OVERIT: i32 = 36;
const ID_SL_ODOBRAT: i32 = 37;
// H64: kľúč TMDB (nepovinný) – menšie plagáty v CZ/SK/EN na krabičkách
const ID_SL_TMDB_POPIS: i32 = 38;
const ID_SL_TMDB: i32 = 39;

/// Prvky kariet (skrývajú sa podľa vybranej karty).
const PRVKY_KARIET: [i32; 52] = [
    ID_K0_DATUM,
    ID_K0_NADPIS_POC,
    ID_K0_POCASIE,
    ID_K0_ZDROJ,
    ID_K0_NADPIS_DNES,
    ID_K0_DNES,
    ID_K0_NADPIS_PLAN,
    ID_K0_PLAN,
    ID_K0_NADPIS_BEH,
    ID_K0_BEH,
    ID_K1_NADPIS,
    ID_K1_KARTY,
    ID_K1_NADPIS2,
    ID_K1_TERAZ,
    ID_K1_AKT,
    ID_K2_NADPIS,
    ID_K2_MERANIA,
    ID_K3_NADPIS,
    ID_K3_VYSLEDKY,
    ID_K3_POPIS,
    ID_K3_VYBER,
    ID_K3_OTVOR,
    ID_K3_NADPIS2,
    ID_K3_HLASENIA,
    ID_K3_POZNAMKA,
    ID_K4_ZBERAC,
    ID_K4_SERVER,
    ID_K4_HLADAJ_POPIS,
    ID_K4_HLADAJ,
    ID_K4_DENNIK,
    ID_K4_NADPIS_STAT,
    ID_K4_STAT,
    ID_K4_DNES,
    ID_K4_NADPIS_SP,
    ID_K4_SP_POPIS,
    ID_K4_SP_POLE,
    ID_K4_SP_PERCENTO,
    ID_K4_SP_ULOZ,
    ID_K4_SP_ZOZNAM,
    ID_K5_DRUH,
    ID_K5_DRUH + 1,
    ID_K5_DRUH + 2,
    ID_K5_DRUH + 3,
    ID_K5_DRUH + 4,
    ID_K5_GRAF,
    ID_K6_NADPIS,
    ID_K6_ZHRNUTIE,
    ID_K6_NADPIS_NAM,
    ID_K6_NAMAHA,
    ID_K6_NADPIS_SUV,
    ID_K6_SUVIS,
    ID_K6_GRAF,
];

/// Zoznamy (ListView) okna.
const ZOZNAMY: [i32; 10] = [
    ID_K0_POCASIE,
    ID_K0_DNES,
    ID_K0_BEH,
    ID_K1_KARTY,
    ID_K1_AKT,
    ID_K2_MERANIA,
    ID_K3_VYSLEDKY,
    ID_K3_HLASENIA,
    ID_K4_DENNIK,
    ID_K4_STAT,
];

/// Prvky s rámikom, ktorý kreslí okno (zoznamy, polia, graf).
const S_RAMIKOM: [i32; 17] = [
    ID_K0_POCASIE,
    ID_K0_DNES,
    ID_K0_BEH,
    ID_K1_KARTY,
    ID_K1_AKT,
    ID_K2_MERANIA,
    ID_K3_VYSLEDKY,
    ID_K3_HLASENIA,
    ID_K4_DENNIK,
    ID_K4_STAT,
    ID_K4_HLADAJ,
    ID_K4_SP_POLE,
    ID_K4_SP_ZOZNAM,
    ID_K5_GRAF,
    ID_K6_NAMAHA,
    ID_K6_SUVIS,
    ID_K6_GRAF,
];

/// Názvy kariet.
const KARTY: [&str; 7] = [
    "Prehľad",
    "Obrazy kariet a aktualizácie",
    "Merania teraz",
    "Výsledky meraní",
    "Grafy",
    "Server zberača",
    "Denník a štatistiky",
];
const KARTA_PREHLAD: usize = 0;
const KARTA_OBRAZY: usize = 1;
const KARTA_MERANIA: usize = 2;
const KARTA_VYSLEDKY: usize = 3;
const KARTA_GRAFY: usize = 4;
const KARTA_SERVER: usize = 5;
const KARTA_DENNIK: usize = 6;

/// Trieda hlavného okna (podľa nej druhé spustenie nájde bežiaci zberač).
const TRIEDA: &str = "OrchideaZberacOkno";
const TRIEDA_PRIECINKA: &str = "OrchideaZberacPriecinok";
const TRIEDA_SLEDOVANIA: &str = "OrchideaZberacSledovanie";
const TRIEDA_GRAFU: &str = "OrchideaZberacGraf";
const NAZOV_SPRAV: &str = "ORCHIDEA – zberač meraní";

/// Písma okna (index do `Vzhlad::fonty`).
const F_BEZNE: usize = 0;
const F_TUCNE: usize = 1;
const F_KURZIVA: usize = 2;
const F_TUCNA_KURZIVA: usize = 3;
const F_PEVNE: usize = 4;

fn karta_prvku(id: i32) -> Option<usize> {
    match id {
        200..=209 => Some(KARTA_PREHLAD),
        110..=119 => Some(KARTA_OBRAZY),
        120..=129 => Some(KARTA_MERANIA),
        130..=139 => Some(KARTA_VYSLEDKY),
        160..=179 => Some(KARTA_GRAFY),
        180..=199 => Some(KARTA_SERVER),
        140..=159 => Some(KARTA_DENNIK),
        _ => None,
    }
}

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn skaluj(v: i32, dpi: u32) -> i32 {
    (v as i64 * dpi as i64 / 96) as i32
}

/// Údaje pre okno z `main.rs`.
pub struct Udaje {
    /// Priečinok MERANIA.
    pub koren: PathBuf,
    /// Nadpis okna („ORCHIDEA – zberač meraní · verzia …“).
    pub nazov: String,
    pub zberac: Arc<crate::siet::Zberac>,
    /// Spustené po prihlásení – len ikona v oblasti oznámení.
    pub skryte: bool,
}

/// Veľkosť a čas zmeny súboru.
type Znamka = Option<(u64, SystemTime)>;

/// Nakreslený graf: veľkosť plochy, pre ktorú je nakreslený, a obraz.
type ObrazGrafu = ((i32, i32), orchidea_pismo::Platno);

/// Riadok denníka pre ľudí: čas, text („NN Názov“ namiesto MAC), krabička.
type RiadokDennika = (String, String, Option<u32>);

/// Obsah jedného zoznamu: texty buniek, ich vzhľad, krabička riadku (prúžok) a tip riadku.
#[derive(Debug, Clone, Default, PartialEq)]
struct Tabulka {
    riadky: Vec<Vec<String>>,
    styly: Vec<Vec<Styl>>,
    zariadenia: Vec<Option<u32>>,
    tipy: Vec<String>,
}

impl Tabulka {
    fn pridaj(&mut self, bunky: Vec<String>, styly: Vec<Styl>, zariadenie: Option<u32>, tip: String) {
        self.riadky.push(bunky);
        self.styly.push(styly);
        self.zariadenia.push(zariadenie);
        self.tipy.push(tip);
    }
}

struct Stav {
    hwnd: Hwnd,
    u: Udaje,
    dpi: u32,
    ikony: (isize, isize),
    karta: usize,
    /// Pás novej verzie: (verzia, stav inštalácie, kedy sa nainštaluje sama – H25).
    pas: Option<(String, Option<String>, Option<String>)>,
    v_oblasti: bool,
    bublina: bool,
    /// R272: ikona odobratá pred inštaláciou novej verzie (proces sa o chvíľu zavrie) – kedy.
    ikona_pred_instalaciou: Option<Instant>,
    /// Ikona sa po neúspešnej výmene vrátila – v tomto behu sa už neodoberá (neblikala by).
    ikona_vratena: bool,
    zoznamy: HashMap<i32, Tabulka>,
    stlpce: HashMap<i32, Vec<(String, i32)>>,
    texty: HashMap<i32, String>,
    zapisane: Sledovany,
    dennik_zberaca: Sledovany,
    dennik_servera: Sledovany,
    prehlad: Sledovany,
    prehlad_servera: Sledovany,
    verzie: Sledovany,
    /// Udalosti aktualizácií (`None` – denník sa zmenil, prepočítať).
    akt: Option<Vec<prehlad::Aktualizacia>>,
    /// Denník pre ľudí (`None` – zmenil sa): (denník servera?, riadky).
    dennik: Option<(bool, Vec<RiadokDennika>)>,
    dennik_servera_vybrany: bool,
    /// Ukazovatele záznamov podľa súboru (prepočítajú sa len pri zmene veľkosti alebo času).
    zaznamy: HashMap<PathBuf, (Znamka, Vec<String>)>,
    /// Rozbor záznamov pre grafy (podľa súboru).
    rozbory: HashMap<PathBuf, (Znamka, prehlad::RozborZaznamu)>,
    merania_cesty: Vec<PathBuf>,
    zaznamy_k3: Vec<(String, PathBuf)>,
    statistika_cas: Option<Instant>,
    grafy_cas: Option<Instant>,
    grafy: grafy::Udaje,
    graf: grafy::Druh,
    /// Karta Server zberača: súbory dohľadu (podľa súboru), rozbor, kedy naposledy.
    server_subory: HashMap<PathBuf, (Znamka, Vec<namaha::Minuta>)>,
    server: namaha::Rozbor,
    server_cas: Option<Instant>,
    /// Prehľad: posledné načítanie štatistík a počasia (raz za minútu – čítajú priečinky).
    prehlad_cas: Option<Instant>,
    /// Tmavý vzhľad (predvolený).
    tmava: bool,
    /// Výsledok nastavenia tmavého titulku (HRESULT, 0 = áno).
    titulok: i32,
    zaciatok_s: u64,
    skuska: bool,
}

/// Čo potrebuje kreslenie – mimo stavu okna (kreslí sa aj vtedy, keď je stav okna požičaný).
#[derive(Debug)]
struct Vzhlad {
    p: Paleta,
    dpi: u32,
    stetce: HashMap<Farba, isize>,
    fonty: [isize; 5],
    karta: usize,
    /// Plochy záložiek kariet (na kliknutie a kreslenie).
    karty: Vec<Rect>,
    /// Výška pásu novej verzie (0 – pás nie je).
    pas: i32,
    /// Pás kariet.
    pas_kariet: Rect,
    /// Zapnuté prepínače (vlastné kreslenie).
    zapnute: HashSet<i32>,
    zoznamy: HashMap<i32, StylZoznamu>,
    /// Karta 1: krabičky teraz (číslo, „NN Názov – verzia“).
    cipy: Vec<(Option<u32>, String)>,
    /// Karta 3: položky výberu krabičky.
    combo: Vec<(Option<u32>, String)>,
    /// Prvky s rámikom a ich poloha (rámik kreslí okno).
    ramiky: Vec<(i32, Rect)>,
}

/// Vzhľad jedného zoznamu pre kreslenie.
#[derive(Debug, Clone, Default)]
struct StylZoznamu {
    styly: Vec<Vec<Styl>>,
    riadky: Vec<Option<u32>>,
    /// krabička stĺpca (farebná hlavička a jemné podfarbenie)
    stlpce: Vec<Option<u32>>,
    hlavicky: Vec<String>,
    tipy: Vec<String>,
}

impl Vzhlad {
    fn novy(tmava: bool) -> Vzhlad {
        Vzhlad {
            p: farby::paleta(tmava),
            dpi: 96,
            stetce: HashMap::new(),
            fonty: [0; 5],
            karta: 0,
            karty: Vec::new(),
            pas: 0,
            pas_kariet: Rect::default(),
            zapnute: HashSet::new(),
            zoznamy: HashMap::new(),
            cipy: Vec::new(),
            combo: Vec::new(),
            ramiky: Vec::new(),
        }
    }

    /// Štetec farby (vytvorí sa raz, žije do zmeny vzhľadu).
    fn stetec(&mut self, f: Farba) -> isize {
        // SAFETY: CreateSolidBrush nemá predpoklady; štetec zmažeme pri zmene vzhľadu alebo na konci.
        *self.stetce.entry(f).or_insert_with(|| unsafe { CreateSolidBrush(colorref(f)) })
    }

    fn zmaz_stetce(&mut self) {
        for (_, s) in self.stetce.drain() {
            // SAFETY: štetec sme vytvorili my; prvky si ho pri ďalšom kreslení vyžiadajú znova.
            unsafe { DeleteObject(s) };
        }
    }

    fn k(&self, v: i32) -> i32 {
        skaluj(v, self.dpi)
    }
}

thread_local! {
    static STAV: RefCell<Option<Stav>> = const { RefCell::new(None) };
    static VYSLEDOK_PRIECINKA: Cell<Option<Option<String>>> = const { Cell::new(None) };
    /// H17: otvorené okno služby sledovania pozretého (0 = žiadne) a či ho zavrel vlastník
    static SLEDOVANIE_OKNO: Cell<Hwnd> = const { Cell::new(0) };
    static SLEDOVANIE_ZAVRETE: Cell<bool> = const { Cell::new(false) };
    static VZHLAD: RefCell<Vzhlad> = RefCell::new(Vzhlad::novy(true));
    /// Nakreslené grafy podľa prvku: (veľkosť plochy, pre ktorú je nakreslený, obraz).
    static GRAF: RefCell<HashMap<i32, ObrazGrafu>> = RefCell::new(HashMap::new());
    /// Pôvodné procedúry hlavičiek zoznamov (vlastné kreslenie hlavičky): hlavička → (procedúra, zoznam).
    static HLAVICKY: RefCell<HashMap<Hwnd, (isize, i32)>> = RefCell::new(HashMap::new());
}

/// Správa „TaskbarCreated“ (čítajú sa pri kreslení bez požičania stavu okna).
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
/// Žiadosť o nakreslenie grafu už čaká vo fronte správ.
static GRAF_CAKA: AtomicBool = AtomicBool::new(false);

fn s_stavom<T>(f: impl FnOnce(&mut Stav) -> T) -> Option<T> {
    STAV.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(f)))
}

/// Stav vzhľadu – vnútri sa nesmie volať nič, čo posiela správy oknám.
fn s_vzhladom<T>(f: impl FnOnce(&mut Vzhlad) -> T) -> Option<T> {
    VZHLAD.with(|v| v.try_borrow_mut().ok().map(|mut v| f(&mut v)))
}

fn paleta() -> Paleta {
    s_vzhladom(|v| v.p).unwrap_or_else(|| farby::paleta(true))
}

fn prvok(hwnd: Hwnd, id: i32) -> Hwnd {
    // SAFETY: obyčajné volanie Win32 s platným oknom.
    unsafe { GetDlgItem(hwnd, id) }
}

fn posli(h: Hwnd, m: u32, wp: usize, lp: isize) -> isize {
    // SAFETY: správa nášmu prvku; ukazovatele v lp (ak sú) žijú počas volania – zaručuje volajúci.
    unsafe { SendMessageW(h, m, wp, lp) }
}

fn nastav_text(h: Hwnd, t: &str) {
    let t = w(t);
    // SAFETY: t je reťazec ukončený nulou, žije počas volania.
    unsafe { SetWindowTextW(h, t.as_ptr()) };
}

fn text(h: Hwnd) -> String {
    // SAFETY: vyrovnávacia pamäť má dĺžku, ktorú Windows vráti, plus nulu.
    unsafe {
        let n = GetWindowTextLengthW(h).max(0) as usize;
        let mut buf = vec![0u16; n + 1];
        let m = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
        String::from_utf16_lossy(&buf[..m])
    }
}

fn sprava(hwnd: Hwnd, text: &str, typ: u32) -> i32 {
    // H25: kým je otázka otvorená, zberač sa sám neaktualizuje
    let _dialog = crate::aktualizacia::OtvorenyDialog::novy();
    let (t, n) = (w(text), w(NAZOV_SPRAV));
    // SAFETY: reťazce sú ukončené nulou; MessageBoxW je modálne okno (stav sa počas neho nepožičiava).
    unsafe { MessageBoxW(hwnd, t.as_ptr(), n.as_ptr(), typ) }
}

/// Chybové hlásenie pred otvorením okna (zberač sa nespustil a pod.).
pub fn chyba(t: &str) {
    sprava(0, t, MB_OK | MB_ICONERROR | MB_SETFOREGROUND);
}

/// Príkazy z príkazového riadka (`--balik` …): výstup do okna príkazového riadka, z ktorého bol zberač spustený.
/// Presmerovaný výstup (`> popis.txt`, rúra v CI) ostáva – Windows ho programu s oknom (podsystém GUI) odovzdá sám.
pub fn pripoj_konzolu() {
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    let platny = |h: isize| h != 0 && h != -1;
    // SAFETY: GetStdHandle/AttachConsole/CreateFileW/SetStdHandle nemajú predpoklady; reťazec žije počas volania.
    unsafe {
        let (vystup, chyby) = (GetStdHandle(STD_OUTPUT_HANDLE), GetStdHandle(STD_ERROR_HANDLE));
        if (platny(vystup) && platny(chyby)) || AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
            return;
        }
        let meno = w("CONOUT$");
        let h = CreateFileW(meno.as_ptr(), 0xC000_0000, 3, std::ptr::null_mut(), 3, 0, 0);
        if !platny(h) {
            return;
        }
        if !platny(vystup) {
            SetStdHandle(STD_OUTPUT_HANDLE, h);
        }
        if !platny(chyby) {
            SetStdHandle(STD_ERROR_HANDLE, h);
        }
    }
}

/// Raz pred prvým oknom: ostré písmo pri zväčšení (DPI) a prvky Common Controls.
fn priprav() {
    static RAZ: std::sync::Once = std::sync::Once::new();
    RAZ.call_once(|| {
        // SAFETY: obyčajné volania Win32 pri štarte; štruktúra žije počas volania.
        unsafe {
            SetProcessDpiAwarenessContext(-4);
            // zoznamy (ListView), štandardné prvky
            InitCommonControlsEx(&InitCommonControls { velkost: 8, triedy: 0x1 | 0x4000 | 0xFF });
        }
    });
}

/// Druhé spustenie: ak zberač už beží, ukáže jeho okno a vráti `true` (tento proces skončí).
pub fn ukaz_beziaci() -> bool {
    let t = w(TRIEDA);
    // SAFETY: reťazec žije počas volania; okno iného procesu len dostane správu.
    unsafe {
        let h = FindWindowW(t.as_ptr(), std::ptr::null());
        if h == 0 {
            return false;
        }
        AllowSetForegroundWindow(u32::MAX);
        PostMessageW(h, WM_UKAZ, 0, 0);
    }
    true
}

fn pismo(meno: &str, velkost: i32, hrubka: i32, kurziva: bool, dpi: u32) -> isize {
    let m = w(meno);
    // SAFETY: parametre sú čísla, meno je reťazec ukončený nulou.
    unsafe {
        CreateFontW(
            -skaluj(velkost, dpi),
            0,
            0,
            0,
            hrubka,
            u32::from(kurziva),
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            m.as_ptr(),
        )
    }
}

fn prvok_novy(rodic: Hwnd, trieda: &str, text: &str, styl: u32, ex: u32, id: i32) -> Hwnd {
    let (t, x) = (w(trieda), w(text));
    // SAFETY: reťazce žijú počas volania; poloha sa nastaví v `rozloz`.
    unsafe {
        CreateWindowExW(
            ex,
            t.as_ptr(),
            x.as_ptr(),
            WS_CHILD | WS_VISIBLE | styl,
            0,
            0,
            10,
            10,
            rodic,
            id as isize,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null_mut(),
        )
    }
}

/// Ikona z vlastnej kresby ([`prehlad::ikona`]) – 32-bitová s priehľadnosťou.
fn vytvor_ikonu(n: i32) -> isize {
    let n = n.clamp(16, 256);
    let body = prehlad::ikona(n as usize);
    let mut bmi = BitmapInfo::rgb32(n, n);
    bmi.vyska = -n;
    // maska: riadky zarovnané na 16 bitov, nuly (priehľadnosť určuje alfa)
    let maska = vec![0u8; (n as usize).div_ceil(16) * 2 * n as usize];
    // SAFETY: CreateDIBSection vráti pamäť n×n×4 B, do ktorej zapíšeme presne n×n bodov; bitmapy po vytvorení
    // ikony uvoľníme (ikona má vlastnú kópiu).
    unsafe {
        let mut bity: *mut c_void = std::ptr::null_mut();
        let farba = CreateDIBSection(0, &bmi, 0, &mut bity, 0, 0);
        if farba == 0 || bity.is_null() {
            return 0;
        }
        std::ptr::copy_nonoverlapping(body.as_ptr(), bity as *mut u32, body.len());
        let mh = CreateBitmap(n, n, 1, 1, maska.as_ptr() as *const c_void);
        let ikona = CreateIconIndirect(&IconInfo { je_ikona: 1, x: 0, y: 0, maska: mh, farba });
        DeleteObject(farba);
        DeleteObject(mh);
        ikona
    }
}

// ---------------------------------------------------------------- okno prvého spustenia (priečinok MERANIA)

extern "system" fn priecinok_proc(hwnd: Hwnd, m: u32, wp: usize, lp: isize) -> isize {
    let koniec = |vysledok: Option<String>| {
        VYSLEDOK_PRIECINKA.with(|v| v.set(Some(vysledok)));
        // SAFETY: naše okno.
        unsafe { DestroyWindow(hwnd) };
    };
    match m {
        WM_COMMAND => {
            match (wp & 0xFFFF) as i32 {
                IDOK => koniec(Some(text(prvok(hwnd, 11)))),
                IDCANCEL => koniec(None),
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            koniec(None);
            0
        }
        WM_SKUSKA => {
            // skúška v CI: priečinok z premennej prostredia a „Použiť“
            if let Ok(p) = std::env::var("ZBERAC_SKUSKA_OKNA") {
                nastav_text(prvok(hwnd, 11), &p);
                println!("okno: prvé spustenie – priečinok {p}");
            }
            koniec(Some(text(prvok(hwnd, 11))));
            0
        }
        WM_DESTROY => {
            // SAFETY: koniec malej slučky správ (hlavné okno má vlastnú).
            unsafe { PostQuitMessage(0) };
            0
        }
        // SAFETY: ostatné správy spracuje Windows.
        _ => unsafe { DefWindowProcW(hwnd, m, wp, lp) },
    }
}

/// Prvé spustenie: opýta sa na priečinok MERANIA (predvolený je vyplnený). `None` – používateľ zrušil.
pub fn opytaj_priecinok(predvoleny: &Path) -> Option<PathBuf> {
    priprav();
    // SAFETY: obyčajné volania Win32; reťazce a štruktúry žijú počas volaní; okno žije, kým beží slučka.
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let trieda = w(TRIEDA_PRIECINKA);
        let ikona = vytvor_ikonu(GetSystemMetricsForDpi(SM_CXICON, GetDpiForSystem()));
        let wc = WndClassExW {
            velkost: std::mem::size_of::<WndClassExW>() as u32,
            styl: 0,
            proc_: Some(priecinok_proc),
            cls_extra: 0,
            wnd_extra: 0,
            instancia: inst,
            ikona,
            kurzor: LoadCursorW(0, 32512usize as *const u16),
            pozadie: (COLOR_WINDOW + 1) as isize,
            menu: std::ptr::null(),
            meno_triedy: trieda.as_ptr(),
            ikona_mala: ikona,
        };
        RegisterClassExW(&wc);
        let dpi = GetDpiForSystem().max(96);
        let k = |v: i32| skaluj(v, dpi);
        let styl = WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
        let mut r = Rect { l: 0, t: 0, r: k(560), b: k(170) };
        AdjustWindowRectExForDpi(&mut r, styl, 0, WS_EX_CONTROLPARENT, dpi);
        let nazov = w("ORCHIDEA – zberač meraní · prvé spustenie");
        let hwnd = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            trieda.as_ptr(),
            nazov.as_ptr(),
            styl,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            r.r - r.l,
            r.b - r.t,
            0,
            0,
            inst,
            std::ptr::null_mut(),
        );
        if hwnd == 0 {
            return Some(predvoleny.to_path_buf());
        }
        let font = pismo("Segoe UI", 15, 400, false, dpi);
        let prvky = [
            (
                prvok_novy(
                    hwnd,
                    "STATIC",
                    "Zberač meraní sa spúšťa prvýkrát. Do ktorého priečinka má ukladať výsledky meraní krabičiek \
                     (priečinok MERANIA)?",
                    SS_NOPREFIX,
                    0,
                    10,
                ),
                (16, 14, 528, 42),
            ),
            (
                prvok_novy(
                    hwnd,
                    "EDIT",
                    &predvoleny.display().to_string(),
                    WS_TABSTOP | ES_AUTOHSCROLL,
                    WS_EX_CLIENTEDGE,
                    11,
                ),
                (16, 64, 528, 28),
            ),
            (
                prvok_novy(hwnd, "BUTTON", "Použiť tento priečinok", WS_TABSTOP | BS_DEFPUSHBUTTON, 0, IDOK),
                (234, 118, 190, 34),
            ),
            (prvok_novy(hwnd, "BUTTON", "Zrušiť", WS_TABSTOP, 0, IDCANCEL), (434, 118, 110, 34)),
        ];
        for (h, (x, y, sirka, vyska)) in prvky {
            MoveWindow(h, k(x), k(y), k(sirka), k(vyska), 1);
            SendMessageW(h, WM_SETFONT, font as usize, 1);
        }
        ShowWindow(hwnd, SW_SHOWNORMAL);
        SetForegroundWindow(hwnd);
        if std::env::var_os("ZBERAC_SKUSKA_OKNA").is_some() {
            PostMessageW(hwnd, WM_SKUSKA, 0, 0);
        }
        let mut msg = Msg::default();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            if IsDialogMessageW(hwnd, &mut msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        DeleteObject(font);
        if ikona != 0 {
            DestroyIcon(ikona);
        }
    }
    let t = VYSLEDOK_PRIECINKA.with(|v| v.take()).flatten()?;
    let t = t.trim().trim_matches('"').trim();
    Some(if t.is_empty() { predvoleny.to_path_buf() } else { PathBuf::from(t) })
}

// ---------------------------------------------------------------- H17: služba sledovania pozretého

/// Text stavu v okne služby podľa uloženého nastavenia – len verzia a stav, nikdy adresa ani token.
fn stav_sledovania() -> String {
    match crate::sledovanie::subor().map(|p| crate::sledovanie::nacitaj(&p)) {
        Some(Ok(Some(n))) if n.sluzba().is_some() => {
            format!("Služba je nastavená ({}). Uložený token ani kľúč sa nezobrazujú.", n.popis())
        }
        // H64: len kľúč TMDB, bez služby sledovania
        Some(Ok(Some(n))) if n.tmdb.is_some() => {
            format!("Služba sledovania nie je nastavená, kľúč TMDB je uložený ({}).", n.popis())
        }
        Some(Ok(Some(n))) => format!("Služba je odobratá ({}).", n.popis()),
        Some(Ok(None)) => "Služba zatiaľ nie je nastavená.".into(),
        Some(Err(e)) => e,
        None => "Priečinok nastavenia nie je známy.".into(),
    }
}

extern "system" fn sledovanie_proc(hwnd: Hwnd, m: u32, wp: usize, lp: isize) -> isize {
    let zavri = || {
        SLEDOVANIE_ZAVRETE.with(|z| z.set(true));
        // SAFETY: naše okno.
        unsafe { DestroyWindow(hwnd) };
    };
    match m {
        WM_COMMAND => {
            let subor = crate::sledovanie::subor();
            let stav = |t: &str| nastav_text(prvok(hwnd, ID_SL_STAV), t);
            match (wp & 0xFFFF) as i32 {
                ID_SL_OVERIT => {
                    let (adresa, token) = (text(prvok(hwnd, ID_SL_ADRESA)), text(prvok(hwnd, ID_SL_TOKEN)));
                    stav("Overujem…");
                    // SAFETY: naše tlačidlo.
                    unsafe { EnableWindow(prvok(hwnd, ID_SL_OVERIT), 0) };
                    // sieť mimo vlákna okna; výsledok príde správou (zavreté okno ju už nedostane)
                    let vlakno =
                        std::thread::Builder::new().name("overenie-sledovania".into()).spawn(move || {
                            let r = crate::sledovanie::over(subor.as_deref(), &adresa, &token);
                            // SAFETY: PostMessageW smie volať ktorékoľvek vlákno.
                            unsafe { PostMessageW(hwnd, WM_OVERENE, r.cislo(), 0) };
                        });
                    if vlakno.is_err() {
                        stav(crate::sledovanie::Overenie::Siet.popis());
                        // SAFETY: naše tlačidlo.
                        unsafe { EnableWindow(prvok(hwnd, ID_SL_OVERIT), 1) };
                    }
                }
                IDOK => {
                    let t = match subor.as_deref() {
                        Some(p) => match crate::sledovanie::uloz_platne(
                            p,
                            &text(prvok(hwnd, ID_SL_ADRESA)),
                            &text(prvok(hwnd, ID_SL_TOKEN)),
                            &text(prvok(hwnd, ID_SL_TMDB)),
                        ) {
                            Ok(n) => {
                                nastav_text(prvok(hwnd, ID_SL_TOKEN), "");
                                // H64: uložený kľúč TMDB sa tiež nezobrazuje
                                nastav_text(prvok(hwnd, ID_SL_TMDB), "");
                                format!(
                                    "Uložené ({}). Krabičky ho dostanú pri najbližšom spojení so zberačom.",
                                    n.popis()
                                )
                            }
                            Err(e) => e,
                        },
                        None => "Priečinok nastavenia nie je známy.".into(),
                    };
                    stav(&t);
                }
                ID_SL_ODOBRAT => {
                    let otazka = "Odobrať službu sledovania pozretého aj kľúč TMDB? Krabičky ich zmažú a prestanú hlásiť \
                                  pozreté.";
                    if sprava(hwnd, otazka, MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES {
                        let t = match subor.as_deref().map(crate::sledovanie::odober) {
                            Some(Ok(Some(n))) => {
                                nastav_text(prvok(hwnd, ID_SL_ADRESA), "");
                                nastav_text(prvok(hwnd, ID_SL_TOKEN), "");
                                nastav_text(prvok(hwnd, ID_SL_TMDB), "");
                                format!(
                                    "Odobraté ({}). Krabičky token aj kľúč TMDB zmažú pri najbližšom spojení so \
                                     zberačom.",
                                    n.popis()
                                )
                            }
                            Some(Ok(None)) => "Služba nebola nastavená – nie je čo odobrať.".into(),
                            Some(Err(e)) => e,
                            None => "Priečinok nastavenia nie je známy.".into(),
                        };
                        stav(&t);
                    }
                }
                IDCANCEL => zavri(),
                _ => {}
            }
            0
        }
        WM_OVERENE => {
            nastav_text(prvok(hwnd, ID_SL_STAV), crate::sledovanie::Overenie::z_cisla(wp).popis());
            // SAFETY: naše tlačidlo.
            unsafe { EnableWindow(prvok(hwnd, ID_SL_OVERIT), 1) };
            0
        }
        WM_CLOSE => {
            zavri();
            0
        }
        WM_DESTROY => {
            SLEDOVANIE_OKNO.with(|o| o.set(0));
            // koniec malej slučky správ – len keď okno zavrel vlastník (pri konci zberača ju ukončí hlavné okno)
            if SLEDOVANIE_ZAVRETE.with(|z| z.get()) {
                // SAFETY: koniec malej slučky správ.
                unsafe { PostQuitMessage(0) };
            }
            0
        }
        // SAFETY: ostatné správy spracuje Windows.
        _ => unsafe { DefWindowProcW(hwnd, m, wp, lp) },
    }
}

/// H17: okno **Služba sledovania pozretého** (tlačidlo v okne zberača alebo ponuka ikony): adresa služby, osobný
/// token (pole s bodkami – uložený token sa nikdy nezobrazí), **Overiť** (len platný / neplatný / sieť), **Uložiť**,
/// **Odobrať**. Nastavenie je v priečinku nastavenia ORCHIDEA (`%APPDATA%\ORCHIDEA\`), nie v priečinku MERANIA.
/// **H64:** nepovinné pole **Kľúč TMDB** (tiež s bodkami, uložený sa nezobrazí) – krabičky si s ním vyberú malý
/// plagát s názvom v CZ/SK/EN.
fn sledovanie_okno(rodic: Hwnd) {
    let otvorene = SLEDOVANIE_OKNO.with(|o| o.get());
    if otvorene != 0 {
        // SAFETY: naše okno.
        unsafe { SetForegroundWindow(otvorene) };
        return;
    }
    SLEDOVANIE_ZAVRETE.with(|z| z.set(false));
    // H25: kým je okno služby otvorené (píše sa doň token), zberač sa sám neaktualizuje
    let _dialog = crate::aktualizacia::OtvorenyDialog::novy();
    let ulozene = crate::sledovanie::subor().and_then(|p| crate::sledovanie::nacitaj(&p).ok().flatten());
    let adresa = ulozene.as_ref().and_then(|n| n.sluzba()).map(|(a, _)| a.to_string()).unwrap_or_default();
    let ma_token = ulozene.as_ref().is_some_and(|n| n.sluzba().is_some());
    let ma_tmdb = ulozene.as_ref().is_some_and(|n| n.tmdb.is_some());
    // SAFETY: obyčajné volania Win32; reťazce a štruktúry žijú počas volaní; okno žije, kým beží malá slučka.
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let trieda = w(TRIEDA_SLEDOVANIA);
        let wc = WndClassExW {
            velkost: std::mem::size_of::<WndClassExW>() as u32,
            styl: 0,
            proc_: Some(sledovanie_proc),
            cls_extra: 0,
            wnd_extra: 0,
            instancia: inst,
            ikona: 0,
            kurzor: LoadCursorW(0, 32512usize as *const u16),
            pozadie: (COLOR_WINDOW + 1) as isize,
            menu: std::ptr::null(),
            meno_triedy: trieda.as_ptr(),
            ikona_mala: 0,
        };
        // druhé otvorenie: trieda už je (chyba sa nevadí)
        RegisterClassExW(&wc);
        let dpi = GetDpiForWindow(rodic).max(96);
        let k = |v: i32| skaluj(v, dpi);
        let styl = WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
        let mut r = Rect { l: 0, t: 0, r: k(620), b: k(376) };
        AdjustWindowRectExForDpi(&mut r, styl, 0, WS_EX_CONTROLPARENT, dpi);
        let nazov = w("ORCHIDEA – služba sledovania pozretého");
        let hwnd = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            trieda.as_ptr(),
            nazov.as_ptr(),
            styl,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            r.r - r.l,
            r.b - r.t,
            rodic,
            0,
            inst,
            std::ptr::null_mut(),
        );
        if hwnd == 0 {
            return;
        }
        SLEDOVANIE_OKNO.with(|o| o.set(hwnd));
        let font = pismo("Segoe UI", 15, 400, false, dpi);
        let token = prvok_novy(
            hwnd,
            "EDIT",
            "",
            WS_TABSTOP | ES_AUTOHSCROLL | ES_PASSWORD,
            WS_EX_CLIENTEDGE,
            ID_SL_TOKEN,
        );
        SendMessageW(token, EM_LIMITTEXT, sklenik_korene::sledovanie::NAJDLHSI_TOKEN, 0);
        let napoveda = w(if ma_token {
            "uložený token sa nezobrazuje – prázdne pole ho ponechá"
        } else {
            "osobný token zo stránky služby"
        });
        SendMessageW(token, EM_SETCUEBANNER, 1, napoveda.as_ptr() as isize);
        // H64: kľúč TMDB – pole s bodkami ako token (uložený kľúč sa nikdy nezobrazí)
        let tmdb = prvok_novy(
            hwnd,
            "EDIT",
            "",
            WS_TABSTOP | ES_AUTOHSCROLL | ES_PASSWORD,
            WS_EX_CLIENTEDGE,
            ID_SL_TMDB,
        );
        SendMessageW(tmdb, EM_LIMITTEXT, sklenik_korene::sledovanie::NAJDLHSI_KLUC_TMDB, 0);
        let napoveda_tmdb = w(if ma_tmdb {
            "uložený kľúč sa nezobrazuje – prázdne pole ho ponechá"
        } else {
            "nepovinné – kľúč API zo stránky TMDB (zadarmo)"
        });
        SendMessageW(tmdb, EM_SETCUEBANNER, 1, napoveda_tmdb.as_ptr() as isize);
        let prvky = [
            (
                prvok_novy(
                    hwnd,
                    "STATIC",
                    "Krabičky hlásia službe sledovania pozretého, čo pozeráte z karty, USB a IPTV (obsah zo servera \
                     S3 sleduje server sám). Osobný token si vytvorte na stránke služby a vložte ho sem – nikam inam. \
                     Kľúč TMDB (nepovinný): krabičky s ním berú menšie plagáty s názvom v češtine, slovenčine \
                     alebo angličtine.",
                    SS_NOPREFIX,
                    0,
                    ID_SL_INFO,
                ),
                (16, 12, 588, 80),
            ),
            (
                prvok_novy(hwnd, "STATIC", "Adresa služby:", SS_NOPREFIX, 0, ID_SL_ADRESA_POPIS),
                (16, 106, 130, 24),
            ),
            (
                prvok_novy(
                    hwnd,
                    "EDIT",
                    &adresa,
                    WS_TABSTOP | ES_AUTOHSCROLL,
                    WS_EX_CLIENTEDGE,
                    ID_SL_ADRESA,
                ),
                (150, 102, 454, 28),
            ),
            (
                prvok_novy(hwnd, "STATIC", "Osobný token:", SS_NOPREFIX, 0, ID_SL_TOKEN_POPIS),
                (16, 146, 130, 24),
            ),
            (token, (150, 142, 454, 28)),
            (prvok_novy(hwnd, "STATIC", "Kľúč TMDB:", SS_NOPREFIX, 0, ID_SL_TMDB_POPIS), (16, 186, 130, 24)),
            (tmdb, (150, 182, 454, 28)),
            (prvok_novy(hwnd, "STATIC", &stav_sledovania(), SS_NOPREFIX, 0, ID_SL_STAV), (16, 224, 588, 64)),
            (prvok_novy(hwnd, "BUTTON", "Overiť", WS_TABSTOP, 0, ID_SL_OVERIT), (16, 324, 110, 34)),
            (prvok_novy(hwnd, "BUTTON", "Odobrať", WS_TABSTOP, 0, ID_SL_ODOBRAT), (136, 324, 110, 34)),
            (
                prvok_novy(hwnd, "BUTTON", "Uložiť", WS_TABSTOP | BS_DEFPUSHBUTTON, 0, IDOK),
                (374, 324, 110, 34),
            ),
            (prvok_novy(hwnd, "BUTTON", "Zavrieť", WS_TABSTOP, 0, IDCANCEL), (494, 324, 110, 34)),
        ];
        for (h, (x, y, sirka, vyska)) in prvky {
            MoveWindow(h, k(x), k(y), k(sirka), k(vyska), 1);
            SendMessageW(h, WM_SETFONT, font as usize, 1);
        }
        ShowWindow(hwnd, SW_SHOWNORMAL);
        SetForegroundWindow(hwnd);
        // malá slučka správ (ako okno prvého spustenia) – hlavné okno dostáva svoje správy ďalej
        let mut msg = Msg::default();
        let mut kod = None;
        loop {
            let r = GetMessageW(&mut msg, 0, 0, 0);
            if r <= 0 {
                if r == 0 {
                    kod = Some(msg.wparam as i32);
                }
                break;
            }
            if IsDialogMessageW(hwnd, &mut msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        // slučku ukončilo hlavné okno (koniec zberača) – okno služby zavrieť a koniec poslať ďalej hlavnej slučke
        if !SLEDOVANIE_ZAVRETE.with(|z| z.get()) {
            let h = SLEDOVANIE_OKNO.with(|o| o.get());
            if h != 0 {
                DestroyWindow(h);
            }
            PostQuitMessage(kod.unwrap_or(0));
        }
        DeleteObject(font);
    }
}

// ---------------------------------------------------------------- vzhľad: tmavý / svetlý

/// Súbor nastavenia zberača (`%APPDATA%\ORCHIDEA\zberac.txt`).
fn subor_nastavenia() -> Option<PathBuf> {
    sklenik_korene::zber::priecinok_nastavenia().map(|p| p.join("zberac.txt"))
}

/// Uložený vzhľad: `tema=svetla` – svetlý, inak (aj bez riadku) tmavý.
fn nacitaj_temu() -> bool {
    let t = subor_nastavenia().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    prehlad::hodnota_nastavenia(&t, "tema") != Some("svetla")
}

/// Zapíše riadok `tema=` do nastavenia (ostatné riadky, aj `priecinok=`, ostanú).
fn uloz_temu(tmava: bool) -> std::io::Result<()> {
    let p = subor_nastavenia().ok_or_else(|| std::io::Error::other("priečinok nastavenia nie je známy"))?;
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let t = std::fs::read_to_string(&p).unwrap_or_default();
    std::fs::write(&p, prehlad::s_nastavenim(&t, "tema", if tmava { "tmava" } else { "svetla" }))
}

/// Téma prvku Windows (posuvníky, rámik výberu): tmavá „DarkMode_*“, inak predvolená.
fn tema_prvku(h: Hwnd, tmava: bool, druh: &str) {
    let meno = w(&format!("DarkMode_{druh}"));
    // SAFETY: reťazec žije počas volania; nulový ukazovateľ = predvolená téma prvku.
    unsafe { SetWindowTheme(h, if tmava { meno.as_ptr() } else { std::ptr::null() }, std::ptr::null()) };
}

/// Použije vzhľad (tmavý / svetlý) na celé okno: titulok, farby zoznamov, témy prvkov, prekreslenie, graf.
fn pouzi_temu(s: &mut Stav) {
    let tmava = s.tmava;
    let p = s_vzhladom(|v| {
        v.zmaz_stetce();
        v.p = farby::paleta(tmava);
        v.zapnute.retain(|&id| id != ID_TEMA_TMAVA && id != ID_TEMA_SVETLA);
        v.zapnute.insert(if tmava { ID_TEMA_TMAVA } else { ID_TEMA_SVETLA });
        v.p
    })
    .unwrap_or_else(|| farby::paleta(tmava));
    let hodnota = i32::from(tmava);
    // SAFETY: ukazovateľ na hodnotu žije počas volania; staršie Windows 10 poznajú atribút 19.
    s.titulok = unsafe {
        let v = &hodnota as *const i32 as *const c_void;
        let r = DwmSetWindowAttribute(s.hwnd, DWMWA_TMAVY_TITULOK, v, 4);
        if r != 0 { DwmSetWindowAttribute(s.hwnd, DWMWA_TMAVY_TITULOK - 1, v, 4) } else { r }
    };
    for id in ZOZNAMY {
        let h = prvok(s.hwnd, id);
        posli(h, LVM_SETBKCOLOR, 0, colorref(p.zoznam) as isize);
        posli(h, LVM_SETTEXTBKCOLOR, 0, colorref(p.zoznam) as isize);
        posli(h, LVM_SETTEXTCOLOR, 0, colorref(p.text) as isize);
        tema_prvku(h, tmava, "Explorer");
    }
    for id in [ID_K4_HLADAJ, ID_K4_SP_POLE, ID_K4_SP_ZOZNAM] {
        tema_prvku(prvok(s.hwnd, id), tmava, "Explorer");
    }
    tema_prvku(prvok(s.hwnd, ID_K3_VYBER), tmava, "CFD");
    GRAF.with(|g| g.borrow_mut().clear());
    // SAFETY: naše okno – prekresliť všetko vrátane rámu a prvkov.
    unsafe {
        RedrawWindow(s.hwnd, std::ptr::null(), 0, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME)
    };
    vykresli_graf(s);
}

/// Prepnutie vzhľadu tlačidlom – uloží sa do nastavenia zberača.
fn prepni_temu(s: &mut Stav, tmava: bool) {
    if s.tmava == tmava {
        return;
    }
    s.tmava = tmava;
    if let Err(e) = uloz_temu(tmava) {
        (s.u.zberac.hlas)(&format!("vzhľad okna sa nepodarilo uložiť: {e}"));
    }
    pouzi_temu(s);
}

// ---------------------------------------------------------------- kreslenie

fn vypln(hdc: isize, r: &Rect, stetec: isize) {
    // SAFETY: hdc a štetec sú platné počas kreslenia.
    unsafe { FillRect(hdc, r, stetec) };
}

/// Text do obdĺžnika (jeden riadok, „…“ na konci ak sa nezmestí).
fn napis(hdc: isize, t: &str, r: &Rect, font: isize, f: Farba, zarovnanie: u32) {
    let mut x = w(t);
    let mut r = *r;
    // SAFETY: hdc platné počas kreslenia; reťazec ukončený nulou žije počas volania; pôvodné písmo sa vráti.
    unsafe {
        let stare = SelectObject(hdc, font);
        SetBkMode(hdc, 1);
        SetTextColor(hdc, colorref(f));
        DrawTextW(
            hdc,
            x.as_mut_ptr(),
            -1,
            &mut r,
            zarovnanie | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        SelectObject(hdc, stare);
    }
}

/// Šírka textu v bodoch obrazovky.
fn sirka_textu(hdc: isize, t: &str, font: isize) -> i32 {
    let x: Vec<u16> = t.encode_utf16().collect();
    let mut v = Velkost::default();
    // SAFETY: hdc platné; pôvodné písmo sa vráti.
    unsafe {
        let stare = SelectObject(hdc, font);
        GetTextExtentPoint32W(hdc, x.as_ptr(), x.len() as i32, &mut v);
        SelectObject(hdc, stare);
    }
    v.w
}

/// Hlavné okno: pozadie, pás novej verzie, pás kariet a rámiky zoznamov a polí.
fn kresli_okno(hwnd: Hwnd, hdc: isize) {
    let mut klient = Rect::default();
    // SAFETY: platné okno.
    unsafe { GetClientRect(hwnd, &mut klient) };
    let karty_text: Vec<String> = KARTY.iter().map(|k| k.to_string()).collect();
    s_vzhladom(|v| {
        let p = v.p;
        let okno = v.stetec(p.okno);
        vypln(hdc, &klient, okno);
        if v.pas > 0 {
            let pas = v.stetec(p.pas);
            vypln(hdc, &Rect { b: v.pas, ..klient }, pas);
        }
        // karty: vybraná tučne s akcentom pod textom, ostatné sivé
        let ciara = v.stetec(p.okraj);
        let pk = v.pas_kariet;
        vypln(hdc, &Rect { t: pk.b - v.k(1), ..pk }, ciara);
        let akcent = v.stetec(p.akcent);
        for (i, r) in v.karty.iter().enumerate() {
            let vybrana = i == v.karta;
            let font = v.fonty[if vybrana { F_TUCNE } else { F_BEZNE }];
            let f = if vybrana { p.text } else { p.text_druhy };
            napis(hdc, &karty_text[i], r, font, f, DT_CENTER);
            if vybrana {
                vypln(hdc, &Rect { l: r.l + v.k(6), r: r.r - v.k(6), t: r.b - v.k(3), b: r.b }, akcent);
            }
        }
        // rámiky viditeľných zoznamov a polí (hranica prvku 3 : 1)
        let ramik = v.stetec(p.okraj_silny);
        for (id, r) in &v.ramiky {
            if karta_prvku(*id) == Some(v.karta) {
                let o = Rect { l: r.l - 1, t: r.t - 1, r: r.r + 1, b: r.b + 1 };
                // SAFETY: hdc a štetec platné počas kreslenia.
                unsafe { FrameRect(hdc, &o, ramik) };
            }
        }
    });
}

/// Farby statických textov a polí (WM_CTLCOLOR*): vráti štetec pozadia.
fn farba_prvku(m: u32, hdc: isize, h: Hwnd) -> isize {
    // SAFETY: GetDlgCtrlID nemá predpoklady.
    let id = unsafe { GetDlgCtrlID(h) };
    s_vzhladom(|v| {
        let p = v.p;
        let (popredie, pozadie) = match (m, id) {
            (_, ID_PAS_TEXT | ID_PAS_RADA) => (p.text, p.pas),
            (_, ID_STAV | ID_K3_POZNAMKA | ID_K0_ZDROJ) => (p.text_druhy, p.okno),
            (WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX, _) => (p.text, p.pole),
            (_, ID_K4_SP_ZOZNAM | ID_K6_ZHRNUTIE) => (p.text, p.zoznam),
            _ => (p.text, p.okno),
        };
        // SAFETY: hdc patrí kresleniu prvku.
        unsafe {
            SetTextColor(hdc, colorref(popredie));
            SetBkColor(hdc, colorref(pozadie));
        }
        v.stetec(pozadie)
    })
    .unwrap_or(0)
}

/// Vlastné kreslenie tlačidiel a prepínačov, krabičiek pri karte 1 a položiek výberu krabičky.
fn kresli_prvok(d: &DrawItemStruct) {
    match d.typ {
        ODT_BUTTON => {
            let t = text(d.hwnd);
            s_vzhladom(|v| {
                let p = v.p;
                let id = d.id as i32;
                let zapnuty = v.zapnute.contains(&id);
                let hlavne = id == ID_PAS_TLACIDLO;
                let (pozadie, popredie, font) = if d.stav & ODS_DISABLED != 0 {
                    (p.tlacidlo, p.text_vypnuty, F_BEZNE)
                } else if zapnuty || hlavne {
                    (p.akcent, p.akcent_text, F_TUCNE)
                } else if d.stav & ODS_SELECTED != 0 {
                    (p.tlacidlo_stlacene, p.text, F_BEZNE)
                } else {
                    (p.tlacidlo, p.text, F_BEZNE)
                };
                let (b, o) = (v.stetec(pozadie), v.stetec(if zapnuty { p.akcent } else { p.okraj_silny }));
                vypln(d.hdc, &d.rc, b);
                // SAFETY: hdc a štetec platné počas kreslenia.
                unsafe { FrameRect(d.hdc, &d.rc, o) };
                if d.stav & ODS_FOCUS != 0 {
                    let z = v.stetec(p.zameranie);
                    let k = v.k(2);
                    for i in 0..k {
                        let r = Rect {
                            l: d.rc.l + 1 + i,
                            t: d.rc.t + 1 + i,
                            r: d.rc.r - 1 - i,
                            b: d.rc.b - 1 - i,
                        };
                        // SAFETY: ako vyššie.
                        unsafe { FrameRect(d.hdc, &r, z) };
                    }
                }
                napis(d.hdc, &t, &d.rc, v.fonty[font], popredie, DT_CENTER);
            });
        }
        ODT_STATIC => {
            s_vzhladom(|v| kresli_cipy(v, d));
        }
        ODT_COMBOBOX => {
            s_vzhladom(|v| {
                let p = v.p;
                let vybrana = d.stav & ODS_SELECTED != 0;
                let b = v.stetec(if vybrana { p.vyber } else { p.pole });
                vypln(d.hdc, &d.rc, b);
                if let Some((c, t)) = v.combo.get(d.polozka as usize).cloned() {
                    let mut x = d.rc.l + v.k(6);
                    if let Some(c) = c {
                        let s = v.stetec(p.zariadenie(c));
                        let m = v.k(10);
                        let y = (d.rc.t + d.rc.b - m) / 2;
                        vypln(d.hdc, &Rect { l: x, t: y, r: x + m, b: y + m }, s);
                        x += m + v.k(8);
                    }
                    napis(d.hdc, &t, &Rect { l: x, ..d.rc }, v.fonty[F_BEZNE], p.text, 0);
                }
            });
        }
        _ => {}
    }
}

/// Karta 1 – krabičky teraz: štvorček farby krabičky a „NN Názov – verzia“, zalomené na šírku.
fn kresli_cipy(v: &mut Vzhlad, d: &DrawItemStruct) {
    let p = v.p;
    let b = v.stetec(p.okno);
    vypln(d.hdc, &d.rc, b);
    let riadok = v.k(21);
    let (mut x, mut y) = (d.rc.l, d.rc.t);
    let uvod = if v.cipy.is_empty() {
        "Krabičky teraz: zoznam zariadení je zatiaľ prázdny"
    } else {
        "Krabičky teraz (verzia z posledného merania):"
    };
    let sw = sirka_textu(d.hdc, uvod, v.fonty[F_BEZNE]);
    napis(d.hdc, uvod, &Rect { l: x, t: y, r: x + sw + 2, b: y + riadok }, v.fonty[F_BEZNE], p.text_druhy, 0);
    x += sw + v.k(14);
    for (c, t) in v.cipy.clone() {
        let m = v.k(10);
        let sirka = m + v.k(6) + sirka_textu(d.hdc, &t, v.fonty[F_BEZNE]) + v.k(18);
        if x + sirka > d.rc.r && x > d.rc.l {
            x = d.rc.l;
            y += riadok;
        }
        if let Some(c) = c {
            let s = v.stetec(p.zariadenie(c));
            let ys = y + (riadok - m) / 2;
            vypln(d.hdc, &Rect { l: x, t: ys, r: x + m, b: ys + m }, s);
        }
        let r = Rect { l: x + m + v.k(6), t: y, r: (x + sirka).min(d.rc.r), b: y + riadok };
        napis(d.hdc, &t, &r, v.fonty[F_BEZNE], p.text, 0);
        x += sirka;
    }
}

/// Vlastné kreslenie riadkov zoznamu (NM_CUSTOMDRAW): farba a písmo bunky, zebra, vybraný riadok, podfarbenie
/// stĺpca krabičky a prúžok farby krabičky na začiatku riadku.
fn kresli_zoznam(id: i32, lp: isize) -> isize {
    // SAFETY: lp ukazuje na NMLVCUSTOMDRAW odosielateľa (dokumentácia NM_CUSTOMDRAW pre ListView), platí počas
    // spracovania; meníme len polia, ktoré dokumentácia dovoľuje meniť.
    let cd = unsafe { &mut *(lp as *mut NmLvCustomDraw) };
    let h = cd.nmcd.hdr.od;
    match cd.nmcd.stadium {
        CDDS_PREPAINT => CDRF_NOTIFYITEMDRAW,
        CDDS_ITEMPREPAINT => {
            // výber kreslí okno samo (farby témy), nie Windows
            cd.nmcd.stav_polozky &= !(CDIS_SELECTED | CDIS_FOCUS);
            CDRF_NOTIFYSUBITEMDRAW | CDRF_NOTIFYPOSTPAINT
        }
        s if s == CDDS_ITEMPREPAINT | CDDS_SUBITEM => {
            cd.nmcd.stav_polozky &= !(CDIS_SELECTED | CDIS_FOCUS);
            let riadok = cd.nmcd.polozka;
            let stlpec = cd.podpolozka.max(0) as usize;
            let vybrany =
                posli(h, LVM_GETITEMSTATE, riadok, LVIS_SELECTED as isize) as u32 & LVIS_SELECTED != 0;
            let hodnoty = s_vzhladom(|v| {
                let p = v.p;
                let z = v.zoznamy.get(&id);
                let styl = z.and_then(|z| z.styly.get(riadok)?.get(stlpec).copied()).unwrap_or_default();
                let zebra = riadok % 2 == 1;
                let pozadie = match z.and_then(|z| z.stlpce.get(stlpec).copied().flatten()) {
                    _ if vybrany => p.vyber,
                    Some(c) => p.odtien(c, zebra),
                    None if zebra => p.zebra,
                    None => p.zoznam,
                };
                let font = match (styl.tucne, styl.kurziva) {
                    (false, false) => F_BEZNE,
                    (true, false) => F_TUCNE,
                    (false, true) => F_KURZIVA,
                    (true, true) => F_TUCNA_KURZIVA,
                };
                (p.farba(styl.ton), pozadie, v.fonty[font])
            });
            if let Some((popredie, pozadie, font)) = hodnoty {
                cd.farba_textu = colorref(popredie);
                cd.farba_pozadia = colorref(pozadie);
                // SAFETY: hdc patrí kresleniu zoznamu; písmo žije, kým žije okno (CDRF_NEWFONT).
                unsafe { SelectObject(cd.nmcd.hdc, font) };
            }
            CDRF_NEWFONT
        }
        CDDS_ITEMPOSTPAINT => {
            let riadok = cd.nmcd.polozka;
            let zariadenie = s_vzhladom(|v| {
                v.zoznamy.get(&id).and_then(|z| z.riadky.get(riadok).copied().flatten()).map(|c| {
                    let f = v.p.zariadenie(c);
                    (v.stetec(f), v.k(4))
                })
            })
            .flatten();
            if let Some((stetec, sirka)) = zariadenie {
                let mut r = Rect { l: LVIR_BOUNDS, ..Rect::default() };
                if posli(h, LVM_GETITEMRECT, riadok, &mut r as *mut Rect as isize) != 0 {
                    vypln(cd.nmcd.hdc, &Rect { r: r.l + sirka, ..r }, stetec);
                }
            }
            CDRF_DODEFAULT
        }
        _ => CDRF_DODEFAULT,
    }
}

/// Hlavička zoznamu – kreslí ju okno celú (tmavá aj svetlá, farebný prúžok stĺpca krabičky).
fn kresli_hlavicku(h: Hwnd, zoznam: i32) {
    let mut ps = PaintStruct::nova();
    // SAFETY: BeginPaint/EndPaint v páre; správy hlavičke idú jej pôvodnej procedúre.
    unsafe {
        let hdc = BeginPaint(h, &mut ps);
        let mut klient = Rect::default();
        GetClientRect(h, &mut klient);
        let n = SendMessageW(h, HDM_GETITEMCOUNT, 0, 0).max(0) as usize;
        let mut obdlzniky = Vec::with_capacity(n);
        for i in 0..n {
            let mut r = Rect::default();
            SendMessageW(h, HDM_GETITEMRECT, i, &mut r as *mut Rect as isize);
            obdlzniky.push(r);
        }
        s_vzhladom(|v| {
            let p = v.p;
            let b = v.stetec(p.hlavicka);
            vypln(hdc, &klient, b);
            let z = v.zoznamy.get(&zoznam).cloned().unwrap_or_default();
            for (i, r) in obdlzniky.iter().enumerate() {
                let krabicka = z.stlpce.get(i).copied().flatten();
                if let Some(c) = krabicka {
                    let s = v.stetec(p.zariadenie(c));
                    vypln(hdc, &Rect { b: r.t + v.k(4), ..*r }, s);
                }
                let t = z.hlavicky.get(i).cloned().unwrap_or_default();
                let rt = Rect { l: r.l + v.k(7), r: r.r - v.k(4), t: r.t + v.k(2), ..*r };
                let f = if krabicka.is_some() { p.text } else { p.text_druhy };
                napis(hdc, &t, &rt, v.fonty[F_TUCNE], f, 0);
                let o = v.stetec(p.okraj);
                vypln(hdc, &Rect { l: r.r - 1, ..*r }, o);
            }
            let o = v.stetec(p.okraj_silny);
            vypln(hdc, &Rect { t: klient.b - 1, ..klient }, o);
        });
        EndPaint(h, &ps);
    }
}

extern "system" fn hlavicka_proc(h: Hwnd, m: u32, wp: usize, lp: isize) -> isize {
    let (povodna, zoznam) = HLAVICKY.with(|x| x.borrow().get(&h).copied()).unwrap_or((0, 0));
    match m {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            kresli_hlavicku(h, zoznam);
            0
        }
        // SAFETY: ostatné správy spracuje pôvodná procedúra hlavičky (bez nej Windows).
        _ if povodna != 0 => unsafe { CallWindowProcW(povodna, h, m, wp, lp) },
        // SAFETY: ako vyššie.
        _ => unsafe { DefWindowProcW(h, m, wp, lp) },
    }
}

/// Plocha grafu: skopíruje nakreslený obraz; ak je pre inú veľkosť, požiada o nové nakreslenie (raz).
extern "system" fn graf_proc(h: Hwnd, m: u32, wp: usize, lp: isize) -> isize {
    match m {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps = PaintStruct::nova();
            // SAFETY: BeginPaint/EndPaint v páre; obraz grafu žije počas kopírovania.
            unsafe {
                let hdc = BeginPaint(h, &mut ps);
                let mut r = Rect::default();
                GetClientRect(h, &mut r);
                let id = GetDlgCtrlID(h);
                let hotovo = GRAF.with(|g| {
                    let g = g.try_borrow().ok()?;
                    let (pre, obraz) = g.get(&id)?;
                    if *pre != (r.r, r.b) || obraz.body.is_empty() {
                        return None;
                    }
                    let bmi = BitmapInfo::rgb32(obraz.sirka as i32, obraz.vyska as i32);
                    SetDIBitsToDevice(
                        hdc,
                        0,
                        0,
                        obraz.sirka as u32,
                        obraz.vyska as u32,
                        0,
                        0,
                        0,
                        obraz.vyska as u32,
                        obraz.body.as_ptr() as *const c_void,
                        &bmi,
                        0,
                    );
                    Some(())
                });
                if hotovo.is_none() {
                    if let Some(b) = s_vzhladom(|v| v.stetec(v.p.zoznam)) {
                        vypln(hdc, &r, b);
                    }
                    poziadaj_graf(GetParent(h));
                }
                EndPaint(h, &ps);
            }
            0
        }
        WM_SIZE => {
            // SAFETY: rodič je hlavné okno.
            poziadaj_graf(unsafe { GetParent(h) });
            0
        }
        // SAFETY: ostatné správy spracuje Windows.
        _ => unsafe { DefWindowProcW(h, m, wp, lp) },
    }
}

/// Žiadosť o nakreslenie grafu (raz vo fronte správ – nikdy nie v slučke).
fn poziadaj_graf(hlavne: Hwnd) {
    if !GRAF_CAKA.swap(true, Ordering::Relaxed) {
        // SAFETY: správa nášmu oknu.
        unsafe { PostMessageW(hlavne, WM_GRAF, 0, 0) };
    }
}

/// Nakreslí graf viditeľnej karty (Grafy alebo Server zberača) pre súčasnú veľkosť plochy; graf neviditeľnej
/// karty sa nakreslí, až keď sa karta ukáže.
fn vykresli_graf(s: &mut Stav) {
    GRAF_CAKA.store(false, Ordering::Relaxed);
    let id = match s.karta {
        KARTA_GRAFY => ID_K5_GRAF,
        KARTA_SERVER => ID_K6_GRAF,
        _ => return,
    };
    let h = prvok(s.hwnd, id);
    let mut r = Rect::default();
    // SAFETY: náš prvok.
    unsafe { GetClientRect(h, &mut r) };
    if r.r <= 0 || r.b <= 0 {
        return;
    }
    let mierka = s.dpi.max(96) as f32 / 96.0;
    let (w, v) = (r.r as f32 / mierka, r.b as f32 / mierka);
    let obraz = if id == ID_K5_GRAF {
        grafy::kresli(s.graf, &s.grafy, &paleta(), w, v, mierka)
    } else {
        grafy::kresli_server(&s.server.body_24h, &paleta(), w, v, mierka)
    };
    GRAF.with(|g| g.borrow_mut().insert(id, ((r.r, r.b), obraz)));
    // SAFETY: náš prvok – prekresliť (bez mazania pozadia, obraz pokryje všetko).
    unsafe { InvalidateRect(h, std::ptr::null(), 0) };
}

// ---------------------------------------------------------------- zoznamy (ListView)

/// Stĺpce zoznamu: prvých `ponechaj` stĺpcov ostane (stĺpec 0 sa podľa dokumentácie zmazať nedá), ostatné sa
/// zmažú a vložia znova podľa `stlpce`. `zariadenia` – krabička stĺpca (farebná hlavička).
fn nastav_stlpce(
    h: Hwnd,
    id: i32,
    stlpce: &[(String, i32)],
    zariadenia: Vec<Option<u32>>,
    dpi: u32,
    ponechaj: usize,
) {
    s_vzhladom(|v| {
        let z = v.zoznamy.entry(id).or_default();
        z.hlavicky = stlpce.iter().map(|x| x.0.clone()).collect();
        z.stlpce = zariadenia;
    });
    while posli(h, LVM_DELETECOLUMN, ponechaj, 0) != 0 {}
    for (i, (nazov, sirka)) in stlpce.iter().enumerate().skip(ponechaj) {
        let mut t = w(nazov);
        let c = LvColumnW {
            maska: LVCF_FMT | LVCF_WIDTH | LVCF_TEXT | LVCF_SUBITEM,
            fmt: 0,
            sirka: skaluj(*sirka, dpi),
            text: t.as_mut_ptr(),
            max: 0,
            podpolozka: i as i32,
            obrazok: 0,
            poradie: 0,
            min: 0,
            predvolena: 0,
            idealna: 0,
        };
        posli(h, LVM_INSERTCOLUMNW, i, &c as *const LvColumnW as isize);
    }
    // SAFETY: náš prvok – prekresliť hlavičku.
    unsafe { InvalidateRect(posli(h, LVM_GETHEADER, 0, 0), std::ptr::null(), 1) };
}

fn polozka(podpolozka: i32, polozka: i32, text: &mut [u16]) -> LvItemW {
    LvItemW {
        maska: LVIF_TEXT,
        polozka,
        podpolozka,
        stav: 0,
        maska_stavu: 0,
        text: text.as_mut_ptr(),
        max: text.len() as i32,
        obrazok: 0,
        param: 0,
        odsadenie: 0,
        skupina: 0,
        stlpcov: 0,
        stlpce: std::ptr::null_mut(),
        formaty: std::ptr::null_mut(),
        skupina2: 0,
    }
}

fn vybrany_riadok(h: Hwnd) -> Option<usize> {
    let i = posli(h, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize);
    (i >= 0).then_some(i as usize)
}

/// Naplní zoznam – len keď sa zmenil (výber ostane); vráti `true`, ak sa zmenil.
fn napln(s: &mut Stav, id: i32, t: Tabulka) -> bool {
    if s.zoznamy.get(&id) == Some(&t) {
        return false;
    }
    // vzhľad buniek skôr než texty (kreslenie číta vzhľad podľa indexu)
    s_vzhladom(|v| {
        let z = v.zoznamy.entry(id).or_default();
        z.styly = t.styly.clone();
        z.riadky = t.zariadenia.clone();
        z.tipy = t.tipy.clone();
    });
    let h = prvok(s.hwnd, id);
    let vyber = vybrany_riadok(h);
    posli(h, WM_SETREDRAW, 0, 0);
    posli(h, LVM_DELETEALLITEMS, 0, 0);
    for (i, r) in t.riadky.iter().enumerate() {
        for (j, bunka) in r.iter().enumerate() {
            let mut x = w(bunka);
            let p = polozka(j as i32, i as i32, &mut x);
            let sprava = if j == 0 { LVM_INSERTITEMW } else { LVM_SETITEMTEXTW };
            posli(h, sprava, i, &p as *const LvItemW as isize);
        }
    }
    if let Some(v) = vyber.filter(|&v| v < t.riadky.len()) {
        let mut x = [0u16; 1];
        let mut p = polozka(0, v as i32, &mut x);
        p.maska = LVIF_STATE;
        p.stav = LVIS_SELECTED;
        p.maska_stavu = LVIS_SELECTED;
        posli(h, LVM_SETITEMSTATE, v, &p as *const LvItemW as isize);
    }
    posli(h, WM_SETREDRAW, 1, 0);
    // SAFETY: náš prvok.
    unsafe { InvalidateRect(h, std::ptr::null(), 1) };
    s.zoznamy.insert(id, t);
    true
}

/// Šírky stĺpcov podľa obsahu (tučné písmo – nič sa zbytočne neoreže), od `najmenej` po `najviac` bodov.
fn prisposob_sirky(s: &Stav, id: i32, najmenej: i32, najviac: i32) {
    let Some(t) = s.zoznamy.get(&id) else { return };
    let h = prvok(s.hwnd, id);
    let hlavicky: Vec<String> =
        s.stlpce.get(&id).map(|x| x.iter().map(|c| c.0.clone()).collect()).unwrap_or_default();
    let Some(font) = s_vzhladom(|v| v.fonty[F_TUCNE]) else { return };
    let k = |v: i32| skaluj(v, s.dpi);
    // SAFETY: DC zoznamu len na meranie textu, hneď sa vráti.
    let sirky: Vec<i32> = unsafe {
        let hdc = GetDC(h);
        let v = (0..hlavicky.len())
            .map(|j| {
                std::iter::once(hlavicky[j].as_str())
                    .chain(t.riadky.iter().filter_map(|r| r.get(j).map(String::as_str)))
                    .map(|x| sirka_textu(hdc, x, font))
                    .max()
                    .unwrap_or(0)
            })
            .collect();
        ReleaseDC(h, hdc);
        v
    };
    for (j, sirka) in sirky.into_iter().enumerate() {
        let sirka = (sirka + k(22)).clamp(k(najmenej), k(najviac));
        posli(h, LVM_SETCOLUMNWIDTH, j, sirka as isize);
    }
}

fn bunka(h: Hwnd, riadok: usize, stlpec: i32) -> String {
    let mut t = vec![0u16; 512];
    let p = polozka(stlpec, riadok as i32, &mut t);
    let n = posli(h, LVM_GETITEMTEXTW, riadok, &p as *const LvItemW as isize).max(0) as usize;
    String::from_utf16_lossy(&t[..n.min(t.len())])
}

fn pocet(h: Hwnd) -> usize {
    posli(h, LVM_GETITEMCOUNT, 0, 0).max(0) as usize
}

/// Nastaví text prvku, len keď sa zmenil (posun a výber ostanú).
fn nastav_ak_iny(s: &mut Stav, id: i32, t: String) -> bool {
    if s.texty.get(&id) == Some(&t) {
        return false;
    }
    nastav_text(prvok(s.hwnd, id), &t);
    s.texty.insert(id, t);
    true
}

/// Vybrané riadky zoznamu do schránky (Ctrl+C) – bunky oddelené tabulátorom.
fn kopiruj_vyber(hwnd: Hwnd, h: Hwnd) {
    let stlpcov = s_stavom(|s| s.stlpce.get(&(unsafe { GetDlgCtrlID(h) })).map_or(1, Vec::len)).unwrap_or(1);
    let mut riadky = Vec::new();
    let mut i = usize::MAX;
    loop {
        let n = posli(h, LVM_GETNEXTITEM, i, LVNI_SELECTED as isize);
        if n < 0 {
            break;
        }
        i = n as usize;
        riadky.push((0..stlpcov as i32).map(|j| bunka(h, i, j)).collect::<Vec<_>>().join("\t"));
    }
    if riadky.is_empty() {
        return;
    }
    let u: Vec<u16> = riadky.join("\r\n").encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: schránku otvárame a zatvárame tu; pamäť GlobalAlloc má presne u.len() znakov; po SetClipboardData
    // patrí schránke (pri chybe ju uvoľníme).
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return;
        }
        EmptyClipboard();
        let g = GlobalAlloc(GMEM_MOVEABLE, u.len() * 2);
        if g != 0 {
            let p = GlobalLock(g) as *mut u16;
            if p.is_null() {
                GlobalFree(g);
            } else {
                std::ptr::copy_nonoverlapping(u.as_ptr(), p, u.len());
                GlobalUnlock(g);
                if SetClipboardData(CF_UNICODETEXT, g) == 0 {
                    GlobalFree(g);
                }
            }
        }
        CloseClipboard();
    }
}

// ---------------------------------------------------------------- rozloženie

fn rozloz(s: &mut Stav) {
    let mut r = Rect::default();
    // SAFETY: platné okno a štruktúra.
    unsafe { GetClientRect(s.hwnd, &mut r) };
    let k = |v: i32| skaluj(v, s.dpi);
    let (sirka, vyska) = (r.r, r.b);
    let h = s.hwnd;
    let mut ramiky = Vec::new();
    let mut mv = |id: i32, x: i32, y: i32, sw: i32, sv: i32| {
        // SAFETY: náš prvok; prekreslí sa raz na konci (RedrawWindow) – nie počas požičaného stavu.
        unsafe { MoveWindow(prvok(h, id), x, y, sw.max(1), sv.max(1), 0) };
        if S_RAMIKOM.contains(&id) {
            ramiky.push((id, Rect { l: x, t: y, r: x + sw.max(1), b: y + sv.max(1) }));
        }
    };
    let mut hore = 0;
    let pas = s.pas.is_some();
    for id in [ID_PAS_TEXT, ID_PAS_RADA, ID_PAS_TLACIDLO] {
        // SAFETY: náš prvok.
        unsafe { ShowWindow(prvok(h, id), if pas { SW_SHOW } else { SW_HIDE }) };
    }
    if pas {
        mv(ID_PAS_TEXT, k(14), k(8), sirka - k(250), k(22));
        mv(ID_PAS_RADA, k(14), k(32), sirka - k(250), k(20));
        mv(ID_PAS_TLACIDLO, sirka - k(224), k(12), k(210), k(34));
        hore = k(58);
    }
    // pás kariet (kreslí ho okno)
    let vyska_kariet = k(36);
    let pas_kariet = Rect { l: 0, t: hore, r: sirka, b: hore + vyska_kariet };
    let karty = s_vzhladom(|v| v.fonty[F_TUCNE]).map(|font| {
        // SAFETY: DC okna len na meranie textu, hneď sa vráti.
        unsafe {
            let hdc = GetDC(h);
            let mut x = k(10);
            let v: Vec<Rect> = KARTY
                .iter()
                .map(|t| {
                    let sw = sirka_textu(hdc, t, font) + k(28);
                    let r = Rect { l: x, t: hore + k(4), r: x + sw, b: hore + vyska_kariet };
                    x += sw;
                    r
                })
                .collect();
            ReleaseDC(h, hdc);
            v
        }
    });
    // riadok stavu a prepínač vzhľadu
    let stav_v = k(34);
    let ys = vyska - stav_v;
    mv(ID_STAV, k(12), ys + k(9), sirka - k(530), k(18));
    mv(ID_SLEDOVANIE, sirka - k(506), ys + k(4), k(180), k(26));
    mv(ID_EXPORT, sirka - k(316), ys + k(4), k(116), k(26));
    mv(ID_TEMA_TMAVA, sirka - k(190), ys + k(4), k(86), k(26));
    mv(ID_TEMA_SVETLA, sirka - k(100), ys + k(4), k(86), k(26));
    let (px, py, pw, pv) =
        (k(14), hore + vyska_kariet + k(12), sirka - k(28), ys - (hore + vyska_kariet + k(12)) - k(4));
    // karta 1
    let nad = k(22);
    let h1 = ((pv - nad - k(10) - nad - k(52)) * 2 / 5).max(k(60));
    mv(ID_K1_NADPIS, px, py, pw, nad);
    mv(ID_K1_KARTY, px, py + nad + k(2), pw, h1);
    let y2 = py + nad + k(2) + h1 + k(12);
    mv(ID_K1_NADPIS2, px, y2, pw, nad);
    mv(ID_K1_TERAZ, px, y2 + nad, pw, k(44));
    mv(ID_K1_AKT, px, y2 + nad + k(48), pw, py + pv - (y2 + nad + k(48)));
    // karta 2
    mv(ID_K2_NADPIS, px, py, pw, nad);
    mv(ID_K2_MERANIA, px, py + nad + k(2), pw, pv - nad - k(2));
    // karta Prehľad: hore dátum a čas; vľavo hore počasie, vpravo hore dnes v systéme. H91: dole vľavo (širší
    // stĺpec – tabuľka) ako krabičky naozaj bežia, dole vpravo čo sa urobilo a čo sa chystá (text sa zalomí)
    mv(ID_K0_DATUM, px, py, pw, k(26));
    let y0 = py + k(34);
    let lw0 = pw * 11 / 20;
    let (rx0, rw0) = (px + lw0 + k(16), pw - lw0 - k(16));
    let hd = k(214).min((py + pv - (y0 + nad + k(2))) * 2 / 5);
    let hp = hd - k(24);
    mv(ID_K0_NADPIS_POC, px, y0, lw0, nad);
    mv(ID_K0_POCASIE, px, y0 + nad + k(2), lw0, hp);
    mv(ID_K0_ZDROJ, px, y0 + nad + k(6) + hp, lw0, k(18));
    mv(ID_K0_NADPIS_DNES, rx0, y0, rw0, nad);
    mv(ID_K0_DNES, rx0, y0 + nad + k(2), rw0, hd);
    let y1 = y0 + nad + k(2) + hd + k(12);
    mv(ID_K0_NADPIS_BEH, px, y1, lw0, nad);
    mv(ID_K0_BEH, px, y1 + nad + k(2), lw0, py + pv - (y1 + nad + k(2)));
    mv(ID_K0_NADPIS_PLAN, rx0, y1, rw0, nad);
    mv(ID_K0_PLAN, rx0, y1 + nad + k(2), rw0, py + pv - (y1 + nad + k(2)));
    // karta 3
    let h3 = ((pv - nad - k(46) - nad - k(22)) * 3 / 5).max(k(120));
    mv(ID_K3_NADPIS, px, py, pw, nad);
    mv(ID_K3_VYSLEDKY, px, py + nad + k(2), pw, h3);
    mv(ID_K3_POZNAMKA, px, py + nad + k(2) + h3 + k(4), pw, k(18));
    let y3 = py + nad + k(2) + h3 + k(30);
    mv(ID_K3_POPIS, px, y3 + k(4), k(70), k(22));
    mv(ID_K3_VYBER, px + k(72), y3, k(320), k(300));
    mv(ID_K3_OTVOR, px + k(402), y3 - k(1), k(200), k(30));
    mv(ID_K3_NADPIS2, px, y3 + k(38), pw, nad);
    mv(ID_K3_HLASENIA, px, y3 + k(38) + nad, pw, py + pv - (y3 + k(38) + nad));
    // karta 4 – Grafy: prepínače a plocha grafu
    for i in 0..grafy::DRUHY.len() as i32 {
        mv(ID_K5_DRUH + i, px + i * k(164), py, k(158), k(30));
    }
    mv(ID_K5_GRAF, px, py + k(40), pw, pv - k(40));
    // karta Server zberača: hore zhrnutie, vľavo námaha a súvislosti, vpravo graf 24 h
    let hz = k(104);
    mv(ID_K6_NADPIS, px, py, pw, nad);
    mv(ID_K6_ZHRNUTIE, px, py + nad + k(2), pw, hz);
    let y6 = py + nad + k(2) + hz + k(10);
    let lw6 = pw * 9 / 20;
    let zvysok = py + pv - y6;
    let hn = (zvysok - 2 * nad - k(10)) / 2;
    mv(ID_K6_NADPIS_NAM, px, y6, lw6, nad);
    mv(ID_K6_NAMAHA, px, y6 + nad + k(2), lw6, hn);
    mv(ID_K6_NADPIS_SUV, px, y6 + nad + hn + k(10), lw6, nad);
    mv(ID_K6_SUVIS, px, y6 + 2 * nad + hn + k(12), lw6, py + pv - (y6 + 2 * nad + hn + k(12)));
    mv(ID_K6_GRAF, px + lw6 + k(14), y6, pw - lw6 - k(14), zvysok);
    // karta Denník a štatistiky: vľavo denník, vpravo štatistiky a spotreba
    let lw = pw * 3 / 5 - k(8);
    let (rx, rw) = (px + lw + k(16), pw - lw - k(16));
    mv(ID_K4_ZBERAC, px, py, k(140), k(28));
    mv(ID_K4_SERVER, px + k(144), py, k(140), k(28));
    mv(ID_K4_HLADAJ_POPIS, px + k(296), py + k(4), k(52), k(22));
    mv(ID_K4_HLADAJ, px + k(350), py + k(1), lw - k(350), k(26));
    mv(ID_K4_DENNIK, px, py + k(36), lw, pv - k(36));
    let hs = (pv * 9 / 20).max(k(120));
    mv(ID_K4_NADPIS_STAT, rx, py, rw, nad);
    mv(ID_K4_STAT, rx, py + nad + k(2), rw, hs);
    let y4 = py + nad + k(2) + hs + k(6);
    mv(ID_K4_DNES, rx, y4, rw, k(40));
    mv(ID_K4_NADPIS_SP, rx, y4 + k(46), rw, nad);
    let y5 = y4 + k(46) + nad + k(4);
    mv(ID_K4_SP_POPIS, rx, y5 + k(3), k(134), k(22));
    mv(ID_K4_SP_POLE, rx + k(136), y5 + k(1), k(56), k(24));
    mv(ID_K4_SP_PERCENTO, rx + k(196), y5 + k(3), k(20), k(22));
    mv(ID_K4_SP_ULOZ, rx + k(220), y5 - k(2), k(100), k(30));
    mv(ID_K4_SP_ZOZNAM, rx, y5 + k(36), rw, py + pv - (y5 + k(36)));
    s_vzhladom(|v| {
        v.pas = hore;
        v.pas_kariet = pas_kariet;
        if let Some(karty) = karty {
            v.karty = karty;
        }
        v.ramiky = ramiky;
    });
    // SAFETY: naše okno – prekresliť všetko naraz (asynchrónne).
    unsafe { RedrawWindow(h, std::ptr::null(), 0, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN) };
}

fn vytvor_fonty(s: &mut Stav) {
    let dpi = s.dpi;
    let fonty = [
        pismo("Segoe UI", 15, 400, false, dpi),
        pismo("Segoe UI", 15, 600, false, dpi),
        pismo("Segoe UI", 15, 400, true, dpi),
        pismo("Segoe UI", 15, 600, true, dpi),
        pismo("Consolas", 14, 400, false, dpi),
    ];
    let stare = s_vzhladom(|v| {
        v.dpi = dpi;
        std::mem::replace(&mut v.fonty, fonty)
    })
    .unwrap_or([0; 5]);
    for id in [
        ID_PAS_TEXT,
        ID_PAS_RADA,
        ID_PAS_TLACIDLO,
        ID_STAV,
        ID_TEMA_TMAVA,
        ID_TEMA_SVETLA,
        ID_EXPORT,
        ID_SLEDOVANIE,
    ]
    .into_iter()
    .chain(PRVKY_KARIET)
    {
        let f = match id {
            ID_PAS_TEXT | ID_K0_DATUM | ID_K0_NADPIS_POC | ID_K0_NADPIS_DNES | ID_K0_NADPIS_PLAN
            | ID_K0_NADPIS_BEH | ID_K1_NADPIS | ID_K1_NADPIS2 | ID_K2_NADPIS | ID_K3_NADPIS
            | ID_K3_NADPIS2 | ID_K4_NADPIS_STAT | ID_K4_NADPIS_SP | ID_K6_NADPIS | ID_K6_NADPIS_NAM
            | ID_K6_NADPIS_SUV => fonty[F_TUCNE],
            ID_K4_SP_ZOZNAM => fonty[F_PEVNE],
            _ => fonty[F_BEZNE],
        };
        posli(prvok(s.hwnd, id), WM_SETFONT, f as usize, 1);
    }
    for f in stare {
        if f != 0 {
            // SAFETY: staré písmo už žiadny prvok nepoužíva (všetky dostali nové).
            unsafe { DeleteObject(f) };
        }
    }
}

/// Zobrazí prvky vybranej karty, ostatné skryje, a hneď ju obnoví.
fn prepni(s: &mut Stav, karta: usize) {
    s.karta = karta.min(KARTY.len() - 1);
    s_vzhladom(|v| v.karta = s.karta);
    for id in PRVKY_KARIET {
        let ukaz = karta_prvku(id) == Some(s.karta);
        // SAFETY: náš prvok.
        unsafe { ShowWindow(prvok(s.hwnd, id), if ukaz { SW_SHOW } else { SW_HIDE }) };
    }
    // SAFETY: naše okno – pás kariet a rámiky.
    unsafe { InvalidateRect(s.hwnd, std::ptr::null(), 1) };
    obnov(s, true);
    if s.karta == KARTA_GRAFY || s.karta == KARTA_SERVER {
        vykresli_graf(s);
    }
}

/// Prepínač zo skupiny (vlastné kreslenie): zapne `id`, ostatné zo `skupina` vypne.
fn zapni(hwnd: Hwnd, skupina: &[i32], id: i32) {
    s_vzhladom(|v| {
        v.zapnute.retain(|x| !skupina.contains(x));
        v.zapnute.insert(id);
    });
    for &x in skupina {
        // SAFETY: náš prvok – prekresliť.
        unsafe { InvalidateRect(prvok(hwnd, x), std::ptr::null(), 0) };
    }
}

// ---------------------------------------------------------------- obsah kariet

fn dnes() -> prehlad::Den {
    prehlad::den(prehlad::miestny(prehlad::teraz_s()))
}

/// Obnoví súbory denníkov a prehľadov; vráti `true`, ak sa denník alebo zoznam verzií zmenil.
fn obnov_subory(s: &mut Stav) -> bool {
    let k = s.u.koren.clone();
    let a = s.dennik_zberaca.obnov(&k.join("_dennik-zberaca.txt"), 2 << 20);
    let b = s.dennik_servera.obnov(&k.join(prehlad::DENNIK_SERVERA), 2 << 20);
    s.prehlad.obnov(&k.join(crate::sklad::PREHLAD), 1 << 20);
    s.prehlad_servera.obnov(&k.join(prehlad::PREHLAD_SERVERA), 1 << 20);
    let v = s.verzie.obnov(&k.join(crate::stahovanie::VERZIE), 1 << 20);
    if v {
        let vlastna = crate::aktualizacia::vlastna_verzia();
        prehlad::nastav_verzie(&s.verzie.text, Some((&vlastna, crate::aktualizacia::vlastny_cas())));
        s.zoznamy.clear();
        s.zaznamy_k3.clear();
        s.texty.clear();
    }
    if a || b {
        s.dennik = None;
    }
    a || b || v
}

fn zoznam(s: &Stav) -> Vec<crate::zoznam::Zariadenie> {
    s.u.zberac.sklad.zoznam.polozky()
}

/// „NN Názov“ zo zoznamu zariadení (`_zariadenia.txt`) – nikdy model z jadra ani MAC.
fn meno(z: &crate::zoznam::Zariadenie) -> String {
    format!("{:02} {}", z.cislo, z.nazov)
}

/// Krabička podľa mena „NN …“ (len číslo zo zoznamu zariadení).
fn krabicka_mena(t: &str, polozky: &[crate::zoznam::Zariadenie]) -> Option<u32> {
    prehlad::cislo_zariadenia(t).filter(|c| polozky.iter().any(|z| z.cislo == *c))
}

/// Udalosti aktualizácií (prepočítajú sa po zmene denníkov).
fn aktualizacie(s: &mut Stav) -> &Vec<prehlad::Aktualizacia> {
    if s.akt.is_none() {
        let polozky = zoznam(s);
        s.akt = Some(prehlad::aktualizacie(
            &[(s.dennik_servera.text.as_str(), false), (s.dennik_zberaca.text.as_str(), true)],
            &polozky,
        ));
    }
    s.akt.get_or_insert_with(Vec::new)
}

fn obnov_k1(s: &mut Stav) {
    let dnes = dnes();
    if let Some(p) = sklenik_korene::zber::priecinok_nastavenia() {
        s.zapisane.obnov(&p.join(prehlad::ZAPISANE), 4 << 20);
    }
    let mut karty = Tabulka::default();
    for k in prehlad::citaj_zapisane(&s.zapisane.text).into_iter().take(500) {
        let druhy = prehlad::popis_druheho_oddielu(&k.druhy_oddiel);
        let styl_druheho =
            if k.druhy_oddiel.starts_with("ORCHIDEA") { Styl::BEZNY } else { Styl::CHYBA_HODNOTY };
        let tip = format!(
            "Disk: {}\nOdtlačok obrazu: {}{}",
            k.disk,
            k.odtlacok,
            if k.druhy_oddiel.is_empty() {
                String::new()
            } else {
                format!("\nDruhý oddiel: {}", k.druhy_oddiel)
            }
        );
        karty.pridaj(
            vec![
                prehlad::datum_a_cas(prehlad::miestny(k.cas_unix)),
                prehlad::popis_disku(&k.disk),
                k.obraz,
                k.meno,
                if k.zberac { "áno" } else { "nie" }.into(),
                prehlad::skrat(&k.odtlacok, 12),
                druhy,
            ],
            vec![Styl::BEZNY, Styl::BEZNY, Styl::BEZNY, Styl::BEZNY, Styl::BEZNY, Styl::BEZNY, styl_druheho],
            None,
            tip,
        );
    }
    napln(s, ID_K1_KARTY, karty);
    let polozky = zoznam(s);
    let mut akt = Tabulka::default();
    for a in aktualizacie(s).clone().into_iter().take(500) {
        let cas = if a.cas.0 < 2000 {
            "–".into()
        } else if a.odhad_casu {
            format!("≈ {}", prehlad::kedy(a.cas, dnes))
        } else {
            prehlad::kedy(a.cas, dnes)
        };
        let ton = match a.stav {
            prehlad::StavAktualizacie::Potvrdena => Ton::Uspech,
            prehlad::StavAktualizacie::Zlyhala => Ton::Chyba,
            prehlad::StavAktualizacie::Pripravena | prehlad::StavAktualizacie::Instaluje
                if a.krabicka == prehlad::ZBERAC_NA_PC =>
            {
                Ton::Info
            }
            _ => Ton::Bezny,
        };
        let styl = Styl::ton(ton);
        let tip = format!(
            "{} · {} → {} · {}{}",
            a.krabicka,
            if a.z_verzie.is_empty() { "?" } else { &a.z_verzie },
            if a.na_verziu.is_empty() { "?" } else { &a.na_verziu },
            a.stav.text(),
            if a.poznamka.is_empty() { String::new() } else { format!("\n{}", a.poznamka) }
        );
        let zariadenie = krabicka_mena(&a.krabicka, &polozky);
        akt.pridaj(
            vec![
                cas,
                a.krabicka,
                prehlad::popis_verzie_s_odtlackom(&a.z_verzie),
                prehlad::popis_verzie_s_odtlackom(&a.na_verziu),
                a.stav.text().into(),
                a.poznamka,
            ],
            vec![Styl::BEZNY, Styl::BEZNY, Styl::BEZNY, Styl::BEZNY, styl, styl],
            zariadenie,
            tip,
        );
    }
    napln(s, ID_K1_AKT, akt);
    let cipy: Vec<(Option<u32>, String)> = polozky
        .iter()
        .map(|z| {
            let verzia = prehlad::merania_zariadenia(&s.u.koren, z)
                .last()
                .and_then(|p| p.file_name().map(|m| m.to_string_lossy().into_owned()))
                .and_then(|m| prehlad::rozober_meno_merania(&m).map(|(_, v)| prehlad::popis_verzie(&v)))
                .unwrap_or_else(|| "bez merania".into());
            (Some(z.cislo), format!("{} – {verzia}", meno(z)))
        })
        .collect();
    let t = if cipy.is_empty() {
        "Krabičky teraz: zoznam zariadení je zatiaľ prázdny".into()
    } else {
        format!(
            "Krabičky teraz (verzia z posledného merania):   {}",
            cipy.iter().map(|c| c.1.as_str()).collect::<Vec<_>>().join("   ·   ")
        )
    };
    s_vzhladom(|v| v.cipy = cipy);
    nastav_ak_iny(s, ID_K1_TERAZ, t);
}

fn obnov_k2(s: &mut Stav) {
    let teraz = prehlad::teraz_s();
    let dnes = dnes();
    let mut t = Tabulka::default();
    let mut cesty = Vec::new();
    for z in zoznam(s) {
        let posledne =
            prehlad::merania_zariadenia(&s.u.koren, &z).last().and_then(|p| prehlad::nacitaj_meranie(p));
        match posledne {
            Some(m) => {
                let stav = prehlad::stav_merania(&m, teraz);
                let styl = if stav.starts_with("začaté") {
                    Styl::CHYBA_HODNOTY
                } else {
                    farby::styl_udalosti(&stav)
                };
                t.pridaj(
                    vec![
                        meno(&z),
                        prehlad::popis_verzie(&m.verzia),
                        prehlad::kedy(m.zaciatok, dnes),
                        stav,
                        prehlad::velkost(m.velkost),
                    ],
                    vec![Styl::BEZNY, Styl::BEZNY, Styl::BEZNY, styl, Styl::BEZNY],
                    Some(z.cislo),
                    format!("{} · verzia {} · {}", meno(&z), m.verzia, m.priecinok.display()),
                );
                cesty.push(m.priecinok);
            }
            None => {
                t.pridaj(
                    vec![meno(&z), "–".into(), "–".into(), "zatiaľ bez merania".into(), "–".into()],
                    vec![
                        Styl::BEZNY,
                        Styl::CHYBA_HODNOTY,
                        Styl::CHYBA_HODNOTY,
                        Styl::CHYBA_HODNOTY,
                        Styl::CHYBA_HODNOTY,
                    ],
                    Some(z.cislo),
                    meno(&z),
                );
                cesty.push(s.u.koren.join(z.priecinok()));
            }
        }
    }
    let nazive = s.u.zberac.server_nazive.load(Ordering::Relaxed);
    let pred_min = |c: crate::sklad::Cas| {
        let teraz_m = prehlad::poradie(prehlad::miestny(teraz));
        prehlad::pred((teraz_m - prehlad::poradie(c)).max(0) as u64 / 60)
    };
    // server zberača (RPi): posledný riadok jeho denníka (prichádza synchronizáciou)
    let srv = &s.dennik_servera.text;
    let (spustenie, verzia_srv) = prehlad::posledne_spustenie(srv).unwrap_or((None, "–".into()));
    let stav_srv = match (prehlad::posledny_cas(srv, None), nazive) {
        (Some(c), true) => {
            format!("beží · posledný riadok denníka {} ({})", prehlad::kedy(c, dnes), pred_min(c))
        }
        (Some(c), false) => format!("neodpovedá · posledný riadok denníka {}", prehlad::kedy(c, dnes)),
        (None, true) => "beží · denník servera zatiaľ neprišiel".into(),
        (None, false) => "neodpovedá (denník servera zatiaľ neprišiel)".into(),
    };
    let styl_srv = farby::styl_udalosti(&stav_srv);
    t.pridaj(
        vec![
            "server zberača meraní".into(),
            prehlad::popis_verzie(&verzia_srv),
            spustenie.map_or("–".into(), |c| prehlad::kedy(c, dnes)),
            stav_srv,
            "–".into(),
        ],
        vec![Styl::BEZNY, Styl::BEZNY, Styl::BEZNY, styl_srv, Styl::CHYBA_HODNOTY],
        None,
        format!("server zberača meraní · verzia {verzia_srv}"),
    );
    cesty.push(s.u.koren.clone());
    // zberač na tomto PC
    let synchronizacia = prehlad::posledny_cas(&s.dennik_zberaca.text, Some("synchronizácia so serverom:"));
    let sync = synchronizacia.map_or("synchronizácia zatiaľ nebola".into(), |c| {
        format!("posledná synchronizácia {} ({})", prehlad::kedy(c, dnes), pred_min(c))
    });
    let vlastna = crate::aktualizacia::vlastna_verzia();
    t.pridaj(
        vec![
            "zberač na tomto PC".into(),
            prehlad::popis_verzie(&vlastna),
            prehlad::kedy(prehlad::miestny(s.zaciatok_s), dnes),
            if nazive {
                format!("záložný zberač (zrkadlo) – krabičkám odpovedá server · {sync}")
            } else {
                format!("odpovedá krabičkám sám (server nebeží) · {sync}")
            },
            "–".into(),
        ],
        vec![Styl::BEZNY, Styl::BEZNY, Styl::BEZNY, Styl::BEZNY, Styl::CHYBA_HODNOTY],
        None,
        format!("zberač na tomto PC · verzia {vlastna}"),
    );
    cesty.push(s.u.koren.clone());
    napln(s, ID_K2_MERANIA, t);
    s.merania_cesty = cesty;
}

fn ukazovatele_zaznamu(s: &mut Stav, p: &Path) -> Vec<String> {
    let znamka = std::fs::metadata(p).ok().map(|m| (m.len(), m.modified().unwrap_or(SystemTime::UNIX_EPOCH)));
    if let Some((z, v)) = s.zaznamy.get(p)
        && *z == znamka
    {
        return v.clone();
    }
    let t = std::fs::read(p).map(|d| String::from_utf8_lossy(&d).into_owned()).unwrap_or_default();
    let v = prehlad::ukazovatele(&t);
    s.zaznamy.insert(p.to_path_buf(), (znamka, v.clone()));
    v
}

fn obnov_k3(s: &mut Stav) {
    let dnes = dnes();
    let polozky = zoznam(s);
    let hlasenia =
        prehlad::hlasenia_krabiciek(&[s.prehlad.text.as_str(), s.prehlad_servera.text.as_str()], &polozky);
    // posledné dokončené meranie každej krabičky
    let mut stlpce = vec![("Ukazovateľ".to_string(), 190)];
    let mut krabicky = vec![None];
    let mut hodnoty: Vec<Vec<String>> = Vec::new();
    let mut verzie: Vec<String> = Vec::new();
    let mut zaznamy = Vec::new();
    for z in &polozky {
        let hotove = prehlad::merania_zariadenia(&s.u.koren, z)
            .iter()
            .rev()
            .filter_map(|p| prehlad::nacitaj_meranie(p))
            .find(|m| m.hotove.is_some());
        stlpce.push((meno(z), 175));
        krabicky.push(Some(z.cislo));
        let mut v = Vec::with_capacity(prehlad::UKAZOVATELE.len() + 1);
        match hotove {
            Some(m) => {
                v.push(format!("{} · {}", prehlad::kedy(m.zaciatok, dnes), prehlad::popis_verzie(&m.verzia)));
                verzie.push(prehlad::popis_verzie_s_odtlackom(&m.verzia));
                match &m.zaznam {
                    Some(p) => {
                        v.extend(ukazovatele_zaznamu(s, p));
                        zaznamy.push((Some(z.cislo), meno(z), p.clone()));
                    }
                    None => v.extend(prehlad::UKAZOVATELE.iter().map(|_| "–".to_string())),
                }
            }
            None => {
                v.push("bez dokončeného merania".into());
                verzie.push("–".into());
                v.extend(prehlad::UKAZOVATELE.iter().map(|_| "–".to_string()));
            }
        }
        hodnoty.push(v);
    }
    if s.stlpce.get(&ID_K3_VYSLEDKY) != Some(&stlpce) {
        s.zoznamy.remove(&ID_K3_VYSLEDKY);
        let h = prvok(s.hwnd, ID_K3_VYSLEDKY);
        posli(h, LVM_DELETEALLITEMS, 0, 0);
        let ponechaj = usize::from(s.stlpce.contains_key(&ID_K3_VYSLEDKY));
        nastav_stlpce(h, ID_K3_VYSLEDKY, &stlpce, krabicky, s.dpi, ponechaj);
        s.stlpce.insert(ID_K3_VYSLEDKY, stlpce.clone());
    }
    let mut t = Tabulka::default();
    for (i, nazov) in std::iter::once("Meranie (začiatok · verzia)").chain(prehlad::UKAZOVATELE).enumerate()
    {
        let bunky: Vec<String> = hodnoty.iter().map(|v| v.get(i).cloned().unwrap_or_default()).collect();
        let najlepsia = if nazov.starts_with("HEVC") { farby::najlepsia(&bunky) } else { None };
        let mut styly = vec![Styl::TUCNE];
        styly.extend(bunky.iter().enumerate().map(|(j, b)| {
            if i == 0 {
                if farby::bez_hodnoty(b) { Styl::CHYBA_HODNOTY } else { Styl::BEZNY }
            } else {
                farby::styl_vysledku(nazov, b, najlepsia == Some(j))
            }
        }));
        let tip = std::iter::once(nazov.to_string())
            .chain(stlpce.iter().skip(1).zip(&bunky).enumerate().map(|(j, ((m, _), b))| {
                if i == 0 {
                    format!("{m}: {} · {}", b, verzie.get(j).map_or("", String::as_str))
                } else {
                    format!("{m}: {b}")
                }
            }))
            .collect::<Vec<_>>()
            .join("\n");
        t.pridaj(std::iter::once(nazov.to_string()).chain(bunky).collect(), styly, None, tip);
    }
    // hodnotenie a „Prečo“ (pravidlá v prehlad::posudok; krabička bez dokončeného merania „–“)
    let posudky: Vec<Option<prehlad::Posudok>> = polozky
        .iter()
        .zip(&hodnoty)
        .map(|(z, v)| {
            if v.first().is_none_or(|x| farby::bez_hodnoty(x)) {
                return None;
            }
            let film = hlasenia
                .iter()
                .rfind(|h| h.krabicka == meno(z) && h.text.contains("FILM_VYSLEDOK"))
                .map(|h| h.text.as_str());
            Some(prehlad::posudok(&v[1..], film)).filter(|p| p.hodnotenie.is_some())
        })
        .collect();
    let mut riadok_h = vec!["Hodnotenie".to_string()];
    let mut styly_h = vec![Styl::TUCNE];
    let mut riadok_p = vec!["Prečo".to_string()];
    let mut styly_p = vec![Styl::TUCNE];
    for p in &posudky {
        match p.as_ref().and_then(|p| p.hodnotenie.map(|h| (h, p))) {
            Some((h, p)) => {
                riadok_h.push(h.text().into());
                styly_h.push(farby::styl_hodnotenia(h));
                riadok_p.push(p.preco.clone());
                styly_p.push(Styl::BEZNY);
            }
            None => {
                for (r, st) in [(&mut riadok_h, &mut styly_h), (&mut riadok_p, &mut styly_p)] {
                    r.push("–".into());
                    st.push(Styl::CHYBA_HODNOTY);
                }
            }
        }
    }
    let tip = |nazov: &str, r: &[String]| {
        std::iter::once(nazov.to_string())
            .chain(stlpce.iter().skip(1).zip(&r[1..]).map(|((m, _), b)| format!("{m}: {b}")))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let tip_h = tip("Hodnotenie (automatické podľa pravidiel – nie je to meranie)", &riadok_h);
    let tip_p = tip("Prečo", &riadok_p);
    t.pridaj(riadok_h, styly_h, None, tip_h);
    t.pridaj(riadok_p, styly_p, None, tip_p);
    if napln(s, ID_K3_VYSLEDKY, t) {
        prisposob_sirky(s, ID_K3_VYSLEDKY, 150, 420);
    }
    // výber krabičky pre „Otvoriť celý záznam“
    if s.zaznamy_k3.iter().map(|x| &x.0).ne(zaznamy.iter().map(|x| &x.1)) {
        let h = prvok(s.hwnd, ID_K3_VYBER);
        let stary = posli(h, CB_GETCURSEL, 0, 0).max(0) as usize;
        s_vzhladom(|v| v.combo = zaznamy.iter().map(|x| (x.0, x.1.clone())).collect());
        posli(h, CB_RESETCONTENT, 0, 0);
        for (_, m, _) in &zaznamy {
            let t = w(m);
            posli(h, CB_ADDSTRING, 0, t.as_ptr() as isize);
        }
        if !zaznamy.is_empty() {
            posli(h, CB_SETCURSEL, stary.min(zaznamy.len() - 1), 0);
        }
    }
    s.zaznamy_k3 = zaznamy.into_iter().map(|x| (x.1, x.2)).collect();
    // hlásenia krabičiek (film A6, Domov A8)
    let mut t = Tabulka::default();
    for h in &hlasenia {
        let popis = prehlad::popis_filmu(&h.text);
        let styl = farby::styl_udalosti(&h.text);
        t.pridaj(
            vec![h.krabicka.clone(), prehlad::kedy(h.cas, dnes), popis.clone()],
            vec![Styl::BEZNY, Styl::BEZNY, styl],
            krabicka_mena(&h.krabicka, &polozky),
            format!("{} · {}\n{popis}", h.krabicka, prehlad::kedy(h.cas, dnes)),
        );
    }
    if t.riadky.is_empty() {
        t.pridaj(
            vec![
                String::new(),
                String::new(),
                "Zatiaľ žiadne hlásenia o skúške filmu (A6) ani o Domove (A8).".into(),
            ],
            vec![Styl::BEZNY, Styl::BEZNY, Styl::CHYBA_HODNOTY],
            None,
            String::new(),
        );
    }
    napln(s, ID_K3_HLASENIA, t);
}

/// Rozbor záznamu pre grafy (prečíta sa len pri zmene veľkosti alebo času súboru).
fn rozbor_zaznamu(s: &mut Stav, p: &Path) -> prehlad::RozborZaznamu {
    let znamka = std::fs::metadata(p).ok().map(|m| (m.len(), m.modified().unwrap_or(SystemTime::UNIX_EPOCH)));
    if let Some((z, r)) = s.rozbory.get(p)
        && *z == znamka
    {
        return r.clone();
    }
    let t = std::fs::read(p).map(|d| String::from_utf8_lossy(&d).into_owned()).unwrap_or_default();
    let r = prehlad::rozbor_zaznamu(&t);
    s.rozbory.insert(p.to_path_buf(), (znamka, r.clone()));
    r
}

/// Karta Grafy: údaje najviac raz za 30 s (prechádzajú všetky merania); pri zmene sa graf nakreslí znova.
fn obnov_grafy(s: &mut Stav, vynut: bool) {
    if !vynut && s.grafy_cas.is_some_and(|c| c.elapsed().as_secs() < 30) {
        return;
    }
    s.grafy_cas = Some(Instant::now());
    let mut zariadenia = Vec::new();
    for z in zoznam(s) {
        let mut merania = Vec::new();
        for p in prehlad::merania_zariadenia(&s.u.koren, &z) {
            let Some(m) = prehlad::nacitaj_meranie(&p) else { continue };
            let rozbor = match (&m.hotove, &m.zaznam) {
                (Some(_), Some(zaznam)) => Some(rozbor_zaznamu(s, zaznam)),
                _ => None,
            };
            merania.push(grafy::MeranieGrafu {
                zaciatok: m.zaciatok,
                verzia: m.verzia,
                hotove: m.hotove.is_some(),
                rozbor,
            });
        }
        zariadenia.push(grafy::ZariadenieGrafu { cislo: z.cislo, meno: meno(&z), merania });
    }
    let potvrdene: Vec<crate::sklad::Cas> = aktualizacie(s)
        .iter()
        .filter(|a| a.stav == prehlad::StavAktualizacie::Potvrdena && a.cas.0 >= 2000)
        .map(|a| a.cas)
        .collect();
    let u = grafy::zostav(&zariadenia, dnes(), &potvrdene);
    if u != s.grafy {
        s.grafy = u;
        vykresli_graf(s);
    }
}

/// Čas procesora pre ľudí: „850 ms“, „12,3 s“, „4,2 min“, „1,5 h“.
fn cas_procesora(ms: f64) -> String {
    let c = |v: f64| format!("{v:.1}").replace('.', ",");
    if ms < 1000.0 {
        format!("{ms:.0} ms")
    } else if ms < 60_000.0 {
        format!("{} s", c(ms / 1000.0))
    } else if ms < 3_600_000.0 {
        format!("{} min", c(ms / 60_000.0))
    } else {
        format!("{} h", c(ms / 3_600_000.0))
    }
}

/// Karta Server zberača: súbory dohľadu posledných 7 dní (`_server\RRRR-MM-DD.txt`) najviac raz za minútu;
/// zhrnutie, námaha činností, súvislosti a graf 24 h.
fn obnov_server(s: &mut Stav, vynut: bool) {
    if !vynut && s.server_cas.is_some_and(|c| c.elapsed().as_secs() < 60) {
        return;
    }
    s.server_cas = Some(Instant::now());
    let teraz = prehlad::miestny(prehlad::teraz_s());
    let najstarsi = crate::dni_od_1970(teraz.0, teraz.1, teraz.2) - 7;
    let priecinok = s.u.koren.join(namaha::PRIECINOK);
    let mut subory: Vec<(prehlad::Den, PathBuf)> = std::fs::read_dir(&priecinok)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let d = namaha::den_suboru(&e.file_name().to_string_lossy())?;
            (crate::dni_od_1970(d.0, d.1, d.2) >= najstarsi).then(|| (d, e.path()))
        })
        .collect();
    subory.sort();
    s.server_subory.retain(|p, _| subory.iter().any(|x| &x.1 == p));
    let mut minuty = Vec::new();
    for (den, p) in &subory {
        let znamka =
            std::fs::metadata(p).ok().map(|m| (m.len(), m.modified().unwrap_or(SystemTime::UNIX_EPOCH)));
        if s.server_subory.get(p).is_none_or(|x| x.0 != znamka) {
            let text = prehlad::citaj_koniec(p, 8 << 20).unwrap_or_default();
            s.server_subory.insert(p.clone(), (znamka, namaha::rozober_den(*den, &text)));
        }
        if let Some((_, m)) = s.server_subory.get(p) {
            minuty.extend(m.iter().cloned());
        }
    }
    let r = namaha::rozbor(&minuty, teraz);
    let (vety, zlepsit) = namaha::zhrnutie(&r);
    let mut zhrnutie = vety.join(" ");
    if !zlepsit.is_empty() {
        zhrnutie += &format!("\r\n\r\nDá sa zlepšiť: {}.", zlepsit.join("; "));
    } else if r.minut_7d > 0 {
        zhrnutie += "\r\n\r\nDá sa zlepšiť: podľa pravidiel nič – žiadny prah nie je prekročený.";
    }
    nastav_ak_iny(s, ID_K6_ZHRNUTIE, zhrnutie);
    // námaha činností: 24 h a 7 dní (najväčšia hore)
    let mut cinnosti: Vec<String> = r.namaha_24h.iter().map(|n| n.cinnost.clone()).collect();
    for n in &r.namaha_7d {
        if !cinnosti.contains(&n.cinnost) {
            cinnosti.push(n.cinnost.clone());
        }
    }
    let mut t = Tabulka::default();
    for (i, c) in cinnosti.iter().enumerate() {
        let (a, b) =
            (r.namaha_24h.iter().find(|n| &n.cinnost == c), r.namaha_7d.iter().find(|n| &n.cinnost == c));
        let pct = |n: Option<&namaha::Namaha>| {
            n.map_or("–".into(), |n| format!("{:.1} %", n.podiel).replace('.', ","))
        };
        let ms = |n: Option<&namaha::Namaha>| n.map_or("–".into(), |n| cas_procesora(n.ms));
        let styl = if i == 0 { Styl::TUCNE } else { Styl::BEZNY };
        t.pridaj(
            vec![namaha::nazov_cinnosti(c), pct(a), ms(a), pct(b), ms(b)],
            vec![styl; 5],
            None,
            format!("{} – {c}", namaha::nazov_cinnosti(c)),
        );
    }
    if t.riadky.is_empty() {
        t.pridaj(
            vec!["zatiaľ bez údajov – server ich začne zapisovať po aktualizácii".into()],
            vec![Styl::CHYBA_HODNOTY],
            None,
            String::new(),
        );
    }
    napln(s, ID_K6_NAMAHA, t);
    // súvislosti
    let c1 = |v: f64| format!("{v:.1}").replace('.', ",");
    let mut t = Tabulka::default();
    let mut riadok = |nazov: &str, hodnota: String, styl: Styl| {
        t.pridaj(
            vec![nazov.into(), hodnota.clone()],
            vec![Styl::TUCNE, styl],
            None,
            format!("{nazov}: {hodnota}"),
        );
    };
    if r.minut_7d == 0 {
        riadok(
            "Údaje",
            "zatiaľ bez údajov – server ich začne zapisovať po aktualizácii".into(),
            Styl::CHYBA_HODNOTY,
        );
    } else {
        riadok("Minút údajov", format!("{} za 24 h · {} za 7 dní", r.minut_24h, r.minut_7d), Styl::BEZNY);
        riadok(
            "Vyťaženie procesora (24 h)",
            format!("priemer {} %, najviac {:.0} %", c1(r.cpu_priemer), r.cpu_max),
            Styl::BEZNY,
        );
        let pricina = r
            .priciny_spiciek
            .iter()
            .map(|(c, n)| format!("{} {n}×", namaha::nazov_cinnosti(c)))
            .collect::<Vec<_>>()
            .join(", ");
        riadok(
            &format!("Špičky nad {:.0} % (24 h)", namaha::SPICKA_CPU),
            if r.spicky == 0 {
                "žiadne".into()
            } else {
                format!("{} min – príčina: {pricina}", r.spicky)
            },
            if r.spicky == 0 { Styl::ton(Ton::Uspech) } else { Styl::BEZNY },
        );
        riadok(
            "Čakanie na kartu (iowait)",
            format!("priemer {} %", c1(r.iowait_priemer)),
            if r.iowait_priemer > namaha::IOWAIT_VELA { Styl::ton(Ton::Chyba) } else { Styl::BEZNY },
        );
        riadok(
            "Teplota (24 h)",
            match (r.teplota_priemer, r.teplota_max) {
                (Some(a), Some(m)) => format!("priemer {:.0} °C, najviac {} °C", a, c1(m)),
                _ => "–".into(),
            },
            r.teplota_max.map_or(Styl::CHYBA_HODNOTY, farby::styl_teploty),
        );
        riadok(
            "Teplota a záťaž",
            match r.korelacia {
                Some(k) if k >= namaha::KORELACIA_SILNA => {
                    format!("r = {:.2} – teplota sleduje záťaž", k).replace('.', ",")
                }
                Some(k) => format!("r = {:.2} – takmer nesúvisia", k).replace('.', ","),
                None => "– (málo údajov)".into(),
            },
            Styl::BEZNY,
        );
        riadok(
            "Zápis na kartu",
            format!("{} MB za deň", c1(r.zapis_mb_den)),
            if r.zapis_mb_den > namaha::ZAPIS_VELA_MB_DEN { Styl::ton(Ton::Jantar) } else { Styl::BEZNY },
        );
        riadok("Sieť", format!("{} MB za deň", c1(r.siet_mb_den)), Styl::BEZNY);
        riadok(
            "Voľná pamäť (najmenej, 7 dní)",
            r.pamat_min_mb.map_or("–".into(), |p| format!("{p:.0} MB")),
            if r.pamat_min_mb.is_some_and(|p| p < namaha::PAMAT_MALO_MB) {
                Styl::ton(Ton::Chyba)
            } else {
                Styl::BEZNY
            },
        );
    }
    napln(s, ID_K6_SUVIS, t);
    if r != s.server {
        s.server = r;
        vykresli_graf(s);
    }
}

/// Dátum pre človeka: „pondelok 30. novembra 2026“.
fn dlhy_datum(r: i32, m: u32, d: u32) -> String {
    const DNI: [&str; 7] = ["pondelok", "utorok", "streda", "štvrtok", "piatok", "sobota", "nedeľa"];
    const MESIACE: [&str; 12] = [
        "januára",
        "februára",
        "marca",
        "apríla",
        "mája",
        "júna",
        "júla",
        "augusta",
        "septembra",
        "októbra",
        "novembra",
        "decembra",
    ];
    // 1. 1. 1970 bol štvrtok (index 3 od pondelka)
    let den = DNI[(crate::dni_od_1970(r, m, d) + 3).rem_euclid(7) as usize];
    format!("{den} {d}. {} {r}", MESIACE[(m.clamp(1, 12) - 1) as usize])
}

/// Číslo s desatinnou čiarkou (bez „,0“).
fn sk_cislo(x: f64) -> String {
    let t = format!("{x:.1}").replace('.', ",");
    t.strip_suffix(",0").map_or(t.clone(), str::to_string).replace('-', "−")
}

/// Karta Prehľad (R276): dátum a čas, počasie zo servera, dnes v systéme, ako krabičky naozaj bežia (H91 – modul
/// `beh`), súhrn od vlákien.
fn obnov_prehlad(s: &mut Stav) {
    let c = crate::cas();
    nastav_ak_iny(s, ID_K0_DATUM, format!("{} · {:02}:{:02}", dlhy_datum(c.0, c.1, c.2), c.3, c.4));
    if s.prehlad_cas.is_some_and(|t| t.elapsed().as_secs() < 60) {
        return;
    }
    s.prehlad_cas = Some(Instant::now());
    // počasie: posledný riadok zo servera zberača
    let poloha = crate::pocasie::poloha(
        &std::fs::read_to_string(s.u.koren.join(crate::pocasie::POLOHA)).unwrap_or_default(),
    );
    let mut t = Tabulka::default();
    let dnes_iso = format!("{:04}-{:02}-{:02}", c.0, c.1, c.2);
    let zdroj = match crate::pocasie::najnovsie(&s.u.koren) {
        Some((den, p)) => {
            let kod = |k: Option<u8>| k.map_or("–", crate::pocasie::popis_kodu).to_string();
            let tep = |x: Option<f64>| x.map_or("–".into(), |x| format!("{} °C", sk_cislo(x)));
            let ton = |k: Option<u8>| match k {
                Some(0..=2) => Ton::Jantar,
                Some(45..=67 | 80..=82 | 95..=99) => Ton::Info,
                Some(71..=77 | 85 | 86) => Ton::Vynikajuce,
                _ => Ton::Bezny,
            };
            let mut vietor = Vec::new();
            if let Some(v) = p.teraz.vietor_kmh {
                vietor.push(format!("vietor {} km/h", sk_cislo(v)));
            }
            if let Some(v) = p.teraz.vlhkost {
                vietor.push(format!("vlhkosť {} %", sk_cislo(v)));
            }
            t.pridaj(
                vec![
                    format!("teraz ({})", p.cas),
                    kod(p.teraz.kod),
                    tep(p.teraz.teplota),
                    String::new(),
                    vietor.join(" · "),
                ],
                vec![Styl::TUCNE, Styl::ton(ton(p.teraz.kod)), Styl::TUCNE, Styl::BEZNY, Styl::BEZNY],
                None,
                String::new(),
            );
            for d in &p.dni {
                let kedy = if d.datum == dnes_iso {
                    "dnes".to_string()
                } else {
                    let mut x = d.datum.split('-').filter_map(|v| v.parse::<u32>().ok());
                    match (x.next(), x.next(), x.next()) {
                        (Some(r), Some(m), Some(dd)) => {
                            let dl = dlhy_datum(r as i32, m, dd);
                            format!("{} {dd}. {m}.", dl.split(' ').next().unwrap_or(""))
                        }
                        _ => d.datum.clone(),
                    }
                };
                let teploty = match (d.min, d.max) {
                    (Some(a), Some(b)) => format!("{} až {} °C", sk_cislo(a), sk_cislo(b)),
                    _ => "–".into(),
                };
                let zrazky = d.zrazky_mm.map_or("–".into(), |z| format!("{} mm", sk_cislo(z)));
                let slnko = if d.vychod.is_empty() {
                    String::new()
                } else {
                    format!("východ {} · západ {}", d.vychod, d.zapad)
                };
                t.pridaj(
                    vec![kedy, kod(d.kod), teploty, zrazky, slnko],
                    vec![Styl::BEZNY, Styl::ton(ton(d.kod)), Styl::BEZNY, Styl::BEZNY, Styl::ton(Ton::Druhy)],
                    None,
                    String::new(),
                );
            }
            // pred 7:00 platí ešte nočné počasie zo včerajška (prvé ranné je o 6:00)
            let stare = if den != dnes_iso && c.3 >= 7 {
                " · ⚠ staré – server zberača sa dnes ešte neozval"
            } else {
                ""
            };
            format!(
                "Údaje: {} · {} · stiahol server zberača o {} (ráno, naobed, poobede, večer, v noci){stare}",
                crate::pocasie::ZDROJ,
                poloha.as_ref().map_or("obec –".into(), |p| format!("obec {} (~10 km)", p.obec)),
                p.cas
            )
        }
        None => {
            let (a, b) = match &poloha {
                Some(p) => (
                    format!("počasie pre obec {} ešte nie je", p.obec),
                    "server zberača ho stiahne do pár minút po aktualizácii na verziu s počasím".to_string(),
                ),
                None => (
                    "obec nie je nastavená".to_string(),
                    format!("v priečinku meraní chýba {}", crate::pocasie::POLOHA),
                ),
            };
            t.pridaj(
                vec!["–".into(), a, String::new(), String::new(), b],
                vec![Styl::BEZNY, Styl::ton(Ton::Druhy), Styl::BEZNY, Styl::BEZNY, Styl::ton(Ton::Druhy)],
                None,
                String::new(),
            );
            format!("Údaje: {} – pýta sa len server zberača", crate::pocasie::ZDROJ)
        }
    };
    napln(s, ID_K0_POCASIE, t);
    nastav_ak_iny(s, ID_K0_ZDROJ, zdroj);
    // dnes v systéme
    obnov_server(s, false);
    let polozky = zoznam(s);
    let den = dnes();
    let (mut merani, mut hotovych) = (0, 0);
    for z in &polozky {
        let st = prehlad::statistika(&prehlad::merania_zariadenia(&s.u.koren, z), den);
        merani += st.dnes;
        hotovych += st.hotovych.min(st.dnes);
    }
    let d = prehlad::dnes_v_dennikoch(
        &[s.dennik_zberaca.text.as_str(), s.dennik_servera.text.as_str()],
        den,
        &polozky,
    );
    let mut t = Tabulka::default();
    let riadok = |t: &mut Tabulka, co: &str, stav: String, ton: Ton| {
        t.pridaj(vec![co.into(), stav], vec![Styl::TUCNE, Styl::ton(ton)], None, String::new());
    };
    riadok(&mut t, "Krabičky v zozname", format!("{} zariadení", polozky.len()), Ton::Bezny);
    // živý stav spojení zo servera (_spojenia.txt, 1. 12. 2026) – súhrn vlákna E pod tabuľkou môže byť starý
    let spoj = std::fs::read(s.u.koren.join(crate::spojenia::SUBOR))
        .ok()
        .map(|b| String::from_utf8_lossy(&b[b.len().saturating_sub(4096)..]).to_string());
    let teraz5 = (c.0, c.1, c.2, c.3, c.4);
    let (text_sp, ton_sp) = match spoj.as_deref().and_then(crate::spojenia::posledny) {
        None => ("zatiaľ bez údajov – posiela ich server zberača (od verzie 1. 12.)".to_string(), Ton::Druhy),
        Some((kedy, stav)) => {
            let vek = crate::spojenia::minut_od(kedy, teraz5);
            let hm = kedy.get(11..16).unwrap_or("");
            if vek.is_none_or(|m| m > 20) {
                (
                    format!(
                        "⚠ server zberača neposlal stav od {kedy} ({})",
                        vek.map_or("?".into(), crate::spojenia::pred)
                    ),
                    Ton::Chyba,
                )
            } else if let Some(k) = stav.strip_prefix("bez spojenia ") {
                (format!("{k} (stav {hm})"), Ton::Chyba)
            } else {
                (format!("žiadna – {stav} (stav {hm})"), Ton::Uspech)
            }
        }
    };
    riadok(&mut t, "Krabičky bez spojenia", text_sp, ton_sp);
    riadok(&mut t, "Merania dnes", format!("{merani} (dokončených {hotovych})"), Ton::Bezny);
    riadok(
        &mut t,
        "Aktualizácie dnes",
        format!("{} potvrdených", d.potvrdenych),
        if d.potvrdenych > 0 { Ton::Uspech } else { Ton::Bezny },
    );
    riadok(
        &mut t,
        "Chyby v denníkoch dnes",
        if d.chyb == 0 {
            "žiadne".into()
        } else {
            format!("{} riadkov – pozri kartu Denník a štatistiky", d.chyb)
        },
        if d.chyb == 0 { Ton::Uspech } else { Ton::Chyba },
    );
    let teraz_t = s.server.body_24h.last().and_then(|b| b.2);
    let tep_servera = match (teraz_t, s.server.teplota_max) {
        (Some(a), Some(b)) => format!("teraz {} °C · najviac za 24 h {} °C", sk_cislo(a), sk_cislo(b)),
        (None, Some(b)) => format!("najviac za 24 h {} °C", sk_cislo(b)),
        _ => "zatiaľ bez údajov".into(),
    };
    let horuci = teraz_t.is_some_and(|x| x > 55.0);
    riadok(&mut t, "Server zberača – teplota", tep_servera, if horuci { Ton::Chyba } else { Ton::Bezny });
    let upozornenie =
        s.dennik_servera.text.lines().rev().filter(|r| r.starts_with(&dnes_iso)).find_map(|r| {
            let i = r.find("UPOZORNENIE").or_else(|| r.find("server zberača vychladol"))?;
            Some(format!("{} {}", r.get(11..16).unwrap_or(""), &r[i..]))
        });
    if let Some(u) = upozornenie {
        let ton = if u.contains("UPOZORNENIE") { Ton::Chyba } else { Ton::Uspech };
        riadok(&mut t, "Upozornenie servera", u, ton);
    }
    riadok(
        &mut t,
        "Zberač na tomto PC",
        prehlad::vlastna_verzia_pre_cloveka(
            &crate::aktualizacia::vlastna_verzia(),
            crate::aktualizacia::vlastny_cas(),
        ),
        Ton::Bezny,
    );
    napln(s, ID_K0_DNES, t);
    // H91: ako krabičky naozaj bežia – súhrn denníka servera po krabičkách (posledné prehrávanie, rýchlosť, stav)
    let mut t = Tabulka::default();
    for k in crate::beh::suhrn(&s.dennik_servera.text, &polozky) {
        let zariadenie = krabicka_mena(&k.meno, &polozky);
        for r in crate::beh::riadky(&k, den) {
            let ton = r.znacka.ton();
            let styly = if r.nadpis {
                vec![Styl::TUCNE, Styl { ton, tucne: true, kurziva: false }, Styl::ton(Ton::Druhy)]
            } else {
                vec![Styl::BEZNY, Styl::ton(ton), Styl::ton(Ton::Druhy)]
            };
            t.pridaj(vec![r.co, r.text, r.kedy], styly, zariadenie, r.tip);
        }
    }
    if t.riadky.is_empty() {
        t.pridaj(
            vec![
                "–".into(),
                "zatiaľ bez hlásení prehrávania – prídu so synchronizáciou denníka servera".into(),
                String::new(),
            ],
            vec![Styl::BEZNY, Styl::ton(Ton::Druhy), Styl::BEZNY],
            None,
            String::new(),
        );
    }
    napln(s, ID_K0_BEH, t);
    // súhrn od vlákien: najnovší súbor v _suhrn (píše vlákno E pri prehľade 7:30 a 19:30, A na konci fázy)
    let suhrn = najnovsi_suhrn(&s.u.koren, (c.0, c.1, c.2, c.3, c.4)).unwrap_or_else(|| {
        "Súhrn zatiaľ nie je. Píše ho vlákno E pri prehľade o 7:30 a 19:30 a vlákno A na konci fázy práce \
         (priečinok _suhrn v priečinku meraní)."
            .into()
    });
    nastav_ak_iny(s, ID_K0_PLAN, suhrn);
}

/// Najnovší súhrn `_suhrn/RRRR-MM-DD HH-MM.txt` (riadky s CRLF pre okno), najviac 4 kB. Hore výrazne čas a vek
/// súhrnu (1. 12. 2026: súhrn z 19:35 ukazoval o 23:47 „03 sa neozýva“, hoci 03 bežala od 19:47).
fn najnovsi_suhrn(koren: &Path, teraz: (i32, u32, u32, u32, u32)) -> Option<String> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(koren.join("_suhrn"))
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .collect();
    v.sort();
    let p = v.last()?;
    let t = std::fs::read_to_string(p).ok()?;
    let mut t: String = t.chars().take(4000).collect();
    t = t.replace("\r\n", "\n").replace('\n', "\r\n");
    let meno = p.file_stem()?.to_string_lossy().to_string();
    Some(format!("{}\r\n\r\n{}", hlavicka_suhrnu(&meno, teraz), t.trim_end()))
}

/// Hlavička súhrnu: „Súhrn z 30. 11. 19:35 (pred 4 h 12 min)“; po 3 h aj upozornenie, že je starý.
fn hlavicka_suhrnu(meno: &str, teraz: (i32, u32, u32, u32, u32)) -> String {
    let cas = meno.get(..16).map(|x| format!("{}:{}", &x[..13], &x[14..])).unwrap_or_default();
    let ludsky = match (
        cas.get(5..7).and_then(|m| m.parse::<u32>().ok()),
        cas.get(8..10).and_then(|d| d.parse::<u32>().ok()),
    ) {
        (Some(m), Some(d)) => format!("{d}. {m}. {}", cas.get(11..16).unwrap_or("")),
        _ => meno.to_string(),
    };
    match crate::spojenia::minut_od(&cas, teraz) {
        Some(v) if v > 180 => format!(
            "⚠ Súhrn z {ludsky} ({}) – môže byť zastaraný; živý stav je vpravo v tabuľke Dnes v systéme.",
            crate::spojenia::pred(v)
        ),
        Some(v) => format!("Súhrn z {ludsky} ({})", crate::spojenia::pred(v)),
        None => format!("Súhrn {meno}"),
    }
}

/// Denník (zberača alebo servera) pre ľudí s filtrom – posledných 1000 riadkov, najnovšie dole, posun na koniec.
fn obnov_dennik(s: &mut Stav) {
    let server = s.dennik_servera_vybrany;
    let hladaj = prehlad::bez_diakritiky(text(prvok(s.hwnd, ID_K4_HLADAJ)).trim());
    // riadky z pamäte (denník sa nedá čítať) sa menia bez zmeny súboru – vtedy vždy znova
    let z_pamate = !server && s.dennik_zberaca.text.is_empty();
    if z_pamate || s.dennik.as_ref().is_none_or(|d| d.0 != server) {
        let polozky = zoznam(s);
        let dnes = dnes();
        let pamat;
        let zdroj: &str = if server {
            &s.dennik_servera.text
        } else if s.dennik_zberaca.text.is_empty() {
            // denník sa nedá čítať (alebo ešte nie je) – riadky tohto behu z pamäte
            pamat = crate::POSLEDNE_RIADKY
                .lock()
                .map(|r| r.iter().cloned().collect::<Vec<_>>().join("\n"))
                .unwrap_or_default();
            &pamat
        } else {
            &s.dennik_zberaca.text
        };
        let riadky = zdroj
            .lines()
            .filter(|r| !r.trim().is_empty())
            .map(|r| match prehlad::riadok_dennika(r) {
                Some((c, t)) => {
                    let t = prehlad::ludsky_riadok(t, &polozky);
                    let z = krabicka_mena(&t, &polozky);
                    (prehlad::cas_dennika(c, dnes), t, z)
                }
                None => (String::new(), r.trim_end().to_string(), None),
            })
            .collect();
        s.dennik = Some((server, riadky));
    }
    let mut t = Tabulka::default();
    if let Some((_, riadky)) = &s.dennik {
        let mut vybrane: Vec<&RiadokDennika> = riadky
            .iter()
            .rev()
            .filter(|r| {
                hladaj.is_empty() || prehlad::bez_diakritiky(&format!("{} {}", r.0, r.1)).contains(&hladaj)
            })
            .take(1000)
            .collect();
        vybrane.reverse();
        for (cas, riadok, z) in vybrane {
            t.pridaj(
                vec![cas.clone(), riadok.clone()],
                vec![Styl { ton: Ton::Druhy, ..Styl::BEZNY }, farby::styl_udalosti(riadok)],
                *z,
                format!("{cas}  {riadok}"),
            );
        }
    }
    if t.riadky.is_empty() {
        let prazdny = if hladaj.is_empty() {
            "(denník je zatiaľ prázdny)".to_string()
        } else {
            format!("(žiadny riadok s „{}“)", text(prvok(s.hwnd, ID_K4_HLADAJ)).trim())
        };
        t.pridaj(vec![String::new(), prazdny], vec![Styl::BEZNY, Styl::CHYBA_HODNOTY], None, String::new());
    }
    let n = t.riadky.len();
    if napln(s, ID_K4_DENNIK, t) {
        posli(prvok(s.hwnd, ID_K4_DENNIK), LVM_ENSUREVISIBLE, n - 1, 0);
    }
}

fn obnov_k4(s: &mut Stav, vynut: bool) {
    obnov_dennik(s);
    // štatistiky – najviac raz za 30 s (prechádzajú všetky priečinky meraní)
    if vynut || s.statistika_cas.is_none_or(|c| c.elapsed().as_secs() >= 30) {
        s.statistika_cas = Some(Instant::now());
        let dnes = dnes();
        let polozky = zoznam(s);
        let mut t = Tabulka::default();
        for z in &polozky {
            let st = prehlad::statistika(&prehlad::merania_zariadenia(&s.u.koren, z), dnes);
            t.pridaj(
                vec![
                    meno(z),
                    st.spolu.to_string(),
                    st.dnes.to_string(),
                    st.hotovych.to_string(),
                    prehlad::velkost(st.objem),
                ],
                vec![Styl::BEZNY; 5],
                Some(z.cislo),
                meno(z),
            );
        }
        napln(s, ID_K4_STAT, t);
        let d = prehlad::dnes_v_dennikoch(
            &[s.dennik_zberaca.text.as_str(), s.dennik_servera.text.as_str()],
            dnes,
            &polozky,
        );
        let t = format!(
            "Dnes: potvrdených aktualizácií {} · riadkov s chybou v denníkoch {} (zlyhala, chyba, No space, nedá …)",
            d.potvrdenych, d.chyb
        );
        nastav_ak_iny(s, ID_K4_DNES, t);
    }
    let sp = prehlad::posledne_spotreby(&s.u.koren, 10);
    let t = if sp.is_empty() { "(zatiaľ nič uložené)".into() } else { sp.join("\r\n") };
    nastav_ak_iny(s, ID_K4_SP_ZOZNAM, t);
}

/// Pás novej verzie zberača (R272): text, rada a tlačidlo; po kliknutí stav inštalácie.
fn obnov_pas(s: &mut Stav) {
    let pas = crate::aktualizacia::pripravena_verzia(&s.u.zberac.ponuky)
        .map(|v| (v, crate::aktualizacia::stav_instalacie(), crate::aktualizacia::plan_automatickej()));
    if pas == s.pas {
        return;
    }
    let zmena_vysky = pas.is_some() != s.pas.is_some();
    if let Some((v, stav, plan)) = &pas {
        let v = prehlad::popis_verzie_s_odtlackom(v);
        nastav_text(prvok(s.hwnd, ID_PAS_TEXT), &format!("Nová verzia zberača {v} je pripravená."));
        // H25: bez kliknutia sa nainštaluje sama, keď vlastník nepracuje s počítačom (najneskôr o 6 h)
        let rada = match (stav, plan) {
            (Some(t), _) => format!("Stav: {t}"),
            (None, Some(p)) => p.clone(),
            (None, None) => "Ak nekliknete, nainštaluje sa sama pri ďalšom spustení zberača.".into(),
        };
        nastav_text(prvok(s.hwnd, ID_PAS_RADA), &rada);
        // SAFETY: náš prvok – po kliknutí sa tlačidlo vypne (inštalácia už čaká)
        unsafe { EnableWindow(prvok(s.hwnd, ID_PAS_TLACIDLO), i32::from(stav.is_none())) };
    }
    s.pas = pas;
    if zmena_vysky {
        rozloz(s);
    }
}

/// Obnoví pás, riadok stavu a vybranú kartu (len keď je okno vidieť, alebo `vynut`).
fn obnov(s: &mut Stav, vynut: bool) {
    // SAFETY: naše okno.
    if !vynut && unsafe { IsWindowVisible(s.hwnd) } == 0 {
        return;
    }
    obnov_pas(s);
    if obnov_subory(s) {
        s.akt = None;
    }
    match s.karta {
        KARTA_PREHLAD => obnov_prehlad(s),
        KARTA_OBRAZY => obnov_k1(s),
        KARTA_MERANIA => obnov_k2(s),
        KARTA_VYSLEDKY => obnov_k3(s),
        KARTA_GRAFY => obnov_grafy(s, vynut),
        KARTA_SERVER => obnov_server(s, vynut),
        _ => obnov_k4(s, vynut),
    }
    let c = crate::cas();
    let stav = format!(
        "Priečinok MERANIA: {}   ·   obnovené {:02}:{:02}:{:02} (každých 5 s)",
        s.u.koren.display(),
        c.3,
        c.4,
        c.5
    );
    nastav_ak_iny(s, ID_STAV, stav);
}

// ---------------------------------------------------------------- ikona v oblasti oznámení

fn udaje_ikony(hwnd: Hwnd, ikona: isize) -> NotifyIconDataW {
    let mut d = NotifyIconDataW {
        velkost: std::mem::size_of::<NotifyIconDataW>() as u32,
        hwnd,
        id: 1,
        priznaky: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        sprava: WM_IKONA,
        ikona,
        tip: [0; 128],
        stav: 0,
        maska_stavu: 0,
        info: [0; 256],
        verzia: 0,
        nadpis_info: [0; 64],
        priznaky_info: 0,
        guid: Guid::default(),
        ikona_bubliny: 0,
    };
    kopiruj(&mut d.tip, "ORCHIDEA – zberač meraní beží (kliknutím otvoríte okno)");
    d
}

fn kopiruj(ciel: &mut [u16], t: &str) {
    let n = ciel.len().saturating_sub(1);
    for (c, z) in ciel[..n].iter_mut().zip(t.encode_utf16()) {
        *c = z;
    }
}

fn pridaj_ikonu(s: &mut Stav) {
    let d = udaje_ikony(s.hwnd, s.ikony.1);
    // SAFETY: štruktúra žije počas volania.
    s.v_oblasti = unsafe { Shell_NotifyIconW(NIM_ADD, &d) } != 0;
}

fn odober_ikonu(s: &mut Stav) {
    if s.v_oblasti {
        let d = udaje_ikony(s.hwnd, 0);
        // SAFETY: štruktúra žije počas volania.
        unsafe { Shell_NotifyIconW(NIM_DELETE, &d) };
        s.v_oblasti = false;
    }
}

/// Časovač inštalácie (R272): kým inštalácia čaká, každých 250 ms.
const CASOVAC_INSTALACIE: usize = 2;

/// R272: inštaláciu novej verzie robí vlákno samoaktualizácie a proces potom ukončí – ikona pri hodinách by ostala
/// ako „duch“ vedľa ikony novej verzie. Keď inštalácia začne, ikona sa odoberie; ak sa zberač do 10 s nezavrel
/// (výmena sa nespustila), vráti sa.
fn sleduj_instalaciu(s: &mut Stav) {
    if !crate::aktualizacia::ziadost_instalacie() {
        // SAFETY: časovač nášho okna (zrušenie neexistujúceho nevadí).
        unsafe { KillTimer(s.hwnd, CASOVAC_INSTALACIE) };
        return;
    }
    // SAFETY: časovač nášho okna (nastavenie znova len obnoví interval).
    unsafe { SetTimer(s.hwnd, CASOVAC_INSTALACIE, 250, std::ptr::null()) };
    let instaluje = crate::aktualizacia::stav_instalacie().is_some_and(|t| t.starts_with("inštalujem"));
    match s.ikona_pred_instalaciou {
        None if instaluje && s.v_oblasti && !s.ikona_vratena => {
            odober_ikonu(s);
            s.ikona_pred_instalaciou = Some(Instant::now());
        }
        Some(c) if c.elapsed().as_secs() >= 10 => {
            s.ikona_pred_instalaciou = None;
            s.ikona_vratena = true;
            pridaj_ikonu(s);
        }
        _ => {}
    }
}

/// Krížik: okno sa skryje, zberač beží ďalej (prvýkrát bublina pri hodinách).
fn skry(s: &mut Stav) {
    // SAFETY: naše okno.
    unsafe { ShowWindow(s.hwnd, SW_HIDE) };
    crate::aktualizacia::okno_viditelne(false);
    if !s.v_oblasti {
        pridaj_ikonu(s);
    }
    if !s.bublina && s.v_oblasti && !s.skuska {
        s.bublina = true;
        let mut d = udaje_ikony(s.hwnd, s.ikony.1);
        d.priznaky = NIF_INFO;
        d.priznaky_info = NIIF_INFO;
        kopiruj(&mut d.nadpis_info, NAZOV_SPRAV);
        kopiruj(&mut d.info, "Zberač beží ďalej a zbiera merania. Okno otvoríte ikonou pri hodinách.");
        // SAFETY: štruktúra žije počas volania.
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
    }
}

fn ukaz(s: &mut Stav) {
    // SAFETY: naše okno.
    unsafe {
        ShowWindow(s.hwnd, SW_SHOW);
        if IsIconic(s.hwnd) != 0 {
            ShowWindow(s.hwnd, SW_RESTORE);
        }
        SetForegroundWindow(s.hwnd);
    }
    crate::aktualizacia::okno_viditelne(true);
    obnov(s, true);
}

/// Ponuka ikony: „Otvoriť okno“, „Služba sledovania pozretého…“ (H17), „Ukončiť zberač…“.
fn ponuka(hwnd: Hwnd) {
    let (otvor, sledovanie, koniec) =
        (w("Otvoriť okno"), w("Služba sledovania pozretého…"), w("Ukončiť zberač…"));
    // SAFETY: ponuku vytvoríme a zrušíme tu; reťazce žijú počas TrackPopupMenu.
    let volba = unsafe {
        let m = CreatePopupMenu();
        AppendMenuW(m, MF_STRING, PONUKA_OTVOR as usize, otvor.as_ptr());
        AppendMenuW(m, MF_STRING, PONUKA_SLEDOVANIE as usize, sledovanie.as_ptr());
        AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(m, MF_STRING, PONUKA_KONIEC as usize, koniec.as_ptr());
        SetMenuDefaultItem(m, PONUKA_OTVOR as u32, 0);
        let mut b = Bod::default();
        GetCursorPos(&mut b);
        // ponuka sa inak nezavrie kliknutím mimo nej
        SetForegroundWindow(hwnd);
        let v = TrackPopupMenu(
            m,
            TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
            b.x,
            b.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        PostMessageW(hwnd, 0, 0, 0);
        DestroyMenu(m);
        v
    };
    match volba {
        PONUKA_OTVOR => {
            s_stavom(ukaz);
        }
        PONUKA_SLEDOVANIE => sledovanie_okno(hwnd),
        PONUKA_KONIEC => ukonci(hwnd),
        _ => {}
    }
}

fn ukonci(hwnd: Hwnd) {
    if sprava(
        hwnd,
        "Zberač prestane zbierať merania. Naozaj ukončiť?",
        MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
    ) == IDYES
    {
        s_stavom(odober_ikonu);
        // SAFETY: naše okno – WM_DESTROY ukončí slučku správ.
        unsafe { DestroyWindow(hwnd) };
    }
}

// ---------------------------------------------------------------- príkazy

/// Uloží spotrebu z poľa okna; vráti uložený riadok alebo chybu pre používateľa.
fn uloz_spotrebu(s: &mut Stav) -> Result<String, String> {
    let n = prehlad::precitaj_spotrebu(&text(prvok(s.hwnd, ID_K4_SP_POLE)))?;
    let c = crate::cas();
    prehlad::uloz_spotrebu(&s.u.koren, c, n).map_err(|e| format!("Spotrebu sa nepodarilo uložiť: {e}"))?;
    obnov_k4(s, false);
    Ok(prehlad::riadok_spotreby(c, n).trim_end().to_string())
}

/// Tlačidlo „Exportovať…“: dialóg „Uložiť ako“ (PDF, Excel, Word, webová stránka, CSV) → zostava meraní
/// (`export::uloz_zostavu`, vlastný kód) → ponuka otvoriť súbor.
fn exportuj(hwnd: Hwnd, koren: &Path) {
    use crate::export::Format;
    const FORMATY: [(&str, &str); 5] = [
        ("PDF (*.pdf)", "pdf"),
        ("Excel (*.xlsx)", "xlsx"),
        ("Word (*.docx)", "docx"),
        ("Webová stránka (*.html)", "html"),
        ("CSV – tabuľka (*.csv)", "csv"),
    ];
    let mut filter: Vec<u16> = Vec::new();
    for (popis, pripona) in FORMATY {
        filter.extend(popis.encode_utf16().chain([0]));
        filter.extend(format!("*.{pripona}").encode_utf16().chain([0]));
    }
    filter.push(0);
    let c = prehlad::miestny(prehlad::teraz_s());
    let mut buf = [0u16; 1024];
    let predvolene: Vec<u16> =
        format!("ORCHIDEA merania {}-{:02}-{:02}.pdf", c.0, c.1, c.2).encode_utf16().collect();
    buf[..predvolene.len()].copy_from_slice(&predvolene);
    let (nadpis, pripona) = (w("Exportovať zostavu meraní"), w("pdf"));
    let mut o = OpenFileNameW {
        velkost: std::mem::size_of::<OpenFileNameW>() as u32,
        vlastnik: hwnd,
        instancia: 0,
        filter: filter.as_ptr(),
        vlastny_filter: std::ptr::null_mut(),
        max_vlastny: 0,
        index_filtra: 1,
        subor: buf.as_mut_ptr(),
        max_subor: buf.len() as u32,
        nazov_suboru: std::ptr::null_mut(),
        max_nazov: 0,
        pociatocny: std::ptr::null(),
        nadpis: nadpis.as_ptr(),
        // prepísať len so súhlasom, bez „len na čítanie“, nemeniť aktuálny priečinok, cesta musí byť, nový vzhľad
        priznaky: 0x2 | 0x4 | 0x8 | 0x800 | 0x8_0000,
        posun_suboru: 0,
        posun_pripony: 0,
        pripona: pripona.as_ptr(),
        data: 0,
        hak: std::ptr::null(),
        sablona: std::ptr::null(),
        rezerva_ptr: std::ptr::null_mut(),
        rezerva: 0,
        priznaky_ex: 0,
    };
    // H25: počas výberu súboru a ukladania zostavy sa zberač sám neaktualizuje
    let _dialog = crate::aktualizacia::OtvorenyDialog::novy();
    // SAFETY: štruktúra a vyrovnávacie pamäte žijú počas modálneho dialógu.
    if unsafe { GetSaveFileNameW(&mut o) } == 0 {
        return;
    }
    let n = buf.iter().position(|&z| z == 0).unwrap_or(buf.len());
    let mut ciel = PathBuf::from(String::from_utf16_lossy(&buf[..n]));
    if Format::z_cesty(&ciel).is_none() {
        let i = (o.index_filtra.max(1) as usize - 1).min(FORMATY.len() - 1);
        let mut s = ciel.into_os_string();
        s.push(format!(".{}", FORMATY[i].1));
        ciel = PathBuf::from(s);
    }
    match crate::export::uloz_zostavu(koren, &ciel) {
        Ok((f, bajtov)) => {
            let t = format!(
                "Zostava meraní je uložená ({}, {} kB):\n{}\n\nOtvoriť ju teraz?",
                f.pripona().to_uppercase(),
                bajtov.div_ceil(1024),
                ciel.display()
            );
            if sprava(hwnd, &t, MB_YESNO) == 6 {
                otvor(hwnd, &ciel.to_string_lossy(), None);
            }
        }
        Err(e) => {
            sprava(hwnd, &format!("Export sa nepodaril: {e}"), MB_OK | MB_ICONERROR);
        }
    }
}

fn otvor(hwnd: Hwnd, program: &str, parameter: Option<&Path>) {
    let (op, p) = (w("open"), w(program));
    let par = parameter.map(|x| w(&format!("\"{}\"", x.display())));
    // SAFETY: reťazce žijú počas volania; ShellExecuteW otvorí Prieskumníka alebo Poznámkový blok.
    unsafe {
        ShellExecuteW(
            hwnd,
            op.as_ptr(),
            p.as_ptr(),
            par.as_ref().map_or(std::ptr::null(), |x| x.as_ptr()),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
}

/// Zdroj denníka (vlastné prepínače „Denník zberača“ / „Denník servera“).
fn vyber_dennik(s: &mut Stav, server: bool) {
    s.dennik_servera_vybrany = server;
    zapni(s.hwnd, &[ID_K4_ZBERAC, ID_K4_SERVER], if server { ID_K4_SERVER } else { ID_K4_ZBERAC });
    obnov_dennik(s);
}

/// Vybraný graf (prepínače karty Grafy).
fn vyber_graf(s: &mut Stav, i: usize) {
    let Some((druh, _)) = grafy::DRUHY.get(i) else { return };
    s.graf = *druh;
    let skupina: Vec<i32> = (0..grafy::DRUHY.len() as i32).map(|j| ID_K5_DRUH + j).collect();
    zapni(s.hwnd, &skupina, ID_K5_DRUH + i as i32);
    vykresli_graf(s);
}

fn prikaz(hwnd: Hwnd, id: i32, kod: usize) {
    // vlastné tlačidlá posielajú pri rýchlom druhom kliknutí „dvojklik“ – je to tiež kliknutie
    let klik = kod == 0 || kod == BN_DOUBLECLICKED;
    match id {
        ID_PAS_TLACIDLO if klik => {
            crate::aktualizacia::ziadaj_instalaciu();
            s_stavom(obnov_pas);
        }
        ID_TEMA_TMAVA | ID_TEMA_SVETLA if klik => {
            s_stavom(|s| prepni_temu(s, id == ID_TEMA_TMAVA));
        }
        ID_EXPORT if klik => {
            if let Some(koren) = s_stavom(|s| s.u.koren.clone()) {
                exportuj(hwnd, &koren);
            }
        }
        ID_SLEDOVANIE if klik => sledovanie_okno(hwnd),
        ID_K3_OTVOR if klik => {
            let p = s_stavom(|s| {
                let i = posli(prvok(s.hwnd, ID_K3_VYBER), CB_GETCURSEL, 0, 0);
                usize::try_from(i).ok().and_then(|i| s.zaznamy_k3.get(i)).map(|x| x.1.clone())
            })
            .flatten();
            match p {
                Some(p) => otvor(hwnd, "notepad.exe", Some(&p)),
                None => {
                    sprava(hwnd, "Žiadna krabička zatiaľ nemá dokončené meranie.", MB_OK);
                }
            }
        }
        ID_K4_ZBERAC | ID_K4_SERVER if klik => {
            s_stavom(|s| vyber_dennik(s, id == ID_K4_SERVER));
        }
        ID_K4_HLADAJ if kod == EN_CHANGE => {
            s_stavom(obnov_dennik);
        }
        ID_K4_SP_ULOZ if klik => {
            if let Some(Err(e)) = s_stavom(uloz_spotrebu) {
                sprava(hwnd, &e, MB_OK | MB_ICONWARNING);
            }
        }
        i if klik && (ID_K5_DRUH..ID_K5_DRUH + grafy::DRUHY.len() as i32).contains(&i) => {
            s_stavom(|s| vyber_graf(s, (i - ID_K5_DRUH) as usize));
        }
        _ => {}
    }
}

/// Oznámenia prvkov (WM_NOTIFY): vlastné kreslenie zoznamov, tipy, Ctrl+C, dvojklik na meranie.
fn oznam(hwnd: Hwnd, lp: isize) -> isize {
    // SAFETY: lp ukazuje na NMHDR odosielateľa (dokumentácia WM_NOTIFY), platí počas spracovania.
    let n = unsafe { &*(lp as *const Nmhdr) };
    let id = n.id as i32;
    if !ZOZNAMY.contains(&id) {
        return 0;
    }
    match n.kod {
        NM_CUSTOMDRAW => kresli_zoznam(id, lp),
        LVN_GETINFOTIPW => {
            // SAFETY: lp ukazuje na NMLVGETINFOTIPW; do pszText zapíšeme najviac cchTextMax znakov s nulou.
            unsafe {
                let t = &mut *(lp as *mut NmLvGetInfoTip);
                let tip = s_vzhladom(|v| {
                    v.zoznamy.get(&id).and_then(|z| z.tipy.get(t.polozka.max(0) as usize).cloned())
                })
                .flatten()
                .filter(|x| !x.is_empty());
                if let Some(tip) = tip
                    && !t.text.is_null()
                    && t.max > 1
                {
                    let u: Vec<u16> = tip.encode_utf16().take(t.max as usize - 1).collect();
                    std::ptr::copy_nonoverlapping(u.as_ptr(), t.text, u.len());
                    *t.text.add(u.len()) = 0;
                }
            }
            0
        }
        LVN_KEYDOWN => {
            // SAFETY: lp ukazuje na NMLVKEYDOWN.
            let kluc = unsafe { (*(lp as *const NmLvKeyDown)).kluc };
            // SAFETY: GetKeyState nemá predpoklady.
            if kluc == u16::from(b'C') && unsafe { GetKeyState(VK_CONTROL) } < 0 {
                kopiruj_vyber(hwnd, n.od);
            }
            0
        }
        NM_DBLCLK if id == ID_K2_MERANIA => {
            let p = s_stavom(|s| {
                vybrany_riadok(prvok(s.hwnd, ID_K2_MERANIA)).and_then(|i| s.merania_cesty.get(i).cloned())
            })
            .flatten();
            if let Some(p) = p {
                otvor(hwnd, &p.display().to_string(), None);
            }
            0
        }
        _ => 0,
    }
}

/// Klik na pás kariet.
fn klik_na_karty(lp: isize) {
    let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
    let karta = s_vzhladom(|v| v.karty.iter().position(|r| r.obsahuje(x, y))).flatten();
    if let Some(k) = karta {
        s_stavom(|s| prepni(s, k));
    }
}

extern "system" fn okno_proc(hwnd: Hwnd, m: u32, wp: usize, lp: isize) -> isize {
    match m {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps = PaintStruct::nova();
            // SAFETY: BeginPaint/EndPaint v páre.
            unsafe {
                let hdc = BeginPaint(hwnd, &mut ps);
                kresli_okno(hwnd, hdc);
                EndPaint(hwnd, &ps);
            }
            0
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => farba_prvku(m, wp as isize, lp),
        WM_DRAWITEM => {
            // SAFETY: lp ukazuje na DRAWITEMSTRUCT (dokumentácia WM_DRAWITEM), platí počas spracovania.
            kresli_prvok(unsafe { &*(lp as *const DrawItemStruct) });
            1
        }
        WM_MEASUREITEM => {
            // SAFETY: lp ukazuje na MEASUREITEMSTRUCT (výber krabičky s vlastným kreslením); GetDpiForWindow nemá
            // predpoklady.
            unsafe {
                let mi = &mut *(lp as *mut MeasureItemStruct);
                mi.vyska = skaluj(24, GetDpiForWindow(hwnd).max(96)) as u32;
            }
            1
        }
        WM_LBUTTONDOWN => {
            klik_na_karty(lp);
            0
        }
        WM_COMMAND => {
            prikaz(hwnd, (wp & 0xFFFF) as i32, (wp >> 16) & 0xFFFF);
            0
        }
        WM_NOTIFY => oznam(hwnd, lp),
        WM_GRAF => {
            s_stavom(vykresli_graf);
            0
        }
        WM_TIMER => {
            match wp {
                9 => {
                    println!("okno: ❌ skúška okna nedobehla včas");
                    // SAFETY: koniec skúšky.
                    unsafe { PostQuitMessage(3) };
                }
                CASOVAC_INSTALACIE => {
                    s_stavom(sleduj_instalaciu);
                }
                _ => {
                    s_stavom(|s| {
                        // H25: nová verzia sa po automatickej inštalácii ukáže tak ako toto okno (vidieť / skryté)
                        // SAFETY: naše okno.
                        crate::aktualizacia::okno_viditelne(unsafe { IsWindowVisible(s.hwnd) } != 0);
                        sleduj_instalaciu(s);
                        obnov(s, false)
                    });
                }
            }
            0
        }
        WM_IKONA => {
            match (lp as u32) & 0xFFFF {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                    s_stavom(ukaz);
                }
                WM_RBUTTONUP | WM_CONTEXTMENU => ponuka(hwnd),
                _ => {}
            }
            0
        }
        WM_UKAZ => {
            s_stavom(ukaz);
            0
        }
        WM_SKUSKA => {
            skuska(hwnd);
            0
        }
        WM_SIZE => {
            if wp != 1 {
                s_stavom(rozloz);
            }
            0
        }
        WM_GETMINMAXINFO => {
            // SAFETY: GetDpiForWindow nemá predpoklady; lp ukazuje na MINMAXINFO (dokumentácia).
            unsafe {
                let dpi = GetDpiForWindow(hwnd).max(96);
                let mm = &mut *(lp as *mut MinMaxInfo);
                mm.min_sledovanie = Bod { x: skaluj(940, dpi), y: skaluj(600, dpi) };
            }
            0
        }
        WM_DPICHANGED => {
            // SAFETY: lp ukazuje na navrhnutý obdĺžnik okna (dokumentácia WM_DPICHANGED).
            unsafe {
                let r = &*(lp as *const Rect);
                SetWindowPos(hwnd, 0, r.l, r.t, r.r - r.l, r.b - r.t, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            s_stavom(|s| {
                s.dpi = (wp & 0xFFFF) as u32;
                vytvor_fonty(s);
                for (&id, stlpce) in &s.stlpce {
                    for (i, (_, sirka)) in stlpce.iter().enumerate() {
                        posli(prvok(s.hwnd, id), LVM_SETCOLUMNWIDTH, i, skaluj(*sirka, s.dpi) as isize);
                    }
                }
                s.zoznamy.remove(&ID_K3_VYSLEDKY);
                rozloz(s);
                obnov(s, true);
            });
            0
        }
        WM_CLOSE => {
            s_stavom(skry);
            0
        }
        WM_DESTROY => {
            s_stavom(odober_ikonu);
            // SAFETY: koniec slučky správ.
            unsafe { PostQuitMessage(0) };
            0
        }
        m if m != 0 && m == TASKBAR_CREATED.load(Ordering::Relaxed) => {
            // panel úloh sa spustil znova (Prieskumník) – ikona sa pridá znova
            s_stavom(|s| {
                s.v_oblasti = false;
                pridaj_ikonu(s);
            });
            0
        }
        // SAFETY: ostatné správy spracuje Windows.
        _ => unsafe { DefWindowProcW(hwnd, m, wp, lp) },
    }
}

// ---------------------------------------------------------------- skúška v CI

/// Vzhľad bunky zoznamu (skúška).
fn styl_bunky(id: i32, riadok: usize, stlpec: usize) -> Styl {
    s_vzhladom(|v| v.zoznamy.get(&id).and_then(|z| z.styly.get(riadok)?.get(stlpec).copied()))
        .flatten()
        .unwrap_or_default()
}

/// Prejde všetky karty aj grafy, vzhľad tmavý a svetlý, uloží spotrebu, skúsi hľadanie a krížik; vypíše výsledok
/// a ukončí slučku (0 = v poriadku).
fn skuska(hwnd: Hwnd) {
    let mut chyby = 0;
    let mut over = |ok: bool, t: String| {
        println!("okno: {} {t}", if ok { "✅" } else { "❌" });
        chyby += usize::from(!ok);
    };
    let zoznam_hwnd = |id: i32| prvok(hwnd, id);
    // vzhľad: tmavý predvolený
    let p = paleta();
    over(p.tmava && s_stavom(|s| s.tmava) == Some(true), "vzhľad – tmavý režim predvolený (téma Noc)".into());
    let bk = posli(zoznam_hwnd(ID_K1_AKT), LVM_GETBKCOLOR, 0, 0) as u32;
    over(
        bk == colorref(p.zoznam),
        format!("vzhľad – pozadie tabuliek #{:06X} (COLORREF {bk:06X})", p.zoznam),
    );
    let titulok = s_stavom(|s| s.titulok).unwrap_or(-1);
    println!(
        "okno: titulok okna tmavý: {}",
        if titulok == 0 { "áno".into() } else { format!("nie (0x{titulok:08X})") }
    );
    // karta Prehľad
    s_stavom(|s| prepni(s, KARTA_PREHLAD));
    let datum = text(zoznam_hwnd(ID_K0_DATUM));
    over(datum.contains(" 20") && datum.contains(':'), format!("karta Prehľad – {datum}"));
    let pc = zoznam_hwnd(ID_K0_POCASIE);
    over(pocet(pc) > 0, format!("karta Prehľad – počasie: {} | {}", bunka(pc, 0, 0), bunka(pc, 0, 1)));
    let dn = zoznam_hwnd(ID_K0_DNES);
    over(
        pocet(dn) >= 5,
        format!("karta Prehľad – dnes {} riadkov: {} = {}", pocet(dn), bunka(dn, 0, 0), bunka(dn, 0, 1)),
    );
    let spoj = (0..pocet(dn)).find(|&i| bunka(dn, i, 0) == "Krabičky bez spojenia");
    over(
        spoj.is_some(),
        format!("karta Prehľad – bez spojenia: {}", spoj.map_or("riadok chýba".into(), |i| bunka(dn, i, 1))),
    );
    // H91: ako krabičky naozaj bežia – skúšobný denník servera (stanica IPTV, meranie dokončené)
    let bh = zoznam_hwnd(ID_K0_BEH);
    for i in 0..pocet(bh) {
        println!(
            "okno: karta Prehľad – beží: {} = {} ({})",
            bunka(bh, i, 0).trim(),
            bunka(bh, i, 1),
            bunka(bh, i, 2)
        );
    }
    let stanica = (0..pocet(bh)).find(|&i| bunka(bh, i, 0) == "Prehrávanie").map(|i| bunka(bh, i, 1));
    over(
        pocet(bh) > 0
            && bunka(bh, 0, 0).starts_with("01 ")
            && stanica.as_deref().is_some_and(|t| t.contains("stanica")),
        format!("karta Prehľad – ako krabičky bežia: {} riadkov, {}", pocet(bh), stanica.unwrap_or_default()),
    );
    // karta 1
    s_stavom(|s| prepni(s, KARTA_OBRAZY));
    let (k, a) = (zoznam_hwnd(ID_K1_KARTY), zoznam_hwnd(ID_K1_AKT));
    over(
        pocet(k) > 0,
        format!("karta 1 – zapísané karty {}: {} · {}", pocet(k), bunka(k, 0, 2), bunka(k, 0, 3)),
    );
    for i in 0..pocet(k) {
        println!("okno: karta 1 – disk: {} · druhý oddiel: {}", bunka(k, i, 1), bunka(k, i, 6));
    }
    over(
        (0..pocet(k)).any(|i| {
            bunka(k, i, 1) == "SD karta v čítačke kariet · 62,3 GB" && bunka(k, i, 6) == "ORCHIDEA · 59,5 GB"
        }),
        "karta 1 – SD karta v čítačke kariet a druhý oddiel ORCHIDEA".into(),
    );
    over(
        pocet(a) > 0,
        format!(
            "karta 1 – aktualizácie {}: {} · {} → {} · {}",
            pocet(a),
            bunka(a, 0, 1),
            bunka(a, 0, 2),
            bunka(a, 0, 3),
            bunka(a, 0, 4)
        ),
    );
    let potvrdena = (0..pocet(a)).find(|&i| bunka(a, i, 4) == "potvrdená");
    over(
        potvrdena.is_some_and(|i| styl_bunky(ID_K1_AKT, i, 4).ton == Ton::Uspech),
        "karta 1 – farby udalostí: potvrdená zelená".into(),
    );
    let t = text(zoznam_hwnd(ID_K1_TERAZ));
    over(t.starts_with("Krabičky teraz"), format!("karta 1 – {t}"));
    // karta 2
    s_stavom(|s| prepni(s, KARTA_MERANIA));
    let m = zoznam_hwnd(ID_K2_MERANIA);
    for i in 0..pocet(m) {
        println!(
            "okno: karta 2 – {} · {} · {} · {}",
            bunka(m, i, 0),
            bunka(m, i, 1),
            bunka(m, i, 3),
            bunka(m, i, 4)
        );
    }
    over(pocet(m) >= 3, format!("karta 2 – riadkov {}", pocet(m)));
    let bez_spravy = (0..pocet(m)).find(|&i| bunka(m, i, 3).starts_with("bez správy"));
    over(
        bez_spravy.is_some_and(|i| styl_bunky(ID_K2_MERANIA, i, 3) == Styl::ton(Ton::Chyba)),
        "karta 2 – „bez správy“ červeno a tučne".into(),
    );
    // karta 3
    s_stavom(|s| prepni(s, KARTA_VYSLEDKY));
    let v = zoznam_hwnd(ID_K3_VYSLEDKY);
    for i in 0..pocet(v) {
        println!("okno: karta 3 – {}: {} | {}", bunka(v, i, 0), bunka(v, i, 1), bunka(v, i, 2));
    }
    over(pocet(v) == prehlad::UKAZOVATELE.len() + 3, format!("karta 3 – riadkov {}", pocet(v)));
    let hodnotenie = (0..pocet(v)).find(|&i| bunka(v, i, 0) == "Hodnotenie");
    if let Some(i) = hodnotenie {
        let (a, b) = (bunka(v, i, 1), bunka(v, i, 2));
        over(
            a == "Super"
                && styl_bunky(ID_K3_VYSLEDKY, i, 1) == farby::styl_hodnotenia(prehlad::Hodnotenie::Super),
            format!("karta 3 – hodnotenie: 01 {a}, 02 {b} · prečo 01: {}", bunka(v, i + 1, 1)),
        );
    }
    let hevc = (0..pocet(v)).find(|&i| bunka(v, i, 0) == "HEVC 1080p, 4 vlákna");
    if let Some(i) = hevc {
        let (a, b) = (styl_bunky(ID_K3_VYSLEDKY, i, 1), styl_bunky(ID_K3_VYSLEDKY, i, 2));
        over(
            a.tucne != b.tucne && a.ton == Ton::Uspech,
            format!("karta 3 – najlepší výkon HEVC tučne ({} / {})", a.tucne, b.tucne),
        );
    }
    let najvyssia = (0..pocet(v)).find(|&i| bunka(v, i, 0) == "Teplota najvyššia");
    over(
        najvyssia.is_some_and(|i| styl_bunky(ID_K3_VYSLEDKY, i, 1).ton == Ton::Uspech),
        format!(
            "karta 3 – teplota pod 50 °C zelená: {}",
            najvyssia.map_or(String::new(), |i| bunka(v, i, 1))
        ),
    );
    over(styl_bunky(ID_K3_VYSLEDKY, 1, 0).tucne, "karta 3 – názvy ukazovateľov tučne".into());
    let hl = zoznam_hwnd(ID_K3_HLASENIA);
    over(
        pocet(hl) > 0 && !bunka(hl, 0, 2).is_empty(),
        format!("karta 3 – hlásenia: {} · {}", bunka(hl, 0, 0), bunka(hl, 0, 2)),
    );
    // karta Grafy: každý graf nakreslený, čiary oboch krabičiek vo farbe krabičky
    s_stavom(|s| prepni(s, KARTA_GRAFY));
    for (i, (druh, nazov)) in grafy::DRUHY.iter().enumerate() {
        prikaz(hwnd, ID_K5_DRUH + i as i32, 0);
        let mut r = Rect::default();
        // SAFETY: náš prvok.
        unsafe { GetClientRect(zoznam_hwnd(ID_K5_GRAF), &mut r) };
        let (pre, body) = GRAF.with(|g| {
            let g = g.borrow();
            let Some((pre, obraz)) = g.get(&ID_K5_GRAF) else { return ((-1, -1), [0, 0]) };
            (*pre, [1, 2].map(|c| grafy::body_farby(obraz, paleta().zariadenie(c))))
        });
        let ma = s_stavom(|s| grafy::ma_udaje(*druh, &s.grafy)).unwrap_or(false);
        let ok =
            pre == (r.r, r.b) && r.r > 0 && ma && (*druh == grafy::Druh::Hevc || body.iter().all(|&n| n > 0));
        over(
            ok,
            format!(
                "karta Grafy – {nazov}: {}×{} bodov, farba 01 {} bodov, farba 02 {} bodov",
                pre.0, pre.1, body[0], body[1]
            ),
        );
    }
    let krivky = s_stavom(|s| {
        s.grafy.krivky.iter().map(|r| format!("{} ({} bodov)", r.meno, r.body.len())).collect::<Vec<_>>()
    })
    .unwrap_or_default();
    over(krivky.len() >= 2, format!("karta Grafy – krivky teploty: {}", krivky.join(", ")));
    // karta Server zberača: zhrnutie, námaha, súvislosti, graf 24 h
    s_stavom(|s| prepni(s, KARTA_SERVER));
    let zhrnutie = text(zoznam_hwnd(ID_K6_ZHRNUTIE));
    println!("okno: karta Server – zhrnutie: {}", zhrnutie.replace("\r\n", " "));
    over(zhrnutie.starts_with("Najviac námahy: "), "karta Server – zhrnutie pre človeka".into());
    let nm = zoznam_hwnd(ID_K6_NAMAHA);
    for i in 0..pocet(nm) {
        println!(
            "okno: karta Server – námaha: {} · {} · {}",
            bunka(nm, i, 0),
            bunka(nm, i, 1),
            bunka(nm, i, 2)
        );
    }
    over(
        pocet(nm) > 0 && bunka(nm, 0, 0) == "sťahovanie z GitHubu",
        format!("karta Server – najväčšia námaha hore: {}", bunka(nm, 0, 0)),
    );
    let sv = zoznam_hwnd(ID_K6_SUVIS);
    for i in 0..pocet(sv) {
        println!("okno: karta Server – {}: {}", bunka(sv, i, 0), bunka(sv, i, 1));
    }
    let (pre, body) = GRAF.with(|g| {
        let g = g.borrow();
        let Some((pre, obraz)) = g.get(&ID_K6_GRAF) else { return ((-1, -1), 0) };
        (*pre, grafy::body_farby(obraz, paleta().zariadenia[0]))
    });
    over(
        pre.0 > 0 && body > 0,
        format!("karta Server – graf 24 h: {}×{} bodov, čiara vyťaženia {body} bodov", pre.0, pre.1),
    );
    // karta Denník: denník, hľadanie, štatistika, spotreba
    s_stavom(|s| prepni(s, KARTA_DENNIK));
    let d = zoznam_hwnd(ID_K4_DENNIK);
    over(pocet(d) > 0, format!("karta Denník – denník zberača {} riadkov", pocet(d)));
    nastav_text(zoznam_hwnd(ID_K4_HLADAJ), "zlyhala");
    s_stavom(obnov_dennik);
    over(
        pocet(d) > 0 && (0..pocet(d)).all(|i| bunka(d, i, 1).contains("zlyhala")),
        format!("karta Denník – hľadanie „zlyhala“: {} riadkov", pocet(d)),
    );
    over(
        styl_bunky(ID_K4_DENNIK, 0, 1) == Styl::ton(Ton::Chyba),
        "karta Denník – riadok so zlyhaním červeno a tučne".into(),
    );
    nastav_text(zoznam_hwnd(ID_K4_HLADAJ), "");
    prikaz(hwnd, ID_K4_SERVER, 0);
    over(
        pocet(d) > 0,
        format!(
            "karta Denník – denník servera {} riadkov: {}",
            pocet(d),
            bunka(d, pocet(d).saturating_sub(1), 1)
        ),
    );
    let mac = (0..pocet(d)).any(|i| bunka(d, i, 1).contains("02-00-00-00-00-0"));
    over(!mac, "karta Denník – denník bez MAC adries (krabičky ako „NN Názov“)".into());
    prikaz(hwnd, ID_K4_ZBERAC, 0);
    let st = zoznam_hwnd(ID_K4_STAT);
    over(
        pocet(st) > 0,
        format!("karta Denník – štatistika {}: {} meraní {}", pocet(st), bunka(st, 0, 0), bunka(st, 0, 1)),
    );
    println!("okno: karta Denník – {}", text(zoznam_hwnd(ID_K4_DNES)));
    nastav_text(zoznam_hwnd(ID_K4_SP_POLE), "37");
    let r = s_stavom(uloz_spotrebu);
    over(
        matches!(&r, Some(Ok(t)) if t.ends_with("týždeň 37 %")),
        format!("karta Denník – spotreba uložená: {r:?}"),
    );
    nastav_text(zoznam_hwnd(ID_K4_SP_POLE), "150");
    let r = s_stavom(uloz_spotrebu);
    over(matches!(r, Some(Err(_))), "karta Denník – 150 % odmietnuté".into());
    over(
        text(zoznam_hwnd(ID_K4_SP_ZOZNAM)).contains("týždeň 37 %"),
        "karta Denník – uložená spotreba je v zozname".into(),
    );
    // vzhľad: svetlý a späť tmavý – uloží sa do nastavenia, priečinok ostane
    let nastavenie = || subor_nastavenia().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    prikaz(hwnd, ID_TEMA_SVETLA, 0);
    let svetla = farby::paleta(false);
    let bk = posli(zoznam_hwnd(ID_K4_DENNIK), LVM_GETBKCOLOR, 0, 0) as u32;
    let n = nastavenie();
    over(
        bk == colorref(svetla.zoznam)
            && prehlad::hodnota_nastavenia(&n, "tema") == Some("svetla")
            && n.contains("priecinok="),
        format!("vzhľad – svetlý: pozadie #{:06X}, uložené tema=svetla, priecinok ostal", svetla.zoznam),
    );
    s_stavom(|s| prepni(s, KARTA_GRAFY));
    let body = GRAF
        .with(|g| g.borrow().get(&ID_K5_GRAF).map_or(0, |x| grafy::body_farby(&x.1, svetla.zariadenie(1))));
    over(body > 0, format!("vzhľad – graf vo svetlom režime: farba 01 {body} bodov"));
    prikaz(hwnd, ID_TEMA_TMAVA, 0);
    over(
        prehlad::hodnota_nastavenia(&nastavenie(), "tema") == Some("tmava") && paleta().tmava,
        "vzhľad – späť tmavý, uložené tema=tmava".into(),
    );
    // pás novej verzie a krížik
    // SAFETY: naše okno a prvky.
    let pas = unsafe { IsWindowVisible(zoznam_hwnd(ID_PAS_TLACIDLO)) } != 0;
    println!("okno: pás novej verzie: {}", if pas { "ukázaný" } else { "skrytý (nová verzia nie je)" });
    // SAFETY: správa nášmu oknu.
    unsafe { SendMessageW(hwnd, WM_CLOSE, 0, 0) };
    // SAFETY: naše okno.
    let skryte = unsafe { IsWindowVisible(hwnd) } == 0;
    over(skryte, "krížik – okno skryté, zberač beží ďalej".into());
    let ikona = s_stavom(|s| s.v_oblasti).unwrap_or(false);
    println!("okno: ikona v oblasti oznámení: {}", if ikona { "áno" } else { "nie (panel úloh nie je)" });
    s_stavom(ukaz);
    // SAFETY: naše okno.
    over(unsafe { IsWindowVisible(hwnd) } != 0, "ikona – okno znova otvorené".into());
    if chyby == 0 {
        println!("okno: ✅ skúška okna prešla");
    }
    s_stavom(odober_ikonu);
    // SAFETY: koniec skúšky – návratový kód podľa výsledku.
    unsafe { PostQuitMessage(i32::from(chyby > 0)) };
}

// ---------------------------------------------------------------- hlavné okno

/// Zoznam (ListView) s vlastným kreslením riadkov a hlavičky.
fn zoznam_novy(hwnd: Hwnd, id: i32, jeden_vyber: bool) -> Hwnd {
    let h = prvok_novy(
        hwnd,
        "SysListView32",
        "",
        WS_TABSTOP
            | LVS_REPORT
            | LVS_SHOWSELALWAYS
            | LVS_NOSORTHEADER
            | if jeden_vyber { LVS_SINGLESEL } else { 0 },
        0,
        id,
    );
    posli(
        h,
        LVM_SETEXTENDEDLISTVIEWSTYLE,
        0,
        LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP | LVS_EX_INFOTIP,
    );
    let hlavicka = posli(h, LVM_GETHEADER, 0, 0);
    if hlavicka != 0 {
        // SAFETY: hlavička je náš prvok; pôvodnú procedúru si zapamätáme a voláme pre ostatné správy.
        let povodna =
            unsafe { SetWindowLongPtrW(hlavicka, GWLP_WNDPROC, hlavicka_proc as *const () as isize) };
        HLAVICKY.with(|x| x.borrow_mut().insert(hlavicka, (povodna, id)));
    }
    h
}

/// Tlačidlo s vlastným kreslením (farby témy).
fn tlacidlo(hwnd: Hwnd, text: &str, id: i32, styl: u32) -> Hwnd {
    prvok_novy(hwnd, "BUTTON", text, WS_TABSTOP | BS_OWNERDRAW | styl, 0, id)
}

/// Otvorí okno zberača a vráti sa po „Ukončiť zberač…“ (návratový kód programu). `None` – okno sa nepodarilo
/// vytvoriť (zberač beží ďalej bez okna).
pub fn spusti(u: Udaje) -> Option<i32> {
    priprav();
    let skuska = std::env::var_os("ZBERAC_SKUSKA_OKNA").is_some();
    let tmava = nacitaj_temu();
    s_vzhladom(|v| *v = Vzhlad::novy(tmava));
    // SAFETY: obyčajné volania Win32; reťazce a štruktúry žijú počas volaní.
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let trieda = w(TRIEDA);
        let dpi = GetDpiForSystem().max(96);
        let ikony = (
            vytvor_ikonu(GetSystemMetricsForDpi(SM_CXICON, dpi)),
            vytvor_ikonu(GetSystemMetricsForDpi(SM_CXSMICON, dpi)),
        );
        let kurzor = LoadCursorW(0, 32512usize as *const u16);
        let wc = WndClassExW {
            velkost: std::mem::size_of::<WndClassExW>() as u32,
            styl: 0,
            proc_: Some(okno_proc),
            cls_extra: 0,
            wnd_extra: 0,
            instancia: inst,
            ikona: ikony.0,
            kurzor,
            pozadie: 0,
            menu: std::ptr::null(),
            meno_triedy: trieda.as_ptr(),
            ikona_mala: ikony.1,
        };
        RegisterClassExW(&wc);
        let trieda_grafu = w(TRIEDA_GRAFU);
        RegisterClassExW(&WndClassExW {
            proc_: Some(graf_proc),
            ikona: 0,
            ikona_mala: 0,
            meno_triedy: trieda_grafu.as_ptr(),
            ..wc
        });
        let tb = w("TaskbarCreated");
        TASKBAR_CREATED.store(RegisterWindowMessageW(tb.as_ptr()), Ordering::Relaxed);
        let styl = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
        let mut r = Rect { l: 0, t: 0, r: skaluj(1160, dpi), b: skaluj(740, dpi) };
        AdjustWindowRectExForDpi(&mut r, styl, 0, WS_EX_CONTROLPARENT, dpi);
        let nazov = w(&u.nazov);
        let hwnd = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            trieda.as_ptr(),
            nazov.as_ptr(),
            styl,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            r.r - r.l,
            r.b - r.t,
            0,
            0,
            inst,
            std::ptr::null_mut(),
        );
        if hwnd == 0 {
            return None;
        }
        let dpi = GetDpiForWindow(hwnd).max(96);
        // pás novej verzie, riadok stavu, prepínač vzhľadu
        prvok_novy(hwnd, "STATIC", "", SS_NOPREFIX | SS_ENDELLIPSIS, 0, ID_PAS_TEXT);
        prvok_novy(hwnd, "STATIC", "", SS_NOPREFIX | SS_ENDELLIPSIS, 0, ID_PAS_RADA);
        tlacidlo(hwnd, "Nainštalovať teraz", ID_PAS_TLACIDLO, 0);
        prvok_novy(hwnd, "STATIC", "", SS_NOPREFIX | SS_ENDELLIPSIS, 0, ID_STAV);
        tlacidlo(hwnd, "Tmavý", ID_TEMA_TMAVA, WS_GROUP);
        tlacidlo(hwnd, "Svetlý", ID_TEMA_SVETLA, 0);
        tlacidlo(hwnd, "Exportovať…", ID_EXPORT, 0);
        tlacidlo(hwnd, "Sledovanie pozretého…", ID_SLEDOVANIE, 0);
        let nadpis = |id: i32, t: &str| prvok_novy(hwnd, "STATIC", t, SS_NOPREFIX | SS_ENDELLIPSIS, 0, id);
        // karta Prehľad
        nadpis(ID_K0_DATUM, "");
        nadpis(ID_K0_NADPIS_POC, "Počasie");
        zoznam_novy(hwnd, ID_K0_POCASIE, true);
        prvok_novy(hwnd, "STATIC", "", SS_NOPREFIX | SS_ENDELLIPSIS, 0, ID_K0_ZDROJ);
        nadpis(ID_K0_NADPIS_PLAN, "Čo sa urobilo a čo sa chystá");
        prvok_novy(hwnd, "STATIC", "", SS_NOPREFIX, 0, ID_K0_PLAN);
        nadpis(ID_K0_NADPIS_DNES, "Dnes v systéme");
        zoznam_novy(hwnd, ID_K0_DNES, true);
        nadpis(
            ID_K0_NADPIS_BEH,
            "Ako krabičky naozaj bežia – prehrávanie, rýchlosť, stav (z denníka servera)",
        );
        zoznam_novy(hwnd, ID_K0_BEH, true);
        // karta 1
        nadpis(ID_K1_NADPIS, "Zapísané karty (ORCHIDEA Zapisovač) – najnovšie hore");
        zoznam_novy(hwnd, ID_K1_KARTY, true);
        nadpis(ID_K1_NADPIS2, "Aktualizácie po sieti (denník servera a zberača) – najnovšie hore");
        prvok_novy(hwnd, "STATIC", "", SS_OWNERDRAW, 0, ID_K1_TERAZ);
        zoznam_novy(hwnd, ID_K1_AKT, true);
        // karta 2
        nadpis(ID_K2_NADPIS, "Merania krabičiek teraz – dvojklik na riadok otvorí priečinok merania");
        zoznam_novy(hwnd, ID_K2_MERANIA, true);
        // karta 3
        nadpis(ID_K3_NADPIS, "Posledné dokončené meranie (HOTOVÉ) každej krabičky");
        zoznam_novy(hwnd, ID_K3_VYSLEDKY, true);
        prvok_novy(
            hwnd,
            "STATIC",
            "Hodnotenie je automatické podľa pravidiel (teplota, výkon, zhoda, zvuk, chyby) – nie je to meranie. \
             Celý text „Prečo“ ukáže tip nad riadkom alebo Ctrl+C.",
            SS_NOPREFIX | SS_ENDELLIPSIS,
            0,
            ID_K3_POZNAMKA,
        );
        prvok_novy(hwnd, "STATIC", "Krabička:", SS_NOPREFIX, 0, ID_K3_POPIS);
        prvok_novy(
            hwnd,
            "COMBOBOX",
            "",
            WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST | CBS_OWNERDRAWFIXED | CBS_HASSTRINGS,
            0,
            ID_K3_VYBER,
        );
        tlacidlo(hwnd, "Otvoriť celý záznam", ID_K3_OTVOR, 0);
        nadpis(
            ID_K3_NADPIS2,
            "Hlásenia krabičiek – skúška filmu (A6) a Domov (A8), posledné pre každú krabičku",
        );
        zoznam_novy(hwnd, ID_K3_HLASENIA, true);
        // karta Grafy
        for (i, (_, nazov)) in grafy::DRUHY.iter().enumerate() {
            tlacidlo(hwnd, nazov, ID_K5_DRUH + i as i32, if i == 0 { WS_GROUP } else { 0 });
        }
        prvok_novy(hwnd, TRIEDA_GRAFU, "", 0, 0, ID_K5_GRAF);
        // karta Server zberača
        nadpis(ID_K6_NADPIS, "Zhrnutie pre človeka – automatický rozbor podľa pravidiel (nie je to meranie)");
        prvok_novy(hwnd, "STATIC", "", SS_NOPREFIX, 0, ID_K6_ZHRNUTIE);
        nadpis(ID_K6_NADPIS_NAM, "Námaha činností – čas procesora zberača na serveri");
        zoznam_novy(hwnd, ID_K6_NAMAHA, true);
        nadpis(ID_K6_NADPIS_SUV, "Súvislosti");
        zoznam_novy(hwnd, ID_K6_SUVIS, true);
        prvok_novy(hwnd, TRIEDA_GRAFU, "", 0, 0, ID_K6_GRAF);
        // karta Denník a štatistiky
        tlacidlo(hwnd, "Denník zberača", ID_K4_ZBERAC, WS_GROUP);
        tlacidlo(hwnd, "Denník servera", ID_K4_SERVER, 0);
        prvok_novy(hwnd, "STATIC", "Hľadať:", SS_NOPREFIX | WS_GROUP, 0, ID_K4_HLADAJ_POPIS);
        let hl = prvok_novy(hwnd, "EDIT", "", WS_TABSTOP | ES_AUTOHSCROLL, 0, ID_K4_HLADAJ);
        let n = w("napr. zlyhala, potvrdená, 02 X96 …");
        SendMessageW(hl, EM_SETCUEBANNER, 0, n.as_ptr() as isize);
        zoznam_novy(hwnd, ID_K4_DENNIK, false);
        nadpis(ID_K4_NADPIS_STAT, "Štatistiky meraní");
        zoznam_novy(hwnd, ID_K4_STAT, true);
        prvok_novy(hwnd, "STATIC", "", SS_NOPREFIX, 0, ID_K4_DNES);
        nadpis(ID_K4_NADPIS_SP, "Spotreba limitu (pre vlákno A – ostáva len na tomto PC)");
        prvok_novy(hwnd, "STATIC", "Týždenná spotreba:", SS_NOPREFIX, 0, ID_K4_SP_POPIS);
        let sp = prvok_novy(hwnd, "EDIT", "", WS_TABSTOP | ES_NUMBER, 0, ID_K4_SP_POLE);
        SendMessageW(sp, EM_LIMITTEXT, 3, 0);
        prvok_novy(hwnd, "STATIC", "%", SS_NOPREFIX, 0, ID_K4_SP_PERCENTO);
        tlacidlo(hwnd, "Uložiť", ID_K4_SP_ULOZ, 0);
        prvok_novy(
            hwnd,
            "EDIT",
            "",
            WS_TABSTOP
                | WS_VSCROLL
                | WS_HSCROLL
                | ES_MULTILINE
                | ES_READONLY
                | ES_AUTOVSCROLL
                | ES_AUTOHSCROLL,
            0,
            ID_K4_SP_ZOZNAM,
        );
        SendMessageW(hwnd, WM_SETICON, 1, ikony.0);
        SendMessageW(hwnd, WM_SETICON, 0, ikony.1);
        let zaciatok_s = prehlad::teraz_s();
        let skryte = u.skryte && !skuska;
        STAV.with(|s| {
            *s.borrow_mut() = Some(Stav {
                hwnd,
                u,
                dpi,
                ikony,
                karta: 0,
                pas: None,
                v_oblasti: false,
                bublina: false,
                ikona_pred_instalaciou: None,
                ikona_vratena: false,
                zoznamy: HashMap::new(),
                stlpce: HashMap::new(),
                texty: HashMap::new(),
                zapisane: Sledovany::default(),
                dennik_zberaca: Sledovany::default(),
                dennik_servera: Sledovany::default(),
                prehlad: Sledovany::default(),
                prehlad_servera: Sledovany::default(),
                verzie: Sledovany::default(),
                akt: None,
                dennik: None,
                dennik_servera_vybrany: false,
                zaznamy: HashMap::new(),
                rozbory: HashMap::new(),
                merania_cesty: Vec::new(),
                zaznamy_k3: Vec::new(),
                statistika_cas: None,
                grafy_cas: None,
                grafy: grafy::Udaje::default(),
                graf: grafy::DRUHY[0].0,
                server_subory: HashMap::new(),
                server: namaha::Rozbor::default(),
                server_cas: None,
                prehlad_cas: None,
                tmava,
                titulok: -1,
                zaciatok_s,
                skuska,
            })
        });
        s_stavom(|s| {
            let stlpce: [(i32, &[(&str, i32)]); 11] = [
                (
                    ID_K0_POCASIE,
                    &[
                        ("Kedy", 150),
                        ("Počasie", 170),
                        ("Teplota", 120),
                        ("Zrážky", 80),
                        ("Vietor a slnko", 230),
                    ],
                ),
                (ID_K0_DNES, &[("Čo", 200), ("Stav", 420)]),
                (ID_K0_BEH, &[("Krabička · čo", 170), ("Ako beží", 440), ("Kedy", 80)]),
                (
                    ID_K6_NAMAHA,
                    &[
                        ("Činnosť", 210),
                        ("24 h – podiel", 95),
                        ("24 h – procesor", 105),
                        ("7 dní – podiel", 95),
                        ("7 dní – procesor", 105),
                    ],
                ),
                (ID_K6_SUVIS, &[("Ukazovateľ", 200), ("Hodnota", 420)]),
                (
                    ID_K1_KARTY,
                    &[
                        ("Čas", 130),
                        ("Disk", 250),
                        ("Obraz", 200),
                        ("Meno", 110),
                        ("Zberač", 60),
                        ("Odtlačok", 115),
                        ("Druhý oddiel", 150),
                    ],
                ),
                (
                    ID_K1_AKT,
                    &[
                        ("Čas", 110),
                        ("Krabička", 200),
                        ("Z verzie", 150),
                        ("Na verziu", 150),
                        ("Stav", 130),
                        ("Poznámka", 300),
                    ],
                ),
                (
                    ID_K2_MERANIA,
                    &[
                        ("Krabička", 230),
                        ("Verzia", 110),
                        ("Začiatok merania", 130),
                        ("Stav", 440),
                        ("Veľkosť", 80),
                    ],
                ),
                (ID_K3_HLASENIA, &[("Krabička", 200), ("Čas", 100), ("Hlásenie", 900)]),
                (ID_K4_DENNIK, &[("Čas", 125), ("Riadok denníka", 2400)]),
                (
                    ID_K4_STAT,
                    &[("Krabička", 190), ("Meraní", 60), ("Dnes", 50), ("HOTOVÉ", 65), ("Objem", 75)],
                ),
            ];
            vytvor_fonty(s);
            for (id, st) in stlpce {
                let st: Vec<(String, i32)> = st.iter().map(|(n, w)| (n.to_string(), *w)).collect();
                nastav_stlpce(prvok(s.hwnd, id), id, &st, vec![None; st.len()], s.dpi, 0);
                s.stlpce.insert(id, st);
            }
            s_vzhladom(|v| {
                v.zapnute.insert(ID_K4_ZBERAC);
                v.zapnute.insert(ID_K5_DRUH);
            });
            pouzi_temu(s);
            rozloz(s);
            pridaj_ikonu(s);
            prepni(s, 0);
        });
        SetTimer(hwnd, 1, 5000, std::ptr::null());
        crate::aktualizacia::okno_viditelne(!skryte);
        if !skryte {
            ShowWindow(hwnd, SW_SHOWNORMAL);
            s_stavom(|s| obnov(s, true));
        }
        if skuska {
            SetTimer(hwnd, 9, 120_000, std::ptr::null());
            PostMessageW(hwnd, WM_SKUSKA, 0, 0);
        }
        let mut msg = Msg::default();
        let mut kod = 0;
        loop {
            let r = GetMessageW(&mut msg, 0, 0, 0);
            if r <= 0 {
                if r == 0 {
                    kod = msg.wparam as i32;
                }
                break;
            }
            // Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+PageDown/PageUp – ďalšia / predošlá karta
            if msg.sprava == WM_KEYDOWN
                && matches!(msg.wparam, VK_TAB | VK_PRIOR | VK_NEXT)
                && GetKeyState(VK_CONTROL) < 0
            {
                let spat = msg.wparam == VK_PRIOR || (msg.wparam == VK_TAB && GetKeyState(VK_SHIFT) < 0);
                s_stavom(|s| prepni(s, (s.karta + if spat { KARTY.len() - 1 } else { 1 }) % KARTY.len()));
                continue;
            }
            if IsDialogMessageW(hwnd, &mut msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        STAV.with(|s| {
            if let Ok(mut s) = s.try_borrow_mut()
                && let Some(mut s) = s.take()
            {
                odober_ikonu(&mut s);
                DestroyIcon(s.ikony.0);
                DestroyIcon(s.ikony.1);
            }
        });
        s_vzhladom(|v| {
            v.zmaz_stetce();
            for f in v.fonty {
                if f != 0 {
                    DeleteObject(f);
                }
            }
        });
        Some(kod)
    }
}
