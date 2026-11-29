//! Okno zberača meraní pre Windows 11 – štyri karty: **Obrazy kariet a aktualizácie**, **Merania teraz**,
//! **Výsledky meraní**, **Denník a štatistiky**. Nad kartami pás novej verzie zberača (R272: „Nainštalovať teraz“).
//!
//! Krížik okno len skryje do oblasti oznámení (ikona pri hodinách); zberač beží ďalej vo vláknach. Ponuka ikony:
//! „Otvoriť okno“, „Ukončiť zberač…“ (s potvrdením). Spustenie po prihlásení (`--skryte`) – rovno do oblasti oznámení.
//! Obsah sa obnovuje sám každých 5 s, len kým je okno vidieť; súbory sa čítajú znova len pri zmene veľkosti alebo
//! času. Údaje pripravuje modul `prehlad` (čistá logika, skúšky na Linuxe) – okno ich len ukazuje.
//!
//! Vlastné väzby na user32, gdi32, comctl32, shell32 a kernel32 (prvky okna Windows – platforma) podľa vzoru
//! ORCHIDEA Zapisovača (`sklenik/sadic/src/okno.rs`). Okno nič neodosiela a nič nemaže; v priečinku MERANIA len
//! číta – jediný zápis je súbor spotreby limitu (`_spotreba-limitu.txt`, synchronizácia ho neprenáša).
//!
//! Skúška v CI: premenná `ZBERAC_SKUSKA_OKNA=<priečinok>` – okno prvého spustenia sa vyplní samo, potom sa prejdú
//! všetky karty, uloží sa spotreba, skúsi sa krížik a výsledok sa vypíše (`okno: ✅ …`).

#![allow(unsafe_code)]

use crate::prehlad::{self, Sledovany};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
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
#[derive(Default, Clone, Copy)]
struct Rect {
    l: i32,
    t: i32,
    r: i32,
    b: i32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Bod {
    x: i32,
    y: i32,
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
struct TcItemW {
    maska: u32,
    stav: u32,
    maska_stavu: u32,
    text: *mut u16,
    max: i32,
    obrazok: i32,
    param: isize,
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
    fn EnableWindow(h: Hwnd, zapni: i32) -> i32;
    fn LoadCursorW(inst: isize, meno: *const u16) -> isize;
    fn BeginPaint(h: Hwnd, ps: *mut PaintStruct) -> isize;
    fn EndPaint(h: Hwnd, ps: *const PaintStruct) -> i32;
    fn FillRect(hdc: isize, r: *const Rect, stetec: isize) -> i32;
    fn GetClientRect(h: Hwnd, r: *mut Rect) -> i32;
    fn InvalidateRect(h: Hwnd, r: *const Rect, zmaz: i32) -> i32;
    fn SetProcessDpiAwarenessContext(k: isize) -> i32;
    fn GetDpiForWindow(h: Hwnd) -> u32;
    fn GetDpiForSystem() -> u32;
    fn GetSystemMetricsForDpi(index: i32, dpi: u32) -> i32;
    fn AdjustWindowRectExForDpi(r: *mut Rect, styl: u32, menu: i32, ex: u32, dpi: u32) -> i32;
    fn SetWindowPos(h: Hwnd, za: Hwnd, x: i32, y: i32, w: i32, v: i32, priznaky: u32) -> i32;
    fn MoveWindow(h: Hwnd, x: i32, y: i32, w: i32, v: i32, prekresli: i32) -> i32;
    fn SetTimer(h: Hwnd, id: usize, ms: u32, f: *const c_void) -> usize;
    fn KillTimer(h: Hwnd, id: usize) -> i32;
    fn GetSysColorBrush(index: i32) -> isize;
    fn GetSysColor(index: i32) -> u32;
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
    fn CreateDIBSection(
        hdc: isize,
        bmi: *const BitmapInfo,
        pouzitie: u32,
        bity: *mut *mut c_void,
        sekcia: isize,
        posun: u32,
    ) -> isize;
    fn CreateBitmap(w: i32, h: i32, roviny: u32, bitov: u32, data: *const c_void) -> isize;
    fn CreateSolidBrush(farba: u32) -> isize;
    fn SetTextColor(hdc: isize, farba: u32) -> u32;
    fn SetBkColor(hdc: isize, farba: u32) -> u32;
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
}

// štýly a správy Windows
const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const WS_CAPTION: u32 = 0x00C0_0000;
const WS_SYSMENU: u32 = 0x0008_0000;
const WS_CLIPCHILDREN: u32 = 0x0200_0000;
const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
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
const SS_NOPREFIX: u32 = 0x80;
const SS_ENDELLIPSIS: u32 = 0x4000;
const BS_DEFPUSHBUTTON: u32 = 0x1;
const BS_AUTORADIOBUTTON: u32 = 0x9;
const CBS_DROPDOWNLIST: u32 = 0x3;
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
const WM_GETMINMAXINFO: u32 = 0x24;
const WM_SETFONT: u32 = 0x30;
const WM_NOTIFY: u32 = 0x4E;
const WM_CONTEXTMENU: u32 = 0x7B;
const WM_SETICON: u32 = 0x80;
const WM_COMMAND: u32 = 0x111;
const WM_TIMER: u32 = 0x113;
const WM_VSCROLL: u32 = 0x115;
const WM_CTLCOLORSTATIC: u32 = 0x138;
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
const SB_BOTTOM: usize = 7;
const EM_SETSEL: u32 = 0xB1;
const EM_SCROLLCARET: u32 = 0xB7;
const EM_LIMITTEXT: u32 = 0xC5;
const EM_SETCUEBANNER: u32 = 0x1501;
const EN_CHANGE: usize = 0x300;
const BM_GETCHECK: u32 = 0xF0;
const BM_SETCHECK: u32 = 0xF1;
const CB_ADDSTRING: u32 = 0x143;
const CB_GETCURSEL: u32 = 0x147;
const CB_RESETCONTENT: u32 = 0x14B;
const CB_SETCURSEL: u32 = 0x14E;
const LVM_GETITEMCOUNT: u32 = 0x1004;
const LVM_DELETEALLITEMS: u32 = 0x1009;
const LVM_GETNEXTITEM: u32 = 0x100C;
const LVM_DELETECOLUMN: u32 = 0x101C;
const LVM_SETCOLUMNWIDTH: u32 = 0x101E;
const LVM_SETITEMSTATE: u32 = 0x102B;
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
const LVS_EX_GRIDLINES: isize = 0x1;
const LVS_EX_FULLROWSELECT: isize = 0x20;
const LVS_EX_LABELTIP: isize = 0x4000;
const LVS_EX_DOUBLEBUFFER: isize = 0x1_0000;
const TCM_GETCURSEL: u32 = 0x130B;
const TCM_SETCURSEL: u32 = 0x130C;
const TCM_ADJUSTRECT: u32 = 0x1328;
const TCM_INSERTITEMW: u32 = 0x133E;
const TCIF_TEXT: u32 = 0x1;
const TCN_SELCHANGE: u32 = -551i32 as u32;
const NM_DBLCLK: u32 = -3i32 as u32;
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
const SWP_NOSIZE: u32 = 0x1;
const SWP_NOMOVE: u32 = 0x2;
const SWP_NOZORDER: u32 = 0x4;
const SWP_NOACTIVATE: u32 = 0x10;
const HWND_BOTTOM: Hwnd = 1;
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
const COLOR_GRAYTEXT: i32 = 17;
const SM_CXICON: i32 = 11;
const SM_CXSMICON: i32 = 49;
/// Pozadie pásu novej verzie (svetlozelené, COLORREF 0x00BBGGRR).
const FARBA_PASU: u32 = 0x00E1_F5E6;

// prvky okna – stále viditeľné
const ID_TAB: i32 = 100;
const ID_PAS_TEXT: i32 = 101;
const ID_PAS_RADA: i32 = 102;
const ID_PAS_TLACIDLO: i32 = 103;
const ID_STAV: i32 = 104;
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
// karta 4 – Denník a štatistiky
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
// ponuka ikony
const PONUKA_OTVOR: i32 = 1;
const PONUKA_KONIEC: i32 = 2;

/// Prvky kariet (skrývajú sa podľa vybranej karty).
const PRVKY_KARIET: [i32; 28] = [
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
];

/// Názvy kariet.
const KARTY: [&str; 4] =
    ["Obrazy kariet a aktualizácie", "Merania teraz", "Výsledky meraní", "Denník a štatistiky"];

/// Trieda hlavného okna (podľa nej druhé spustenie nájde bežiaci zberač).
const TRIEDA: &str = "OrchideaZberacOkno";
const TRIEDA_PRIECINKA: &str = "OrchideaZberacPriecinok";
const NAZOV_SPRAV: &str = "ORCHIDEA – zberač meraní";

fn karta_prvku(id: i32) -> Option<usize> {
    match id {
        110..=119 => Some(0),
        120..=129 => Some(1),
        130..=139 => Some(2),
        140..=159 => Some(3),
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

struct Stav {
    hwnd: Hwnd,
    u: Udaje,
    dpi: u32,
    /// Písma: bežné, tučné, pevnej šírky.
    fonty: Vec<isize>,
    ikony: (isize, isize),
    karta: usize,
    /// Pás novej verzie: (verzia, stav inštalácie).
    pas: Option<(String, Option<String>)>,
    v_oblasti: bool,
    bublina: bool,
    /// R272: ikona odobratá pred inštaláciou novej verzie (proces sa o chvíľu zavrie) – kedy.
    ikona_pred_instalaciou: Option<Instant>,
    /// Ikona sa po neúspešnej výmene vrátila – v tomto behu sa už neodoberá (neblikala by).
    ikona_vratena: bool,
    zoznamy: HashMap<i32, Vec<Vec<String>>>,
    stlpce: HashMap<i32, Vec<(String, i32)>>,
    texty: HashMap<i32, String>,
    zapisane: Sledovany,
    dennik_zberaca: Sledovany,
    dennik_servera: Sledovany,
    prehlad: Sledovany,
    prehlad_servera: Sledovany,
    /// Riadky aktualizácií (`None` – denník sa zmenil, prepočítať).
    aktualizacie: Option<Vec<Vec<String>>>,
    /// Ukazovatele záznamov podľa súboru (prepočítajú sa len pri zmene veľkosti alebo času).
    zaznamy: HashMap<PathBuf, (Znamka, Vec<String>)>,
    merania_cesty: Vec<PathBuf>,
    zaznamy_k3: Vec<(String, PathBuf)>,
    statistika_cas: Option<Instant>,
    zaciatok_s: u64,
    skuska: bool,
}

thread_local! {
    static STAV: RefCell<Option<Stav>> = const { RefCell::new(None) };
    static VYSLEDOK_PRIECINKA: Cell<Option<Option<String>>> = const { Cell::new(None) };
}

/// Štetec pásu a správa „TaskbarCreated“ (čítajú sa pri kreslení bez požičania stavu okna).
static STETEC_PASU: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

fn s_stavom<T>(f: impl FnOnce(&mut Stav) -> T) -> Option<T> {
    STAV.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(f)))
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
            // zoznamy (ListView), karty (Tab), štandardné prvky
            InitCommonControlsEx(&InitCommonControls { velkost: 8, triedy: 0x1 | 0x8 | 0x4000 | 0xFF });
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

fn pismo(meno: &str, velkost: i32, hrubka: i32, dpi: u32) -> isize {
    let m = w(meno);
    // SAFETY: parametre sú čísla, meno je reťazec ukončený nulou.
    unsafe { CreateFontW(-skaluj(velkost, dpi), 0, 0, 0, hrubka, 0, 0, 0, 1, 0, 0, 5, 0, m.as_ptr()) }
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
    let bmi = BitmapInfo {
        velkost: 40,
        sirka: n,
        vyska: -n,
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
        let font = pismo("Segoe UI", 15, 400, dpi);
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

// ---------------------------------------------------------------- zoznamy (ListView)

/// Stĺpce zoznamu: prvých `ponechaj` stĺpcov ostane (stĺpec 0 sa podľa dokumentácie zmazať nedá), ostatné sa
/// zmažú a vložia znova podľa `stlpce`.
fn nastav_stlpce(h: Hwnd, stlpce: &[(String, i32)], dpi: u32, ponechaj: usize) {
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

/// Naplní zoznam riadkami – len keď sa zmenili (výber ostane).
fn napln(s: &mut Stav, id: i32, riadky: Vec<Vec<String>>) {
    if s.zoznamy.get(&id) == Some(&riadky) {
        return;
    }
    let h = prvok(s.hwnd, id);
    let vyber = vybrany_riadok(h);
    posli(h, WM_SETREDRAW, 0, 0);
    posli(h, LVM_DELETEALLITEMS, 0, 0);
    for (i, r) in riadky.iter().enumerate() {
        for (j, bunka) in r.iter().enumerate() {
            let mut t = w(bunka);
            let p = polozka(j as i32, i as i32, &mut t);
            let sprava = if j == 0 { LVM_INSERTITEMW } else { LVM_SETITEMTEXTW };
            posli(h, sprava, i, &p as *const LvItemW as isize);
        }
    }
    if let Some(v) = vyber.filter(|&v| v < riadky.len()) {
        let mut t = [0u16; 1];
        let mut p = polozka(0, v as i32, &mut t);
        p.maska = LVIF_STATE;
        p.stav = LVIS_SELECTED;
        p.maska_stavu = LVIS_SELECTED;
        posli(h, LVM_SETITEMSTATE, v, &p as *const LvItemW as isize);
    }
    posli(h, WM_SETREDRAW, 1, 0);
    // SAFETY: náš prvok.
    unsafe { InvalidateRect(h, std::ptr::null(), 1) };
    s.zoznamy.insert(id, riadky);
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

// ---------------------------------------------------------------- rozloženie

fn rozloz(s: &mut Stav) {
    let mut r = Rect::default();
    // SAFETY: platné okno a štruktúra.
    unsafe { GetClientRect(s.hwnd, &mut r) };
    let k = |v: i32| skaluj(v, s.dpi);
    let (sirka, vyska) = (r.r, r.b);
    let h = s.hwnd;
    let mv = |id: i32, x: i32, y: i32, sw: i32, sv: i32| {
        // SAFETY: náš prvok.
        unsafe { MoveWindow(prvok(h, id), x, y, sw.max(1), sv.max(1), 1) };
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
    let stav_v = k(24);
    mv(ID_STAV, k(10), vyska - stav_v + k(3), sirka - k(20), k(18));
    let (tx, ty, tw, tv) = (k(6), hore + k(6), sirka - k(12), vyska - hore - k(6) - stav_v);
    mv(ID_TAB, tx, ty, tw, tv);
    let mut a = Rect { l: 0, t: 0, r: tw, b: tv };
    posli(prvok(h, ID_TAB), TCM_ADJUSTRECT, 0, &mut a as *mut Rect as isize);
    let (px, py, pw, pv) = (tx + a.l + k(8), ty + a.t + k(8), a.r - a.l - k(16), a.b - a.t - k(16));
    // karta 1
    let nad = k(22);
    let h1 = ((pv - nad - k(10) - nad - k(46)) * 2 / 5).max(k(60));
    mv(ID_K1_NADPIS, px, py, pw, nad);
    mv(ID_K1_KARTY, px, py + nad + k(2), pw, h1);
    let y2 = py + nad + k(2) + h1 + k(10);
    mv(ID_K1_NADPIS2, px, y2, pw, nad);
    mv(ID_K1_TERAZ, px, y2 + nad, pw, k(42));
    mv(ID_K1_AKT, px, y2 + nad + k(44), pw, py + pv - (y2 + nad + k(44)));
    // karta 2
    mv(ID_K2_NADPIS, px, py, pw, nad);
    mv(ID_K2_MERANIA, px, py + nad + k(2), pw, pv - nad - k(2));
    // karta 3
    let h3 = ((pv - nad - k(44) - nad) * 3 / 5).max(k(120));
    mv(ID_K3_NADPIS, px, py, pw, nad);
    mv(ID_K3_VYSLEDKY, px, py + nad + k(2), pw, h3);
    let y3 = py + nad + k(2) + h3 + k(8);
    mv(ID_K3_POPIS, px, y3 + k(4), k(70), k(22));
    mv(ID_K3_VYBER, px + k(72), y3, k(280), k(260));
    mv(ID_K3_OTVOR, px + k(362), y3 - k(2), k(200), k(30));
    mv(ID_K3_NADPIS2, px, y3 + k(36), pw, nad);
    mv(ID_K3_HLASENIA, px, y3 + k(36) + nad, pw, py + pv - (y3 + k(36) + nad));
    // karta 4: vľavo denník, vpravo štatistiky a spotreba
    let lw = pw * 3 / 5 - k(8);
    let (rx, rw) = (px + lw + k(16), pw - lw - k(16));
    mv(ID_K4_ZBERAC, px, py, k(150), k(24));
    mv(ID_K4_SERVER, px + k(154), py, k(150), k(24));
    mv(ID_K4_HLADAJ_POPIS, px + k(312), py + k(3), k(52), k(22));
    mv(ID_K4_HLADAJ, px + k(366), py, lw - k(366), k(26));
    mv(ID_K4_DENNIK, px, py + k(32), lw, pv - k(32));
    let hs = (pv * 9 / 20).max(k(120));
    mv(ID_K4_NADPIS_STAT, rx, py, rw, nad);
    mv(ID_K4_STAT, rx, py + nad + k(2), rw, hs);
    let y4 = py + nad + k(2) + hs + k(6);
    mv(ID_K4_DNES, rx, y4, rw, k(40));
    mv(ID_K4_NADPIS_SP, rx, y4 + k(46), rw, nad);
    let y5 = y4 + k(46) + nad + k(4);
    mv(ID_K4_SP_POPIS, rx, y5 + k(3), k(134), k(22));
    mv(ID_K4_SP_POLE, rx + k(136), y5, k(56), k(26));
    mv(ID_K4_SP_PERCENTO, rx + k(196), y5 + k(3), k(20), k(22));
    mv(ID_K4_SP_ULOZ, rx + k(220), y5 - k(2), k(100), k(30));
    mv(ID_K4_SP_ZOZNAM, rx, y5 + k(34), rw, py + pv - (y5 + k(34)));
    // SAFETY: naše okno – prekresliť pás.
    unsafe { InvalidateRect(h, std::ptr::null(), 1) };
}

fn vytvor_fonty(s: &mut Stav) {
    for f in s.fonty.drain(..) {
        // SAFETY: písmo sme vytvorili my a už sa nepoužíva.
        unsafe { DeleteObject(f) };
    }
    s.fonty = vec![
        pismo("Segoe UI", 15, 400, s.dpi),
        pismo("Segoe UI", 15, 600, s.dpi),
        pismo("Consolas", 14, 400, s.dpi),
    ];
    for id in [ID_TAB, ID_PAS_TEXT, ID_PAS_RADA, ID_PAS_TLACIDLO, ID_STAV].into_iter().chain(PRVKY_KARIET) {
        let f = match id {
            ID_PAS_TEXT | ID_K1_NADPIS | ID_K1_NADPIS2 | ID_K2_NADPIS | ID_K3_NADPIS | ID_K3_NADPIS2
            | ID_K4_NADPIS_STAT | ID_K4_NADPIS_SP => s.fonty[1],
            ID_K4_DENNIK | ID_K3_HLASENIA | ID_K4_SP_ZOZNAM => s.fonty[2],
            _ => s.fonty[0],
        };
        posli(prvok(s.hwnd, id), WM_SETFONT, f as usize, 1);
    }
}

/// Zobrazí prvky vybranej karty, ostatné skryje, a hneď ju obnoví.
fn prepni(s: &mut Stav, karta: usize) {
    s.karta = karta.min(3);
    posli(prvok(s.hwnd, ID_TAB), TCM_SETCURSEL, s.karta, 0);
    for id in PRVKY_KARIET {
        let ukaz = karta_prvku(id) == Some(s.karta);
        // SAFETY: náš prvok.
        unsafe { ShowWindow(prvok(s.hwnd, id), if ukaz { SW_SHOW } else { SW_HIDE }) };
    }
    obnov(s, true);
}

// ---------------------------------------------------------------- obsah kariet

fn dnes() -> prehlad::Den {
    prehlad::den(prehlad::miestny(prehlad::teraz_s()))
}

/// Obnoví súbory denníkov a prehľadov; vráti `true`, ak sa denník zmenil.
fn obnov_subory(s: &mut Stav) -> bool {
    let k = s.u.koren.clone();
    let a = s.dennik_zberaca.obnov(&k.join("_dennik-zberaca.txt"), 2 << 20);
    let b = s.dennik_servera.obnov(&k.join(prehlad::DENNIK_SERVERA), 2 << 20);
    s.prehlad.obnov(&k.join(crate::sklad::PREHLAD), 1 << 20);
    s.prehlad_servera.obnov(&k.join(prehlad::PREHLAD_SERVERA), 1 << 20);
    a || b
}

fn zoznam(s: &Stav) -> Vec<crate::zoznam::Zariadenie> {
    s.u.zberac.sklad.zoznam.polozky()
}

fn obnov_k1(s: &mut Stav) {
    let dnes = dnes();
    if let Some(p) = sklenik_korene::zber::priecinok_nastavenia() {
        s.zapisane.obnov(&p.join(prehlad::ZAPISANE), 4 << 20);
    }
    let karty: Vec<Vec<String>> = prehlad::citaj_zapisane(&s.zapisane.text)
        .into_iter()
        .take(500)
        .map(|k| {
            vec![
                prehlad::datum_a_cas(prehlad::miestny(k.cas_unix)),
                k.disk,
                k.obraz,
                k.meno,
                if k.zberac { "áno" } else { "nie" }.into(),
                prehlad::skrat(&k.odtlacok, 12),
            ]
        })
        .collect();
    napln(s, ID_K1_KARTY, karty);
    let polozky = zoznam(s);
    if s.aktualizacie.is_none() {
        let akt = prehlad::aktualizacie(
            &[(s.dennik_servera.text.as_str(), false), (s.dennik_zberaca.text.as_str(), true)],
            &polozky,
        );
        s.aktualizacie = Some(
            akt.into_iter()
                .take(500)
                .map(|a| {
                    let cas = if a.cas.0 < 2000 {
                        "–".into()
                    } else if a.odhad_casu {
                        format!("≈ {}", prehlad::kedy(a.cas, dnes))
                    } else {
                        prehlad::kedy(a.cas, dnes)
                    };
                    vec![cas, a.krabicka, a.z_verzie, a.na_verziu, a.stav.text().into(), a.poznamka]
                })
                .collect(),
        );
    }
    let riadky = s.aktualizacie.clone().unwrap_or_default();
    napln(s, ID_K1_AKT, riadky);
    let teraz: Vec<String> = polozky
        .iter()
        .map(|z| {
            let verzia = prehlad::merania_zariadenia(&s.u.koren, z)
                .last()
                .and_then(|p| p.file_name().map(|m| m.to_string_lossy().into_owned()))
                .and_then(|m| prehlad::rozober_meno_merania(&m).map(|(_, v)| v))
                .unwrap_or_else(|| "bez merania".into());
            format!("{:02} {} – {verzia}", z.cislo, z.nazov)
        })
        .collect();
    let t = if teraz.is_empty() {
        "Krabičky teraz: zoznam zariadení je zatiaľ prázdny".into()
    } else {
        format!("Krabičky teraz (verzia z posledného merania):   {}", teraz.join("   ·   "))
    };
    nastav_ak_iny(s, ID_K1_TERAZ, t);
}

fn obnov_k2(s: &mut Stav) {
    let teraz = prehlad::teraz_s();
    let dnes = dnes();
    let mut riadky = Vec::new();
    let mut cesty = Vec::new();
    for z in zoznam(s) {
        let posledne =
            prehlad::merania_zariadenia(&s.u.koren, &z).last().and_then(|p| prehlad::nacitaj_meranie(p));
        match posledne {
            Some(m) => {
                riadky.push(vec![
                    format!("{:02}", z.cislo),
                    z.nazov.clone(),
                    m.verzia.clone(),
                    prehlad::kedy(m.zaciatok, dnes),
                    prehlad::stav_merania(&m, teraz),
                    prehlad::velkost(m.velkost),
                ]);
                cesty.push(m.priecinok);
            }
            None => {
                riadky.push(vec![
                    format!("{:02}", z.cislo),
                    z.nazov.clone(),
                    "–".into(),
                    "–".into(),
                    "zatiaľ bez merania".into(),
                    "–".into(),
                ]);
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
    riadky.push(vec![
        "–".into(),
        "server zberača meraní".into(),
        verzia_srv,
        spustenie.map_or("–".into(), |c| prehlad::kedy(c, dnes)),
        stav_srv,
        "–".into(),
    ]);
    cesty.push(s.u.koren.clone());
    // zberač na tomto PC
    let synchronizacia = prehlad::posledny_cas(&s.dennik_zberaca.text, Some("synchronizácia so serverom:"));
    let sync = synchronizacia.map_or("synchronizácia zatiaľ nebola".into(), |c| {
        format!("posledná synchronizácia {} ({})", prehlad::kedy(c, dnes), pred_min(c))
    });
    riadky.push(vec![
        "–".into(),
        "zberač na tomto PC".into(),
        crate::aktualizacia::vlastna_verzia(),
        prehlad::kedy(prehlad::miestny(s.zaciatok_s), dnes),
        if nazive {
            format!("záložný zberač (zrkadlo) – krabičkám odpovedá server · {sync}")
        } else {
            format!("odpovedá krabičkám sám (server nebeží) · {sync}")
        },
        "–".into(),
    ]);
    cesty.push(s.u.koren.clone());
    napln(s, ID_K2_MERANIA, riadky);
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
    // posledné dokončené meranie každej krabičky
    let mut stlpce = vec![("Ukazovateľ".to_string(), 190)];
    let mut hodnoty: Vec<Vec<String>> = Vec::new();
    let mut zaznamy = Vec::new();
    for z in &polozky {
        let meno = format!("{:02} {}", z.cislo, z.nazov);
        let hotove = prehlad::merania_zariadenia(&s.u.koren, z)
            .iter()
            .rev()
            .filter_map(|p| prehlad::nacitaj_meranie(p))
            .find(|m| m.hotove.is_some());
        stlpce.push((meno.clone(), 175));
        let mut v = Vec::with_capacity(prehlad::UKAZOVATELE.len() + 1);
        match hotove {
            Some(m) => {
                v.push(format!("{} · {}", prehlad::kedy(m.zaciatok, dnes), m.verzia));
                match &m.zaznam {
                    Some(p) => {
                        v.extend(ukazovatele_zaznamu(s, p));
                        zaznamy.push((meno, p.clone()));
                    }
                    None => v.extend(prehlad::UKAZOVATELE.iter().map(|_| "–".to_string())),
                }
            }
            None => {
                v.push("bez dokončeného merania".into());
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
        nastav_stlpce(h, &stlpce, s.dpi, ponechaj);
        s.stlpce.insert(ID_K3_VYSLEDKY, stlpce);
    }
    let riadky: Vec<Vec<String>> = std::iter::once("Meranie (začiatok · verzia)")
        .chain(prehlad::UKAZOVATELE)
        .enumerate()
        .map(|(i, nazov)| {
            std::iter::once(nazov.to_string())
                .chain(hodnoty.iter().map(|v| v.get(i).cloned().unwrap_or_default()))
                .collect()
        })
        .collect();
    napln(s, ID_K3_VYSLEDKY, riadky);
    // výber krabičky pre „Otvoriť celý záznam“
    if s.zaznamy_k3.iter().map(|x| &x.0).ne(zaznamy.iter().map(|x| &x.0)) {
        let h = prvok(s.hwnd, ID_K3_VYBER);
        let stary = posli(h, CB_GETCURSEL, 0, 0).max(0) as usize;
        posli(h, CB_RESETCONTENT, 0, 0);
        for (meno, _) in &zaznamy {
            let t = w(meno);
            posli(h, CB_ADDSTRING, 0, t.as_ptr() as isize);
        }
        if !zaznamy.is_empty() {
            posli(h, CB_SETCURSEL, stary.min(zaznamy.len() - 1), 0);
        }
    }
    s.zaznamy_k3 = zaznamy;
    // hlásenia krabičiek (film A6, Domov A8)
    let hlasenia =
        prehlad::hlasenia_krabiciek(&[s.prehlad.text.as_str(), s.prehlad_servera.text.as_str()], &polozky);
    let mut t = String::new();
    let mut posledna = String::new();
    for h in &hlasenia {
        if h.krabicka != posledna {
            t += &format!("{}\r\n", h.krabicka);
            posledna = h.krabicka.clone();
        }
        t += &format!("    {}   {}\r\n", prehlad::kedy(h.cas, dnes), prehlad::popis_filmu(&h.text));
    }
    if t.is_empty() {
        t = "Zatiaľ žiadne hlásenia o skúške filmu (A6) ani o Domove (A8).".into();
    }
    nastav_ak_iny(s, ID_K3_HLASENIA, t);
}

fn zaskrtnute(s: &Stav, id: i32) -> bool {
    posli(prvok(s.hwnd, id), BM_GETCHECK, 0, 0) == 1
}

/// Denník (zberača alebo servera) s filtrom – posledných 1000 riadkov, najnovšie dole, posun na koniec.
fn obnov_dennik(s: &mut Stav) {
    let server = zaskrtnute(s, ID_K4_SERVER);
    let hladaj = text(prvok(s.hwnd, ID_K4_HLADAJ));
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
    let riadky = prehlad::filtruj(zdroj.lines(), &hladaj, 1000);
    let t = if riadky.is_empty() {
        if hladaj.trim().is_empty() {
            "(denník je zatiaľ prázdny)".into()
        } else {
            format!("(žiadny riadok s „{}“)", hladaj.trim())
        }
    } else {
        riadky.join("\r\n")
    };
    if nastav_ak_iny(s, ID_K4_DENNIK, t) {
        let h = prvok(s.hwnd, ID_K4_DENNIK);
        let n = posli(h, 0x000E, 0, 0).max(0) as usize; // WM_GETTEXTLENGTH
        posli(h, EM_SETSEL, n, n as isize);
        posli(h, EM_SCROLLCARET, 0, 0);
        posli(h, WM_VSCROLL, SB_BOTTOM, 0);
    }
}

fn obnov_k4(s: &mut Stav, vynut: bool) {
    obnov_dennik(s);
    // štatistiky – najviac raz za 30 s (prechádzajú všetky priečinky meraní)
    if vynut || s.statistika_cas.is_none_or(|c| c.elapsed().as_secs() >= 30) {
        s.statistika_cas = Some(Instant::now());
        let dnes = dnes();
        let polozky = zoznam(s);
        let riadky = polozky
            .iter()
            .map(|z| {
                let st = prehlad::statistika(&prehlad::merania_zariadenia(&s.u.koren, z), dnes);
                vec![
                    format!("{:02} {}", z.cislo, z.nazov),
                    st.spolu.to_string(),
                    st.dnes.to_string(),
                    st.hotovych.to_string(),
                    prehlad::velkost(st.objem),
                ]
            })
            .collect();
        napln(s, ID_K4_STAT, riadky);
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
        .map(|v| (v, crate::aktualizacia::stav_instalacie()));
    if pas == s.pas {
        return;
    }
    let zmena_vysky = pas.is_some() != s.pas.is_some();
    if let Some((v, stav)) = &pas {
        nastav_text(prvok(s.hwnd, ID_PAS_TEXT), &format!("Nová verzia zberača {v} je pripravená."));
        let rada = match stav {
            Some(t) => format!("Stav: {t}"),
            None => "Ak neklikneš, nainštaluje sa sama pri ďalšom spustení zberača.".into(),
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
        s.aktualizacie = None;
    }
    match s.karta {
        0 => obnov_k1(s),
        1 => obnov_k2(s),
        2 => obnov_k3(s),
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
    obnov(s, true);
}

/// Ponuka ikony: „Otvoriť okno“, „Ukončiť zberač…“.
fn ponuka(hwnd: Hwnd) {
    let (otvor, koniec) = (w("Otvoriť okno"), w("Ukončiť zberač…"));
    // SAFETY: ponuku vytvoríme a zrušíme tu; reťazce žijú počas TrackPopupMenu.
    let volba = unsafe {
        let m = CreatePopupMenu();
        AppendMenuW(m, MF_STRING, PONUKA_OTVOR as usize, otvor.as_ptr());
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

fn prikaz(hwnd: Hwnd, id: i32, kod: usize) {
    match (id, kod) {
        (ID_PAS_TLACIDLO, 0) => {
            crate::aktualizacia::ziadaj_instalaciu();
            s_stavom(obnov_pas);
        }
        (ID_K3_OTVOR, 0) => {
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
        (ID_K4_ZBERAC | ID_K4_SERVER, 0) | (ID_K4_HLADAJ, EN_CHANGE) => {
            s_stavom(obnov_dennik);
        }
        (ID_K4_SP_ULOZ, 0) => {
            if let Some(Err(e)) = s_stavom(uloz_spotrebu) {
                sprava(hwnd, &e, MB_OK | MB_ICONWARNING);
            }
        }
        _ => {}
    }
}

fn oznam(hwnd: Hwnd, n: &Nmhdr) {
    if n.kod == TCN_SELCHANGE && n.od == prvok(hwnd, ID_TAB) {
        let k = posli(n.od, TCM_GETCURSEL, 0, 0).max(0) as usize;
        s_stavom(|s| prepni(s, k));
    } else if n.kod == NM_DBLCLK && n.od == prvok(hwnd, ID_K2_MERANIA) {
        let p = s_stavom(|s| {
            vybrany_riadok(prvok(s.hwnd, ID_K2_MERANIA)).and_then(|i| s.merania_cesty.get(i).cloned())
        })
        .flatten();
        if let Some(p) = p {
            otvor(hwnd, &p.display().to_string(), None);
        }
    }
}

extern "system" fn okno_proc(hwnd: Hwnd, m: u32, wp: usize, lp: isize) -> isize {
    match m {
        WM_PAINT => {
            let mut ps = PaintStruct {
                hdc: 0,
                zmaz: 0,
                rc: Rect::default(),
                obnov: 0,
                prirastok: 0,
                rezerva: [0; 32],
            };
            // SAFETY: BeginPaint/EndPaint v páre; štetec pásu žije, kým žije okno.
            unsafe {
                let hdc = BeginPaint(hwnd, &mut ps);
                let pas = s_stavom(|s| s.pas.is_some().then(|| skaluj(58, s.dpi))).flatten();
                if let Some(v) = pas {
                    let mut r = Rect::default();
                    GetClientRect(hwnd, &mut r);
                    r.b = v;
                    FillRect(hdc, &r, STETEC_PASU.load(Ordering::Relaxed));
                }
                EndPaint(hwnd, &ps);
            }
            0
        }
        WM_CTLCOLORSTATIC => {
            let hdc = wp as isize;
            // SAFETY: hdc patrí kresleniu prvku; vrátime štetec, ktorý žije, kým žije okno (alebo systémový).
            unsafe {
                if lp == prvok(hwnd, ID_PAS_TEXT) || lp == prvok(hwnd, ID_PAS_RADA) {
                    SetBkColor(hdc, FARBA_PASU);
                    return STETEC_PASU.load(Ordering::Relaxed);
                }
                if lp == prvok(hwnd, ID_STAV) {
                    SetTextColor(hdc, GetSysColor(COLOR_GRAYTEXT));
                }
                SetBkColor(hdc, GetSysColor(COLOR_WINDOW));
                GetSysColorBrush(COLOR_WINDOW)
            }
        }
        WM_COMMAND => {
            prikaz(hwnd, (wp & 0xFFFF) as i32, (wp >> 16) & 0xFFFF);
            0
        }
        WM_NOTIFY => {
            // SAFETY: lp ukazuje na NMHDR odosielateľa (dokumentácia WM_NOTIFY), platí počas spracovania.
            let n = unsafe { &*(lp as *const Nmhdr) };
            oznam(hwnd, n);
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
                mm.min_sledovanie = Bod { x: skaluj(820, dpi), y: skaluj(560, dpi) };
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
                rozloz(s);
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

/// Prejde všetky karty, uloží spotrebu, skúsi hľadanie a krížik; vypíše výsledok a ukončí slučku (0 = v poriadku).
fn skuska(hwnd: Hwnd) {
    let mut chyby = 0;
    let mut over = |ok: bool, t: String| {
        println!("okno: {} {t}", if ok { "✅" } else { "❌" });
        chyby += usize::from(!ok);
    };
    let zoznam_hwnd = |id: i32| prvok(hwnd, id);
    // karta 1
    s_stavom(|s| prepni(s, 0));
    let (k, a) = (zoznam_hwnd(ID_K1_KARTY), zoznam_hwnd(ID_K1_AKT));
    over(
        pocet(k) > 0,
        format!("karta 1 – zapísané karty {}: {} · {}", pocet(k), bunka(k, 0, 2), bunka(k, 0, 3)),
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
    let t = text(zoznam_hwnd(ID_K1_TERAZ));
    over(t.starts_with("Krabičky teraz"), format!("karta 1 – {t}"));
    // karta 2
    s_stavom(|s| prepni(s, 1));
    let m = zoznam_hwnd(ID_K2_MERANIA);
    for i in 0..pocet(m) {
        println!(
            "okno: karta 2 – {} {} · {} · {} · {}",
            bunka(m, i, 0),
            bunka(m, i, 1),
            bunka(m, i, 2),
            bunka(m, i, 4),
            bunka(m, i, 5)
        );
    }
    over(pocet(m) >= 3, format!("karta 2 – riadkov {}", pocet(m)));
    // karta 3
    s_stavom(|s| prepni(s, 2));
    let v = zoznam_hwnd(ID_K3_VYSLEDKY);
    for i in 0..pocet(v) {
        println!("okno: karta 3 – {}: {}", bunka(v, i, 0), bunka(v, i, 1));
    }
    over(pocet(v) == prehlad::UKAZOVATELE.len() + 1, format!("karta 3 – riadkov {}", pocet(v)));
    let h = text(zoznam_hwnd(ID_K3_HLASENIA));
    over(!h.is_empty(), format!("karta 3 – hlásenia: {}", h.lines().nth(1).unwrap_or("").trim()));
    // karta 4: denník, hľadanie, štatistika, spotreba
    s_stavom(|s| prepni(s, 3));
    let d = text(zoznam_hwnd(ID_K4_DENNIK));
    over(d.lines().count() > 0, format!("karta 4 – denník zberača {} riadkov", d.lines().count()));
    nastav_text(zoznam_hwnd(ID_K4_HLADAJ), "zlyhala");
    s_stavom(obnov_dennik);
    let d = text(zoznam_hwnd(ID_K4_DENNIK));
    over(
        d.lines().all(|r| r.contains("zlyhala")),
        format!("karta 4 – hľadanie „zlyhala“: {} riadkov", d.lines().count()),
    );
    nastav_text(zoznam_hwnd(ID_K4_HLADAJ), "");
    posli(zoznam_hwnd(ID_K4_ZBERAC), BM_SETCHECK, 0, 0);
    posli(zoznam_hwnd(ID_K4_SERVER), BM_SETCHECK, 1, 0);
    s_stavom(obnov_dennik);
    let d = text(zoznam_hwnd(ID_K4_DENNIK));
    over(d.lines().count() > 0, format!("karta 4 – denník servera {} riadkov", d.lines().count()));
    let st = zoznam_hwnd(ID_K4_STAT);
    over(
        pocet(st) > 0,
        format!("karta 4 – štatistika {}: {} meraní {}", pocet(st), bunka(st, 0, 0), bunka(st, 0, 1)),
    );
    println!("okno: karta 4 – {}", text(zoznam_hwnd(ID_K4_DNES)));
    nastav_text(zoznam_hwnd(ID_K4_SP_POLE), "37");
    let r = s_stavom(uloz_spotrebu);
    over(
        matches!(&r, Some(Ok(t)) if t.ends_with("týždeň 37 %")),
        format!("karta 4 – spotreba uložená: {r:?}"),
    );
    nastav_text(zoznam_hwnd(ID_K4_SP_POLE), "150");
    let r = s_stavom(uloz_spotrebu);
    over(matches!(r, Some(Err(_))), "karta 4 – 150 % odmietnuté".into());
    over(
        text(zoznam_hwnd(ID_K4_SP_ZOZNAM)).contains("týždeň 37 %"),
        "karta 4 – uložená spotreba je v zozname".into(),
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

/// Otvorí okno zberača a vráti sa po „Ukončiť zberač…“ (návratový kód programu). `None` – okno sa nepodarilo
/// vytvoriť (zberač beží ďalej bez okna).
pub fn spusti(u: Udaje) -> Option<i32> {
    priprav();
    let skuska = std::env::var_os("ZBERAC_SKUSKA_OKNA").is_some();
    // SAFETY: obyčajné volania Win32; reťazce a štruktúry žijú počas volaní.
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let trieda = w(TRIEDA);
        let dpi = GetDpiForSystem().max(96);
        let ikony = (
            vytvor_ikonu(GetSystemMetricsForDpi(SM_CXICON, dpi)),
            vytvor_ikonu(GetSystemMetricsForDpi(SM_CXSMICON, dpi)),
        );
        let wc = WndClassExW {
            velkost: std::mem::size_of::<WndClassExW>() as u32,
            styl: 0,
            proc_: Some(okno_proc),
            cls_extra: 0,
            wnd_extra: 0,
            instancia: inst,
            ikona: ikony.0,
            kurzor: LoadCursorW(0, 32512usize as *const u16),
            pozadie: (COLOR_WINDOW + 1) as isize,
            menu: std::ptr::null(),
            meno_triedy: trieda.as_ptr(),
            ikona_mala: ikony.1,
        };
        RegisterClassExW(&wc);
        let tb = w("TaskbarCreated");
        TASKBAR_CREATED.store(RegisterWindowMessageW(tb.as_ptr()), Ordering::Relaxed);
        STETEC_PASU.store(CreateSolidBrush(FARBA_PASU), Ordering::Relaxed);
        let styl = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
        let mut r = Rect { l: 0, t: 0, r: skaluj(1040, dpi), b: skaluj(700, dpi) };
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
        // karty (prvá – ostatné prvky ležia nad ňou)
        let tab = prvok_novy(hwnd, "SysTabControl32", "", WS_CLIPSIBLINGS | WS_TABSTOP, 0, ID_TAB);
        for (i, nazov) in KARTY.iter().enumerate() {
            let mut t = w(nazov);
            let k = TcItemW {
                maska: TCIF_TEXT,
                stav: 0,
                maska_stavu: 0,
                text: t.as_mut_ptr(),
                max: 0,
                obrazok: 0,
                param: 0,
            };
            SendMessageW(tab, TCM_INSERTITEMW, i, &k as *const TcItemW as isize);
        }
        // pás novej verzie a riadok stavu
        prvok_novy(hwnd, "STATIC", "", SS_NOPREFIX | SS_ENDELLIPSIS, 0, ID_PAS_TEXT);
        prvok_novy(hwnd, "STATIC", "", SS_NOPREFIX | SS_ENDELLIPSIS, 0, ID_PAS_RADA);
        prvok_novy(hwnd, "BUTTON", "Nainštalovať teraz", WS_TABSTOP | BS_DEFPUSHBUTTON, 0, ID_PAS_TLACIDLO);
        prvok_novy(hwnd, "STATIC", "", SS_NOPREFIX | SS_ENDELLIPSIS, 0, ID_STAV);
        let nadpis = |id: i32, t: &str| prvok_novy(hwnd, "STATIC", t, SS_NOPREFIX | SS_ENDELLIPSIS, 0, id);
        let zoznam_novy = |id: i32| {
            let h = prvok_novy(
                hwnd,
                "SysListView32",
                "",
                WS_TABSTOP | LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS | LVS_NOSORTHEADER,
                WS_EX_CLIENTEDGE,
                id,
            );
            SendMessageW(
                h,
                LVM_SETEXTENDEDLISTVIEWSTYLE,
                0,
                LVS_EX_FULLROWSELECT | LVS_EX_GRIDLINES | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP,
            );
            h
        };
        let citanie = |id: i32| {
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
                WS_EX_CLIENTEDGE,
                id,
            )
        };
        // karta 1
        nadpis(ID_K1_NADPIS, "Zapísané karty (ORCHIDEA Zapisovač) – najnovšie hore");
        zoznam_novy(ID_K1_KARTY);
        nadpis(ID_K1_NADPIS2, "Aktualizácie po sieti (denník servera a zberača) – najnovšie hore");
        prvok_novy(hwnd, "STATIC", "", SS_NOPREFIX, 0, ID_K1_TERAZ);
        zoznam_novy(ID_K1_AKT);
        // karta 2
        nadpis(ID_K2_NADPIS, "Merania krabičiek teraz – dvojklik na riadok otvorí priečinok merania");
        zoznam_novy(ID_K2_MERANIA);
        // karta 3
        nadpis(ID_K3_NADPIS, "Posledné dokončené meranie (HOTOVÉ) každej krabičky");
        zoznam_novy(ID_K3_VYSLEDKY);
        prvok_novy(hwnd, "STATIC", "Krabička:", SS_NOPREFIX, 0, ID_K3_POPIS);
        prvok_novy(hwnd, "COMBOBOX", "", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST, 0, ID_K3_VYBER);
        prvok_novy(hwnd, "BUTTON", "Otvoriť celý záznam", WS_TABSTOP, 0, ID_K3_OTVOR);
        nadpis(
            ID_K3_NADPIS2,
            "Hlásenia krabičiek – skúška filmu (A6) a Domov (A8), posledné pre každú krabičku",
        );
        citanie(ID_K3_HLASENIA);
        // karta 4
        prvok_novy(
            hwnd,
            "BUTTON",
            "Denník zberača",
            WS_TABSTOP | WS_GROUP | BS_AUTORADIOBUTTON,
            0,
            ID_K4_ZBERAC,
        );
        prvok_novy(hwnd, "BUTTON", "Denník servera", WS_TABSTOP | BS_AUTORADIOBUTTON, 0, ID_K4_SERVER);
        SendMessageW(prvok(hwnd, ID_K4_ZBERAC), BM_SETCHECK, 1, 0);
        prvok_novy(hwnd, "STATIC", "Hľadať:", SS_NOPREFIX | WS_GROUP, 0, ID_K4_HLADAJ_POPIS);
        let hl = prvok_novy(hwnd, "EDIT", "", WS_TABSTOP | ES_AUTOHSCROLL, WS_EX_CLIENTEDGE, ID_K4_HLADAJ);
        let n = w("napr. zlyhala, potvrdená, 02 X96 …");
        SendMessageW(hl, EM_SETCUEBANNER, 0, n.as_ptr() as isize);
        let dennik = citanie(ID_K4_DENNIK);
        SendMessageW(dennik, EM_LIMITTEXT, 0, 0);
        nadpis(ID_K4_NADPIS_STAT, "Štatistiky meraní");
        zoznam_novy(ID_K4_STAT);
        prvok_novy(hwnd, "STATIC", "", SS_NOPREFIX, 0, ID_K4_DNES);
        nadpis(ID_K4_NADPIS_SP, "Spotreba limitu (pre vlákno A – ostáva len na tomto PC)");
        prvok_novy(hwnd, "STATIC", "Týždenná spotreba:", SS_NOPREFIX, 0, ID_K4_SP_POPIS);
        let sp = prvok_novy(hwnd, "EDIT", "", WS_TABSTOP | ES_NUMBER, WS_EX_CLIENTEDGE, ID_K4_SP_POLE);
        SendMessageW(sp, EM_LIMITTEXT, 3, 0);
        prvok_novy(hwnd, "STATIC", "%", SS_NOPREFIX, 0, ID_K4_SP_PERCENTO);
        prvok_novy(hwnd, "BUTTON", "Uložiť", WS_TABSTOP, 0, ID_K4_SP_ULOZ);
        citanie(ID_K4_SP_ZOZNAM);
        // karty pod všetkými prvkami
        SetWindowPos(tab, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        SendMessageW(hwnd, WM_SETICON, 1, ikony.0);
        SendMessageW(hwnd, WM_SETICON, 0, ikony.1);
        let zaciatok_s = prehlad::teraz_s();
        let skryte = u.skryte && !skuska;
        STAV.with(|s| {
            *s.borrow_mut() = Some(Stav {
                hwnd,
                u,
                dpi,
                fonty: Vec::new(),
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
                aktualizacie: None,
                zaznamy: HashMap::new(),
                merania_cesty: Vec::new(),
                zaznamy_k3: Vec::new(),
                statistika_cas: None,
                zaciatok_s,
                skuska,
            })
        });
        s_stavom(|s| {
            let stlpce: [(i32, &[(&str, i32)]); 4] = [
                (
                    ID_K1_KARTY,
                    &[
                        ("Čas", 130),
                        ("Disk", 300),
                        ("Obraz", 220),
                        ("Meno", 120),
                        ("Zberač", 60),
                        ("Odtlačok", 120),
                    ],
                ),
                (
                    ID_K1_AKT,
                    &[
                        ("Čas", 110),
                        ("Krabička", 210),
                        ("Z verzie", 80),
                        ("Na verziu", 80),
                        ("Stav", 140),
                        ("Poznámka", 330),
                    ],
                ),
                (
                    ID_K2_MERANIA,
                    &[
                        ("Č.", 40),
                        ("Krabička", 220),
                        ("Verzia", 80),
                        ("Začiatok merania", 130),
                        ("Stav", 420),
                        ("Veľkosť", 80),
                    ],
                ),
                (
                    ID_K4_STAT,
                    &[("Krabička", 170), ("Meraní", 60), ("Dnes", 50), ("HOTOVÉ", 65), ("Objem", 75)],
                ),
            ];
            for (id, st) in stlpce {
                let st: Vec<(String, i32)> = st.iter().map(|(n, w)| (n.to_string(), *w)).collect();
                nastav_stlpce(prvok(s.hwnd, id), &st, s.dpi, 0);
                s.stlpce.insert(id, st);
            }
            vytvor_fonty(s);
            rozloz(s);
            pridaj_ikonu(s);
            prepni(s, 0);
        });
        SetTimer(hwnd, 1, 5000, std::ptr::null());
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
                for f in s.fonty.drain(..) {
                    DeleteObject(f);
                }
                DestroyIcon(s.ikony.0);
                DestroyIcon(s.ikony.1);
            }
        });
        Some(kod)
    }
}
