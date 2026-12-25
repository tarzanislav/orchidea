//! Okno SADIČA pre Windows 11 – jednoduché ako Raspberry Pi Imager: 1. obraz, 2. karta, 3. nastavenie,
//! tlačidlo **Zapísať** a ukazovateľ priebehu. Tlačidlo **Rozšírené…** prepne okno do pokročilého
//! režimu: **H389** zápis obrazu s ďalšími voľbami (meno, Wi-Fi, server zberača, zachovanie, 1 GiB, hybrid,
//! zostavenie obrazov), napálenie ISO (Linux, Windows …) s rozborom a kontrolným súčtom, čisté formátovanie
//! (FAT32/exFAT, MBR/GPT) a kontrola falošnej kapacity. Súbor sa dá do okna aj pretiahnuť myšou.
//!
//! **H389 (vlastník 23. 12.: „veľa zbytočných vecí“, „maximálna automatizácia, aby som sa necyklil“):** hlavná
//! záložka má len to, čo treba pri bežnom zápise (obraz, karta, jazyk, S3, IPTV, obec, Zapísať, Pre používateľa);
//! voľby obrazu pre používateľa (otázka na hlásenia chýb, pribalenie údajov z PC) sú v okne, ktoré
//! „Pre používateľa“ otvorí ([`okno_volieb`]); priečinok meraní sa nájde sám ([`crate::pribalenie::najdi_priecinok_merani`]).
//!
//! Vlastné väzby na user32, gdi32, comctl32 a comdlg32 (prvky okna Windows – platforma); hlavička je
//! nakreslená vlastným písmom STONKA. Zápis beží vo vlastnom vlákne a do okna posiela priebeh.
//!
//! H97: okno je v troch jazykoch (čeština, slovenčina, angličtina) – texty sú v katalógu [`crate::texty`] (tu len
//! kľúče `okno.…`), jazyk podľa Windows alebo podľa voľby v hlavičke (zapamätá sa v `%APPDATA%\ORCHIDEA`).

#![allow(unsafe_code)]

use crate::disk::{self, InfoDisku};
use crate::formatuj::{Formatovanie, System};
use crate::kluc_pouzivatela as kl;
use crate::nastavenie_krabicky as nk;
use crate::obraz_pouzivatela as op;
use crate::oddiely::Schema;
use crate::platforma;
use crate::predosly_obraz as pp;
use crate::texty::{self, Trojica as _};
use crate::{Faza, Uloha, iso, sha256};
use orchidea_pismo::{Pismo, Platno};
use sklenik_karta::{Nastavenie, navrhni_meno};
use std::cell::RefCell;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

type Hwnd = isize;

#[allow(dead_code)]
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

#[allow(dead_code)]
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Rect {
    l: i32,
    t: i32,
    r: i32,
    b: i32,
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

/// Položka záložky (TCITEMW).
#[allow(dead_code)]
#[repr(C)]
struct TcItemW {
    maska: u32,
    stav: u32,
    maska_stavu: u32,
    text: *mut u16,
    max_text: i32,
    obrazok: i32,
    param: isize,
}

/// Hlavička oznámenia WM_NOTIFY (NMHDR).
#[allow(dead_code)]
#[repr(C)]
struct NmHdr {
    od: Hwnd,
    id: usize,
    kod: u32,
}

#[allow(dead_code)]
#[repr(C)]
struct InitCommonControls {
    velkost: u32,
    triedy: u32,
}

#[allow(dead_code)]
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
    hak: *const c_void,
    sablona: *const u16,
    rezerva_ptr: *mut c_void,
    rezerva: u32,
    priznaky_ex: u32,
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
    fn UpdateWindow(h: Hwnd) -> i32;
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
    fn GetClientRect(h: Hwnd, r: *mut Rect) -> i32;
    fn InvalidateRect(h: Hwnd, r: *const Rect, zmaz: i32) -> i32;
    fn SetProcessDpiAwarenessContext(k: isize) -> i32;
    fn GetDpiForWindow(h: Hwnd) -> u32;
    fn GetDpiForSystem() -> u32;
    fn AdjustWindowRectExForDpi(r: *mut Rect, styl: u32, menu: i32, ex: u32, dpi: u32) -> i32;
    fn SetWindowPos(h: Hwnd, za: Hwnd, x: i32, y: i32, w: i32, v: i32, priznaky: u32) -> i32;
    fn MoveWindow(h: Hwnd, x: i32, y: i32, w: i32, v: i32, prekresli: i32) -> i32;
    fn SetTimer(h: Hwnd, id: usize, ms: u32, f: *const c_void) -> usize;
    fn KillTimer(h: Hwnd, id: usize) -> i32;
    fn GetSysColorBrush(index: i32) -> isize;
    fn GetSysColor(index: i32) -> u32;
    fn FillRect(hdc: isize, r: *const Rect, stetec: isize) -> i32;
    // H389: okno „Pre používateľa“ – výška textu, poloha nad hlavným oknom, zameranie
    fn GetDC(h: Hwnd) -> isize;
    fn ReleaseDC(h: Hwnd, hdc: isize) -> i32;
    fn DrawTextW(hdc: isize, text: *const u16, dlzka: i32, r: *mut Rect, format: u32) -> i32;
    fn GetWindowRect(h: Hwnd, r: *mut Rect) -> i32;
    fn SetFocus(h: Hwnd) -> Hwnd;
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
    fn SetTextColor(hdc: isize, farba: u32) -> u32;
    fn SetBkColor(hdc: isize, farba: u32) -> u32;
    fn CreateSolidBrush(farba: u32) -> isize;
    fn SelectObject(hdc: isize, o: isize) -> isize;
}

// H69: tmavý režim (Windows: Nastavenia – Prispôsobenie – Farby – Tmavý)
#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegGetValueW(
        kluc: isize,
        podkluc: *const u16,
        hodnota: *const u16,
        priznaky: u32,
        typ: *mut u32,
        data: *mut c_void,
        velkost: *mut u32,
    ) -> i32;
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(h: Hwnd, atribut: u32, hodnota: *const c_void, velkost: u32) -> i32;
}

#[link(name = "uxtheme")]
unsafe extern "system" {
    fn SetWindowTheme(h: Hwnd, aplikacia: *const u16, zoznam: *const u16) -> i32;
}

#[link(name = "comctl32")]
unsafe extern "system" {
    fn InitCommonControlsEx(i: *const InitCommonControls) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn DragAcceptFiles(h: Hwnd, prijmi: i32);
    fn DragQueryFileW(hdrop: isize, i: u32, buf: *mut u16, n: u32) -> u32;
    fn DragFinish(hdrop: isize);
}

#[link(name = "comdlg32")]
unsafe extern "system" {
    fn GetOpenFileNameW(o: *mut OpenFileNameW) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(meno: *const u16) -> isize;
    fn GetDriveTypeW(koren: *const u16) -> u32;
    fn GetConsoleProcessList(zoznam: *mut u32, pocet: u32) -> u32;
    fn FreeConsole() -> i32;
}

// štýly a správy Windows
const WS_CAPTION: u32 = 0x00C0_0000;
const WS_SYSMENU: u32 = 0x0008_0000;
const WS_MINIMIZEBOX: u32 = 0x0002_0000;
const WS_CLIPCHILDREN: u32 = 0x0200_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_TABSTOP: u32 = 0x0001_0000;
const WS_VSCROLL: u32 = 0x0020_0000;
const WS_EX_CLIENTEDGE: u32 = 0x200;
const WS_EX_CONTROLPARENT: u32 = 0x1_0000;
const ES_AUTOHSCROLL: u32 = 0x80;
const ES_PASSWORD: u32 = 0x20;
const CBS_DROPDOWNLIST: u32 = 0x3;
const BS_DEFPUSHBUTTON: u32 = 0x1;
const SS_NOPREFIX: u32 = 0x80;
const SS_PATHELLIPSIS: u32 = 0x8000;
const CW_USEDEFAULT: i32 = 0x8000_0000u32 as i32;
const WM_DESTROY: u32 = 0x2;
const WM_PAINT: u32 = 0xF;
const WM_ERASEBKGND: u32 = 0x14;
const WM_CTLCOLOREDIT: u32 = 0x133;
const WM_CTLCOLORLISTBOX: u32 = 0x134;
const WM_CLOSE: u32 = 0x10;
const WM_SETFONT: u32 = 0x30;
const WM_COMMAND: u32 = 0x111;
const WM_TIMER: u32 = 0x113;
const WM_CTLCOLORSTATIC: u32 = 0x138;
const WM_DEVICECHANGE: u32 = 0x219;
const WM_DPICHANGED: u32 = 0x2E0;
const WM_DROPFILES: u32 = 0x233;
const BM_GETCHECK: u32 = 0xF0;
const BM_SETCHECK: u32 = 0xF1;
const BS_AUTOCHECKBOX: u32 = 0x3;
const CBN_SELCHANGE: usize = 1;
/// H339: text poľa EDIT sa zmenil (WM_COMMAND).
const EN_CHANGE: usize = 0x300;
const SW_HIDE: i32 = 0;
const SW_SHOW: i32 = 5;
const WM_APP: u32 = 0x8000;
const WM_PRIEBEH: u32 = WM_APP + 1;
const WM_HOTOVO: u32 = WM_APP + 2;
const WM_SKUSKA: u32 = WM_APP + 3;
const CB_ADDSTRING: u32 = 0x143;
const CB_GETCURSEL: u32 = 0x147;
const CB_RESETCONTENT: u32 = 0x14B;
const CB_SETCURSEL: u32 = 0x14E;
const CB_SETITEMDATA: u32 = 0x151;
const EM_LIMITTEXT: u32 = 0xC5;
const EM_SETCUEBANNER: u32 = 0x1501;
const PBM_SETPOS: u32 = 0x402;
const PBM_SETRANGE32: u32 = 0x406;
const PBM_SETSTATE: u32 = 0x410;
const MB_OKCANCEL: u32 = 0x1;
const MB_YESNO: u32 = 0x4;
const MB_ICONERROR: u32 = 0x10;
const MB_ICONWARNING: u32 = 0x30;
const MB_ICONINFORMATION: u32 = 0x40;
const MB_DEFBUTTON2: u32 = 0x100;
const COLOR_WINDOW: i32 = 5;
const COLOR_GRAYTEXT: i32 = 17;
// H69: záložky a karta Setup
const WM_NOTIFY: u32 = 0x4E;
const WM_SIET: u32 = WM_APP + 4;
/// H182: obrazy so S2 a bez S2 sú zostavené (výsledok vo [`VYSLEDOK_OBRAZOV`]).
const WM_OBRAZY: u32 = WM_APP + 5;
/// H340: obraz pre používateľa je pripravený (výsledok vo [`VYSLEDOK_POUZIVATELA`]).
const WM_POUZIVATEL: u32 = WM_APP + 6;
/// **H389:** skúška okna „Pre používateľa“ v CI (`SADIC_SKUSKA_VOLBY`).
const WM_SKUSKA_VOLBY: u32 = WM_APP + 7;
const WS_GROUP: u32 = 0x0002_0000;
const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
const BS_AUTORADIOBUTTON: u32 = 0x9;
const CBS_DROPDOWN: u32 = 0x2;
const CBS_AUTOHSCROLL: u32 = 0x40;
const EM_SETPASSWORDCHAR: u32 = 0xCC;
const TCM_GETCURSEL: u32 = 0x130B;
const TCM_SETCURSEL: u32 = 0x130C;
const TCM_INSERTITEMW: u32 = 0x133E;
const TCM_SETITEMW: u32 = 0x133D;
const TCN_SELCHANGE: u32 = (-551i32) as u32;
/// Bodka v poli hesla (ako Windows pri ES_PASSWORD).
const BODKA_HESLA: usize = 0x25CF;

// prvky okna
const ID_OBRAZ: i32 = 101;
const ID_VYBER: i32 = 102;
const ID_KARTA: i32 = 103;
const ID_OBNOV: i32 = 104;
const ID_MENO: i32 = 105;
const ID_WIFI: i32 = 106;
const ID_HESLO: i32 = 107;
const ID_JAZYK: i32 = 108;
const ID_ZAPIS: i32 = 109;
const ID_PRIEBEH: i32 = 110;
const ID_STAV: i32 = 111;
const ID_PATA: i32 = 115;
const ID_ROZSIRENE: i32 = 116;
// rozšírený režim
const ID_ULOHA: i32 = 120;
const ID_ISO: i32 = 121;
const ID_ISO_VYBER: i32 = 122;
const ID_ROZBOR: i32 = 123;
const ID_SYSTEM: i32 = 124;
const ID_SCHEMA: i32 = 125;
const ID_MENOVKA: i32 = 126;
const ID_UPLNE: i32 = 127;
const ID_SUCET: i32 = 128;
/// A11: rola karty – server zberača meraní (RPi č. 7).
const ID_ZBERAC: i32 = 129;
/// Pripraviť hybrid: súkromné doplnky z priečinka DOPLNKY a HYBRID.TXT na pripojenú kartu (vlastník 30. 11. 2026).
const ID_HYBRID: i32 = 130;
/// H182: Zostaviť obrazy „so S2“ a „bez S2“ s 2. oddielom do priečinka OBRAZY (vlastník 9. 12. 20:07).
const ID_OBRAZY: i32 = 131;
/// H263: „Zachovať nastavenia“ – údaje 2. oddielu starej karty na PC a späť (predvolene zaškrtnuté).
const ID_ZACHOVAT: i32 = 132;
/// H263: záložné rozloženie – prvý oddiel 1 GiB (A19) namiesto 4 GiB z toho istého obrazu.
const ID_PRVY_1GIB: i32 = 133;
/// H339: kľúč u používateľa – adresa servera S3 (nápis 215), obec pre počasie (nápis 216) a ponuka obcí.
const ID_S3: i32 = 134;
const ID_OBEC: i32 = 135;
const ID_OBEC_VYBER: i32 = 136;
/// H340: „Pripraviť obraz pre používateľa“ – IPTV (karta Setup) a adresa S3 do nového súboru `…-pouzivatel.img`.
const ID_POUZIVATEL: i32 = 137;
// **H389:** „Pri prvom štarte sa opýtať na hlásenia chýb“ (H357, H364) a „Pribaliť údaje z tohto PC“ (H384) sú
// v okne „Pre používateľa“ ([`okno_volieb`], prvky `ID_V_…`) – na hlavnej záložke nie.
/// **H370:** IPTV na hlavnej záložke (nápisy 217, 218) – server Xtream alebo zoznam M3U, používateľ, heslo v poradí
/// [`kl::POLIA_IPTV`]; to isté nastavenie ako polia karty Setup (zrkadlí [`zrkadli_iptv`]). Nápis 219 pod obcou.
const ID_IPTV_ADRESA: i32 = 142;
const ID_IPTV_MENO: i32 = 143;
const ID_IPTV_HESLO: i32 = 144;
/// **H457:** „Bez IPTV“ vedľa servera IPTV – polia IPTV prázdne a zablokované, nič sa nedoplní (predošlý obraz,
/// DPAPI, obraz u používateľa) ani nezapíše (obraz pre používateľa, kľúč).
const ID_BEZ_IPTV: i32 = 145;

/// H69: záložky „Zápis karty“ | „Nastavenie krabičky (Setup)“ pod hlavičkou.
const ID_ZALOZKY: i32 = 140;
/// H97: výber jazyka okna v hlavičke vpravo hore.
const ID_JAZYK_OKNA: i32 = 141;
// karta Setup (H69): nadpisy krokov 421–423, polia formulára 600 + i (meno) a 700 + i (hodnota)
const ID_S_KARTA: i32 = 401;
const ID_S_SIET: i32 = 402;
const ID_S_KRABICKY: i32 = 403;
const ID_S_HLADAJ: i32 = 404;
const ID_S_KOD: i32 = 405;
const ID_S_NACITAJ: i32 = 406;
const ID_S_INFO: i32 = 407;
const ID_S_SEKCIA: i32 = 408;
const ID_S_POPIS: i32 = 409;
const ID_S_UKAZ: i32 = 410;
const ID_S_ULOZ: i32 = 411;
const ID_S_STAV: i32 = 412;
/// H182: „Zapamätať na tomto PC“ – polia karty Setup šifrované DPAPI ([`crate::nastavenia_pc`]).
const ID_S_ZAPAMATAJ: i32 = 413;
const ID_S_MENO_POLA: i32 = 600;
const ID_S_POLE: i32 = 700;

const SIRKA: i32 = 600;
/// Posun obsahu záložky „Zápis karty“ pod pás záložiek (H69).
const POSUN: i32 = 36;
/// **H389:** celé okno najviac 640 bodov (pri 150 % na obrazovke 1920 × 1080 sa zmestí aj s lištou okna; H370
/// rátal 640, ale okno malo po H384 spodok tlačidiel 666 – nález Fable 23. 12.). Meno, Wi-Fi, server zberača,
/// zachovanie, 1 GiB, hybrid a obrazy sú v rozšírenom režime, voľby „Pre používateľa“ v jeho okne. Overuje
/// `kluc_pouzivatela::skusky::h389_rozlozenia_bez_prekrytia_do_640` (100–200 %).
const VYSKA: i32 = 594 + POSUN;
/// Rozšírený režim (**H389:** tiež najviac 640 bodov – tlačidlo „◂ Jednoduché“ je v riadku tlačidiel).
const VYSKA_ROZSIRENA: i32 = 598 + POSUN;
/// Karta Setup (H69) – rovnako vysoká ako jednoduchý zápis (zmestí sa aj na 1280 × 720 pri 150 %).
const VYSKA_SETUP: i32 = 600 + POSUN;
const HLAVICKA: i32 = 92;

/// Úlohy rozšíreného režimu (kľúče textov). **H389:** prvá je zápis obrazu ORCHIDEA s ďalšími voľbami.
const ULOHY: [&str; 4] = ["okno.uloha.zapis", "okno.uloha.napal", "okno.uloha.format", "okno.uloha.kontrola"];
const U_ZAPIS: usize = 0;
const U_NAPAL: usize = 1;
const U_FORMAT: usize = 2;
const U_KONTROLA: usize = 3;

/// Všetky prvky okna (na skrývanie prvkov, ktoré v režime nie sú).
const VSETKY: &[i32] = &[
    201,
    202,
    203,
    211,
    212,
    213,
    214,
    215,
    216,
    217,
    218,
    219,
    ID_OBRAZ,
    ID_VYBER,
    ID_KARTA,
    ID_OBNOV,
    ID_MENO,
    ID_WIFI,
    ID_HESLO,
    ID_S3,
    ID_IPTV_ADRESA,
    ID_IPTV_MENO,
    ID_IPTV_HESLO,
    ID_BEZ_IPTV,
    ID_OBEC,
    ID_OBEC_VYBER,
    ID_JAZYK,
    ID_ZBERAC,
    ID_ZACHOVAT,
    ID_PRVY_1GIB,
    ID_ZAPIS,
    ID_HYBRID,
    ID_OBRAZY,
    ID_POUZIVATEL,
    ID_PRIEBEH,
    ID_STAV,
    ID_PATA,
    ID_ROZSIRENE,
    301,
    302,
    303,
    304,
    311,
    312,
    313,
    ID_ULOHA,
    ID_ISO,
    ID_ISO_VYBER,
    ID_ROZBOR,
    ID_SYSTEM,
    ID_SCHEMA,
    ID_MENOVKA,
    ID_UPLNE,
    ID_SUCET,
];

/// Rozloženie jednoduchého režimu: (id, x, y, šírka, výška) v logických bodoch (pri 96 DPI). Pri zoznamoch
/// (COMBOBOX) je výška vrátane rozbalenej ponuky – v okne je zoznam vysoký ako riadok. **H389:** len to, čo treba pri
/// bežnom zápise (vlastník 23. 12.); bez prekrytia, vo vnútri okna a najviac 640 bodov overí
/// `kluc_pouzivatela::skusky::h389_rozlozenia_bez_prekrytia_do_640` (100 % až 200 %).
const ROZLOZENIE: &[(i32, i32, i32, i32, i32)] = &[
    (201, 24, 110, 552, 24),
    (ID_OBRAZ, 24, 140, 430, 24),
    (ID_VYBER, 464, 136, 112, 30),
    (202, 24, 174, 552, 24),
    (ID_KARTA, 24, 202, 430, 240),
    (ID_OBNOV, 464, 200, 112, 30),
    (203, 24, 240, 552, 24),
    // riadky po 32 bodoch: jazyk krabičky, server S3, IPTV (server alebo M3U; používateľ a heslo), obec
    (214, 24, 274, 120, 24),
    (ID_JAZYK, 150, 270, 220, 200),
    (215, 24, 306, 120, 24),
    (ID_S3, 150, 302, 426, 28),
    (217, 24, 338, 120, 24),
    (ID_IPTV_ADRESA, 150, 334, 300, 28),
    (ID_BEZ_IPTV, 458, 337, 118, 22),
    (218, 24, 370, 120, 24),
    (ID_IPTV_MENO, 150, 366, 210, 28),
    (ID_IPTV_HESLO, 366, 366, 210, 28),
    // H339: obec pre počasie – písať vľavo, vybrať v ponuke vpravo; H370: pod ňou „nevyplnené – krabička sa opýta“
    (216, 24, 402, 120, 24),
    (ID_OBEC, 150, 398, 170, 28),
    (ID_OBEC_VYBER, 328, 398, 248, 300),
    (219, 150, 427, 426, 18),
    // Zapísať, Pre používateľa; „Rozšírené…“ vpravo v tom istom riadku
    (ID_ZAPIS, 24, 454, 180, 40),
    (ID_POUZIVATEL, 212, 454, 150, 40),
    (ID_ROZSIRENE, 464, 460, 112, 28),
    (ID_PRIEBEH, 24, 502, 552, 12),
    // H389: tri riadky – po zápise kľúča pre používateľa „Hotovo. Ďalší kľúč: …“ a súhrn kľúča
    (ID_STAV, 24, 522, 552, 64),
];

/// **H389 – rozšírený režim, úloha „Zapísať obraz ORCHIDEA OS – ďalšie voľby“:** to, čo bolo na hlavnej záložke
/// navyše – meno, Wi-Fi a heslo, server zberača meraní, 1. oddiel len 1 GiB, zachovať nastavenia karty, Pripraviť
/// hybrid, Zostaviť obrazy. Jazyk, S3, IPTV a obec sa berú z hlavnej záložky (to isté nastavenie).
const ROZSIRENE_ZAPIS: &[(i32, i32, i32, i32, i32)] = &[
    (301, 24, 104, 552, 24),
    (ID_ULOHA, 24, 132, 552, 200),
    (302, 24, 168, 552, 24),
    (ID_OBRAZ, 24, 198, 430, 24),
    (ID_VYBER, 464, 194, 112, 30),
    (303, 24, 232, 552, 24),
    (ID_KARTA, 24, 260, 430, 240),
    (ID_OBNOV, 464, 258, 112, 30),
    (304, 24, 296, 552, 24),
    (211, 24, 330, 120, 24),
    (ID_MENO, 150, 326, 426, 28),
    (212, 24, 362, 120, 24),
    (ID_WIFI, 150, 358, 210, 28),
    (ID_HESLO, 366, 358, 210, 28),
    (ID_ZBERAC, 150, 392, 230, 22),
    (ID_PRVY_1GIB, 386, 392, 190, 22),
    (ID_ZACHOVAT, 150, 418, 426, 22),
    (ID_ZAPIS, 24, 450, 180, 40),
    (ID_HYBRID, 212, 450, 120, 40),
    (ID_OBRAZY, 340, 450, 116, 40),
    (ID_ROZSIRENE, 464, 456, 112, 28),
    (ID_PRIEBEH, 24, 498, 552, 12),
    (ID_STAV, 24, 518, 552, 44),
    (ID_PATA, 24, 568, 552, 22),
];

/// Rozšírený režim – napálenie ISO alebo obrazu disku.
const ROZSIRENE_NAPAL: &[(i32, i32, i32, i32, i32)] = &[
    (301, 24, 104, 552, 24),
    (ID_ULOHA, 24, 132, 552, 200),
    (302, 24, 168, 552, 24),
    (ID_ISO, 24, 198, 430, 24),
    (ID_ISO_VYBER, 464, 194, 112, 30),
    (ID_ROZBOR, 24, 230, 552, 50),
    (303, 24, 286, 552, 24),
    (ID_KARTA, 24, 314, 430, 240),
    (ID_OBNOV, 464, 312, 112, 30),
    (304, 24, 350, 552, 24),
    (311, 24, 384, 120, 24),
    (ID_SCHEMA, 150, 380, 150, 200),
    (313, 24, 416, 120, 24),
    (ID_SUCET, 150, 412, 426, 28),
    (ID_ZAPIS, 24, 450, 432, 40),
    (ID_ROZSIRENE, 464, 456, 112, 28),
    (ID_PRIEBEH, 24, 498, 552, 12),
    (ID_STAV, 24, 518, 552, 44),
    (ID_PATA, 24, 568, 552, 22),
];

/// Rozšírený režim – čisté formátovanie.
const ROZSIRENE_FORMAT: &[(i32, i32, i32, i32, i32)] = &[
    (301, 24, 104, 552, 24),
    (ID_ULOHA, 24, 132, 552, 200),
    (302, 24, 168, 552, 24),
    (ID_ROZBOR, 24, 198, 552, 80),
    (303, 24, 286, 552, 24),
    (ID_KARTA, 24, 314, 430, 240),
    (ID_OBNOV, 464, 312, 112, 30),
    (304, 24, 350, 552, 24),
    (311, 24, 384, 120, 24),
    (ID_SYSTEM, 150, 380, 150, 200),
    (312, 320, 384, 80, 24),
    (ID_SCHEMA, 400, 380, 176, 200),
    (313, 24, 416, 120, 24),
    (ID_MENOVKA, 150, 412, 150, 28),
    (ID_UPLNE, 320, 414, 256, 24),
    (ID_ZAPIS, 24, 450, 432, 40),
    (ID_ROZSIRENE, 464, 456, 112, 28),
    (ID_PRIEBEH, 24, 498, 552, 12),
    (ID_STAV, 24, 518, 552, 44),
    (ID_PATA, 24, 568, 552, 22),
];

/// Rozšírený režim – kontrola karty.
const ROZSIRENE_KONTROLA: &[(i32, i32, i32, i32, i32)] = &[
    (301, 24, 104, 552, 24),
    (ID_ULOHA, 24, 132, 552, 200),
    (302, 24, 168, 552, 24),
    (ID_ROZBOR, 24, 198, 552, 80),
    (303, 24, 286, 552, 24),
    (ID_KARTA, 24, 314, 430, 240),
    (ID_OBNOV, 464, 312, 112, 30),
    (304, 24, 350, 552, 24),
    (ID_UPLNE, 24, 384, 552, 24),
    (ID_ZAPIS, 24, 450, 432, 40),
    (ID_ROZSIRENE, 464, 456, 112, 28),
    (ID_PRIEBEH, 24, 498, 552, 12),
    (ID_STAV, 24, 518, 552, 44),
    (ID_PATA, 24, 568, 552, 22),
];

/// Všetky prvky okna vrátane karty Setup (na skrývanie).
fn vsetky_prvky() -> Vec<i32> {
    let mut v = VSETKY.to_vec();
    v.extend([ID_ZALOZKY, ID_JAZYK_OKNA, 421, 422, 423, ID_S_ZAPAMATAJ]);
    v.extend(ID_S_KARTA..=ID_S_STAV);
    for i in 0..nk::POLIA.len() as i32 {
        v.extend([ID_S_MENO_POLA + i, ID_S_POLE + i]);
    }
    v
}

/// Rozloženie okna: pás záložiek, potom záložka „Zápis karty“ (posunutá o [`POSUN`]) alebo karta Setup.
fn rozlozenie_okna(s: &Stav) -> Vec<(i32, i32, i32, i32, i32)> {
    let mut r = vec![(ID_ZALOZKY, 16, 96, 568, 30), (ID_JAZYK_OKNA, 460, 12, 124, 200)];
    if s.setup {
        r.extend(rozlozenie_setup(s));
    } else {
        r.extend(
            rozlozenie(s.rozsirene, s.uloha).into_iter().map(|(id, x, y, w, v)| (id, x, y + POSUN, w, v)),
        );
    }
    r
}

/// Rozloženie karty Setup (H69): 1 spôsob, 2 krabička alebo karta, 3 čo nastaviť (najviac 5 polí), Uložiť.
fn rozlozenie_setup(s: &Stav) -> Vec<(i32, i32, i32, i32, i32)> {
    let mut r = vec![(421, 24, 134, 552, 24), (ID_S_KARTA, 24, 160, 552, 22), (ID_S_SIET, 24, 184, 552, 22)];
    r.push((422, 24, 214, 552, 24));
    if s.sposob_siet {
        r.extend([
            (ID_S_KRABICKY, 24, 240, 300, 220),
            (ID_S_HLADAJ, 332, 238, 110, 30),
            (ID_S_KOD, 452, 240, 124, 28),
            (ID_S_NACITAJ, 24, 274, 180, 34),
            (ID_S_INFO, 212, 274, 364, 40),
        ]);
    } else {
        r.push((ID_S_INFO, 24, 240, 552, 72));
    }
    r.extend([
        (423, 24, 322, 170, 24),
        (ID_S_SEKCIA, 200, 318, 376, 300),
        (ID_S_POPIS, 24, 350, 400, 34),
        (ID_S_UKAZ, 432, 352, 144, 22),
    ]);
    for (k, i) in nk::polia_sekcie(s.sekcia).into_iter().enumerate() {
        let y = 386 + 32 * k as i32;
        r.push((ID_S_MENO_POLA + i as i32, 24, y + 4, 172, 24));
        r.push((ID_S_POLE + i as i32, 200, y, 376, 28));
    }
    r.extend([
        (ID_S_ULOZ, 24, 552, 360, 40),
        (ID_S_ZAPAMATAJ, 396, 560, 180, 24),
        (ID_S_STAV, 24, 597, 552, 38),
    ]);
    r
}

/// Rozloženie záložky „Zápis karty“ podľa režimu a úlohy (**H389:** pevné tabuľky – overuje ich skúška).
fn rozlozenie(rozsirene: bool, uloha: usize) -> Vec<(i32, i32, i32, i32, i32)> {
    let t = match (rozsirene, uloha) {
        (false, _) => ROZLOZENIE,
        (true, U_ZAPIS) => ROZSIRENE_ZAPIS,
        (true, U_NAPAL) => ROZSIRENE_NAPAL,
        (true, U_FORMAT) => ROZSIRENE_FORMAT,
        _ => ROZSIRENE_KONTROLA,
    };
    t.to_vec()
}

/// Jazyk ORCHIDEA OS na karte (`jazyk=` v SKLENIK.TXT): meno v ňom samom a kód.
const JAZYKY: [(&str, &str); 3] = [("Slovenčina", "sk"), ("Čeština", "cs"), ("English", "en")];

/// H97: text okna v jazyku `j` (kľúč katalógu [`crate::texty`]).
fn tx(j: nk::Jazyk, kluc: &str) -> &'static str {
    texty::text(j, kluc)
}

/// H97: text okna s parametrami `{meno}`.
fn txs(j: nk::Jazyk, kluc: &str, parametre: &[(&str, &str)]) -> String {
    texty::text_s(j, kluc, parametre)
}

/// Index jazyka karty v [`JAZYKY`] podľa jazyka okna (predvolený jazyk ORCHIDEA OS na karte).
fn jazyk_karty(j: nk::Jazyk) -> usize {
    JAZYKY.iter().position(|(_, k)| *k == j.kod()).unwrap_or(0)
}

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Skúška v CI: obraz, číslo disku a meno sa vyplnia samy a zápis sa spustí bez otázok.
/// Rozšírená skúška: (úloha, parameter) – napr. (formátovanie, „exfat:SKUSKA“) alebo (napálenie, ISO).
struct Skuska {
    obraz: String,
    disk: u32,
    meno: String,
    rozsirena: Option<(usize, String)>,
}

/// Práca, ktorá beží vo vlákne.
enum Praca {
    Zapis(Priprava),
    Napal { iso: String, disk: InfoDisku, schema: Schema, sucet: Option<String> },
    Formatuj { disk: InfoDisku, f: Formatovanie },
    Kontrola { disk: InfoDisku, uplne: bool },
}

struct Stav {
    hwnd: Hwnd,
    dpi: u32,
    pismo: Pismo,
    hlavicka: Option<Platno>,
    fonty: Vec<isize>,
    obraz: Option<PathBuf>,
    disky: Vec<InfoDisku>,
    pracuje: bool,
    /// Na obrazovke je výsledok práce – zápis, overenie, zostavenie (vlastník 14. 12.). Po opätovnom
    /// rozpoznaní karty Windowsom sa zoznam kariet obnoví, ale text výsledku ostane.
    vysledok: bool,
    zrus: Arc<AtomicBool>,
    zavriet: bool,
    dovol_virtualny: bool,
    skuska: Option<Skuska>,
    rozsirene: bool,
    uloha: usize,
    iso: Option<PathBuf>,
    rozbor: Option<iso::Rozbor>,
    /// Druh poslednej spustenej práce (na správu po dokončení): 0 zápis, 1 napálenie, 2 formát, 3 kontrola.
    druh_prace: u8,
    /// H69: vybraná karta Setup (inak „Zápis karty“)
    setup: bool,
    /// H69: spôsob Setup – cez sieť (inak na kartu)
    sposob_siet: bool,
    /// H69: vybraná sekcia formulára
    sekcia: usize,
    /// Jazyk okna (H69 karta Setup, H97 celé okno): uložená voľba alebo jazyk Windows
    jazyk: nk::Jazyk,
    /// H69: krabičky nájdené objavením
    krabicky: Vec<nk::Krabicka>,
    /// H69: načítaný formulár krabičky (adresa, kód, formulár)
    formular: Option<(std::net::SocketAddr, String, nk::Formular)>,
    /// H69: beží práca siete (hľadanie, načítanie, uloženie)
    siet_bezi: bool,
    /// H69: meno služby sledovania z vloženej karty
    meno_sluzby: Option<String>,
    /// H69: po zápise karty ešte toľkokrát skúsiť zapísať API-TOKENY.TXT (časovač, kým Windows kartu pripojí)
    tokeny_po_zapise: u8,
    /// H97: jazyk ORCHIDEA OS na karte vybral používateľ – zmena jazyka okna ho neprepíše
    jazyk_karty_zmeneny: bool,
    /// H339: ponuka obcí pre počasie (položky zoznamu `ID_OBEC_VYBER` v tom istom poradí)
    obce_ponuka: Vec<kl::ObecZoznamu>,
    /// **H370:** nastavenia vybraného obrazu u používateľa (`…-pouzivatel.img`) – okno ich predvyplní; pri zápise
    /// ostane z obrazu to, čo používateľ v okne nezmenil
    z_obrazu: Option<op::ZObrazu>,
    /// **H377:** polia IPTV hlavnej záložky vyplnilo okno z obrazu u používateľa (pri výbere iného obrazu sa
    /// vyprázdnia, ak ich používateľ nezmenil – IPTV jedného obrazu nesmie prejsť na kľúč z iného)
    iptv_predvyplnene: bool,
    /// **H447:** nastavenia najnovšieho predošlého obrazu u používateľa pri novom obraze z CI (polia IPTV a S3 boli
    /// prázdne) – okno z neho predvyplnilo server a používateľa IPTV, S3, obec a jazyk; heslo IPTV sa použije pri
    /// príprave (`iptv_s_predoslym`), do poľa nikdy
    predosly: Option<pp::Predosly>,
    /// **H457:** „Bez IPTV“ zaškrtnuté – IPTV sa nikde nedoplní ani nezapíše
    bez_iptv: bool,
    /// **H457:** polia IPTV hlavnej záložky pred zaškrtnutím „Bez IPTV“ (texty, `iptv_predvyplnene`, `IPTV_ZMENENE`)
    /// – po odškrtnutí sa vrátia. Nikdy do denníka.
    iptv_pred_bez: Option<([String; 3], bool, bool)>,
    /// **H389:** voľby okna „Pre používateľa“ (ostanú do zatvorenia; pri výbere obrazu u používateľa z obrazu) –
    /// otázka na hlásenia chýb (predvolene áno – krabička sa raz opýta, H364), pribaliť údaje z PC (áno)
    hlasenia: bool,
    pribalit: bool,
    /// **H389:** skúška v CI – okno „Pre používateľa“ sa otvorí a samo potvrdí (`SADIC_SKUSKA_VOLBY`)
    skuska_volby: bool,
}

/// **H370:** používateľ zmenil pole IPTV (klávesnicou) od výberu obrazu – programové vyplnenie (DPAPI, zrkadlenie
/// počas neho) sa nepočíta ([`PROGRAM_PISE`]).
static IPTV_ZMENENE: AtomicBool = AtomicBool::new(false);
/// **H370:** okno práve samo vypĺňa polia (EN_CHANGE nie je zmena používateľa).
static PROGRAM_PISE: AtomicBool = AtomicBool::new(false);
/// **H372:** polia karty Setup, ktoré používateľ zmenil (klávesnicou) od výberu obrazu – bit `i` = `nk::POLIA[i]`.
/// Pri obraze u používateľa prepíše hodnotu obrazu len zmenené pole ([`kl::ponechaj_z_obrazu`]).
static SETUP_ZMENENE: AtomicU64 = AtomicU64::new(0);

/// H69: výsledok práce siete karty Setup (z vlákna do okna).
enum Siet {
    Najdene(std::io::Result<Vec<nk::Krabicka>>),
    Nacitane(std::net::SocketAddr, String, Result<nk::Formular, nk::ChybaApi>),
    Ulozene(Vec<&'static str>, Result<nk::Ulozenie, nk::ChybaApi>),
}

static VYSLEDOK_SIETE: Mutex<Option<Siet>> = Mutex::new(None);
/// Farba textu stavu karty Setup (COLORREF).
static FARBA_STAVU_SETUP: AtomicU32 = AtomicU32::new(0x0030_3030);

thread_local! {
    static STAV: RefCell<Option<Stav>> = const { RefCell::new(None) };
}

static VYSLEDOK: Mutex<Option<Result<String, String>>> = Mutex::new(None);
/// Farba textu stavu (COLORREF) – číta sa pri kreslení prvku bez požičania stavu okna.
static FARBA_STAVU: AtomicU32 = AtomicU32::new(0x0030_3030);
static TEXT_PRIEBEHU: Mutex<String> = Mutex::new(String::new());
/// H97: jazyk okna pre vlákno zápisu (index v `Jazyk::VSETKY`) – priebeh sa po prepnutí jazyka píše hneď v novom.
static JAZYK_PRIEBEHU: AtomicU8 = AtomicU8::new(0);

fn nastav_jazyk_priebehu(j: nk::Jazyk) {
    let i = nk::Jazyk::VSETKY.iter().position(|&x| x == j).unwrap_or(0);
    JAZYK_PRIEBEHU.store(i as u8, Ordering::Relaxed);
}

fn jazyk_priebehu() -> nk::Jazyk {
    nk::Jazyk::VSETKY.get(JAZYK_PRIEBEHU.load(Ordering::Relaxed) as usize).copied().unwrap_or_default()
}

fn s_stavom<T>(f: impl FnOnce(&mut Stav) -> T) -> Option<T> {
    STAV.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(f)))
}

fn prvok(hwnd: Hwnd, id: i32) -> Hwnd {
    // SAFETY: obyčajné volanie Win32 s platným oknom.
    unsafe { GetDlgItem(hwnd, id) }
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
    let nazov = s_stavom(|s| tx(s.jazyk, "okno.nazov")).unwrap_or("ORCHIDEA Zapisovač");
    let (t, n) = (w(text), w(nazov));
    // SAFETY: reťazce sú ukončené nulou; MessageBoxW je modálne okno (stav sa počas neho nepožičiava).
    unsafe { MessageBoxW(hwnd, t.as_ptr(), n.as_ptr(), typ) }
}

fn skaluj(v: i32, dpi: u32) -> i32 {
    (v as i64 * dpi as i64 / 96) as i32
}

/// Hľadá obraz SKLENÍKA: priečinok programu, aktuálny priečinok a Stiahnuté súbory; najnovší vyhráva.
fn najdi_obraz() -> Option<PathBuf> {
    let mut miesta: Vec<PathBuf> = Vec::new();
    if let Ok(p) = std::env::current_exe()
        && let Some(d) = p.parent()
    {
        miesta.push(d.to_path_buf());
    }
    if let Ok(d) = std::env::current_dir() {
        miesta.push(d);
    }
    if let Some(u) = std::env::var_os("USERPROFILE") {
        miesta.push(PathBuf::from(u).join("Downloads"));
    }
    let mut najlepsi: Option<(std::time::SystemTime, PathBuf)> = None;
    for m in miesta {
        for z in std::fs::read_dir(&m).into_iter().flatten().flatten() {
            let meno = z.file_name().to_string_lossy().to_lowercase();
            if !(meno.starts_with("sklenik") && (meno.ends_with(".img") || meno.ends_with(".zip"))) {
                continue;
            }
            let cas = z.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
            if najlepsi.as_ref().is_none_or(|(c, _)| cas > *c) {
                najlepsi = Some((cas, z.path()));
            }
        }
    }
    najlepsi.map(|(_, p)| p)
}

fn popis_disku(j: nk::Jazyk, d: &InfoDisku) -> String {
    format!("{} – {} ({})", d.model.trim(), disk::velkost(d.velkost), zbernica(j, d.zbernica))
}

/// H97: zbernica disku v jazyku okna (príkazový riadok ostáva po slovensky – `Zbernica::popis`).
fn zbernica(j: nk::Jazyk, z: disk::Zbernica) -> String {
    match z {
        disk::Zbernica::Sd => tx(j, "okno.zbernica.sd").into(),
        disk::Zbernica::Virtualna => tx(j, "okno.zbernica.virtualna").into(),
        disk::Zbernica::Nvme => tx(j, "okno.zbernica.nvme").into(),
        disk::Zbernica::Sata => tx(j, "okno.zbernica.sata").into(),
        disk::Zbernica::Ina(k) => txs(j, "okno.zbernica.ina", &[("kod", &k.to_string())]),
        z => z.popis(),
    }
}

/// H97: súborový systém v ponuke formátovania v jazyku okna.
fn system_v_ponuke(j: nk::Jazyk, s: System) -> &'static str {
    match s {
        System::Automaticky => tx(j, "okno.fs.automaticky"),
        System::Udf => tx(j, "okno.fs.udf"),
        System::F2fs => tx(j, "okno.fs.f2fs"),
        System::Xfs => tx(j, "okno.fs.xfs"),
        s => s.v_ponuke(),
    }
}

/// H97: druh obrazu z rozboru v jazyku okna.
fn druh_iso(j: nk::Jazyk, d: iso::Druh) -> &'static str {
    tx(
        j,
        match d {
            iso::Druh::ObrazDisku => "okno.druh.obraz_disku",
            iso::Druh::HybridneIso => "okno.druh.hybridne_iso",
            iso::Druh::WindowsIso => "okno.druh.windows_iso",
            iso::Druh::IsoNaRozbalenie => "okno.druh.iso_na_rozbalenie",
            iso::Druh::Nezname => "okno.druh.nezname",
        },
    )
}

/// H97: ako sa obraz zapíše (odporúčanie rozboru) v jazyku okna.
fn odporucanie(j: nk::Jazyk, r: &iso::Rozbor) -> &'static str {
    tx(
        j,
        match r.druh() {
            iso::Druh::ObrazDisku => "okno.odporucanie.obraz_disku",
            iso::Druh::HybridneIso => "okno.odporucanie.hybridne_iso",
            iso::Druh::WindowsIso => "okno.odporucanie.windows_iso",
            iso::Druh::IsoNaRozbalenie => "okno.odporucanie.iso_na_rozbalenie",
            iso::Druh::Nezname => "okno.odporucanie.nezname",
        },
    )
}

fn nakresli_hlavicku(s: &mut Stav, sirka: i32) {
    let v = skaluj(HLAVICKA, s.dpi);
    let k = s.dpi as f32 / 96.0;
    let mut p = Platno::nove(sirka.max(1) as usize, v.max(1) as usize, 0x0F1C15);
    let j = s.jazyk;
    p.text(&s.pismo, tx(j, "okno.nazov"), 24.0 * k, 52.0 * k, 30.0 * k, 3.8 * k, 0x6FD08C);
    let podtitul = tx(
        j,
        if s.setup {
            "okno.podtitul_setup"
        } else if s.rozsirene {
            "okno.podtitul_rozsirene"
        } else {
            "okno.podtitul"
        },
    );
    p.text(&s.pismo, podtitul, 24.0 * k, 79.0 * k, 12.0 * k, 1.5 * k, 0xE8F0EA);
    let heslo = tx(j, "okno.heslo");
    let hw = s.pismo.sirka(heslo, 11.0 * k, 1.3 * k);
    p.text(&s.pismo, heslo, sirka as f32 - 24.0 * k - hw, 52.0 * k, 11.0 * k, 1.3 * k, 0x9DB3A5);
    s.hlavicka = Some(p);
}

/// Nakreslí hlavičku znova (po prepnutí režimu sa mení podtitul).
fn nakresli_hlavicku_znova(s: &mut Stav) {
    let mut r = Rect::default();
    // SAFETY: platné okno a štruktúra.
    unsafe { GetClientRect(s.hwnd, &mut r) };
    nakresli_hlavicku(s, r.r - r.l);
    // SAFETY: platné okno.
    unsafe { InvalidateRect(s.hwnd, std::ptr::null(), 1) };
}

fn vytvor_fonty(s: &mut Stav) {
    for f in s.fonty.drain(..) {
        // SAFETY: písmo sme vytvorili my a už sa nepoužíva.
        unsafe { DeleteObject(f) };
    }
    let meno = w("Segoe UI");
    let font = |v: i32, hrubka: i32| {
        // SAFETY: parametre sú konštanty, meno je reťazec ukončený nulou.
        unsafe { CreateFontW(-skaluj(v, s.dpi), 0, 0, 0, hrubka, 0, 0, 0, 1, 0, 0, 5, 0, meno.as_ptr()) }
    };
    s.fonty = vec![font(15, 400), font(16, 600), font(18, 600), font(13, 400)];
}

fn rozloz(s: &mut Stav) {
    vytvor_fonty(s);
    let r = rozlozenie_okna(s);
    for id in vsetky_prvky() {
        if !r.iter().any(|z| z.0 == id) {
            // SAFETY: náš prvok.
            unsafe { ShowWindow(prvok(s.hwnd, id), SW_HIDE) };
        }
    }
    for &(id, x, y, sirka, vyska) in &r {
        let h = prvok(s.hwnd, id);
        let font = match id {
            201..=203 | 301..=304 | 421..=423 => s.fonty[1],
            ID_ZAPIS | ID_S_ULOZ => s.fonty[2],
            ID_PATA | ID_ROZBOR | ID_S_POPIS | ID_S_STAV | 219 => s.fonty[3],
            _ => s.fonty[0],
        };
        let d = s.dpi;
        // SAFETY: platné okná; písmo žije, kým ho nenahradíme.
        unsafe {
            MoveWindow(h, skaluj(x, d), skaluj(y, d), skaluj(sirka, d), skaluj(vyska, d), 1);
            SendMessageW(h, WM_SETFONT, font as usize, 1);
            ShowWindow(h, SW_SHOW);
        }
    }
    let mut r = Rect::default();
    // SAFETY: platné okno a štruktúra.
    unsafe { GetClientRect(s.hwnd, &mut r) };
    nakresli_hlavicku(s, r.r - r.l);
    // SAFETY: platné okno.
    unsafe { InvalidateRect(s.hwnd, std::ptr::null(), 1) };
}

fn nacitaj_disky(s: &mut Stav) {
    let karta = prvok(s.hwnd, ID_KARTA);
    let predtym = vybrany_disk(s).map(|d| d.cislo);
    s.disky = platforma::povolene_disky(s.dovol_virtualny);
    // SAFETY: zoznam je náš prvok; reťazce žijú počas volania.
    unsafe {
        SendMessageW(karta, CB_RESETCONTENT, 0, 0);
        for (i, d) in s.disky.iter().enumerate() {
            let t = w(&popis_disku(s.jazyk, d));
            SendMessageW(karta, CB_ADDSTRING, 0, t.as_ptr() as isize);
            SendMessageW(karta, CB_SETITEMDATA, i, d.cislo as isize);
        }
        let vyber = s.disky.iter().position(|d| Some(d.cislo) == predtym).unwrap_or(0);
        if !s.disky.is_empty() {
            SendMessageW(karta, CB_SETCURSEL, vyber, 0);
        }
    }
    if !s.pracuje {
        let (stav, j) = (prvok(s.hwnd, ID_STAV), s.jazyk);
        if s.disky.is_empty() {
            FARBA_STAVU.store(0x0050_6070, Ordering::Relaxed);
            let t = tx(j, "okno.stav.vlozte_kartu");
            nastav_text(stav, &riadok_predosleho(s).map_or_else(|| t.to_string(), |r| format!("{t}\n{r}")));
        } else if s.rozsirene && s.uloha == U_NAPAL && s.iso.is_none() {
            FARBA_STAVU.store(0x0050_6070, Ordering::Relaxed);
            nastav_text(stav, tx(j, "okno.stav.vyberte_iso"));
        } else if s.rozsirene && s.uloha != U_ZAPIS {
            FARBA_STAVU.store(0x0030_3030, Ordering::Relaxed);
            nastav_text(stav, tx(j, "okno.stav.pripravene_rozsirene"));
        } else if s.obraz.is_none() {
            FARBA_STAVU.store(0x0050_6070, Ordering::Relaxed);
            nastav_text(stav, tx(j, "okno.stav.vyberte_obraz"));
        } else {
            // H389: druhý riadok – odkiaľ je priečinok meraní (`_domov`, zoznamy, šetriče), bez cesty
            FARBA_STAVU.store(0x0030_3030, Ordering::Relaxed);
            let merania = tx(j, crate::pribalenie::priecinok_merani_na_pc().1.kluc_textu());
            let mut t = format!("{}\n{merania}", tx(j, "okno.stav.pripravene"));
            // H447: odkiaľ sú IPTV a S3 (len meno súboru)
            if let Some(r) = riadok_predosleho(s) {
                t = format!("{t}\n{r}");
            }
            nastav_text(stav, &t);
        }
    }
}

fn vybrany_disk(s: &Stav) -> Option<InfoDisku> {
    // SAFETY: zoznam je náš prvok.
    let i = unsafe { SendMessageW(prvok(s.hwnd, ID_KARTA), CB_GETCURSEL, 0, 0) };
    if i < 0 {
        return None;
    }
    s.disky.get(i as usize).cloned()
}

fn nastav_obraz(s: &mut Stav, p: Option<PathBuf>) {
    let novy = s.obraz != p;
    s.obraz = p;
    let t =
        s.obraz.as_ref().map_or(tx(s.jazyk, "okno.ziadny_obraz").to_string(), |p| p.display().to_string());
    nastav_text(prvok(s.hwnd, ID_OBRAZ), &t);
    if novy {
        s.predosly = None;
        s.z_obrazu = s.obraz.as_deref().and_then(op::nacitaj_zo_suboru);
        predvypln_z_obrazu(s);
        predvypln_z_predosleho(s);
    }
}

/// **H447 – nový obraz z CI, polia IPTV alebo S3 prázdne:** okno samo nájde najnovší predošlý obraz u používateľa
/// ([`pp::najdi`] – priečinok obrazu, rodič a ich podpriečinky) a z neho predvyplní server a používateľa IPTV
/// (viditeľne), heslo nie (prázdne pole s nápovedou „●●●●●● (z predošlého obrazu)“ – pri príprave sa použije),
/// adresu S3, obec a jazyk krabičky – len do prázdnych polí; čo človek v okne zmení, má prednosť
/// ([`pp::dopln_iptv`]). Nič nenájde → nič sa nemení. Stavový riadok povie len meno priečinka a súboru.
fn predvypln_z_predosleho(s: &mut Stav) {
    let Some(obraz) = s.obraz.clone().filter(|_| s.z_obrazu.is_none()) else { return };
    let h = s.hwnd;
    // H457: pri „Bez IPTV“ sa IPTV z predošlého obrazu neberie (S3, obec a jazyk áno)
    let iptv_prazdne = !s.bez_iptv && iptv_hlavnej(s).iter().all(|t| t.trim().is_empty());
    let s3_prazdne = text(prvok(h, ID_S3)).trim().is_empty();
    if !iptv_prazdne && !s3_prazdne {
        return;
    }
    let Some(p) = pp::najdi(&obraz) else { return };
    PROGRAM_PISE.store(true, Ordering::Relaxed);
    if iptv_prazdne && let Some([adresa, meno]) = op::iptv_do_okna(&p.z) {
        nastav_text(prvok(h, ID_IPTV_ADRESA), &adresa);
        nastav_text(prvok(h, ID_IPTV_MENO), &meno);
        nastav_text(prvok(h, ID_IPTV_HESLO), "");
        s.iptv_predvyplnene = true;
        IPTV_ZMENENE.store(false, Ordering::Relaxed);
    }
    if s3_prazdne && let Some(a) = &p.z.s3_adresa {
        nastav_text(prvok(h, ID_S3), a);
    }
    if text(prvok(h, ID_OBEC)).trim().is_empty()
        && let Some(o) = &p.z.poloha
    {
        let t = kl::obec_z_polohy(kl::OBCE, o).map_or_else(|| o.obec.clone(), |o| o.popis());
        nastav_text(prvok(h, ID_OBEC), &t);
        obnov_ponuku_obci(s);
    }
    if !s.jazyk_karty_zmeneny
        && let Some(i) = JAZYKY.iter().position(|(_, k)| *k == p.z.jazyk)
    {
        // SAFETY: náš prvok.
        unsafe { SendMessageW(prvok(h, ID_JAZYK), CB_SETCURSEL, i, 0) };
    }
    PROGRAM_PISE.store(false, Ordering::Relaxed);
    s.predosly = Some(p);
    napoveda_iptv(s);
    // stav (meno súboru, bez hodnôt) – aj keď sa karty načítajú až potom (`nacitaj_disky` ho pridá)
    if let Some(t) = riadok_predosleho(s) {
        nastav_text(prvok(h, ID_STAV), &t);
    }
}

/// **H447:** riadok stavu „prevzaté z predošlého obrazu: SKUSKA …\…-pouzivatel.img“ (len mená, nikdy hodnoty).
fn riadok_predosleho(s: &Stav) -> Option<String> {
    let p = s.predosly.as_ref()?;
    Some(txs(s.jazyk, "okno.predosly.prevzate", &[("subor", &pp::popis(&p.cesta))]))
}

/// **H447:** heslo z predošlého obrazu sa použije – IPTV predvyplnil predošlý obraz (nie obraz u používateľa).
fn heslo_z_predosleho(s: &Stav) -> bool {
    !s.bez_iptv
        && s.z_obrazu.is_none()
        && s.iptv_predvyplnene
        && s.predosly.as_ref().is_some_and(pp::Predosly::ma_heslo)
}

/// **H447:** IPTV hlavnej záložky na prípravu – pri predvyplnení z predošlého obrazu doplnené aj heslo
/// ([`pp::dopln_iptv`]; zmenené polia okna majú prednosť), inak [`iptv_pre_obraz`].
fn iptv_s_predoslym(s: &Stav) -> [String; 3] {
    pp::iptv_na_pripravu(&iptv_pre_obraz(s), predosle_tokeny(s), s.bez_iptv)
}

/// **H447:** tokeny predošlého obrazu, keď z neho okno predvyplnilo IPTV (nový obraz z CI), inak `None`.
fn predosle_tokeny(s: &Stav) -> Option<&nk::Hodnoty> {
    s.predosly.as_ref().filter(|_| s.z_obrazu.is_none() && s.iptv_predvyplnene).map(|p| &p.tokeny)
}

/// **H457 – „Bez IPTV“** zaškrtnuté: texty polí IPTV sa odložia ([`Stav::iptv_pred_bez`]), polia sa vyprázdnia
/// (zrkadlením aj na karte Setup) a zablokujú; odškrtnuté: polia sa odblokujú a vrátia. Uložené na PC (DPAPI) sa
/// nemení – pri „Bez IPTV“ sa na PC neukladá ([`zapamataj`]).
fn klik_bez_iptv(s: &mut Stav) {
    let h = s.hwnd;
    let zap = zaskrtnute(s, ID_BEZ_IPTV);
    if zap == s.bez_iptv {
        return;
    }
    let polia = [ID_IPTV_ADRESA, ID_IPTV_MENO, ID_IPTV_HESLO];
    if zap {
        s.iptv_pred_bez = Some((iptv_hlavnej(s), s.iptv_predvyplnene, IPTV_ZMENENE.load(Ordering::Relaxed)));
    }
    let (texty, predvyplnene, zmenene) =
        if zap { (Default::default(), false, false) } else { s.iptv_pred_bez.take().unwrap_or_default() };
    s.bez_iptv = zap;
    PROGRAM_PISE.store(true, Ordering::Relaxed);
    for (id, t) in polia.into_iter().zip::<[String; 3]>(texty) {
        nastav_text(prvok(h, id), &t);
    }
    PROGRAM_PISE.store(false, Ordering::Relaxed);
    s.iptv_predvyplnene = predvyplnene;
    IPTV_ZMENENE.store(zmenene, Ordering::Relaxed);
    for id in polia {
        // SAFETY: naše prvky.
        unsafe { EnableWindow(prvok(h, id), (!zap && !s.pracuje) as i32) };
    }
    napoveda_iptv(s);
    if zap {
        FARBA_STAVU.store(FARBA_BEZNA, Ordering::Relaxed);
        nastav_text(prvok(h, ID_STAV), tx(s.jazyk, "okno.stav.bez_iptv"));
    } else {
        nacitaj_disky(s);
    }
}

/// **H447:** hodnoty karty Setup s IPTV z predošlého obrazu (aj heslo) pri zápise nového obrazu z CI – inak by na
/// kľúč išiel server a používateľ bez hesla.
fn setup_s_predoslym(s: &Stav, setup: nk::Hodnoty) -> nk::Hodnoty {
    // H457: „Bez IPTV“ – na kľúč žiadne IPTV z okna, karty Setup (DPAPI) ani z predošlého obrazu
    if s.bez_iptv {
        kl::bez_iptv(&setup)
    } else if s.z_obrazu.is_none() && s.iptv_predvyplnene && s.predosly.is_some() {
        kl::s_iptv(&setup, &iptv_s_predoslym(s))
    } else {
        setup
    }
}

/// **H370 – obraz u používateľa:** jazyk krabičky, otázka na hlásenia chýb, obec a server S3 z obrazu do polí okna;
/// **H377:** aj adresa servera IPTV a používateľ (viditeľne ako S3), heslo nikdy – prázdne pole s nápovedou
/// „●●●●●● (v obraze)“ ([`op::iptv_do_okna`], [`op::napovedy_iptv`]). Čo používateľ potom nezmení, zapíše sa
/// z obrazu ([`op::jazyk_zapisu`], [`kl::iptv_z_obrazu`]); prázdne pole nič neprepíše.
fn predvypln_z_obrazu(s: &mut Stav) {
    let zmenene = IPTV_ZMENENE.swap(false, Ordering::Relaxed);
    SETUP_ZMENENE.store(0, Ordering::Relaxed);
    napoveda_iptv(s);
    let h = s.hwnd;
    // H377: IPTV predošlého obrazu, ktoré používateľ nezmenil, z polí preč (pri zrkadlení aj z karty Setup)
    if s.iptv_predvyplnene && !zmenene {
        PROGRAM_PISE.store(true, Ordering::Relaxed);
        for id in [ID_IPTV_ADRESA, ID_IPTV_MENO, ID_IPTV_HESLO] {
            nastav_text(prvok(h, id), "");
        }
        PROGRAM_PISE.store(false, Ordering::Relaxed);
    }
    s.iptv_predvyplnene = false;
    let Some(z) = s.z_obrazu.clone() else { return };
    PROGRAM_PISE.store(true, Ordering::Relaxed);
    if let Some(i) = JAZYKY.iter().position(|(_, k)| *k == z.jazyk) {
        // SAFETY: náš prvok.
        unsafe { SendMessageW(prvok(h, ID_JAZYK), CB_SETCURSEL, i, 0) };
    }
    s.jazyk_karty_zmeneny = false;
    // H389: otázka na hlásenia chýb z obrazu – do okna „Pre používateľa“ (pri zápise ostane z obrazu)
    s.hlasenia = z.hlasenia_von;
    // H372: kľúč u používateľa je nový – „Zachovať nastavenia karty“ predvolene vypnuté (staré údaje kľúča by
    // prepísali nastavenia obrazu); používateľ ho môže zapnúť
    // SAFETY: náš prvok.
    unsafe { SendMessageW(prvok(h, ID_ZACHOVAT), BM_SETCHECK, 0, 0) };
    if let Some(a) = &z.s3_adresa {
        nastav_text(prvok(h, ID_S3), a);
    }
    // H377: IPTV z obrazu viditeľne – server a používateľ do polí, heslo pole prázdne (nápoveda „●●●●●● (v obraze)“)
    // H457: pri „Bez IPTV“ nie
    if !s.bez_iptv
        && let Some([adresa, meno]) = op::iptv_do_okna(&z)
    {
        nastav_text(prvok(h, ID_IPTV_ADRESA), &adresa);
        nastav_text(prvok(h, ID_IPTV_MENO), &meno);
        nastav_text(prvok(h, ID_IPTV_HESLO), "");
        s.iptv_predvyplnene = true;
    }
    if let Some(p) = &z.poloha {
        let t = kl::obec_z_polohy(kl::OBCE, p).map_or_else(|| p.obec.clone(), |o| o.popis());
        nastav_text(prvok(h, ID_OBEC), &t);
        obnov_ponuku_obci(s);
    }
    PROGRAM_PISE.store(false, Ordering::Relaxed);
}

/// **H370:** nápoveda polí IPTV hlavnej záložky – pri obraze u používateľa s IPTV „zadané v obraze – prázdne = bez
/// zmeny“, **H377:** pri hesle „●●●●●● (v obraze)“ (aj keď je pole práve aktívne), inak bežná ([`op::napovedy_iptv`]).
fn napoveda_iptv(s: &Stav) {
    let mut kluce = op::napovedy_iptv(s.z_obrazu.as_ref());
    if heslo_z_predosleho(s) {
        kluce[2] = "okno.napoveda.iptv_heslo_z_predosleho";
    }
    for (id, kluc) in [ID_IPTV_ADRESA, ID_IPTV_MENO, ID_IPTV_HESLO].into_iter().zip(kluce) {
        let n = w(tx(s.jazyk, kluc));
        let aj_aktivne = usize::from(
            kluc == "okno.napoveda.iptv_heslo_v_obraze" || kluc == "okno.napoveda.iptv_heslo_z_predosleho",
        );
        // SAFETY: náš prvok; prvok si text nápovedy skopíruje.
        unsafe { SendMessageW(prvok(s.hwnd, id), EM_SETCUEBANNER, aj_aktivne, n.as_ptr() as isize) };
    }
}

/// Výber súboru (GetOpenFileNameW). **H370:** `priecinok` = počiatočný priečinok (lpstrInitialDir – priečinok práve
/// vybraného obrazu, [`crate::obraz_pouzivatela::priecinok_vyberu`]); `None` = posledný použitý (Windows).
fn vyber_subor(hwnd: Hwnd, filter: &str, nadpis: &str, priecinok: Option<PathBuf>) -> Option<PathBuf> {
    let mut buf = vec![0u16; 1024];
    let filter: Vec<u16> = filter.encode_utf16().collect();
    let nadpis = w(nadpis);
    let priecinok = priecinok.map(|p| w(&p.display().to_string()));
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
        pociatocny: priecinok.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
        nadpis: nadpis.as_ptr(),
        priznaky: 0x1000 | 0x800 | 0x8_0000 | 0x8 | 0x4,
        posun_suboru: 0,
        posun_pripony: 0,
        pripona: std::ptr::null(),
        data: 0,
        hak: std::ptr::null(),
        sablona: std::ptr::null(),
        rezerva_ptr: std::ptr::null_mut(),
        rezerva: 0,
        priznaky_ex: 0,
    };
    // SAFETY: štruktúra a vyrovnávacie pamäte žijú počas modálneho dialógu.
    if unsafe { GetOpenFileNameW(&mut o) } == 0 {
        return None;
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..n])))
}

fn zamkni(s: &Stav, pracuje: bool) {
    for id in [
        ID_VYBER,
        ID_KARTA,
        ID_OBNOV,
        ID_MENO,
        ID_WIFI,
        ID_HESLO,
        ID_S3,
        ID_IPTV_ADRESA,
        ID_IPTV_MENO,
        ID_IPTV_HESLO,
        ID_OBEC,
        ID_OBEC_VYBER,
        ID_JAZYK,
        ID_ZBERAC,
        ID_ZACHOVAT,
        ID_PRVY_1GIB,
        ID_ROZSIRENE,
        ID_ULOHA,
        ID_ISO_VYBER,
        ID_SYSTEM,
        ID_SCHEMA,
        ID_MENOVKA,
        ID_UPLNE,
        ID_SUCET,
        ID_HYBRID,
        ID_OBRAZY,
        ID_POUZIVATEL,
        ID_BEZ_IPTV,
    ] {
        // H457: pri „Bez IPTV“ ostanú polia IPTV zablokované aj po práci
        let iptv = [ID_IPTV_ADRESA, ID_IPTV_MENO, ID_IPTV_HESLO].contains(&id);
        // SAFETY: naše prvky.
        unsafe { EnableWindow(prvok(s.hwnd, id), (!pracuje && !(iptv && s.bez_iptv)) as i32) };
    }
    nastav_text(prvok(s.hwnd, ID_ZAPIS), if pracuje { tx(s.jazyk, "okno.zrusit") } else { text_tlacidla(s) });
}

fn text_tlacidla(s: &Stav) -> &'static str {
    tx(
        s.jazyk,
        match (s.rozsirene, s.uloha) {
            (false, _) | (true, U_ZAPIS) => "okno.zapisat",
            (true, U_NAPAL) => "okno.tlacidlo.napal",
            (true, U_FORMAT) => "okno.tlacidlo.format",
            _ => "okno.tlacidlo.kontrola",
        },
    )
}

fn vyber_combo(s: &Stav, id: i32) -> usize {
    // SAFETY: náš prvok.
    unsafe { SendMessageW(prvok(s.hwnd, id), CB_GETCURSEL, 0, 0) }.max(0) as usize
}

fn zaskrtnute(s: &Stav, id: i32) -> bool {
    // SAFETY: náš prvok.
    unsafe { SendMessageW(prvok(s.hwnd, id), BM_GETCHECK, 0, 0) == 1 }
}

/// Texty prvkov podľa úlohy rozšíreného režimu.
fn obnov_texty(s: &mut Stav) {
    let (h, j) = (s.hwnd, s.jazyk);
    let (nadpis2, rozbor) = match s.uloha {
        U_ZAPIS => (tx(j, "okno.krok.obraz_zapis"), String::new()),
        U_NAPAL => (tx(j, "okno.krok.obraz_iso"), popis_rozboru(s)),
        U_FORMAT => (tx(j, "okno.krok.co_sa_stane"), tx(j, "okno.popis.format").to_string()),
        _ => (tx(j, "okno.krok.co_sa_stane"), tx(j, "okno.popis.kontrola").to_string()),
    };
    nastav_text(prvok(h, 302), nadpis2);
    nastav_text(prvok(h, ID_ROZBOR), &rozbor);
    // H389: pri zápise obrazu „3 Karta“ (ako na hlavnej záložke), inak „3 Disk“
    nastav_text(
        prvok(h, 303),
        tx(j, if s.uloha == U_ZAPIS { "okno.krok.karta_3" } else { "okno.krok.disk" }),
    );
    let (l1, l2, l3) = match s.uloha {
        U_NAPAL => (tx(j, "okno.tabulka"), "", "SHA-256"),
        U_FORMAT => (tx(j, "okno.system"), tx(j, "okno.tabulka"), tx(j, "okno.menovka")),
        _ => ("", "", ""),
    };
    nastav_text(prvok(h, 311), l1);
    nastav_text(prvok(h, 312), l2);
    nastav_text(prvok(h, 313), l3);
    nastav_text(
        prvok(h, ID_UPLNE),
        tx(j, if s.uloha == U_KONTROLA { "okno.uplna_kontrola" } else { "okno.uplne_vymazanie" }),
    );
    nastav_text(prvok(h, ID_ZAPIS), if s.pracuje { tx(j, "okno.zrusit") } else { text_tlacidla(s) });
    let nazov = tx(
        j,
        if s.setup {
            "okno.titulok_setup"
        } else if s.rozsirene {
            "okno.titulok_rozsirene"
        } else {
            "okno.titulok"
        },
    );
    nastav_text(h, nazov);
}

fn popis_rozboru(s: &Stav) -> String {
    let j = s.jazyk;
    let Some(r) = &s.rozbor else {
        if s.iso.is_some() {
            return tx(j, "okno.rozbor.zip").into();
        }
        return tx(j, "okno.rozbor.uvod").into();
    };
    let mut st = Vec::new();
    if r.bios() || r.mbr_kod && r.hybridne() {
        st.push("BIOS");
    }
    if r.efi() {
        st.push("UEFI");
    }
    let mut t = format!(
        "{} · {} · {}",
        druh_iso(j, r.druh()),
        r.system.clone().unwrap_or_else(|| if r.menovka.is_empty() {
            "–".into()
        } else {
            r.menovka.clone()
        }),
        disk::velkost(r.velkost)
    );
    if !st.is_empty() {
        t += &format!(" · {}", txs(j, "okno.rozbor.start", &[("start", &st.join(" + "))]));
    }
    t += &format!("\n→ {}", odporucanie(j, r));
    if !r.nad_4gb().is_empty() {
        t += &format!(" – {}", tx(j, "okno.rozbor.nad_4gb"));
    }
    if matches!(r.druh(), iso::Druh::WindowsIso | iso::Druh::IsoNaRozbalenie) && !r.efi() {
        t += &format!("\n{}", tx(j, "okno.rozbor.bez_uefi"));
    }
    t
}

/// Nastaví ISO (alebo obraz) rozšíreného režimu a hneď ho rozoberie.
fn nastav_iso(s: &mut Stav, p: Option<PathBuf>) {
    let zip = p.as_ref().is_some_and(|c| c.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")));
    s.rozbor = p.as_ref().filter(|_| !zip).and_then(|c| {
        let (cesta, docasny) = crate::zip::priprav_obraz(c).ok()?;
        let r = std::fs::File::open(&cesta).ok().and_then(|mut f| iso::rozober(&mut f).ok());
        if docasny {
            let _ = std::fs::remove_file(&cesta);
        }
        r
    });
    s.iso = p;
    let t = s.iso.as_ref().map_or(tx(s.jazyk, "okno.ziadny_obraz").to_string(), |p| p.display().to_string());
    nastav_text(prvok(s.hwnd, ID_ISO), &t);
    obnov_texty(s);
}

/// H97: znova naplní zoznam (combo) textami; výber ostane na rovnakom mieste (prázdny zoznam = prvá položka).
fn napln_zoznam(hwnd: Hwnd, id: i32, polozky: &[&str], vyber: Option<usize>) {
    let z = prvok(hwnd, id);
    // SAFETY: náš prvok; reťazce žijú počas volania (zoznam si ich skopíruje).
    unsafe {
        let predtym = SendMessageW(z, CB_GETCURSEL, 0, 0).max(0) as usize;
        SendMessageW(z, CB_RESETCONTENT, 0, 0);
        for p in polozky {
            let t = w(p);
            SendMessageW(z, CB_ADDSTRING, 0, t.as_ptr() as isize);
        }
        SendMessageW(z, CB_SETCURSEL, vyber.unwrap_or(predtym).min(polozky.len().saturating_sub(1)), 0);
    }
}

/// H97: texty prvkov, ktoré závisia len od jazyka okna (nápisy, tlačidlá, nápovedy, zoznamy, záložky). Texty
/// podľa režimu a stavu nastaví `obnov_texty`, `obnov_setup` a `nacitaj_disky`.
fn nastav_texty_jazyka(s: &mut Stav) {
    let (h, j) = (s.hwnd, s.jazyk);
    for (id, kluc) in [
        (201, "okno.krok.obraz"),
        (202, "okno.krok.karta"),
        (203, "okno.krok.nastavenie"),
        (211, "okno.meno"),
        (212, "okno.wifi"),
        (213, "okno.heslo_wifi"),
        (214, "okno.jazyk"),
        (215, "okno.s3"),
        (216, "okno.obec"),
        (217, "okno.iptv"),
        (218, "okno.iptv_prihlasenie"),
        (ID_BEZ_IPTV, "okno.bez_iptv"),
        (219, "okno.obec_nevyplnena"),
        (ID_VYBER, "okno.vybrat"),
        (ID_OBNOV, "okno.obnovit"),
        (ID_ZBERAC, "okno.zberac"),
        (ID_ZACHOVAT, "okno.zachovat"),
        (ID_PRVY_1GIB, "okno.prvy_1gib"),
        (ID_HYBRID, "okno.hybrid"),
        (ID_OBRAZY, "okno.obrazy"),
        (ID_POUZIVATEL, "okno.pouzivatel"),
        (ID_PATA, "okno.pata"),
        (301, "okno.krok.uloha"),
        (304, "okno.krok.moznosti"),
        (ID_ISO_VYBER, "okno.vybrat"),
    ] {
        nastav_text(prvok(h, id), tx(j, kluc));
    }
    nastav_text(
        prvok(h, ID_ROZSIRENE),
        tx(j, if s.rozsirene { "okno.jednoduche" } else { "okno.rozsirene" }),
    );
    for (id, kluc) in [
        (ID_MENO, "okno.napoveda.meno"),
        (ID_WIFI, "okno.napoveda.wifi"),
        (ID_HESLO, "okno.napoveda.heslo"),
        (ID_S3, "okno.napoveda.s3"),
        (ID_OBEC, "okno.napoveda.obec"),
        (ID_MENOVKA, "okno.napoveda.menovka"),
        (ID_SUCET, "okno.napoveda.sucet"),
    ] {
        let n = w(tx(j, kluc));
        // SAFETY: náš prvok; prvok si text nápovedy skopíruje.
        unsafe { SendMessageW(prvok(h, id), EM_SETCUEBANNER, 0, n.as_ptr() as isize) };
    }
    napoveda_iptv(s);
    let ulohy: Vec<&str> = ULOHY.iter().map(|k| tx(j, k)).collect();
    napln_zoznam(h, ID_ULOHA, &ulohy, Some(s.uloha));
    let systemy: Vec<&str> = crate::formatuj::PONUKA.iter().map(|&x| system_v_ponuke(j, x)).collect();
    napln_zoznam(h, ID_SYSTEM, &systemy, None);
    napln_zoznam(h, ID_SCHEMA, &[tx(j, "okno.schema.mbr"), tx(j, "okno.schema.gpt")], None);
    // záložky
    for (i, kluc) in ["okno.zalozka.zapis", "okno.zalozka.setup"].into_iter().enumerate() {
        let mut t = w(tx(j, kluc));
        let polozka = TcItemW {
            maska: 1,
            stav: 0,
            maska_stavu: 0,
            text: t.as_mut_ptr(),
            max_text: 0,
            obrazok: -1,
            param: 0,
        };
        // SAFETY: náš prvok; položka a text žijú počas volania.
        unsafe { SendMessageW(prvok(h, ID_ZALOZKY), TCM_SETITEMW, i, &polozka as *const TcItemW as isize) };
    }
    // karta Setup (H69)
    for (id, t) in [
        (421, tx(j, "okno.setup.sposob")),
        (423, tx(j, "okno.setup.co_nastavit")),
        (ID_S_KARTA, tx(j, "okno.setup.sposob_karta")),
        (ID_S_SIET, tx(j, "okno.setup.sposob_siet")),
        (ID_S_HLADAJ, tx(j, "okno.setup.hladat")),
        (ID_S_NACITAJ, tx(j, "okno.setup.nacitat_z_krabicky")),
        (ID_S_UKAZ, tx(j, "okno.setup.ukazat_hesla")),
        (ID_S_ZAPAMATAJ, tx(j, "okno.setup.zapamatat")),
    ] {
        nastav_text(prvok(h, id), t);
    }
    let n = w(tx(j, "okno.setup.kod_z_tv"));
    // SAFETY: náš prvok; prvok si text nápovedy skopíruje.
    unsafe { SendMessageW(prvok(h, ID_S_KOD), EM_SETCUEBANNER, 1, n.as_ptr() as isize) };
    let sekcie: Vec<&str> = nk::SEKCIE.iter().map(|x| j.t(x.nazov)).collect();
    napln_zoznam(h, ID_S_SEKCIA, &sekcie, Some(s.sekcia));
}

/// H97: prepne jazyk okna (výber v hlavičke) – všetky texty hneď; voľbu uloží do súboru volieb, jazyk ORCHIDEA OS
/// na karte zmení s ním, ak ho používateľ nevybral sám.
fn zmen_jazyk(s: &mut Stav, j: nk::Jazyk) {
    if s.jazyk == j {
        return;
    }
    s.jazyk = j;
    nastav_jazyk_priebehu(j);
    if let Some(c) = texty::cesta_volby() {
        // nepodarené uloženie nevadí – okno ostane v zvolenom jazyku do zatvorenia
        let _ = texty::uloz_jazyk(&c, j);
    }
    // H370: jazyk z obrazu u používateľa ostáva, kým ho používateľ nezmení
    if !s.jazyk_karty_zmeneny && s.z_obrazu.is_none() && s.predosly.is_none() {
        // SAFETY: náš prvok.
        unsafe { SendMessageW(prvok(s.hwnd, ID_JAZYK), CB_SETCURSEL, jazyk_karty(j), 0) };
    }
    nastav_texty_jazyka(s);
    let obraz = s.obraz.clone();
    nastav_obraz(s, obraz);
    let t = s.iso.as_ref().map_or(tx(j, "okno.ziadny_obraz").to_string(), |p| p.display().to_string());
    nastav_text(prvok(s.hwnd, ID_ISO), &t);
    obnov_texty(s);
    obnov_setup(s);
    stav_setup(s.hwnd, "", FARBA_BEZNA);
    rozloz(s);
    if !s.pracuje {
        nacitaj_disky(s);
    }
}

/// Prepne jednoduchý ↔ rozšírený režim (zmení aj výšku okna).
fn prepni_rezim(s: &mut Stav, rozsirene: bool) {
    s.rozsirene = rozsirene;
    nastav_text(
        prvok(s.hwnd, ID_ROZSIRENE),
        tx(s.jazyk, if rozsirene { "okno.jednoduche" } else { "okno.rozsirene" }),
    );
    nastav_vysku(s);
    obnov_texty(s);
    rozloz(s);
    nacitaj_disky(s);
}

/// Výška okna podľa záložky a režimu.
fn nastav_vysku(s: &Stav) {
    let styl = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
    let v = if s.setup {
        VYSKA_SETUP
    } else if s.rozsirene {
        VYSKA_ROZSIRENA
    } else {
        VYSKA
    };
    let mut r = Rect { l: 0, t: 0, r: skaluj(SIRKA, s.dpi), b: skaluj(v, s.dpi) };
    // SAFETY: platné okno a štruktúra.
    unsafe {
        AdjustWindowRectExForDpi(&mut r, styl, 0, WS_EX_CONTROLPARENT, s.dpi);
        SetWindowPos(s.hwnd, 0, 0, 0, r.r - r.l, r.b - r.t, 0x2 | 0x4);
    }
}

/// H69: prepne záložku „Zápis karty“ ↔ „Nastavenie krabičky (Setup)“.
fn prepni_zalozku(s: &mut Stav, setup: bool) {
    s.setup = setup;
    prenes_iptv(s.hwnd, setup);
    // SAFETY: náš prvok.
    unsafe { SendMessageW(prvok(s.hwnd, ID_ZALOZKY), TCM_SETCURSEL, usize::from(setup), 0) };
    if setup && s.meno_sluzby.is_none() {
        s.meno_sluzby = nk::meno_sluzby(&korene_diskov());
    }
    nastav_vysku(s);
    obnov_texty(s);
    if s.pracuje {
        // zápis beží ďalej: tlačidlo ostáva „Zrušiť“ a prvky zápisu zamknuté
        zamkni(s, true);
    }
    if setup {
        obnov_setup(s);
    }
    rozloz(s);
    if !setup && !s.pracuje {
        nacitaj_disky(s);
    }
}

/// Údaje na zápis prečítané z okna (alebo chyba pre používateľa).
struct Priprava {
    obraz: String,
    disk: InfoDisku,
    nastavenie: Nastavenie,
    zhrnutie: String,
    /// H263: zachovať údaje karty, záložné rozloženie 1 GiB
    zachovat: bool,
    prvy_1gib: bool,
}

fn priprav(s: &Stav) -> Result<Priprava, String> {
    let j = s.jazyk;
    let obraz = s.obraz.clone().ok_or(tx(j, "okno.chyba.najprv_obraz"))?;
    let disk = vybrany_disk(s).ok_or(tx(j, "okno.chyba.vlozte_disk"))?;
    let meno_text = text(prvok(s.hwnd, ID_MENO));
    let meno = navrhni_meno(&meno_text);
    let mut wifi = text(prvok(s.hwnd, ID_WIFI)).trim().to_string();
    let mut heslo = text(prvok(s.hwnd, ID_HESLO));
    // H69: Wi-Fi z karty Setup, keď na tejto záložke nie je vyplnená
    let setup = hodnoty_setup(s);
    if wifi.is_empty()
        && let Some(w) = setup.hodnota("wifi")
    {
        wifi = w.to_string();
        heslo = setup.hodnota("wifi_heslo").unwrap_or("").to_string();
    }
    // H339: adresa servera S3 a obec pre počasie z tejto záložky (adresa z okna má prednosť pred kartou Setup)
    let obec = obec_okna(s).map_err(|e| txs(j, "okno.chyba.obec", &[("chyba", &texty::preloz(j, e))]))?;
    let setup = kl::iptv_z_obrazu(&setup, iptv_ostava_z_obrazu(s));
    let setup = setup_s_predoslym(s, setup);
    let setup = kl::hodnoty_kluca(&setup, &text(prvok(s.hwnd, ID_S3)), obec.as_ref())
        .map_err(|e| txs(j, "okno.chyba.setup", &[("chyba", &texty::preloz(j, e))]))?;
    // H372: obraz u používateľa – hodnotu obrazu prepíše len pole, ktoré používateľ v okne zmenil
    let setup = zasada_obrazu(s, &setup);
    // H69: API tokeny z karty Setup – tvar sa overí pred zápisom (zapíšu sa po ňom do API-TOKENY.TXT)
    nk::text_tokenov(&setup).map_err(|e| txs(j, "okno.chyba.setup", &[("chyba", &texty::preloz(j, e))]))?;
    // H79: Wi-Fi ide do SKLENIK.TXT (vyššie), do API-TOKENY.TXT ostatné polia
    let tokeny = nk::popis_karty(s.jazyk, &nk::bez_wifi(&setup));
    // SAFETY: náš prvok.
    let jk = unsafe { SendMessageW(prvok(s.hwnd, ID_JAZYK), CB_GETCURSEL, 0, 0) }.clamp(0, 2) as usize;
    // H370: obraz u používateľa – jazyk z obrazu, kým ho používateľ v okne nezmenil
    let kod = op::jazyk_zapisu(JAZYKY[jk].1, s.jazyk_karty_zmeneny, s.z_obrazu.as_ref());
    let jk = JAZYKY.iter().position(|(_, k)| *k == kod).unwrap_or(jk);
    let mut arg = vec![format!("jazyk={}", JAZYKY[jk].1)];
    if !meno.is_empty() {
        arg.push(format!("meno={meno}"));
    }
    if !wifi.is_empty() {
        arg.push(format!("wifi={wifi}"));
    }
    if !heslo.is_empty() {
        arg.push(format!("wifi_heslo={heslo}"));
    }
    // A11: karta pre server zberača meraní (RPi č. 7) – zariadenie nemeria, len zbiera merania krabičiek
    let server = zaskrtnute(s, ID_ZBERAC);
    if server {
        arg.push("rola=zberac".into());
    }
    let nastavenie = Nastavenie::z_argumentov(arg.iter().map(String::as_str))
        .map_err(|e| txs(j, "okno.chyba.nastavenie", &[("chyba", &texty::preloz(j, &e))]))?;
    // H389: otázka na hlásenia chýb pri obraze u používateľa ostane z obrazu (`prenes_rezim` pri zápise)
    // H97: potvrdenie – ktorý disk a že sa zmaže všetko (vo všetkých jazykoch)
    let nazov_disku = popis_disku(j, &disk);
    // H372: kľúč u používateľa bez adresy S3 alebo IPTV (ani v obraze, ani v okne) – výstraha na začiatku
    let vystraha = s.z_obrazu.as_ref().map_or_else(String::new, |z| {
        let iptv = z.iptv || kl::POLIA_IPTV.iter().any(|id| setup.hodnota(id).is_some());
        kl::vystraha_chyba(j, z.s3_adresa.is_some() || setup.hodnota("s3_adresa").is_some(), iptv)
    });
    let mut zhrnutie = vystraha
        + &format!(
            "{}\n{}\n\n{}",
            txs(j, "okno.potvrd.zapis", &[("disk", &nazov_disku)]),
            txs(j, "okno.potvrd.zmaze_kartu", &[("disk", &nazov_disku)]),
            txs(j, "okno.potvrd.meno", &[("meno", if meno.is_empty() { "–" } else { &meno })])
        );
    if !meno.is_empty() && meno != meno_text.trim() {
        zhrnutie += &format!("  {}", txs(j, "okno.potvrd.upravene", &[("povodne", meno_text.trim())]));
    }
    zhrnutie += &format!(
        "\n{}\n{}",
        txs(j, "okno.potvrd.wifi", &[("wifi", if wifi.is_empty() { "–" } else { &wifi })]),
        txs(j, "okno.potvrd.jazyk", &[("jazyk", JAZYKY[jk].0)])
    );
    if server {
        zhrnutie += &format!("\n{}", tx(j, "okno.potvrd.rola"));
    }
    if !tokeny.is_empty() {
        zhrnutie += &format!("\n{}", txs(j, "okno.potvrd.setup", &[("polia", &tokeny.join(", "))]));
    }
    if let Some(o) = &obec {
        zhrnutie += &format!("\n{}", txs(j, "okno.potvrd.obec", &[("obec", &o.popis())]));
    }
    // H263: zachovanie údajov karty a záložné rozloženie
    let (zachovat, prvy_1gib) = (zaskrtnute(s, ID_ZACHOVAT), zaskrtnute(s, ID_PRVY_1GIB));
    zhrnutie +=
        &format!("\n\n{}", tx(j, if zachovat { "okno.potvrd.zachovat" } else { "okno.potvrd.nezachovat" }));
    if prvy_1gib {
        zhrnutie += &format!("\n{}", tx(j, "okno.potvrd.prvy_1gib"));
    }
    zhrnutie += &format!("\n\n{}", tx(j, "okno.potvrd.pokracovat"));
    Ok(Priprava { obraz: obraz.display().to_string(), disk, nastavenie, zhrnutie, zachovat, prvy_1gib })
}

fn cas(sekundy: f64) -> String {
    let s = sekundy.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

fn text_fazy(j: nk::Jazyk, f: Faza) -> &'static str {
    tx(
        j,
        match f {
            Faza::Rozbalenie => "okno.faza.rozbalenie",
            Faza::Zapis | Faza::Citanie => "okno.faza.zapis",
            Faza::Overenie => "okno.faza.overenie",
            Faza::Sucet => "okno.faza.sucet",
            Faza::Mazanie => "okno.faza.mazanie",
            Faza::Formatovanie => "okno.faza.formatovanie",
            Faza::SkuskaZapis => "okno.faza.skuska_zapis",
            Faza::SkuskaCitanie => "okno.faza.skuska_citanie",
            Faza::Kopirovanie => "okno.faza.kopirovanie",
            Faza::Zalohovanie => "okno.faza.zalohovanie",
        },
    )
}

fn spusti_pracu(hwnd: Hwnd, praca: Praca, dovol_virtualny: bool, zrus: Arc<AtomicBool>) {
    zrus.store(false, Ordering::Relaxed);
    std::thread::spawn(move || {
        let ocakavany = match &praca {
            Praca::Zapis(p) => p.disk.clone(),
            Praca::Napal { disk, .. } | Praca::Formatuj { disk, .. } | Praca::Kontrola { disk, .. } => {
                disk.clone()
            }
        };
        let mut potvrd = |d: &InfoDisku| d.model == ocakavany.model && d.velkost == ocakavany.velkost;
        let mut posledny = (Faza::Rozbalenie, -1i64, Instant::now());
        let mut start = Instant::now();
        let mut priebeh = |f: Faza, hotovo: u64, celkom: u64| {
            if f != posledny.0 {
                start = Instant::now();
            }
            let podiel = hotovo as f64 / celkom.max(1) as f64;
            let promile = match f {
                Faza::Rozbalenie => 0,
                Faza::Zapis | Faza::Citanie => (podiel * 600.0) as i64,
                Faza::Overenie => 600 + (podiel * 400.0) as i64,
                _ => (podiel * 1000.0) as i64,
            };
            if f == posledny.0 && promile == posledny.1 && posledny.2.elapsed().as_millis() < 250 {
                return;
            }
            let t = start.elapsed().as_secs_f64().max(0.001);
            let rychlost = hotovo as f64 / 1e6 / t;
            let zostava = if podiel > 0.01 { t * (1.0 - podiel) / podiel } else { 0.0 };
            let j = jazyk_priebehu();
            let text = match f {
                Faza::Rozbalenie => tx(j, "okno.faza.rozbalenie_zip").to_string(),
                _ => txs(
                    j,
                    "okno.priebeh",
                    &[
                        ("faza", text_fazy(j, f)),
                        ("percent", &format!("{:.0}", podiel * 100.0)),
                        ("rychlost", &format!("{rychlost:.0}")),
                        ("zostava", &cas(zostava)),
                    ],
                ),
            };
            if let Ok(mut g) = TEXT_PRIEBEHU.lock() {
                *g = text;
            }
            posledny = (f, promile, Instant::now());
            // SAFETY: odoslanie správy oknu z iného vlákna je vo Win32 dovolené.
            unsafe { PostMessageW(hwnd, WM_PRIEBEH, promile.clamp(0, 1000) as usize, 0) };
        };
        let r = match praca {
            Praca::Zapis(p) => {
                let u = Uloha {
                    obraz: &p.obraz,
                    disk: p.disk.cislo,
                    nastavenie: &p.nastavenie,
                    dovol_virtualny,
                    zapisovat: true,
                    zachovat: if p.zachovat {
                        crate::zachovaj::Zachovat::Ano
                    } else {
                        crate::zachovaj::Zachovat::Nie
                    },
                    prvy_sektorov: p.prvy_1gib.then_some(sklenik_karta::PRVY_1_GIB),
                };
                platforma::vykonaj(&u, &mut potvrd, &mut priebeh, &zrus)
            }
            Praca::Napal { iso, disk, schema, sucet } => platforma::napal_jadro(
                &iso,
                disk.cislo,
                schema,
                sucet.as_deref(),
                dovol_virtualny,
                &mut potvrd,
                &mut priebeh,
                &zrus,
            ),
            Praca::Formatuj { disk, f } => {
                platforma::formatuj_jadro(disk.cislo, &f, dovol_virtualny, &mut potvrd, &mut priebeh, &zrus)
            }
            Praca::Kontrola { disk, uplne } => platforma::skontroluj_jadro(
                disk.cislo,
                uplne,
                dovol_virtualny,
                &mut potvrd,
                &mut priebeh,
                &zrus,
            ),
        }
        .map_err(|e| e.1);
        if let Ok(mut g) = VYSLEDOK.lock() {
            *g = Some(r);
        }
        // SAFETY: ako vyššie.
        unsafe { PostMessageW(hwnd, WM_HOTOVO, 0, 0) };
    });
}

/// Pripraví prácu rozšíreného režimu z okna (alebo chybu pre používateľa) a text potvrdenia.
fn priprav_rozsirenu(s: &Stav) -> Result<(Praca, String), String> {
    let j = s.jazyk;
    let disk = vybrany_disk(s).ok_or(tx(j, "okno.chyba.vlozte_disk"))?;
    let schema = if vyber_combo(s, ID_SCHEMA) == 1 { Schema::Gpt } else { Schema::Mbr };
    let nazov_disku = popis_disku(j, &disk);
    // H97: varovanie – ktorý disk a že sa zmaže všetko; na konci otázka
    let zmaze = txs(j, "okno.potvrd.zmaze_disk", &[("disk", &nazov_disku)]);
    let pokracovat = tx(j, "okno.potvrd.pokracovat");
    match s.uloha {
        U_NAPAL => {
            let iso = s.iso.clone().ok_or(tx(j, "okno.chyba.najprv_iso"))?;
            let text_suctu = text(prvok(s.hwnd, ID_SUCET));
            let sucet = if text_suctu.trim().is_empty() {
                None
            } else {
                Some(sha256::najdi_sucet(&text_suctu).ok_or(tx(j, "okno.chyba.sucet"))?)
            };
            let co = s.rozbor.as_ref().map_or(tx(j, "okno.potvrd.obraz_v_zip").to_string(), |r| {
                format!(
                    "{} – {}",
                    druh_iso(j, r.druh()),
                    r.system.clone().unwrap_or_else(|| r.menovka.clone())
                )
            });
            let ako = s.rozbor.as_ref().map_or(tx(j, "okno.potvrd.rozbali_sa"), |r| odporucanie(j, r));
            let meno = iso.file_name().map_or(String::new(), |m| m.to_string_lossy().into_owned());
            let zhrnutie = format!(
                "{}\n{meno}\n{co}\n→ {ako}{}\n\n{zmaze}\n\n{pokracovat}",
                txs(j, "okno.potvrd.napal", &[("disk", &nazov_disku)]),
                if sucet.is_some() {
                    format!("\n{}", tx(j, "okno.potvrd.najprv_sucet"))
                } else {
                    String::new()
                }
            );
            Ok((Praca::Napal { iso: iso.display().to_string(), disk, schema, sucet }, zhrnutie))
        }
        U_FORMAT => {
            let system = crate::formatuj::PONUKA
                .get(vyber_combo(s, ID_SYSTEM))
                .copied()
                .unwrap_or(System::Automaticky);
            let f = Formatovanie {
                system,
                schema,
                menovka: text(prvok(s.hwnd, ID_MENOVKA)).trim().to_string(),
                klaster: None,
                uplne: zaskrtnute(s, ID_UPLNE),
            };
            let zhrnutie = format!(
                "{}\n{}{}{}\n\n{zmaze}\n\n{pokracovat}",
                txs(j, "okno.potvrd.format", &[("disk", &nazov_disku)]),
                txs(
                    j,
                    "okno.potvrd.tabulka",
                    &[("system", system.pre(disk.velkost).nazov()), ("schema", schema.nazov())]
                ),
                if f.menovka.is_empty() {
                    String::new()
                } else {
                    format!(", {}", txs(j, "okno.potvrd.menovka", &[("menovka", &f.menovka)]))
                },
                if f.uplne { format!("\n{}", tx(j, "okno.potvrd.uplne")) } else { String::new() }
            );
            Ok((Praca::Formatuj { disk, f }, zhrnutie))
        }
        _ => {
            let uplne = zaskrtnute(s, ID_UPLNE);
            let zhrnutie = format!(
                "{}\n\n{zmaze}{}\n\n{pokracovat}",
                txs(j, "okno.potvrd.kontrola", &[("disk", &nazov_disku)]),
                if uplne { format!("\n\n{}", tx(j, "okno.potvrd.uplna_kontrola")) } else { String::new() }
            );
            Ok((Praca::Kontrola { disk, uplne }, zhrnutie))
        }
    }
}

/// Tlačidlo „Pripraviť hybrid“: súkromné doplnky z priečinka DOPLNKY vedľa Zapisovača a HYBRID.TXT na pripojenú
/// kartu ORCHIDEA s hybridom (`hybrid_karta`). Disky sa hľadajú medzi vymeniteľnými a pevnými (čítačky kariet).
fn klik_hybrid(hwnd: Hwnd) {
    if s_stavom(|s| s.pracuje).unwrap_or(false) {
        return;
    }
    let doplnky = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(crate::hybrid_karta::DOPLNKY)))
        .unwrap_or_else(|| PathBuf::from(crate::hybrid_karta::DOPLNKY));
    let _ = std::fs::create_dir_all(&doplnky);
    let korene = korene_diskov();
    let j = s_stavom(|s| s.jazyk).unwrap_or_default();
    nastav_text(prvok(hwnd, ID_STAV), tx(j, "okno.stav.hybrid"));
    match crate::hybrid_karta::priprav(&korene, &doplnky) {
        Ok(p) => {
            // H165: meno a ikona dlaždíc S2 a S3 z priečinka meraní na 2. oddiel s hybridom
            let domov = crate::domov_karta::na_pripojenu_kartu(
                crate::domov_karta::DomovZPc::vedla_programu().as_ref(),
                &p.prvy_oddiel,
                std::slice::from_ref(&p.druhy_oddiel),
                true,
            );
            let t = format!("{}\n\n{domov}", crate::hybrid_karta::popis(&p));
            nastav_text(prvok(hwnd, ID_STAV), &t);
            sprava(hwnd, &t, MB_ICONINFORMATION);
        }
        Err(e) => {
            nastav_text(prvok(hwnd, ID_STAV), e.lines().next().unwrap_or(&e));
            sprava(hwnd, &e, MB_ICONWARNING);
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// H182: obrazy „so S2“ a „bez S2“, nastavenia krabičky zapamätané na tomto PC
// ---------------------------------------------------------------------------------------------------------------

/// Druh práce „zostavenie obrazov“ (`Stav::druh_prace`; 0–3 zápis, napálenie, formát, kontrola).
const DRUH_OBRAZY: u8 = 4;

/// Výsledok zostavenia obrazov (z vlákna do okna): v poriadku, riadky bez mien balíkov.
static VYSLEDOK_OBRAZOV: Mutex<Option<(bool, String)>> = Mutex::new(None);

/// „Zostaviť obrazy“ – z vybraného obrazu ORCHIDEA dva súbory `.img` s 2. oddielom („so S2“, „bez S2“) do priečinka
/// `OBRAZY` vedľa Zapisovača ([`crate::obraz_s2`]); vo vlákne, výsledok príde ako WM_OBRAZY. Zrušiť sa dá tlačidlom
/// Zápis (počas práce „Zrušiť“).
fn klik_obrazy(hwnd: Hwnd) {
    let Some((obraz, j, pracuje, zrus)) = s_stavom(|s| (s.obraz.clone(), s.jazyk, s.pracuje, s.zrus.clone()))
    else {
        return;
    };
    if pracuje {
        return;
    }
    let Some(obraz) = obraz else {
        sprava(hwnd, tx(j, "okno.chyba.najprv_obraz"), MB_ICONWARNING);
        return;
    };
    let vedla = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    let ciel = vedla.join(crate::obraz_s2::PRIECINOK);
    let mut otazka = txs(j, "okno.obrazy.potvrd", &[("priecinok", &ciel.display().to_string())]);
    // staré obrazy sa nemažú (v priečinku meraní sa nič nemaže) – len povedať, koľko miesta zaberajú
    let (stare, bajtov) = crate::obraz_s2::stare_obrazy(&ciel);
    if stare > 0 {
        let gb = format!("{:.1}", bajtov as f64 / 1e9);
        otazka +=
            &format!("\n\n{}", txs(j, "okno.obrazy.stare", &[("pocet", &stare.to_string()), ("gb", &gb)]));
    }
    if sprava(hwnd, &otazka, MB_OKCANCEL | MB_ICONINFORMATION) != 1 {
        return;
    }
    s_stavom(|s| {
        s.pracuje = true;
        s.vysledok = false;
        s.druh_prace = DRUH_OBRAZY;
        zamkni(s, true);
        // SAFETY: náš ukazovateľ priebehu.
        unsafe {
            SendMessageW(prvok(s.hwnd, ID_PRIEBEH), PBM_SETSTATE, 1, 0);
            SendMessageW(prvok(s.hwnd, ID_PRIEBEH), PBM_SETPOS, 0, 0);
        }
        FARBA_STAVU.store(FARBA_BEZNA, Ordering::Relaxed);
        nastav_text(prvok(s.hwnd, ID_STAV), tx(j, "okno.obrazy.zostavujem"));
    });
    zrus.store(false, Ordering::Relaxed);
    std::thread::spawn(move || {
        let doplnky = vedla.join(crate::hybrid_karta::DOPLNKY);
        let domov = crate::domov_karta::DomovZPc::vedla_programu();
        let mut miesta = vec![vedla.clone()];
        miesta.extend(obraz.parent().map(|p| p.to_path_buf()));
        miesta.extend(std::env::var_os("USERPROFILE").map(|u| PathBuf::from(u).join("Downloads")));
        let hybrid = if crate::obraz_s2::je_zip_s_hybridom(&obraz) {
            None
        } else {
            crate::obraz_s2::najdi_zip_s_hybridom(&miesta)
        };
        let teraz = crate::oddiely::teraz() as i64;
        let mut riadky = Vec::new();
        let mut ok = true;
        let varianty = [crate::obraz_s2::Variant::SoS2, crate::obraz_s2::Variant::BezS2];
        for (i, v) in varianty.into_iter().enumerate() {
            let z = crate::obraz_s2::Ziadost {
                obraz: &obraz,
                hybrid: hybrid.as_deref(),
                variant: v,
                doplnky: &doplnky,
                domov: domov.as_ref(),
                ciel: &ciel,
                unix_s: teraz,
            };
            let mut posledny = Instant::now();
            let mut priebeh = |h: u64, n: u64| {
                if h < n && posledny.elapsed().as_millis() < 250 {
                    return;
                }
                posledny = Instant::now();
                let percent = h.saturating_mul(100) / n.max(1);
                let promile = (i as u64 * 500 + percent * 5).min(1000);
                if let Ok(mut g) = TEXT_PRIEBEHU.lock() {
                    *g = txs(
                        jazyk_priebehu(),
                        "okno.obrazy.priebeh",
                        &[("variant", v.text()), ("percent", &percent.to_string())],
                    );
                }
                // SAFETY: odoslanie správy oknu z iného vlákna je vo Win32 dovolené.
                unsafe { PostMessageW(hwnd, WM_PRIEBEH, promile as usize, 0) };
            };
            match crate::obraz_s2::zostav(&z, &mut priebeh, &zrus) {
                Ok(o) => riadky.push(format!("✓ {}", o.popis())),
                Err(e) => {
                    ok = false;
                    riadky.push(format!("✗ {}: {e}", v.text()));
                }
            }
        }
        riadky.push(domov.as_ref().map_or_else(crate::domov_karta::bez_priecinka, |d| d.popis()));
        if let Ok(mut g) = VYSLEDOK_OBRAZOV.lock() {
            *g = Some((ok, riadky.join("\n")));
        }
        // SAFETY: ako vyššie.
        unsafe { PostMessageW(hwnd, WM_OBRAZY, 0, 0) };
    });
}

/// Výsledok zostavenia obrazov (WM_OBRAZY).
fn obrazy_hotovo(hwnd: Hwnd) {
    let Some((ok, t)) = VYSLEDOK_OBRAZOV.lock().ok().and_then(|mut g| g.take()) else { return };
    // okno sa zatvára (WM_CLOSE počas práce) – ako po zápise
    if s_stavom(|s| s.zavriet).unwrap_or(false) {
        // SAFETY: naše okno.
        unsafe { DestroyWindow(hwnd) };
        return;
    }
    let Some(j) = s_stavom(|s| {
        s.pracuje = false;
        s.vysledok = true;
        zamkni(s, false);
        // SAFETY: náš ukazovateľ priebehu.
        unsafe {
            SendMessageW(prvok(s.hwnd, ID_PRIEBEH), PBM_SETSTATE, if ok { 1 } else { 2 }, 0);
            if ok {
                SendMessageW(prvok(s.hwnd, ID_PRIEBEH), PBM_SETPOS, 1000, 0);
            }
        }
        FARBA_STAVU.store(if ok { FARBA_OK } else { FARBA_CHYBA }, Ordering::Relaxed);
        nastav_text(prvok(s.hwnd, ID_STAV), t.lines().next().unwrap_or(""));
        s.jazyk
    }) else {
        return;
    };
    let nadpis = tx(j, if ok { "okno.obrazy.hotovo" } else { "okno.obrazy.chyba" });
    let text = format!("{nadpis}\n\n{t}\n\n{}", tx(j, "okno.obrazy.ako_zapisat"));
    sprava(hwnd, &text, if ok { MB_ICONINFORMATION } else { MB_ICONWARNING });
}

// ---------------------------------------------------------------------------------------------------------------
// H340: obraz pre používateľa (kľúč rodiny kamaráta – bez zberača, IPTV a S3 vopred)
// ---------------------------------------------------------------------------------------------------------------

/// Druh práce „obraz pre používateľa“ (`Stav::druh_prace`).
const DRUH_POUZIVATEL: u8 = 5;

/// Výsledok prípravy (z vlákna do okna): v poriadku, text bez hodnôt.
/// **H370:** pri úspechu aj cesta nového obrazu – okno ho samo vyberie (stačí stlačiť Zapísať).
static VYSLEDOK_POUZIVATELA: Mutex<Option<(bool, String, Option<PathBuf>)>> = Mutex::new(None);

/// **„Pre používateľa“** – z vybraného obrazu nový súbor `…-pouzivatel.img` vedľa neho ([`crate::obraz_pouzivatela`]):
/// `rezim=pouzivatel`, **H370:** IPTV, adresa servera S3, jazyk krabičky a obec (POLOHA.TXT) z tejto záložky,
/// ostatné polia karty Setup (bez Wi-Fi a bez `pocasie_obec`), meno a ikona S3 z `_domov`. **H389:** najprv okno volieb
/// ([`okno_volieb`]) – čo pôjde do obrazu, otázka na hlásenia chýb, pribalenie údajov z PC, odkiaľ je priečinok
/// meraní a upozornenie, že súbor s heslom IPTV je súkromný. Vo vlákne, výsledok ako WM_POUZIVATEL.
fn klik_pouzivatel(hwnd: Hwnd) {
    let Some((obraz, j, pracuje, setup, s3, jk, obec, (hlasenia, pribalit), (dpi, skuska), bez_iptv)) =
        s_stavom(|s| {
            (
                s.obraz.clone(),
                s.jazyk,
                s.pracuje,
                // H457: pri „Bez IPTV“ bez IPTV (ani z karty Setup – DPAPI, ani z predošlého obrazu)
                pp::hodnoty_pre_pouzivatela(
                    &hodnoty_setup(s),
                    &iptv_pre_obraz(s),
                    predosle_tokeny(s),
                    s.bez_iptv,
                ),
                text(prvok(s.hwnd, ID_S3)),
                vyber_combo(s, ID_JAZYK).min(JAZYKY.len() - 1),
                obec_okna(s),
                (s.hlasenia, s.pribalit),
                (s.dpi, s.skuska_volby),
                s.bez_iptv,
            )
        })
    else {
        return;
    };
    if pracuje {
        return;
    }
    let Some(obraz) = obraz else {
        sprava(hwnd, tx(j, "okno.chyba.najprv_obraz"), MB_ICONWARNING);
        return;
    };
    // H370: obec pre počasie z hlavnej záložky do obrazu (POLOHA.TXT) – chyba obce hneď
    let obec = match obec {
        Ok(o) => o,
        Err(e) => {
            sprava(hwnd, &txs(j, "okno.chyba.obec", &[("chyba", &texty::preloz(j, e))]), MB_ICONWARNING);
            return;
        }
    };
    // tvar hodnôt hneď (chyba bez hodnôt – preklad z katalógu)
    let h = match kl::hodnoty_obrazu_pouzivatela(&setup, &s3).and_then(|h| nk::text_tokenov(&h).map(|_| h)) {
        Ok(h) => h,
        Err(e) => {
            sprava(hwnd, &txs(j, "okno.chyba.setup", &[("chyba", &texty::preloz(j, e))]), MB_ICONWARNING);
            return;
        }
    };
    let ciel = crate::obraz_pouzivatela::ciel_pre(&obraz);
    // H389: priečinok meraní sa nájde sám (vedľa Zapisovača, inak podľa zberača) – `_domov`, zoznamy, šetriče
    let (merania, odkial) = crate::pribalenie::priecinok_merani_na_pc();
    let domov = merania.as_deref().and_then(crate::domov_karta::DomovZPc::z_adresara);
    let vstup = VolbyOkna {
        text: text_volieb(j, &ciel, &h, domov.as_ref(), JAZYKY[jk].0, obec.as_ref(), bez_iptv),
        merania: tx(j, odkial.kluc_textu()).into(),
        hlasenia,
        pribalit,
    };
    let Some(v) = okno_volieb(hwnd, j, dpi, vstup, skuska) else { return };
    s_stavom(|s| {
        s.hlasenia = v.hlasenia;
        s.pribalit = v.pribalit;
    });
    if skuska {
        // H389: skúška v CI – okno volieb sa otvorilo, prečítalo a zatvorilo; obraz sa nepripravuje
        let an = |b: bool| if b { "áno" } else { "nie" };
        println!(
            "okno: ✅ voľby pre používateľa – hlásenia {} · pribaliť {} · {}",
            an(v.hlasenia),
            an(v.pribalit),
            odkial.kluc_textu()
        );
        // SAFETY: koniec skúšky.
        unsafe { PostQuitMessage(0) };
        return;
    }
    let volby = op::Volby {
        hlasenia_von: v.hlasenia,
        jazyk: Some(JAZYKY[jk].1.to_string()),
        poloha: obec.as_ref().and_then(kl::ObecZoznamu::poloha),
        // H384: zoznamy, krajiny a šetriče z priečinka meraní (len čítanie)
        pribalit: if v.pribalit { merania } else { None },
        // H457: IPTV ani zo základného obrazu (obraz u používateľa ako základ)
        bez_iptv,
    };
    s_stavom(|s| {
        s.pracuje = true;
        s.vysledok = false;
        s.druh_prace = DRUH_POUZIVATEL;
        zamkni(s, true);
        // SAFETY: náš ukazovateľ priebehu.
        unsafe {
            SendMessageW(prvok(s.hwnd, ID_PRIEBEH), PBM_SETSTATE, 1, 0);
            SendMessageW(prvok(s.hwnd, ID_PRIEBEH), PBM_SETPOS, 0, 0);
        }
        FARBA_STAVU.store(FARBA_BEZNA, Ordering::Relaxed);
        nastav_text(prvok(s.hwnd, ID_STAV), tx(j, "okno.pouzivatel.pripravujem"));
    });
    std::thread::spawn(move || {
        let teraz = crate::oddiely::teraz() as i64;
        let v = crate::obraz_pouzivatela::priprav(&obraz, &ciel, &h, "", domov.as_ref(), &volby, teraz);
        let vysledok = match v {
            Ok(p) => (
                true,
                format!(
                    "{}\n{}\n\n{}",
                    tx(j, "okno.pouzivatel.hotovo"),
                    p.obraz.display(),
                    p.riadky.iter().map(|r| format!("✓ {r}")).collect::<Vec<_>>().join("\n")
                ),
                Some(p.obraz),
            ),
            Err(e) => (false, format!("{}\n{e}", tx(j, "okno.pouzivatel.chyba")), None),
        };
        if let Ok(mut g) = VYSLEDOK_POUZIVATELA.lock() {
            *g = Some(vysledok);
        }
        // SAFETY: odoslanie správy oknu z iného vlákna je vo Win32 dovolené.
        unsafe { PostMessageW(hwnd, WM_POUZIVATEL, 0, 0) };
    });
}

/// **H389:** text okna „Pre používateľa“ – výstraha, čo chýba (S3, IPTV), nový súbor, čo pôjde do obrazu (len mená
/// polí), dlaždica S3 (z `_domov` alebo predvolená Kinovna), jazyk a obec. Hodnoty nikdy.
fn text_volieb(
    j: nk::Jazyk,
    ciel: &std::path::Path,
    h: &nk::Hodnoty,
    domov: Option<&crate::domov_karta::DomovZPc>,
    jazyk: &str,
    obec: Option<&kl::ObecZoznamu>,
    bez_iptv: bool,
) -> String {
    let polia = nk::popis_karty(j, h);
    let s3_z_domova = domov.is_some_and(|x| !op::len_s3(&x.balik).prazdny());
    let dlazdica = tx(j, if s3_z_domova { "okno.volby.dlazdica_s3" } else { "okno.volby.dlazdica_kinovna" });
    // H457: „Bez IPTV“ je voľba – bez výstrahy, že IPTV chýba; v texte povedané
    let iptv = bez_iptv || kl::POLIA_IPTV.iter().any(|id| h.hodnota(id).is_some());
    let nic = tx(j, "okno.pouzivatel.nic");
    let bez = if bez_iptv { format!("{}\n\n", tx(j, "okno.stav.bez_iptv")) } else { String::new() };
    kl::vystraha_chyba(j, h.hodnota("s3_adresa").is_some(), iptv)
        + &bez
        + &txs(
            j,
            "okno.volby.text",
            &[
                ("obraz", &ciel.display().to_string()),
                ("polia", &if polia.is_empty() { nic.to_string() } else { polia.join(", ") }),
                ("dlazdica", dlazdica),
                ("jazyk", jazyk),
                (
                    "obec",
                    &obec.map_or_else(
                        || tx(j, "okno.pouzivatel.obec_nie").to_string(),
                        kl::ObecZoznamu::popis,
                    ),
                ),
            ],
        )
}

// ---------------------------------------------------------------------------------------------------------------
// H389: okno „Pre používateľa“ – otázka na hlásenia chýb a pribalenie údajov z PC (vlastné modálne okno; MessageBox
// zaškrtávacie polia nemá a na hlavnej záložke pre ne nie je miesto do 640 bodov). Voľba druhu obrazu B (S2 + IPTV)
// až po Vianociach (vlastník 23. 12. 20:20) – S2 beží len v hybridnom obraze (H391).
// ---------------------------------------------------------------------------------------------------------------

const ID_V_TEXT: i32 = 801;
const ID_V_HLASENIA: i32 = 805;
const ID_V_PRIBALIT: i32 = 806;
const ID_V_MERANIA: i32 = 807;
/// IDOK – Enter (IsDialogMessageW)
const ID_V_OK: i32 = 1;
/// IDCANCEL – Esc
const ID_V_ZRUS: i32 = 2;
const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_DLGMODALFRAME: u32 = 0x1;
const DT_CALCRECT: u32 = 0x400;
const DT_WORDBREAK: u32 = 0x10;
const DT_NOPREFIX: u32 = 0x800;
const DT_EXPANDTABS: u32 = 0x40;
/// Šírka okna volieb (logické body).
const SIRKA_VOLIEB: i32 = 560;

/// Vstup a výsledok okna volieb.
struct VolbyOkna {
    /// výstraha, nový súbor, čo pôjde do obrazu (bez hodnôt)
    text: String,
    /// „Priečinok meraní: vedľa Zapisovača“ (bez cesty)
    merania: String,
    hlasenia: bool,
    pribalit: bool,
}

/// Stav otvoreného okna volieb: voľby a výsledok (`None` = okno je otvorené, `Some(true)` = Pripraviť).
struct StavVolieb {
    volby: VolbyOkna,
    vysledok: Option<bool>,
}

thread_local! {
    static VOLBY: RefCell<Option<StavVolieb>> = const { RefCell::new(None) };
}

static TRIEDA_VOLIEB: AtomicBool = AtomicBool::new(false);

/// Zatvorí okno volieb: pri `ok` prečíta zaškrtnutia.
fn zavri_volby(h: Hwnd, ok: bool) {
    let zaskrt = |id: i32| {
        // SAFETY: náš prvok.
        unsafe { SendMessageW(prvok(h, id), BM_GETCHECK, 0, 0) == 1 }
    };
    let (hlasenia, pribalit) = (zaskrt(ID_V_HLASENIA), zaskrt(ID_V_PRIBALIT));
    VOLBY.with(|v| {
        if let Ok(mut v) = v.try_borrow_mut()
            && let Some(v) = v.as_mut()
        {
            if ok {
                v.volby.hlasenia = hlasenia;
                v.volby.pribalit = pribalit;
            }
            v.vysledok = Some(ok);
        }
    });
}

extern "system" fn volby_proc(h: Hwnd, m: u32, wp: usize, lp: isize) -> isize {
    match m {
        WM_COMMAND => {
            match (wp & 0xFFFF) as i32 {
                ID_V_OK => zavri_volby(h, true),
                ID_V_ZRUS => zavri_volby(h, false),
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            zavri_volby(h, false);
            0
        }
        WM_ERASEBKGND if TMAVY.load(Ordering::Relaxed) => {
            let mut r = Rect::default();
            // SAFETY: wp je kontext kreslenia zo správy; štetec žije do konca programu.
            unsafe {
                GetClientRect(h, &mut r);
                FillRect(wp as isize, &r, STETEC_POZADIA.load(Ordering::Relaxed));
            }
            1
        }
        WM_CTLCOLORSTATIC => {
            let (hdc, tmavy) = (wp as isize, TMAVY.load(Ordering::Relaxed));
            let farba = if lp == prvok(h, ID_V_MERANIA) {
                // SAFETY: systémová farba.
                Some(if tmavy { TMAVY_SIVY } else { unsafe { GetSysColor(COLOR_GRAYTEXT) } })
            } else if tmavy {
                Some(TMAVY_TEXT)
            } else {
                None
            };
            // SAFETY: hdc patrí kresleniu prvku; vrátime systémový štetec alebo náš (žije do konca programu).
            unsafe {
                if let Some(f) = farba {
                    SetTextColor(hdc, f);
                }
                if tmavy {
                    SetBkColor(hdc, TMAVE_POZADIE);
                    STETEC_POZADIA.load(Ordering::Relaxed)
                } else {
                    SetBkColor(hdc, GetSysColor(COLOR_WINDOW));
                    GetSysColorBrush(COLOR_WINDOW)
                }
            }
        }
        // SAFETY: ostatné správy spracuje Windows.
        _ => unsafe { DefWindowProcW(h, m, wp, lp) },
    }
}

/// Výška textu `t` v bodoch obrazovky pri šírke `sirka` (bodov obrazovky) a písme `pismo` – ako ho zalomí STATIC.
fn vyska_textu(h: Hwnd, t: &str, sirka: i32, pismo: isize) -> i32 {
    let w16: Vec<u16> = t.encode_utf16().collect();
    let mut r = Rect { l: 0, t: 0, r: sirka, b: 0 };
    // SAFETY: kontext kreslenia okna `h` sa vráti; text a obdĺžnik žijú počas volania.
    unsafe {
        let hdc = GetDC(h);
        let stare = SelectObject(hdc, pismo);
        DrawTextW(
            hdc,
            w16.as_ptr(),
            w16.len() as i32,
            &mut r,
            DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX | DT_EXPANDTABS,
        );
        SelectObject(hdc, stare);
        ReleaseDC(h, hdc);
    }
    r.b - r.t
}

/// **H389 – okno „Pre používateľa“** (modálne nad hlavným oknom `vlastnik`): čo pôjde do obrazu, „Pri prvom štarte sa
/// opýtať na hlásenia chýb“, „Pribaliť údaje z tohto PC“, odkiaľ je priečinok meraní, tlačidlá Pripraviť obraz
/// a Zrušiť. `None` = zrušené. `skuska` (CI) – okno samo potvrdí.
fn okno_volieb(vlastnik: Hwnd, j: nk::Jazyk, dpi: u32, vstup: VolbyOkna, skuska: bool) -> Option<VolbyOkna> {
    let d = dpi.max(96);
    let k = |v: i32| skaluj(v, d);
    let trieda = w("SadicVolbyPouzivatela");
    // SAFETY: obyčajné volania Win32; reťazce a štruktúry žijú počas volaní; okno a písma po skončení zrušíme.
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        if !TRIEDA_VOLIEB.swap(true, Ordering::Relaxed) {
            let wc = WndClassExW {
                cb_size: std::mem::size_of::<WndClassExW>() as u32,
                styl: 0,
                proc_: Some(volby_proc),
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
            RegisterClassExW(&wc);
        }
        let styl = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
        let ex = WS_EX_DLGMODALFRAME | WS_EX_CONTROLPARENT;
        let nazov = w(tx(j, "okno.volby.nadpis"));
        let h = CreateWindowExW(
            ex,
            trieda.as_ptr(),
            nazov.as_ptr(),
            styl,
            0,
            0,
            10,
            10,
            vlastnik,
            0,
            inst,
            std::ptr::null_mut(),
        );
        if h == 0 {
            return None;
        }
        let meno_pisma = w("Segoe UI");
        let pismo = |v: i32, hrubka: i32| {
            CreateFontW(-k(v), 0, 0, 0, hrubka, 0, 0, 0, 1, 0, 0, 5, 0, meno_pisma.as_ptr())
        };
        let (bezne, tucne) = (pismo(15, 400), pismo(16, 600));
        // výška textu podľa zalomenia, o riadok viac na istotu
        let sirka_textu = k(SIRKA_VOLIEB - 48);
        let riadok = vyska_textu(h, "Ag", sirka_textu, bezne);
        let v_textu = vyska_textu(h, &vstup.text, sirka_textu, bezne) + riadok;
        let novy = |trieda: &str, styl: u32, id: i32, x: i32, y: i32, sirka: i32, vyska: i32, pis: isize| {
            let (t, e) = (w(trieda), w(""));
            let p = CreateWindowExW(
                0,
                t.as_ptr(),
                e.as_ptr(),
                WS_CHILD | WS_VISIBLE | styl,
                x,
                y,
                sirka,
                vyska,
                h,
                id as isize,
                inst,
                std::ptr::null_mut(),
            );
            SendMessageW(p, WM_SETFONT, pis as usize, 0);
            p
        };
        let mut y = k(16);
        novy("STATIC", SS_NOPREFIX, ID_V_TEXT, k(24), y, sirka_textu, v_textu, bezne);
        y += v_textu + k(8);
        novy(
            "BUTTON",
            WS_TABSTOP | WS_GROUP | BS_AUTOCHECKBOX,
            ID_V_HLASENIA,
            k(24),
            y,
            sirka_textu,
            k(24),
            bezne,
        );
        y += k(28);
        novy("BUTTON", WS_TABSTOP | BS_AUTOCHECKBOX, ID_V_PRIBALIT, k(24), y, sirka_textu, k(24), bezne);
        y += k(30);
        novy("STATIC", SS_NOPREFIX, ID_V_MERANIA, k(24), y, sirka_textu, k(22), bezne);
        y += k(34);
        let (s_ok, s_zrus) = (k(170), k(120));
        novy(
            "BUTTON",
            WS_TABSTOP | WS_GROUP | BS_DEFPUSHBUTTON,
            ID_V_OK,
            k(SIRKA_VOLIEB - 24) - s_zrus - k(8) - s_ok,
            y,
            s_ok,
            k(34),
            bezne,
        );
        novy("BUTTON", WS_TABSTOP, ID_V_ZRUS, k(SIRKA_VOLIEB - 24) - s_zrus, y, s_zrus, k(34), bezne);
        y += k(34) + k(16);
        for (id, t) in [
            (ID_V_HLASENIA, tx(j, "okno.hlasenia_von")),
            (ID_V_PRIBALIT, tx(j, "okno.pribalit")),
            (ID_V_MERANIA, vstup.merania.as_str()),
            (ID_V_OK, tx(j, "okno.volby.pripravit")),
            (ID_V_ZRUS, tx(j, "okno.zrusit")),
        ] {
            nastav_text(prvok(h, id), t);
        }
        nastav_text(prvok(h, ID_V_TEXT), &vstup.text);
        SendMessageW(prvok(h, ID_V_HLASENIA), BM_SETCHECK, usize::from(vstup.hlasenia), 0);
        SendMessageW(prvok(h, ID_V_PRIBALIT), BM_SETCHECK, usize::from(vstup.pribalit), 0);
        if TMAVY.load(Ordering::Relaxed) {
            let ano: i32 = 1;
            if DwmSetWindowAttribute(h, 20, &ano as *const i32 as *const c_void, 4) != 0 {
                DwmSetWindowAttribute(h, 19, &ano as *const i32 as *const c_void, 4);
            }
            let (explorer, prazdne) = (w("DarkMode_Explorer"), w(""));
            for id in [ID_V_HLASENIA, ID_V_PRIBALIT] {
                SetWindowTheme(prvok(h, id), prazdne.as_ptr(), prazdne.as_ptr());
            }
            for id in [ID_V_OK, ID_V_ZRUS] {
                SetWindowTheme(prvok(h, id), explorer.as_ptr(), std::ptr::null());
            }
        }
        // veľkosť podľa obsahu a poloha nad hlavným oknom (stred, nie nad hornou hranou obrazovky)
        let mut r = Rect { l: 0, t: 0, r: k(SIRKA_VOLIEB), b: y };
        AdjustWindowRectExForDpi(&mut r, styl, 0, ex, d);
        let (sirka, vyska) = (r.r - r.l, r.b - r.t);
        let mut o = Rect::default();
        GetWindowRect(vlastnik, &mut o);
        let x = o.l + ((o.r - o.l) - sirka) / 2;
        let y0 = (o.t + ((o.b - o.t) - vyska) / 2).max(o.t.min(0));
        SetWindowPos(h, 0, x, y0, sirka, vyska, 0x4 | 0x10);
        VOLBY.with(|v| *v.borrow_mut() = Some(StavVolieb { volby: vstup, vysledok: None }));
        EnableWindow(vlastnik, 0);
        ShowWindow(h, SW_SHOW);
        SetFocus(prvok(h, ID_V_OK));
        if skuska {
            // CI: rozmery okna, potom „Pripraviť obraz“ (správa prejde slučkou nižšie)
            let mut c = Rect::default();
            GetClientRect(h, &mut c);
            let mut tl = Rect::default();
            GetWindowRect(prvok(h, ID_V_ZRUS), &mut tl);
            println!(
                "okno: voľby – okno {}×{} bodov, tlačidlá vysoké {} (DPI {d})",
                c.r - c.l,
                c.b - c.t,
                tl.b - tl.t
            );
            PostMessageW(h, WM_COMMAND, ID_V_OK as usize, 0);
        }
        let mut msg = Msg::default();
        loop {
            if VOLBY.with(|v| {
                v.try_borrow().ok().is_some_and(|v| v.as_ref().is_some_and(|v| v.vysledok.is_some()))
            }) {
                break;
            }
            let r = GetMessageW(&mut msg, 0, 0, 0);
            if r <= 0 {
                // WM_QUIT počas okna volieb – vrátiť ho hlavnej slučke
                if r == 0 {
                    PostQuitMessage(msg.wparam as i32);
                }
                break;
            }
            if IsDialogMessageW(h, &mut msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        // hlavné okno najprv povoliť – Windows mu vráti aktiváciu
        EnableWindow(vlastnik, 1);
        DestroyWindow(h);
        DeleteObject(bezne);
        DeleteObject(tucne);
        let v = VOLBY.with(|v| v.borrow_mut().take())?;
        (v.vysledok == Some(true)).then_some(v.volby)
    }
}

/// **H389 – skúška okna „Pre používateľa“ v CI:** bez obrazu (CI ho nemá) skúšobný obraz `sklenik-skuska-volby.img`
/// v dočasnom priečinku, potom tlačidlo „Pre používateľa“ – okno volieb vyberie druh zo skúšky, potvrdí a výsledok
/// vypíše (`klik_pouzivatel`); obraz sa nepripravuje.
fn skuska_volieb(hwnd: Hwnd) {
    let p = std::env::temp_dir().join("sklenik-skuska-volby.img");
    if std::fs::write(&p, sklenik_karta::skusobny_obraz(40)).is_err() {
        println!("okno: ❌ skúšobný obraz pre okno volieb sa nedá zapísať");
        // SAFETY: koniec skúšky.
        unsafe { PostQuitMessage(1) };
        return;
    }
    s_stavom(|s| nastav_obraz(s, Some(p.clone())));
    klik_pouzivatel(hwnd);
    let _ = std::fs::remove_file(&p);
}

/// Výsledok prípravy obrazu pre používateľa (WM_POUZIVATEL).
fn pouzivatel_hotovo(hwnd: Hwnd) {
    let Some((ok, t, novy)) = VYSLEDOK_POUZIVATELA.lock().ok().and_then(|mut g| g.take()) else { return };
    if s_stavom(|s| s.zavriet).unwrap_or(false) {
        // SAFETY: naše okno.
        unsafe { DestroyWindow(hwnd) };
        return;
    }
    let Some(j) = s_stavom(|s| {
        s.pracuje = false;
        s.vysledok = true;
        zamkni(s, false);
        // SAFETY: náš ukazovateľ priebehu.
        unsafe {
            SendMessageW(prvok(s.hwnd, ID_PRIEBEH), PBM_SETSTATE, if ok { 1 } else { 2 }, 0);
            if ok {
                SendMessageW(prvok(s.hwnd, ID_PRIEBEH), PBM_SETPOS, 1000, 0);
            }
        }
        FARBA_STAVU.store(if ok { FARBA_OK } else { FARBA_CHYBA }, Ordering::Relaxed);
        // H370: nový obraz pre používateľa je hneď vybraný – stačí vložiť kľúč a stlačiť Zapísať
        if let Some(p) = novy {
            nastav_obraz(s, Some(p));
            nacitaj_disky(s);
        }
        nastav_text(prvok(s.hwnd, ID_STAV), t.lines().next().unwrap_or(""));
        s.jazyk
    }) else {
        return;
    };
    let text = if ok { format!("{t}\n\n{}", tx(j, "okno.pouzivatel.ako_zapisat")) } else { t };
    sprava(hwnd, &text, if ok { MB_ICONINFORMATION } else { MB_ICONWARNING });
}

/// Nastavenia krabičky zapamätané na tomto PC (DPAPI) do polí karty Setup; zaškrtne „Zapamätať na tomto PC“.
fn nacitaj_zapamatane(hwnd: Hwnd) {
    let r = crate::nastavenia_pc::nacitaj();
    let Some(j) = s_stavom(|s| {
        // H372: pri obraze u používateľa sa nastavenia z PC (DPAPI) do polí nenačítajú – platí obraz
        if s.z_obrazu.is_some() {
            return s.jazyk;
        }
        if let Ok(Some(h)) = &r {
            // H370: vyplnenie z PC nie je zmena IPTV v okne (obraz u používateľa si svoje IPTV nechá)
            PROGRAM_PISE.store(true, Ordering::Relaxed);
            for (i, p) in nk::POLIA.iter().enumerate() {
                // H457: pri „Bez IPTV“ sa IPTV z PC nevyplní
                if s.bez_iptv && op::je_kluc_iptv(p.id) {
                    continue;
                }
                if let Some(v) = h.hodnota(p.id) {
                    nastav_text(prvok(s.hwnd, ID_S_POLE + i as i32), v);
                }
            }
            PROGRAM_PISE.store(false, Ordering::Relaxed);
            // H447: IPTV zapamätané na tomto PC je hodnota okna – predošlý obraz ho nedoplní ani neprepíše
            if s.predosly.is_some() && kl::POLIA_IPTV.iter().any(|id| h.hodnota(id).is_some()) {
                s.iptv_predvyplnene = false;
                napoveda_iptv(s);
            }
            // SAFETY: náš prvok.
            unsafe { SendMessageW(prvok(s.hwnd, ID_S_ZAPAMATAJ), BM_SETCHECK, 1, 0) };
        }
        s.jazyk
    }) else {
        return;
    };
    match r {
        Ok(Some(h)) => {
            let t = txs(j, "okno.setup.zapamatane_nacitane", &[("polia", &mena_poli(j, &h.vyplnene()))]);
            stav_setup(hwnd, &t, FARBA_BEZNA);
        }
        Ok(None) => {}
        Err(e) => stav_setup(hwnd, &format!("✗ {e}"), FARBA_CHYBA),
    }
}

/// „Zapamätať na tomto PC“: zaškrtnuté – polia karty Setup šifrované DPAPI na PC; nezaškrtnuté a `aj_zabudni` –
/// zapamätané sa zmažú. Vráti riadok stavu (prázdny = nič sa nestalo); nikdy hodnoty.
fn zapamataj(s: &Stav, aj_zabudni: bool) -> String {
    let j = s.jazyk;
    // H457: pri „Bez IPTV“ sú polia IPTV len dočasne prázdne – uložené na PC (aj IPTV) sa nemení
    if s.bez_iptv {
        return String::new();
    }
    if zaskrtnute(s, ID_S_ZAPAMATAJ) {
        match crate::nastavenia_pc::uloz(&hodnoty_setup(s)) {
            Ok(p) => txs(j, "okno.setup.zapamatane", &[("polia", &mena_poli(j, &p))]),
            Err(e) => format!("✗ {e}"),
        }
    } else if aj_zabudni {
        match crate::nastavenia_pc::zmaz() {
            Ok(true) => tx(j, "okno.setup.zabudnute").to_string(),
            Ok(false) => String::new(),
            Err(e) => format!("✗ {e}"),
        }
    } else {
        String::new()
    }
}

/// Zaškrtnutie „Zapamätať na tomto PC“ – hneď uloží alebo zabudne.
fn klik_zapamataj(hwnd: Hwnd) {
    let t = s_stavom(|s| zapamataj(s, true)).unwrap_or_default();
    if !t.is_empty() {
        let farba = if t.starts_with('✗') { FARBA_CHYBA } else { FARBA_OK };
        stav_setup(hwnd, &t, farba);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// H69: karta „Nastavenie krabičky (Setup)“
// ---------------------------------------------------------------------------------------------------------------

/// Časovač zápisu API-TOKENY.TXT po zápise karty (kým Windows kartu pripojí).
const CASOVAC_TOKENOV: usize = 2;
const FARBA_OK: u32 = 0x0028_8A2E;
const FARBA_CHYBA: u32 = 0x0020_20C8;
const FARBA_POZOR: u32 = 0x0050_6070;
const FARBA_BEZNA: u32 = 0x0030_3030;

// ---- H69: tmavý režim (podľa Windows „Režim aplikácií: Tmavý“, zisťuje sa pri štarte) ----

static TMAVY: AtomicBool = AtomicBool::new(false);
static STETEC_POZADIA: AtomicIsize = AtomicIsize::new(0);
static STETEC_POLA: AtomicIsize = AtomicIsize::new(0);
/// Pozadie okna v tmavom režime (COLORREF 0x00BBGGRR).
const TMAVE_POZADIE: u32 = 0x0020_2020;
/// Pozadie polí na písanie v tmavom režime.
const TMAVE_POLE: u32 = 0x002C_2C2C;
const TMAVY_TEXT: u32 = 0x00F0_F0F0;
const TMAVY_SIVY: u32 = 0x00B0_B0B0;

/// Windows používa pre aplikácie tmavý režim (`AppsUseLightTheme` = 0 v HKCU …\Themes\Personalize).
fn tmavy_rezim() -> bool {
    let (podkluc, hodnota) =
        (w("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w("AppsUseLightTheme"));
    let (mut v, mut n) = (1u32, 4u32);
    // SAFETY: reťazce sú ukončené nulou; v a n žijú počas volania (RRF_RT_REG_DWORD = 4 bajty).
    let r = unsafe {
        RegGetValueW(
            0x8000_0001u32 as i32 as isize,
            podkluc.as_ptr(),
            hodnota.as_ptr(),
            0x10,
            std::ptr::null_mut(),
            &mut v as *mut u32 as *mut c_void,
            &mut n,
        )
    };
    r == 0 && v == 0
}

/// Farba textu podľa režimu: v tmavom svetlejšie odtiene farieb stavu, inak svetlý text.
fn farba_textu(f: u32) -> u32 {
    if !TMAVY.load(Ordering::Relaxed) {
        return f;
    }
    match f {
        FARBA_OK => 0x0078_D878,
        FARBA_CHYBA => 0x0070_70FF,
        FARBA_POZOR => 0x0060_C8E8,
        _ => TMAVY_TEXT,
    }
}

/// Zapne tmavý režim okna: tmavý pruh s názvom (DWM), štetce a tmavé témy prvkov (Windows 10 1809+, 11).
fn zapni_tmavy_rezim(hwnd: Hwnd) {
    TMAVY.store(true, Ordering::Relaxed);
    let ano: i32 = 1;
    // SAFETY: platné okno a prvky; reťazce ukončené nulou žijú počas volaní; štetce žijú do konca programu.
    unsafe {
        STETEC_POZADIA.store(CreateSolidBrush(TMAVE_POZADIE), Ordering::Relaxed);
        STETEC_POLA.store(CreateSolidBrush(TMAVE_POLE), Ordering::Relaxed);
        // DWMWA_USE_IMMERSIVE_DARK_MODE = 20 (staršie Windows 10: 19)
        if DwmSetWindowAttribute(hwnd, 20, &ano as *const i32 as *const c_void, 4) != 0 {
            DwmSetWindowAttribute(hwnd, 19, &ano as *const i32 as *const c_void, 4);
        }
        let (explorer, cfd, prazdne) = (w("DarkMode_Explorer"), w("DarkMode_CFD"), w(""));
        let zaskrtavacie = [
            ID_ZBERAC,
            ID_ZACHOVAT,
            ID_PRVY_1GIB,
            ID_UPLNE,
            ID_S_KARTA,
            ID_S_SIET,
            ID_S_UKAZ,
            ID_S_ZAPAMATAJ,
        ];
        let zoznamy =
            [ID_KARTA, ID_JAZYK, ID_ULOHA, ID_SYSTEM, ID_SCHEMA, ID_S_KRABICKY, ID_S_SEKCIA, ID_JAZYK_OKNA];
        let tlacidla = [
            ID_VYBER,
            ID_OBNOV,
            ID_ZAPIS,
            ID_HYBRID,
            ID_OBRAZY,
            ID_POUZIVATEL,
            ID_ROZSIRENE,
            ID_ISO_VYBER,
            ID_S_HLADAJ,
            ID_S_NACITAJ,
            ID_S_ULOZ,
        ];
        let mut polia = vec![
            ID_MENO,
            ID_WIFI,
            ID_HESLO,
            ID_S3,
            ID_IPTV_ADRESA,
            ID_IPTV_MENO,
            ID_IPTV_HESLO,
            ID_OBEC,
            ID_MENOVKA,
            ID_SUCET,
            ID_S_KOD,
        ];
        polia.extend((0..nk::POLIA.len() as i32).map(|i| ID_S_POLE + i));
        for id in zaskrtavacie {
            // bez témy: text kreslí okno farbou z WM_CTLCOLORSTATIC (téma by ho nechala čierny)
            SetWindowTheme(prvok(hwnd, id), prazdne.as_ptr(), prazdne.as_ptr());
        }
        for id in zoznamy.into_iter().chain(polia) {
            SetWindowTheme(prvok(hwnd, id), cfd.as_ptr(), std::ptr::null());
        }
        for id in tlacidla {
            SetWindowTheme(prvok(hwnd, id), explorer.as_ptr(), std::ptr::null());
        }
    }
}

/// Koreňové priečinky diskov s písmenom (vymeniteľné a pevné – čítačky kariet).
fn korene_diskov() -> Vec<PathBuf> {
    (b'C'..=b'Z')
        .map(|p| format!("{}:\\", p as char))
        .filter(|r| {
            let k = w(r);
            // SAFETY: k je reťazec ukončený nulou.
            matches!(unsafe { GetDriveTypeW(k.as_ptr()) }, 2 | 3)
        })
        .map(PathBuf::from)
        .collect()
}

/// **H165:** meno a ikona dlaždíc S2 a S3 z priečinka meraní (`_domov` vedľa Zapisovača) na kartu s 1. oddielom
/// `prvy` – do pamäte `DOMOV` na 2. oddiele tej istej karty (podľa čísla disku zväzku), bez neho na 1. oddiele
/// ([`crate::domov_karta`]). Riadok do okna bez mien a obsahu.
fn domov_na_kartu(prvy: &std::path::Path) -> String {
    let disk = |k: &std::path::Path| -> Vec<u32> {
        let t = k.to_string_lossy();
        crate::windows::disky_zvazku(&format!(r"\\.\{}", t.trim_end_matches('\\'))).into_iter().collect()
    };
    let (datove, vsetky) = crate::domov_karta::oddiely_karty(prvy, &korene_diskov(), &disk, &|c| {
        crate::windows::zvazky_na_disku(c).len()
    });
    crate::domov_karta::na_pripojenu_kartu(
        crate::domov_karta::DomovZPc::vedla_programu().as_ref(),
        prvy,
        &datove,
        vsetky,
    )
}

/// Hodnoty polí karty Setup (nikdy do denníka – `Debug` ich skryje).
fn hodnoty_setup(s: &Stav) -> nk::Hodnoty {
    let mut h = nk::Hodnoty::default();
    for (i, p) in nk::POLIA.iter().enumerate() {
        let t = text(prvok(s.hwnd, ID_S_POLE + i as i32));
        if !t.trim().is_empty() {
            h.nastav(p.id, &t);
        }
    }
    h
}

/// **H370:** dvojice (pole hlavnej záložky, pole karty Setup) pre IPTV v poradí [`kl::POLIA_IPTV`].
fn dvojice_iptv() -> impl Iterator<Item = (i32, i32)> {
    (0..kl::POLIA_IPTV.len())
        .filter_map(|i| kl::pole_setup_iptv(i).map(|k| (ID_IPTV_ADRESA + i as i32, ID_S_POLE + k as i32)))
}

/// **H370:** je `id` pole IPTV (hlavná záložka alebo karta Setup)?
fn je_pole_iptv(id: i32) -> bool {
    dvojice_iptv().any(|(a, b)| id == a || id == b)
}

/// **H370 – jedna hodnota, dve miesta:** po zmene poľa IPTV `id` (EN_CHANGE) dostane rovnaký text jeho dvojica na
/// druhej záložke. Bez stavu okna (volá sa aj počas `s_stavom`, napr. keď DPAPI vyplní kartu Setup); zhodný text sa
/// neprepisuje ([`kl::zrkadli`]) – zmena dvojice sa tak nevráti späť.
fn zrkadli_iptv(hwnd: Hwnd, id: i32) {
    for (a, b) in dvojice_iptv() {
        let (z, na) = if id == a {
            (a, b)
        } else if id == b {
            (b, a)
        } else {
            continue;
        };
        if let Some(t) = kl::zrkadli(&text(prvok(hwnd, z)), &text(prvok(hwnd, na))) {
            nastav_text(prvok(hwnd, na), &t);
        }
    }
}

/// **H370:** pri prepnutí záložky dostane otváraná záložka hodnoty IPTV z tej, ktorá sa zatvára (poistka k EN_CHANGE).
fn prenes_iptv(hwnd: Hwnd, na_setup: bool) {
    for (a, b) in dvojice_iptv() {
        zrkadli_iptv(hwnd, if na_setup { a } else { b });
    }
}

/// **H370:** obraz u používateľa má IPTV a používateľ ho v okne od výberu obrazu nezmenil – na kľúči ostane IPTV
/// z obrazu (hodnoty z okna, napr. z DPAPI, ho neprepíšu).
fn iptv_ostava_z_obrazu(s: &Stav) -> bool {
    s.z_obrazu.as_ref().is_some_and(|z| z.iptv) && !IPTV_ZMENENE.load(Ordering::Relaxed)
}

/// **H370:** IPTV z hlavnej záložky v poradí [`kl::POLIA_IPTV`] (nikdy do denníka).
fn iptv_hlavnej(s: &Stav) -> [String; 3] {
    [ID_IPTV_ADRESA, ID_IPTV_MENO, ID_IPTV_HESLO].map(|id| text(prvok(s.hwnd, id)))
}

/// **H377:** IPTV hlavnej záložky pre „Pre používateľa“ – polia, ktoré okno len predvyplnilo z obrazu u používateľa
/// (heslo v nich nie je) a používateľ ich nezmenil, sa neberú – ako pred H377, keď tieto polia ostali prázdne.
fn iptv_pre_obraz(s: &Stav) -> [String; 3] {
    if s.iptv_predvyplnene && !IPTV_ZMENENE.load(Ordering::Relaxed) {
        Default::default()
    } else {
        iptv_hlavnej(s)
    }
}

/// **H339:** obec pre počasie z tejto záložky – položka vybraná v ponuke, inak napísaný text; prázdne = bez obce.
fn obec_okna(s: &Stav) -> Result<Option<kl::ObecZoznamu>, &'static str> {
    // SAFETY: náš prvok.
    let i = unsafe { SendMessageW(prvok(s.hwnd, ID_OBEC_VYBER), CB_GETCURSEL, 0, 0) };
    kl::obec_z_okna(&s.obce_ponuka, usize::try_from(i).ok(), &text(prvok(s.hwnd, ID_OBEC)))
}

/// **H339:** nastavenia na kľúč po zápise obrazu – karta Setup a nad ňou adresa servera S3 a obec z tejto záložky
/// (overené už pred zápisom v `priprav`; chyba tu = len karta Setup, bez obce).
fn kluc_okna(s: &Stav) -> (nk::Hodnoty, Option<kl::ObecZoznamu>) {
    let setup = kl::iptv_z_obrazu(&hodnoty_setup(s), iptv_ostava_z_obrazu(s));
    let setup = setup_s_predoslym(s, setup);
    let obec = obec_okna(s).ok().flatten();
    // H372: obraz u používateľa – hodnotu obrazu prepíše len pole, ktoré používateľ v okne zmenil
    match kl::hodnoty_kluca(&setup, &text(prvok(s.hwnd, ID_S3)), obec.as_ref()) {
        Ok(h) => (zasada_obrazu(s, &h), obec),
        Err(_) => (zasada_obrazu(s, &setup), None),
    }
}

/// **H372 – zásada vlastníka pri obraze u používateľa:** z hodnôt okna `h` vypadnú polia, ktoré obraz má a ktoré
/// používateľ v okne od výberu obrazu nezmenil (prázdne, predvyplnené z obrazu alebo z DPAPI) – na kľúči tak ostane
/// hodnota obrazu ([`kl::zapis_na_kluc`] súbor obrazu len doplní). Bez obrazu u používateľa bez zmeny.
fn zasada_obrazu(s: &Stav, h: &nk::Hodnoty) -> nk::Hodnoty {
    let Some(z) = &s.z_obrazu else { return h.clone() };
    let s3 = text(prvok(s.hwnd, ID_S3));
    let bity = SETUP_ZMENENE.load(Ordering::Relaxed);
    let setup = |id: &str| nk::POLIA.iter().position(|p| p.id == id).is_some_and(|i| bity & (1 << i) != 0);
    let zmenene = |id: &str| match id {
        "s3_adresa" => kl::s3_zmenena(&s3, z.s3_adresa.as_deref()) || setup(id),
        id if kl::POLIA_IPTV.contains(&id) => IPTV_ZMENENE.load(Ordering::Relaxed) || setup(id),
        id => setup(id),
    };
    kl::ponechaj_z_obrazu(h, &z.polia, &zmenene)
}

/// **H372:** EN_CHANGE poľa karty Setup od používateľa (nie programové vyplnenie) → bit v [`SETUP_ZMENENE`].
fn oznac_zmenu_setup(id: i32) {
    if PROGRAM_PISE.load(Ordering::Relaxed) {
        return;
    }
    if let Ok(i) = usize::try_from(id - ID_S_POLE)
        && i < nk::POLIA.len()
        && i < 64
    {
        SETUP_ZMENENE.fetch_or(1 << i, Ordering::Relaxed);
    }
}

/// **H339:** ponuka obcí podľa textu poľa „Obec – počasie“; jednoznačná obec sa vyberie sama, pri rovnakom mene vo
/// viacerých krajoch vyberie používateľ (krajina podľa jazyka okna je v ponuke prvá).
fn obnov_ponuku_obci(s: &mut Stav) {
    let t = text(prvok(s.hwnd, ID_OBEC));
    let prednost = if s.jazyk == nk::Jazyk::Cs { "CZ" } else { "SK" };
    s.obce_ponuka = kl::hladaj_obce(kl::OBCE, &t, prednost, kl::NAJVIAC_PONUKA);
    // H447: jednoznačná alebo jediná obec sa vyberie sama (časť mena stačí)
    let vyber = kl::vyber_v_ponuke(&s.obce_ponuka, &t);
    let z = prvok(s.hwnd, ID_OBEC_VYBER);
    // SAFETY: náš prvok; reťazce žijú počas volania.
    unsafe {
        SendMessageW(z, CB_RESETCONTENT, 0, 0);
        for o in &s.obce_ponuka {
            let p = w(&o.popis());
            SendMessageW(z, CB_ADDSTRING, 0, p.as_ptr() as isize);
        }
        // -1 = bez výberu
        SendMessageW(z, CB_SETCURSEL, vyber.unwrap_or(usize::MAX), 0);
    }
}

/// Mená polí (pre správu „vynechané“).
fn mena_poli(j: nk::Jazyk, id: &[&str]) -> String {
    nk::POLIA.iter().filter(|p| id.contains(&p.id)).map(|p| j.t(p.nazov)).collect::<Vec<_>>().join(", ")
}

/// Text a farba stavu karty Setup.
fn stav_setup(hwnd: Hwnd, t: &str, farba: u32) {
    FARBA_STAVU_SETUP.store(farba, Ordering::Relaxed);
    nastav_text(prvok(hwnd, ID_S_STAV), t);
}

/// Texty a stav prvkov karty Setup podľa spôsobu, sekcie a načítaného formulára.
fn obnov_setup(s: &mut Stav) {
    let (j, h) = (s.jazyk, s.hwnd);
    // SAFETY: naše prvky.
    unsafe {
        SendMessageW(prvok(h, ID_S_KARTA), BM_SETCHECK, usize::from(!s.sposob_siet), 0);
        SendMessageW(prvok(h, ID_S_SIET), BM_SETCHECK, usize::from(s.sposob_siet), 0);
        SendMessageW(prvok(h, ID_S_SEKCIA), CB_SETCURSEL, s.sekcia, 0);
    }
    nastav_text(
        prvok(h, 422),
        if s.sposob_siet {
            tx(j, "okno.setup.krabicka_domacej_sieti")
        } else {
            tx(j, "okno.setup.karta_orchidea")
        },
    );
    if !s.sposob_siet {
        nastav_text(prvok(h, ID_S_INFO), tx(j, "okno.setup.vyplnene_nastavenia_zapisu_kartu"));
    } else if s.formular.is_none() {
        nastav_text(prvok(h, ID_S_INFO), tx(j, "okno.setup.nastavenia_api_tokeny_zadat"));
    }
    nastav_text(
        prvok(h, ID_S_ULOZ),
        if s.sposob_siet {
            tx(j, "okno.setup.ulozit_do_krabicky")
        } else {
            tx(j, "okno.setup.ulozit_vlozenu_kartu_orchidea")
        },
    );
    let sekcia = &nk::SEKCIE[s.sekcia.min(nk::SEKCIE.len() - 1)];
    let mut popis = j.t(sekcia.popis).to_string();
    if !s.sposob_siet {
        let polia = nk::polia_sekcie(s.sekcia);
        if polia.iter().all(|&i| !nk::POLIA[i].na_kartu) {
            popis += " ";
            popis += tx(j, "okno.setup.na_kartu_nejde_pouzite_siet");
        } else if sekcia.id == "wifi" {
            popis += " ";
            popis += tx(j, "okno.setup.plati_od_dalsieho_startu");
        }
    }
    nastav_text(prvok(h, ID_S_POPIS), &popis);
    for (i, p) in nk::POLIA.iter().enumerate() {
        let z_krabicky = s.formular.as_ref().and_then(|(_, _, f)| f.pole(p.id));
        let zapnute = if s.sposob_siet { z_krabicky.is_some() } else { p.na_kartu };
        let meno = z_krabicky
            .map(|k| k.nazov.clone())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| nk::nazov_pola(j, p, s.meno_sluzby.as_deref()));
        nastav_text(prvok(h, ID_S_MENO_POLA + i as i32), &meno);
        let napoveda = if !zapnute {
            if !s.sposob_siet {
                tx(j, "okno.setup.na_kartu_nejde").to_string()
            } else if s.formular.is_some() {
                tx(j, "okno.setup.tato_krabicka_to_zatial").to_string()
            } else {
                tx(j, "okno.setup.najprv_nacitajte_krabicky").to_string()
            }
        } else if let Some(k) = z_krabicky.filter(|k| k.zadane) {
            format!(
                "{}{} – {}",
                tx(j, "okno.setup.zadane"),
                k.maska.as_ref().map_or(String::new(), |m| format!(" ({m})")),
                tx(j, "okno.setup.prazdne_bez_zmeny")
            )
        } else {
            j.t(p.napoveda).to_string()
        };
        let e = prvok(h, ID_S_POLE + i as i32);
        let n = w(&napoveda);
        // SAFETY: náš prvok; prvok si text nápovedy skopíruje.
        unsafe {
            SendMessageW(e, EM_SETCUEBANNER, 1, n.as_ptr() as isize);
            EnableWindow(e, zapnute as i32);
        }
    }
    let volne = !s.siet_bezi;
    for id in [ID_S_HLADAJ, ID_S_NACITAJ, ID_S_ULOZ, ID_S_KARTA, ID_S_SIET, ID_S_KRABICKY, ID_S_KOD] {
        // SAFETY: naše prvky.
        unsafe { EnableWindow(prvok(h, id), volne as i32) };
    }
}

/// Ukáže alebo skryje tokeny a heslá (bodky).
fn ukaz_tajne(s: &mut Stav) {
    let ukaz = zaskrtnute(s, ID_S_UKAZ);
    for (i, _) in nk::POLIA.iter().enumerate().filter(|(_, p)| p.tajne) {
        let e = prvok(s.hwnd, ID_S_POLE + i as i32);
        // SAFETY: náš prvok.
        unsafe {
            SendMessageW(e, EM_SETPASSWORDCHAR, if ukaz { 0 } else { BODKA_HESLA }, 0);
            InvalidateRect(e, std::ptr::null(), 1);
        }
    }
}

/// Spustí prácu siete vo vlákne; výsledok príde ako WM_SIET.
fn spusti_siet(hwnd: Hwnd, f: impl FnOnce() -> Siet + Send + 'static) {
    std::thread::spawn(move || {
        let v = f();
        if let Ok(mut g) = VYSLEDOK_SIETE.lock() {
            *g = Some(v);
        }
        // SAFETY: odoslanie správy oknu z iného vlákna je vo Win32 dovolené.
        unsafe { PostMessageW(hwnd, WM_SIET, 0, 0) };
    });
}

/// „Hľadať“ – objavenie krabičiek (UDP, 1,5 s).
fn klik_hladaj(hwnd: Hwnd) {
    let Some(j) = s_stavom(|s| {
        if s.siet_bezi {
            return None;
        }
        s.siet_bezi = true;
        obnov_setup(s);
        Some(s.jazyk)
    })
    .flatten() else {
        return;
    };
    stav_setup(hwnd, tx(j, "okno.setup.hladam_krabicky_domacej_sieti"), FARBA_BEZNA);
    spusti_siet(hwnd, || {
        Siet::Najdene(nk::najdi_krabicky(&nk::ciele_objavenia(&[]), std::time::Duration::from_millis(1500)))
    });
}

/// „Načítať z krabičky“ – formulár z krabičky s kódom z TV.
fn klik_nacitaj(hwnd: Hwnd) {
    let Some((j, r)) = s_stavom(|s| {
        if s.siet_bezi {
            return None;
        }
        let j = s.jazyk;
        let zoznam = prvok(s.hwnd, ID_S_KRABICKY);
        // SAFETY: náš prvok.
        let i = unsafe { SendMessageW(zoznam, CB_GETCURSEL, 0, 0) };
        let adresa = nk::adresa_z_textu(&text(zoznam))
            .or_else(|| usize::try_from(i).ok().and_then(|i| s.krabicky.get(i)).map(|k| k.adresa));
        let kod: String = text(prvok(s.hwnd, ID_S_KOD)).chars().filter(char::is_ascii_digit).collect();
        let r = match (adresa, kod.len()) {
            (None, _) => Err(tx(j, "okno.setup.vyberte_krabicku_hladat_alebo")),
            (_, n) if n != 6 => Err(tx(j, "okno.setup.opiste_miestny_kod_televizora")),
            (Some(a), _) => {
                s.siet_bezi = true;
                obnov_setup(s);
                Ok((a, kod))
            }
        };
        Some((j, r))
    })
    .flatten() else {
        return;
    };
    match r {
        Err(e) => stav_setup(hwnd, e, FARBA_POZOR),
        Ok((a, kod)) => {
            stav_setup(hwnd, tx(j, "okno.setup.nacitavam"), FARBA_BEZNA);
            spusti_siet(hwnd, move || {
                let r = nk::nacitaj(a, &kod);
                Siet::Nacitane(a, kod, r)
            });
        }
    }
}

/// „Uložiť“ na karte Setup – na kartu alebo do krabičky.
fn klik_uloz_setup(hwnd: Hwnd) {
    let Some((siet, j, h, bezi)) =
        s_stavom(|s| (s.sposob_siet, s.jazyk, hodnoty_setup(s), s.siet_bezi || s.pracuje))
    else {
        return;
    };
    if bezi {
        return;
    }
    if siet {
        uloz_cez_siet(hwnd, j, h);
        return;
    }
    if let Err(e) = nk::text_tokenov(&h) {
        stav_setup(hwnd, &format!("✗ {}", texty::preloz(j, e)), FARBA_CHYBA);
        return;
    }
    if nk::popis_karty(j, &h).is_empty() {
        stav_setup(hwnd, tx(j, "okno.setup.nic_nie_vyplnene_vyplnte"), FARBA_POZOR);
        return;
    }
    let karty = nk::karty_orchidea(&korene_diskov());
    let (t, farba) = match karty.as_slice() {
        [] => (tx(j, "okno.setup.karta_orchidea_nenasla_subor").to_string(), FARBA_POZOR),
        [k] => match nk::zapis_na_kartu(k, j, &h) {
            Ok(p) => {
                let mut t = format!(
                    "✓ {} {}: {} – {}",
                    tx(j, "okno.setup.na_karte"),
                    k.display(),
                    p.join(", "),
                    tx(j, "okno.setup.prevezme_a_prepise")
                );
                let mimo = nk::mimo_karty(&h);
                if !mimo.is_empty() {
                    t += &format!(" {} {}.", tx(j, "okno.setup.na_kartu_neslo"), mena_poli(j, &mimo));
                }
                // H165: meno a ikona dlaždíc S2 a S3 z priečinka meraní na tú istú kartu
                t += &format!(" {}", domov_na_kartu(k));
                (t, FARBA_OK)
            }
            Err(e) => (format!("✗ {}", texty::preloz(j, &e)), FARBA_CHYBA),
        },
        _ => (tx(j, "okno.setup.vlozenych_viac_kariet_orchidea").to_string(), FARBA_POZOR),
    };
    // H182: „Zapamätať na tomto PC“ – uložiť aj na PC (šifrované)
    let z = s_stavom(|s| zapamataj(s, false)).unwrap_or_default();
    let t = if z.is_empty() { t } else { format!("{t} {z}") };
    stav_setup(hwnd, &t, farba);
}

/// Uloženie do krabičky (POST) – len polia, ktoré krabička ponúkla.
fn uloz_cez_siet(hwnd: Hwnd, j: nk::Jazyk, h: nk::Hodnoty) {
    let Some(r) = s_stavom(|s| {
        if s.siet_bezi {
            return None;
        }
        let Some((a, kod, f)) = s.formular.clone() else {
            return Some(Err(tx(j, "okno.setup.najprv_nacitajte_nastavenia_krabicky")));
        };
        if !h.vyplnene().iter().any(|id| f.pole(id).is_some()) {
            return Some(Err(tx(j, "okno.setup.nic_ste_nevyplnili")));
        }
        s.siet_bezi = true;
        obnov_setup(s);
        Some(Ok((a, kod, f)))
    })
    .flatten() else {
        return;
    };
    match r {
        Err(e) => stav_setup(hwnd, e, FARBA_POZOR),
        Ok((a, kod, f)) => {
            stav_setup(hwnd, tx(j, "okno.setup.ukladam_krabicka_overuje_kluce"), FARBA_BEZNA);
            spusti_siet(hwnd, move || {
                let mimo = nk::mimo_krabicky(&h, &f);
                let r = nk::uloz(a, &kod, &h, &f);
                Siet::Ulozene(mimo, r)
            });
        }
    }
}

/// Výsledok práce siete (WM_SIET).
fn siet_hotovo(hwnd: Hwnd) {
    let Some(v) = VYSLEDOK_SIETE.lock().ok().and_then(|mut g| g.take()) else { return };
    let Some((t, farba)) = s_stavom(|s| {
        s.siet_bezi = false;
        let j = s.jazyk;
        let r = match v {
            Siet::Najdene(Ok(k)) => {
                s.krabicky = k;
                let zoznam = prvok(s.hwnd, ID_S_KRABICKY);
                // SAFETY: náš prvok; reťazce žijú počas volania.
                unsafe {
                    SendMessageW(zoznam, CB_RESETCONTENT, 0, 0);
                    for k in &s.krabicky {
                        let t = w(&k.popis());
                        SendMessageW(zoznam, CB_ADDSTRING, 0, t.as_ptr() as isize);
                    }
                    if !s.krabicky.is_empty() {
                        SendMessageW(zoznam, CB_SETCURSEL, 0, 0);
                    }
                }
                if s.krabicky.is_empty() {
                    (tx(j, "okno.setup.ziadna_krabicka_neozvala_otvorena").to_string(), FARBA_POZOR)
                } else {
                    (
                        format!(
                            "{} {}. {}",
                            tx(j, "okno.setup.najdene_krabicky"),
                            s.krabicky.len(),
                            tx(j, "okno.setup.vyberte_krabicku_opiste_kod")
                        ),
                        FARBA_OK,
                    )
                }
            }
            Siet::Najdene(Err(e)) => {
                (format!("✗ {} ({:?})", tx(j, "okno.setup.siet_nejde"), e.kind()), FARBA_CHYBA)
            }
            Siet::Nacitane(a, kod, Ok(f)) => {
                let info = format!(
                    "{} „{}“ – {} {} min.",
                    tx(j, "okno.setup.nacitane_z_krabicky"),
                    f.krabicka,
                    tx(j, "okno.setup.kod_plati_este"),
                    f.plati_s.div_ceil(60)
                );
                nastav_text(prvok(s.hwnd, ID_S_INFO), &info);
                // prvá sekcia, ktorú krabička ponúka
                if !nk::polia_sekcie(s.sekcia).iter().any(|&i| f.pole(nk::POLIA[i].id).is_some())
                    && let Some(p) = nk::POLIA.iter().find(|p| f.pole(p.id).is_some())
                {
                    s.sekcia = p.sekcia;
                }
                s.formular = Some((a, kod, f));
                (tx(j, "okno.setup.vyplnte_polia_stlacte_ulozit").to_string(), FARBA_OK)
            }
            Siet::Nacitane(_, _, Err(e)) => {
                s.formular = None;
                (format!("✗ {}", nk::text_chyby(j, &e)), FARBA_CHYBA)
            }
            Siet::Ulozene(mimo, Ok(u)) if u.ulozene => {
                // odoslané hodnoty sa z okna zmažú (krabička server vypla; tokeny netreba držať)
                if let Some((_, _, f)) = s.formular.take() {
                    for (i, p) in nk::POLIA.iter().enumerate() {
                        if f.pole(p.id).is_some() {
                            nastav_text(prvok(s.hwnd, ID_S_POLE + i as i32), "");
                        }
                    }
                }
                let mut t = format!("✓ {} {}", tx(j, "okno.setup.ulozene_v_krabicke"), u.spravy.join(" · "));
                if !mimo.is_empty() {
                    t += &format!(" {} {}.", tx(j, "okno.setup.krabicka_zatial_nevie"), mena_poli(j, &mimo));
                }
                (t, FARBA_OK)
            }
            Siet::Ulozene(_, Ok(u)) => (format!("✗ {}", u.spravy.join(" · ")), FARBA_CHYBA),
            Siet::Ulozene(_, Err(e)) => {
                if matches!(e, nk::ChybaApi::Vyprsal | nk::ChybaApi::Privela | nk::ChybaApi::Neodpoveda) {
                    s.formular = None;
                }
                (format!("✗ {}", nk::text_chyby(j, &e)), FARBA_CHYBA)
            }
        };
        obnov_setup(s);
        rozloz(s);
        r
    }) else {
        return;
    };
    stav_setup(hwnd, &t, farba);
}

/// Po zápise karty: API-TOKENY.TXT na kartu, keď ju Windows pripojí (časovač, najviac 8 pokusov po 2,5 s).
fn tokeny_po_zapise(hwnd: Hwnd) {
    let Some((j, h, obec, zostava)) = s_stavom(|s| {
        s.tokeny_po_zapise = s.tokeny_po_zapise.saturating_sub(1);
        // H79: Wi-Fi je už v SKLENIK.TXT – heslo nejde ešte aj do API-TOKENY.TXT; H339: adresa S3 a obec z okna
        let (h, obec) = kluc_okna(s);
        (s.jazyk, nk::bez_wifi(&h), obec, s.tokeny_po_zapise)
    }) else {
        return;
    };
    let karty = nk::karty_orchidea(&korene_diskov());
    let pouzivatel = s_stavom(|s| s.z_obrazu.is_some()).unwrap_or(false);
    let vysledok = match karty.as_slice() {
        // H372: pri kľúči u používateľa súhrn „Na kľúči je: …“ (áno/nie, bez hodnôt)
        [k] => Some(
            kl::zapis_na_kluc(k, j, &h, obec.as_ref())
                .map(|p| (p, pouzivatel.then(|| kl::text_suhrnu(j, &kl::suhrn_kluca(k))))),
        ),
        [] if zostava > 0 => return,
        _ => None,
    };
    // SAFETY: časovač nášho okna.
    unsafe { KillTimer(hwnd, CASOVAC_TOKENOV) };
    s_stavom(|s| s.tokeny_po_zapise = 0);
    let (t, farba) = match vysledok {
        // H389: kľúč pre používateľa – čo ďalej (ďalší kľúč) a súhrn kľúča
        Some(Ok((_, Some(suhrn)))) => (format!("✓ {}\n{suhrn}", tx(j, "okno.hotovo.dalsi_kluc")), FARBA_OK),
        Some(Ok((p, None))) => (
            format!(
                "✓ {} ({}) – {}",
                tx(j, "okno.setup.nastavenia_su_karte"),
                p.join(", "),
                tx(j, "okno.setup.prevezme_pri_starte")
            ),
            FARBA_OK,
        ),
        Some(Err(e)) => (format!("✗ API-TOKENY.TXT: {}", texty::preloz(j, &e)), FARBA_CHYBA),
        None => (tx(j, "okno.setup.nastavenia_kartu_nezapisali_karta").to_string(), FARBA_POZOR),
    };
    FARBA_STAVU.store(farba, Ordering::Relaxed);
    nastav_text(prvok(hwnd, ID_STAV), &t);
    stav_setup(hwnd, &t, farba);
}

fn klik_zapis(hwnd: Hwnd) {
    // ak práca beží, tlačidlo zápis ruší
    let Some((pracuje, j, druh)) = s_stavom(|s| (s.pracuje, s.jazyk, s.druh_prace)) else { return };
    if pracuje {
        // H340: príprava obrazu pre používateľa (kópia a pár súborov) sa nedá zrušiť – o chvíľu je hotová
        if druh == DRUH_POUZIVATEL {
            return;
        }
        // H188 d5: pri zostavovaní obrazov iná otázka (karta sa nemení)
        let otazka = tx(j, if druh == DRUH_OBRAZY { "okno.zrusit_obrazy" } else { "okno.zrusit_zapis" });
        if sprava(hwnd, otazka, MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == 6 {
            s_stavom(|s| s.zrus.store(true, Ordering::Relaxed));
        }
        return;
    }
    let Some(priprava) = s_stavom(|s| {
        // H389: úloha „Zapísať obraz ORCHIDEA OS – ďalšie voľby“ je ten istý zápis ako na hlavnej záložke
        if s.rozsirene && s.uloha != U_ZAPIS {
            priprav_rozsirenu(s).map(|(p, z)| {
                let druh = match p {
                    Praca::Napal { .. } => 1,
                    Praca::Formatuj { .. } => 2,
                    _ => 3,
                };
                (p, z, druh)
            })
        } else {
            priprav(s).map(|p| {
                let z = p.zhrnutie.clone();
                (Praca::Zapis(p), z, 0)
            })
        }
    }) else {
        return;
    };
    let skuska = s_stavom(|s| s.skuska.is_some()).unwrap_or(false);
    let (p, zhrnutie, druh) = match priprava {
        Ok(p) => p,
        Err(e) => {
            if skuska {
                println!("okno: {e}");
                // SAFETY: koniec skúšky.
                unsafe { PostQuitMessage(1) };
            } else {
                sprava(hwnd, &e, MB_ICONWARNING);
            }
            return;
        }
    };
    if !skuska && sprava(hwnd, &zhrnutie, MB_OKCANCEL | MB_ICONWARNING | MB_DEFBUTTON2) != 1 {
        return;
    }
    // H182: „Zapamätať na tomto PC“ – polia karty Setup šifrované na PC (na kartu idú aj teraz)
    if druh == 0 {
        s_stavom(|s| zapamataj(s, false));
    }
    let Some((dovol, zrus)) = s_stavom(|s| {
        s.pracuje = true;
        s.vysledok = false;
        s.druh_prace = druh;
        zamkni(s, true);
        // SAFETY: náš ukazovateľ priebehu.
        unsafe {
            SendMessageW(prvok(s.hwnd, ID_PRIEBEH), PBM_SETSTATE, 1, 0);
            SendMessageW(prvok(s.hwnd, ID_PRIEBEH), PBM_SETPOS, 0, 0);
        }
        FARBA_STAVU.store(0x0030_3030, Ordering::Relaxed);
        nastav_text(prvok(s.hwnd, ID_STAV), tx(j, "okno.stav.zaciatok"));
        (s.dovol_virtualny, s.zrus.clone())
    }) else {
        return;
    };
    if skuska {
        match &p {
            Praca::Zapis(p) => {
                println!("okno: zapisujem {} na disk {} ({})", p.obraz, p.disk.cislo, popis_disku(j, &p.disk))
            }
            _ => println!("okno: rozšírené – {}", zhrnutie.replace('\n', " ")),
        }
    }
    spusti_pracu(hwnd, p, dovol, zrus);
}

fn hotovo(hwnd: Hwnd) {
    let r = VYSLEDOK.lock().ok().and_then(|mut g| g.take());
    let Some((skuska, zavriet, druh, j, pouzivatel)) = s_stavom(|s| {
        s.pracuje = false;
        s.vysledok = true;
        zamkni(s, false);
        let ok = matches!(r, Some(Ok(_)));
        // H389: kľúč pre používateľa – po zápise jasne, čo ďalej
        let pouzivatel = s.z_obrazu.is_some() && s.druh_prace == 0;
        // SAFETY: náš ukazovateľ priebehu.
        unsafe {
            SendMessageW(prvok(s.hwnd, ID_PRIEBEH), PBM_SETSTATE, if ok { 1 } else { 2 }, 0);
            if ok {
                SendMessageW(prvok(s.hwnd, ID_PRIEBEH), PBM_SETPOS, 1000, 0);
            }
        }
        let j = s.jazyk;
        let t = match (&r, s.druh_prace) {
            (Some(Ok(_)), 0) => {
                // R278: výsledok druhého oddielu a hybridného obrazu priamo v okne (vlastník 29. 11. 2026)
                let druhy = platforma::DRUHY_ODDIEL.lock().ok().and_then(|g| g.clone()).unwrap_or_default();
                if druhy.contains("NESKOPÍROVAL") {
                    txs(j, "okno.hotovo.ale", &[("co", druhy.rsplit(" · ").next().unwrap_or(&druhy))])
                } else if pouzivatel {
                    format!("✓ {}", tx(j, "okno.hotovo.dalsi_kluc"))
                } else if druhy.contains("S2 na karte: áno") {
                    // H182 (H188 D3c): obraz so S2 – jasne, že S2 je na karte
                    tx(j, "okno.hotovo.s2_ano").to_string()
                } else if druhy.contains("S2 na karte: nie") {
                    tx(j, "okno.hotovo.s2_nie").to_string()
                } else if druhy.contains("hybridný obraz") {
                    txs(j, "okno.hotovo.hybrid", &[("druhy", &druhy)])
                } else {
                    tx(j, "okno.hotovo.karta").to_string()
                }
            }
            (Some(Ok(t)), _) => {
                format!("✓ {}", texty::preloz(j, t.lines().next().unwrap_or(tx(j, "okno.hotovo"))))
            }
            (Some(Err(e)), _) => {
                format!("✗ {}", texty::preloz(j, e.lines().next().unwrap_or(tx(j, "okno.chyba"))))
            }
            (None, _) => tx(j, "okno.neznamy_vysledok").into(),
        };
        // H165: meno a ikona S2/S3 z priečinka meraní (riadok bez mien) za výsledkom zápisu karty
        let t = match (&r, s.druh_prace, platforma::DOMOV_KARTY.lock().ok().and_then(|g| g.clone())) {
            (Some(Ok(_)), 0, Some(d)) if !pouzivatel => format!("{t} · {d}"),
            _ => t,
        };
        FARBA_STAVU.store(if ok { 0x0028_8A2E } else { 0x0020_20C8 }, Ordering::Relaxed);
        nastav_text(prvok(s.hwnd, ID_STAV), &t);
        (s.skuska.is_some(), s.zavriet, s.druh_prace, j, pouzivatel)
    }) else {
        return;
    };
    if skuska {
        match &r {
            Some(Ok(h)) if druh == 0 => println!("okno: ✅ zapísané a overené – odtlačok {h}"),
            Some(Ok(t)) => println!("okno: ✅ {}", t.replace('\n', " | ")),
            Some(Err(e)) => println!("okno: ❌ {e}"),
            None => println!("okno: ❌ bez výsledku"),
        }
        // SAFETY: koniec skúšky – návratový kód podľa výsledku.
        unsafe { PostQuitMessage(if matches!(r, Some(Ok(_))) { 0 } else { 1 }) };
        return;
    }
    if zavriet {
        // SAFETY: naše okno.
        unsafe { DestroyWindow(hwnd) };
        return;
    }
    // H69: API tokeny z karty Setup – keď Windows kartu pripojí (písmeno disku), zapíšu sa do API-TOKENY.TXT
    if druh == 0
        && matches!(r, Some(Ok(_)))
        && s_stavom(|s| {
            let (h, obec) = kluc_okna(s);
            // H372: pri obraze u používateľa vždy (súhrn kľúča, aj keď z okna nie je čo dopísať)
            let tokeny = !nk::popis_karty(s.jazyk, &nk::bez_wifi(&h)).is_empty()
                || obec.is_some()
                || s.z_obrazu.is_some();
            s.tokeny_po_zapise = if tokeny { 8 } else { 0 };
            tokeny
        })
        .unwrap_or(false)
    {
        // SAFETY: časovač nášho okna.
        unsafe { SetTimer(hwnd, CASOVAC_TOKENOV, 2500, std::ptr::null()) };
    }
    match r {
        Some(Ok(t)) if druh != 0 => {
            sprava(hwnd, &format!("{}\n\n{}", tx(j, "okno.hotovo"), texty::preloz(j, &t)), MB_ICONINFORMATION)
        }
        Some(Ok(_)) => {
            // H69: API tokeny sa zapisujú, kým je táto správa otvorená (časovač beží aj v modálnom okne)
            let tokeny = s_stavom(|s| s.tokeny_po_zapise > 0).unwrap_or(false);
            // H165: riadok o mene a ikone S2/S3 z priečinka meraní
            let domov =
                platforma::DOMOV_KARTY.lock().ok().and_then(|g| g.clone()).map(|d| format!("\n\n{d}"));
            // H263: zachované údaje starej karty a kde je záloha na PC
            let zachovanie = platforma::ZACHOVANIE
                .lock()
                .ok()
                .and_then(|g| g.clone())
                .map(|t| format!("\n\n{}", texty::preloz(j, &t)));
            sprava(
                hwnd,
                &format!(
                    "{}\n{}\n\n{}{}{}{}",
                    tx(j, "okno.hotovo.sprava"),
                    tx(j, if tokeny { "okno.hotovo.pockat_na_setup" } else { "okno.hotovo.vybrat" }),
                    tx(j, "okno.rada_umiestnenie"),
                    zachovanie.unwrap_or_default(),
                    domov.unwrap_or_default(),
                    // H389: kľúč pre používateľa – ďalší kľúč bez „Pre používateľa“
                    if pouzivatel {
                        format!("\n\n{}", tx(j, "okno.hotovo.dalsi_kluc"))
                    } else {
                        String::new()
                    }
                ),
                MB_ICONINFORMATION,
            )
        }
        Some(Err(e)) => sprava(hwnd, &texty::preloz(j, &e), MB_ICONERROR),
        None => 0,
    };
}

extern "system" fn okno_proc(hwnd: Hwnd, m: u32, wp: usize, lp: isize) -> isize {
    match m {
        WM_ERASEBKGND if TMAVY.load(Ordering::Relaxed) => {
            let mut r = Rect::default();
            // SAFETY: wp je kontext kreslenia zo správy; štetec žije do konca programu.
            unsafe {
                GetClientRect(hwnd, &mut r);
                FillRect(wp as isize, &r, STETEC_POZADIA.load(Ordering::Relaxed));
            }
            1
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX if TMAVY.load(Ordering::Relaxed) => {
            // SAFETY: hdc patrí kresleniu prvku; štetec žije do konca programu.
            unsafe {
                SetTextColor(wp as isize, TMAVY_TEXT);
                SetBkColor(wp as isize, TMAVE_POLE);
            }
            STETEC_POLA.load(Ordering::Relaxed)
        }
        WM_PAINT => {
            let mut ps = PaintStruct {
                hdc: 0,
                zmaz: 0,
                rc: Rect::default(),
                obnov: 0,
                prirastok: 0,
                rezerva: [0; 32],
            };
            // SAFETY: BeginPaint/EndPaint v páre, plátno žije počas kreslenia.
            unsafe {
                let hdc = BeginPaint(hwnd, &mut ps);
                s_stavom(|s| {
                    if let Some(p) = &s.hlavicka {
                        let bmi = BitmapInfo {
                            velkost: 40,
                            sirka: p.sirka as i32,
                            vyska: -(p.vyska as i32),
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
                        SetDIBitsToDevice(
                            hdc,
                            0,
                            0,
                            p.sirka as u32,
                            p.vyska as u32,
                            0,
                            0,
                            0,
                            p.vyska as u32,
                            p.body.as_ptr() as *const c_void,
                            &bmi,
                            0,
                        );
                    }
                });
                EndPaint(hwnd, &ps);
            }
            0
        }
        WM_CTLCOLORSTATIC => {
            let hdc = wp as isize;
            let tmavy = TMAVY.load(Ordering::Relaxed);
            let farba = if lp == prvok(hwnd, ID_STAV) {
                Some(farba_textu(FARBA_STAVU.load(Ordering::Relaxed)))
            } else if lp == prvok(hwnd, ID_S_STAV) {
                Some(farba_textu(FARBA_STAVU_SETUP.load(Ordering::Relaxed)))
            } else if lp == prvok(hwnd, ID_PATA)
                || lp == prvok(hwnd, 219)
                || lp == prvok(hwnd, ID_S_POPIS)
                || lp == prvok(hwnd, ID_S_INFO)
            {
                // SAFETY: systémová farba.
                Some(if tmavy { TMAVY_SIVY } else { unsafe { GetSysColor(COLOR_GRAYTEXT) } })
            } else if tmavy {
                Some(TMAVY_TEXT)
            } else {
                None
            };
            // SAFETY: hdc patrí kresleniu prvku; vrátime systémový štetec alebo náš (žije do konca programu).
            unsafe {
                if let Some(f) = farba {
                    SetTextColor(hdc, f);
                }
                if tmavy {
                    SetBkColor(hdc, TMAVE_POZADIE);
                    STETEC_POZADIA.load(Ordering::Relaxed)
                } else {
                    SetBkColor(hdc, GetSysColor(COLOR_WINDOW));
                    GetSysColorBrush(COLOR_WINDOW)
                }
            }
        }
        WM_COMMAND => {
            let id = (wp & 0xFFFF) as i32;
            let kod = (wp >> 16) & 0xFFFF;
            match (id, kod) {
                (ID_VYBER, 0) => {
                    let (j, priecinok) = s_stavom(|s| {
                        (s.jazyk, crate::obraz_pouzivatela::priecinok_vyberu(s.obraz.as_deref()))
                    })
                    .unwrap_or_default();
                    let filter = format!(
                        "{}\0*.img;*.zip\0{}\0*.*\0\0",
                        tx(j, "okno.subor.obraz"),
                        tx(j, "okno.subor.vsetky")
                    );
                    if let Some(p) = vyber_subor(hwnd, &filter, tx(j, "okno.subor.nadpis_obraz"), priecinok) {
                        s_stavom(|s| {
                            nastav_obraz(s, Some(p));
                            nacitaj_disky(s);
                        });
                    }
                }
                (ID_ISO_VYBER, 0) => {
                    let (j, priecinok) =
                        s_stavom(|s| (s.jazyk, crate::obraz_pouzivatela::priecinok_vyberu(s.iso.as_deref())))
                            .unwrap_or_default();
                    let filter = format!(
                        "{}\0*.iso;*.img;*.zip;*.raw;*.bin\0{}\0*.*\0\0",
                        tx(j, "okno.subor.iso"),
                        tx(j, "okno.subor.vsetky")
                    );
                    if let Some(p) = vyber_subor(hwnd, &filter, tx(j, "okno.subor.nadpis_iso"), priecinok) {
                        s_stavom(|s| {
                            nastav_iso(s, Some(p));
                            nacitaj_disky(s);
                        });
                    }
                }
                (ID_ROZSIRENE, 0) => {
                    s_stavom(|s| {
                        let r = !s.rozsirene;
                        prepni_rezim(s, r);
                        nakresli_hlavicku_znova(s);
                    });
                }
                (ID_ULOHA, CBN_SELCHANGE) => {
                    s_stavom(|s| {
                        s.uloha = vyber_combo(s, ID_ULOHA).min(ULOHY.len() - 1);
                        obnov_texty(s);
                        rozloz(s);
                        nacitaj_disky(s);
                    });
                }
                (ID_OBNOV, 0) => {
                    s_stavom(nacitaj_disky);
                }
                // H97: jazyk okna (hlavička vpravo hore) – zapamätá sa
                (ID_JAZYK_OKNA, CBN_SELCHANGE) => {
                    s_stavom(|s| {
                        let j =
                            nk::Jazyk::VSETKY.get(vyber_combo(s, ID_JAZYK_OKNA)).copied().unwrap_or(s.jazyk);
                        zmen_jazyk(s, j);
                    });
                }
                // H370: IPTV na hlavnej záložke a na karte Setup – jedna hodnota, dve miesta
                (_, EN_CHANGE) if je_pole_iptv(id) => {
                    if !PROGRAM_PISE.load(Ordering::Relaxed) {
                        IPTV_ZMENENE.store(true, Ordering::Relaxed);
                    }
                    oznac_zmenu_setup(id);
                    zrkadli_iptv(hwnd, id);
                }
                // H372: zmena poľa karty Setup od používateľa (obraz u používateľa – prepíše len zmenené)
                (_, EN_CHANGE) if (ID_S_POLE..ID_S_POLE + nk::POLIA.len() as i32).contains(&id) => {
                    oznac_zmenu_setup(id);
                }
                // H339: obec pre počasie – ponuka podľa napísaného mena
                (ID_OBEC, EN_CHANGE) => {
                    s_stavom(obnov_ponuku_obci);
                }
                // jazyk ORCHIDEA OS na karte si používateľ vybral sám – zmena jazyka okna ho už neprepíše
                (ID_JAZYK, CBN_SELCHANGE) => {
                    s_stavom(|s| s.jazyk_karty_zmeneny = true);
                }
                // Enter na karte Setup nesmie spustiť zápis karty (skryté predvolené tlačidlo)
                (ID_ZAPIS, 0) if !s_stavom(|s| s.setup).unwrap_or(false) => klik_zapis(hwnd),
                (ID_HYBRID, 0) => klik_hybrid(hwnd),
                (ID_OBRAZY, 0) => klik_obrazy(hwnd),
                (ID_POUZIVATEL, 0) => klik_pouzivatel(hwnd),
                (ID_BEZ_IPTV, 0) => {
                    s_stavom(klik_bez_iptv);
                }
                (ID_S_ZAPAMATAJ, 0) => klik_zapamataj(hwnd),
                // H69: karta Setup
                (ID_S_KARTA | ID_S_SIET, 0) => {
                    s_stavom(|s| {
                        s.sposob_siet = id == ID_S_SIET;
                        obnov_setup(s);
                        rozloz(s);
                    });
                }
                (ID_S_SEKCIA, CBN_SELCHANGE) => {
                    s_stavom(|s| {
                        s.sekcia = vyber_combo(s, ID_S_SEKCIA).min(nk::SEKCIE.len() - 1);
                        obnov_setup(s);
                        rozloz(s);
                    });
                }
                (ID_S_UKAZ, 0) => {
                    s_stavom(ukaz_tajne);
                }
                (ID_S_HLADAJ, 0) => klik_hladaj(hwnd),
                (ID_S_NACITAJ, 0) => klik_nacitaj(hwnd),
                (ID_S_ULOZ, 0) => klik_uloz_setup(hwnd),
                _ => {}
            }
            0
        }
        WM_NOTIFY => {
            // SAFETY: lp ukazuje na hlavičku NMHDR (dokumentácia WM_NOTIFY), žije počas správy.
            let n = unsafe { &*(lp as *const NmHdr) };
            if n.id == ID_ZALOZKY as usize && n.kod == TCN_SELCHANGE {
                // SAFETY: náš prvok.
                let i = unsafe { SendMessageW(prvok(hwnd, ID_ZALOZKY), TCM_GETCURSEL, 0, 0) };
                s_stavom(|s| prepni_zalozku(s, i == 1));
            }
            0
        }
        WM_SIET => {
            siet_hotovo(hwnd);
            0
        }
        WM_OBRAZY => {
            obrazy_hotovo(hwnd);
            0
        }
        WM_POUZIVATEL => {
            pouzivatel_hotovo(hwnd);
            0
        }
        WM_SKUSKA_VOLBY => {
            skuska_volieb(hwnd);
            0
        }
        WM_DROPFILES => {
            let hdrop = wp as isize;
            let mut buf = vec![0u16; 1024];
            // SAFETY: hdrop pochádza zo správy WM_DROPFILES; buffer má udanú dĺžku; DragFinish ho uvoľní.
            let n = unsafe {
                let n = DragQueryFileW(hdrop, 0, buf.as_mut_ptr(), buf.len() as u32) as usize;
                DragFinish(hdrop);
                n
            };
            if n > 0 {
                let p = PathBuf::from(String::from_utf16_lossy(&buf[..n.min(buf.len())]));
                let iso = p
                    .extension()
                    .is_some_and(|e| !e.eq_ignore_ascii_case("img") && !e.eq_ignore_ascii_case("zip"));
                let meno = p.file_name().map_or(String::new(), |m| m.to_string_lossy().to_lowercase());
                s_stavom(|s| {
                    if s.pracuje {
                        return;
                    }
                    // obraz SKLENÍK do jednoduchého režimu, všetko ostatné (ISO …) do napálenia
                    // H182: aj obraz so S2 / bez S2 zo Zapisovača („ORCHIDEA … .img“ z priečinka OBRAZY)
                    // H389: aj do úlohy „Zapísať obraz ORCHIDEA OS – ďalšie voľby“ rozšíreného režimu
                    if !iso
                        && (meno.starts_with("sklenik") || meno.starts_with("orchidea"))
                        && (!s.rozsirene || s.uloha == U_ZAPIS)
                    {
                        nastav_obraz(s, Some(p));
                    } else {
                        if !s.rozsirene || s.uloha != U_NAPAL {
                            s.uloha = U_NAPAL;
                            // SAFETY: náš prvok.
                            unsafe { SendMessageW(prvok(s.hwnd, ID_ULOHA), CB_SETCURSEL, U_NAPAL, 0) };
                            if !s.rozsirene {
                                prepni_rezim(s, true);
                                nakresli_hlavicku_znova(s);
                            } else {
                                rozloz(s);
                            }
                        }
                        nastav_iso(s, Some(p));
                    }
                    nacitaj_disky(s);
                });
            }
            0
        }
        WM_DEVICECHANGE => {
            // karta pripojená alebo odpojená – zoznam sa obnoví o chvíľu (Windows ju ešte pripravuje)
            if wp == 0x8000 || wp == 0x8004 || wp == 0x7 {
                // SAFETY: časovač nášho okna.
                unsafe { SetTimer(hwnd, 1, 1200, std::ptr::null()) };
            }
            1
        }
        WM_TIMER if wp == CASOVAC_TOKENOV => {
            tokeny_po_zapise(hwnd);
            0
        }
        WM_TIMER => {
            // SAFETY: časovač nášho okna.
            unsafe { KillTimer(hwnd, wp) };
            s_stavom(|s| {
                if !s.pracuje {
                    // 14. 12.: po zápise Windows kartu znova rozpozná – výsledok (aj chyba) musí ostať čitateľný
                    let (stav, farba) = (
                        s.vysledok.then(|| text(prvok(s.hwnd, ID_STAV))),
                        FARBA_STAVU.load(Ordering::Relaxed),
                    );
                    nacitaj_disky(s);
                    if let Some(t) = stav {
                        FARBA_STAVU.store(farba, Ordering::Relaxed);
                        nastav_text(prvok(s.hwnd, ID_STAV), &t);
                    }
                }
            });
            0
        }
        WM_PRIEBEH => {
            let t = TEXT_PRIEBEHU.lock().map(|g| g.clone()).unwrap_or_default();
            s_stavom(|s| {
                // SAFETY: náš ukazovateľ priebehu.
                unsafe { SendMessageW(prvok(s.hwnd, ID_PRIEBEH), PBM_SETPOS, wp, 0) };
                nastav_text(prvok(s.hwnd, ID_STAV), &t);
            });
            0
        }
        WM_HOTOVO => {
            hotovo(hwnd);
            0
        }
        WM_SKUSKA => {
            // skúška v CI: vyplní obraz, kartu a meno a stlačí Zapísať
            let ok = s_stavom(|s| {
                let Some(k) = &s.skuska else { return false };
                let (obraz, disk, meno, rozsirena) =
                    (k.obraz.clone(), k.disk, k.meno.clone(), k.rozsirena.clone());
                if let Some((uloha, param)) = rozsirena {
                    prepni_rezim(s, true);
                    s.uloha = uloha;
                    // SAFETY: naše prvky.
                    unsafe { SendMessageW(prvok(s.hwnd, ID_ULOHA), CB_SETCURSEL, uloha, 0) };
                    obnov_texty(s);
                    rozloz(s);
                    match uloha {
                        U_NAPAL => nastav_iso(s, Some(PathBuf::from(&param))),
                        U_FORMAT => {
                            let (sys, menovka) = param.split_once(':').unwrap_or((&param, ""));
                            let i = System::z_textu(sys)
                                .and_then(|x| crate::formatuj::PONUKA.iter().position(|&y| y == x))
                                .unwrap_or(0);
                            // SAFETY: naše prvky.
                            unsafe { SendMessageW(prvok(s.hwnd, ID_SYSTEM), CB_SETCURSEL, i, 0) };
                            nastav_text(prvok(s.hwnd, ID_MENOVKA), menovka);
                        }
                        _ => {}
                    }
                    if let Some(r) = &s.rozbor {
                        println!("okno: rozbor – {}", r.suhrn().replace('\n', " | "));
                    }
                } else {
                    nastav_obraz(s, Some(PathBuf::from(obraz)));
                }
                nacitaj_disky(s);
                println!(
                    "okno: v zozname kariet {} položka(y): {:?}",
                    s.disky.len(),
                    s.disky.iter().map(|d| popis_disku(s.jazyk, d)).collect::<Vec<_>>()
                );
                let Some(i) = s.disky.iter().position(|d| d.cislo == disk) else { return false };
                // SAFETY: naše prvky.
                unsafe { SendMessageW(prvok(s.hwnd, ID_KARTA), CB_SETCURSEL, i, 0) };
                if !s.rozsirene {
                    nastav_text(prvok(s.hwnd, ID_MENO), &meno);
                }
                true
            })
            .unwrap_or(false);
            if ok {
                klik_zapis(hwnd);
            } else {
                println!("okno: ❌ skúšobný disk nie je v zozname");
                // SAFETY: koniec skúšky.
                unsafe { PostQuitMessage(1) };
            }
            0
        }
        WM_DPICHANGED => {
            // SAFETY: lp ukazuje na navrhnutý obdĺžnik okna (dokumentácia WM_DPICHANGED).
            unsafe {
                let r = &*(lp as *const Rect);
                SetWindowPos(hwnd, 0, r.l, r.t, r.r - r.l, r.b - r.t, 0x4 | 0x10);
            }
            s_stavom(|s| {
                s.dpi = (wp & 0xFFFF) as u32;
                rozloz(s);
            });
            0
        }
        WM_CLOSE => {
            let (pracuje, j) = s_stavom(|s| (s.pracuje, s.jazyk)).unwrap_or((false, nk::Jazyk::En));
            if pracuje {
                if sprava(hwnd, tx(j, "okno.zavriet_pocas_zapisu"), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2)
                    == 6
                {
                    s_stavom(|s| {
                        s.zavriet = true;
                        s.zrus.store(true, Ordering::Relaxed);
                    });
                }
            } else {
                // SAFETY: naše okno.
                unsafe { DestroyWindow(hwnd) };
            }
            0
        }
        WM_DESTROY => {
            // SAFETY: koniec slučky správ.
            unsafe { PostQuitMessage(0) };
            0
        }
        // SAFETY: ostatné správy spracuje Windows.
        _ => unsafe { DefWindowProcW(hwnd, m, wp, lp) },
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

/// Otvorí okno SADIČA a vráti sa až po jeho zatvorení (návratový kód programu).
pub fn spusti(dovol_virtualny: bool) -> i32 {
    let skuska = std::env::var("SADIC_SKUSKA_OKNA")
        .ok()
        .and_then(|v| {
            let c: Vec<&str> = v.split('|').collect();
            (c.len() == 3).then(|| Skuska {
                obraz: c[0].into(),
                disk: c[1].parse().unwrap_or(u32::MAX),
                meno: c[2].into(),
                rozsirena: None,
            })
        })
        .or_else(|| {
            // rozšírená skúška: „napal|disk|cesta.iso“, „formatuj|disk|exfat:MENOVKA“, „kontrola|disk|“
            let v = std::env::var("SADIC_SKUSKA_ROZSIRENE").ok()?;
            let c: Vec<&str> = v.splitn(3, '|').collect();
            let uloha = match *c.first()? {
                "napal" => U_NAPAL,
                "formatuj" => U_FORMAT,
                _ => U_KONTROLA,
            };
            Some(Skuska {
                obraz: String::new(),
                disk: c.get(1)?.parse().unwrap_or(u32::MAX),
                meno: String::new(),
                rozsirena: Some((uloha, c.get(2).unwrap_or(&"").to_string())),
            })
        });
    // H389: skúška okna „Pre používateľa“ v CI – okno sa otvorí a samo potvrdí
    let skuska_volby = std::env::var_os("SADIC_SKUSKA_VOLBY").is_some();
    // SAFETY: obyčajné volania Win32 pri štarte; štruktúry žijú počas volaní.
    unsafe {
        // spustené dvojklikom: konzolové okno, ktoré Windows otvorilo len pre nás, zatvoríme
        let mut procesy = [0u32; 2];
        if skuska.is_none() && !skuska_volby && GetConsoleProcessList(procesy.as_mut_ptr(), 2) == 1 {
            FreeConsole();
        }
        SetProcessDpiAwarenessContext(-4);
        InitCommonControlsEx(&InitCommonControls { velkost: 8, triedy: 0x20 | 0x4000 | 0xFF });
        let inst = GetModuleHandleW(std::ptr::null());
        let trieda = w("SadicOkno");
        let wc = WndClassExW {
            cb_size: std::mem::size_of::<WndClassExW>() as u32,
            styl: 0,
            proc_: Some(okno_proc),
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
        RegisterClassExW(&wc);
        let dpi = GetDpiForSystem().max(96);
        let styl = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        let mut r = Rect { l: 0, t: 0, r: skaluj(SIRKA, dpi), b: skaluj(VYSKA, dpi) };
        AdjustWindowRectExForDpi(&mut r, styl, 0, WS_EX_CONTROLPARENT, dpi);
        let nazov = w(tx(texty::jazyk_okna(), "okno.titulok"));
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
            let j = texty::jazyk_okna();
            eprintln!("{}: {}", tx(j, "okno.nazov"), tx(j, "okno.nevytvorene"));
            return 1;
        }
        let dpi = GetDpiForWindow(hwnd).max(96);
        // H97: jazyk okna – uložená voľba, inak jazyk Windows; texty prvkov nastaví `nastav_texty_jazyka`
        let j = texty::jazyk_okna();
        for id in [201, 202, 203, 211, 212, 213, 214, 215, 216, 217, 218, 219] {
            prvok_novy(hwnd, "STATIC", "", SS_NOPREFIX, 0, id);
        }
        prvok_novy(hwnd, "STATIC", "", SS_NOPREFIX | SS_PATHELLIPSIS, 0, ID_OBRAZ);
        prvok_novy(hwnd, "BUTTON", "", WS_TABSTOP, 0, ID_VYBER);
        prvok_novy(hwnd, "COMBOBOX", "", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST, 0, ID_KARTA);
        prvok_novy(hwnd, "BUTTON", "", WS_TABSTOP, 0, ID_OBNOV);
        // H389: poradie tabulátora ako na obrazovke – hlavná záložka (jazyk, S3, IPTV, obec), potom voľby zápisu
        // rozšíreného režimu (meno, Wi-Fi, server zberača, 1 GiB, zachovať); skryté prvky tabulátor preskočí
        let jazyk = prvok_novy(hwnd, "COMBOBOX", "", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST, 0, ID_JAZYK);
        for (nazov, _) in JAZYKY {
            let t = w(nazov);
            SendMessageW(jazyk, CB_ADDSTRING, 0, t.as_ptr() as isize);
        }
        // jazyk ORCHIDEA OS na karte: predvolený podľa jazyka okna
        SendMessageW(jazyk, CB_SETCURSEL, jazyk_karty(j), 0);
        // H339: adresa servera S3 (najviac ako krabička), obec pre počasie a ponuka obcí (poradie tabulátora)
        let e = prvok_novy(hwnd, "EDIT", "", WS_TABSTOP | ES_AUTOHSCROLL, WS_EX_CLIENTEDGE, ID_S3);
        SendMessageW(e, EM_LIMITTEXT, kl::NAJDLHSIA_ADRESA_S3, 0);
        // H370: IPTV za S3 (poradie tabulátora ako na obrazovke); heslo skryté ako na karte Setup
        for (id, heslo) in [(ID_IPTV_ADRESA, false), (ID_IPTV_MENO, false), (ID_IPTV_HESLO, true)] {
            let e = prvok_novy(
                hwnd,
                "EDIT",
                "",
                WS_TABSTOP | ES_AUTOHSCROLL | if heslo { ES_PASSWORD } else { 0 },
                WS_EX_CLIENTEDGE,
                id,
            );
            SendMessageW(e, EM_LIMITTEXT, 2000, 0);
        }
        let e = prvok_novy(hwnd, "EDIT", "", WS_TABSTOP | ES_AUTOHSCROLL, WS_EX_CLIENTEDGE, ID_OBEC);
        SendMessageW(e, EM_LIMITTEXT, 100, 0);
        prvok_novy(hwnd, "COMBOBOX", "", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST, 0, ID_OBEC_VYBER);
        for (id, heslo) in [(ID_MENO, false), (ID_WIFI, false), (ID_HESLO, true)] {
            let e = prvok_novy(
                hwnd,
                "EDIT",
                "",
                WS_TABSTOP | ES_AUTOHSCROLL | if heslo { ES_PASSWORD } else { 0 },
                WS_EX_CLIENTEDGE,
                id,
            );
            SendMessageW(e, EM_LIMITTEXT, if id == ID_HESLO { 63 } else { 32 }, 0);
        }
        prvok_novy(hwnd, "BUTTON", "", WS_TABSTOP | BS_AUTOCHECKBOX, 0, ID_ZBERAC);
        // H457: „Bez IPTV“ – predvolene nie
        prvok_novy(hwnd, "BUTTON", "", WS_TABSTOP | BS_AUTOCHECKBOX, 0, ID_BEZ_IPTV);
        // H263: záložné rozloženie 1 GiB – predvolene nie; zachovať nastavenia – predvolene áno
        prvok_novy(hwnd, "BUTTON", "", WS_TABSTOP | BS_AUTOCHECKBOX, 0, ID_PRVY_1GIB);
        let zachovat = prvok_novy(hwnd, "BUTTON", "", WS_TABSTOP | BS_AUTOCHECKBOX, 0, ID_ZACHOVAT);
        SendMessageW(zachovat, BM_SETCHECK, 1, 0);
        prvok_novy(hwnd, "BUTTON", "", WS_TABSTOP | BS_DEFPUSHBUTTON, 0, ID_ZAPIS);
        prvok_novy(hwnd, "BUTTON", "", WS_TABSTOP, 0, ID_POUZIVATEL);
        prvok_novy(hwnd, "BUTTON", "", WS_TABSTOP, 0, ID_HYBRID);
        prvok_novy(hwnd, "BUTTON", "", WS_TABSTOP, 0, ID_OBRAZY);
        prvok_novy(hwnd, "BUTTON", "", WS_TABSTOP, 0, ID_ROZSIRENE);
        let pb = prvok_novy(hwnd, "msctls_progress32", "", 0, 0, ID_PRIEBEH);
        SendMessageW(pb, PBM_SETRANGE32, 0, 1000);
        prvok_novy(hwnd, "STATIC", "", SS_NOPREFIX, 0, ID_STAV);
        prvok_novy(hwnd, "STATIC", "", SS_NOPREFIX, 0, ID_PATA);
        // rozšírený režim (skrytý, kým sa neprepne)
        for id in [301, 302, 303, 304, 311, 312, 313] {
            prvok_novy(hwnd, "STATIC", "", SS_NOPREFIX, 0, id);
        }
        prvok_novy(hwnd, "COMBOBOX", "", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST, 0, ID_ULOHA);
        prvok_novy(hwnd, "STATIC", "", SS_NOPREFIX | SS_PATHELLIPSIS, 0, ID_ISO);
        prvok_novy(hwnd, "BUTTON", "", WS_TABSTOP, 0, ID_ISO_VYBER);
        prvok_novy(hwnd, "STATIC", "", SS_NOPREFIX, 0, ID_ROZBOR);
        prvok_novy(hwnd, "COMBOBOX", "", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST, 0, ID_SYSTEM);
        prvok_novy(hwnd, "COMBOBOX", "", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST, 0, ID_SCHEMA);
        let m = prvok_novy(hwnd, "EDIT", "", WS_TABSTOP | ES_AUTOHSCROLL, WS_EX_CLIENTEDGE, ID_MENOVKA);
        SendMessageW(m, EM_LIMITTEXT, 11, 0);
        let u = prvok_novy(hwnd, "BUTTON", "", WS_TABSTOP | BS_AUTOCHECKBOX, 0, ID_UPLNE);
        SendMessageW(u, BM_SETCHECK, 0, 0);
        let k = prvok_novy(hwnd, "EDIT", "", WS_TABSTOP | ES_AUTOHSCROLL, WS_EX_CLIENTEDGE, ID_SUCET);
        SendMessageW(k, EM_LIMITTEXT, 200, 0);
        // H69: záložky a karta „Nastavenie krabičky (Setup)“ (skrytá, kým sa nevyberie)
        let z = prvok_novy(hwnd, "SysTabControl32", "", WS_TABSTOP | WS_CLIPSIBLINGS, 0, ID_ZALOZKY);
        for i in 0..2 {
            let mut t = w("");
            let polozka = TcItemW {
                maska: 1,
                stav: 0,
                maska_stavu: 0,
                text: t.as_mut_ptr(),
                max_text: 0,
                obrazok: -1,
                param: 0,
            };
            SendMessageW(z, TCM_INSERTITEMW, i, &polozka as *const TcItemW as isize);
        }
        // H97: výber jazyka okna v hlavičke (mená jazykov v nich samých)
        let vj =
            prvok_novy(hwnd, "COMBOBOX", "", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST, 0, ID_JAZYK_OKNA);
        for x in nk::Jazyk::VSETKY {
            let t = w(x.nazov());
            SendMessageW(vj, CB_ADDSTRING, 0, t.as_ptr() as isize);
        }
        SendMessageW(vj, CB_SETCURSEL, nk::Jazyk::VSETKY.iter().position(|&x| x == j).unwrap_or(0), 0);
        for id in [421, 422, 423] {
            prvok_novy(hwnd, "STATIC", "", SS_NOPREFIX, 0, id);
        }
        prvok_novy(hwnd, "BUTTON", "", WS_TABSTOP | WS_GROUP | BS_AUTORADIOBUTTON, 0, ID_S_KARTA);
        prvok_novy(hwnd, "BUTTON", "", BS_AUTORADIOBUTTON, 0, ID_S_SIET);
        prvok_novy(
            hwnd,
            "COMBOBOX",
            "",
            WS_TABSTOP | WS_GROUP | WS_VSCROLL | CBS_DROPDOWN | CBS_AUTOHSCROLL,
            0,
            ID_S_KRABICKY,
        );
        prvok_novy(hwnd, "BUTTON", "", WS_TABSTOP, 0, ID_S_HLADAJ);
        let kod = prvok_novy(hwnd, "EDIT", "", WS_TABSTOP | ES_AUTOHSCROLL, WS_EX_CLIENTEDGE, ID_S_KOD);
        SendMessageW(kod, EM_LIMITTEXT, 7, 0);
        prvok_novy(hwnd, "BUTTON", "", WS_TABSTOP, 0, ID_S_NACITAJ);
        prvok_novy(hwnd, "STATIC", "", SS_NOPREFIX, 0, ID_S_INFO);
        prvok_novy(hwnd, "COMBOBOX", "", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST, 0, ID_S_SEKCIA);
        prvok_novy(hwnd, "STATIC", "", SS_NOPREFIX, 0, ID_S_POPIS);
        for (i, p) in nk::POLIA.iter().enumerate() {
            prvok_novy(hwnd, "STATIC", "", SS_NOPREFIX, 0, ID_S_MENO_POLA + i as i32);
            let e = prvok_novy(
                hwnd,
                "EDIT",
                "",
                WS_TABSTOP | ES_AUTOHSCROLL | if p.tajne { ES_PASSWORD } else { 0 },
                WS_EX_CLIENTEDGE,
                ID_S_POLE + i as i32,
            );
            let limit = match p.id {
                "wifi" => 32,
                "wifi_heslo" => 63,
                _ => 2000,
            };
            SendMessageW(e, EM_LIMITTEXT, limit, 0);
        }
        prvok_novy(hwnd, "BUTTON", "", WS_TABSTOP | BS_AUTOCHECKBOX, 0, ID_S_UKAZ);
        prvok_novy(hwnd, "BUTTON", "", WS_TABSTOP, 0, ID_S_ULOZ);
        prvok_novy(hwnd, "BUTTON", "", WS_TABSTOP | BS_AUTOCHECKBOX, 0, ID_S_ZAPAMATAJ);
        prvok_novy(hwnd, "STATIC", "", SS_NOPREFIX, 0, ID_S_STAV);
        if tmavy_rezim() {
            zapni_tmavy_rezim(hwnd);
        }
        DragAcceptFiles(hwnd, 1);

        STAV.with(|s| {
            *s.borrow_mut() = Some(Stav {
                hwnd,
                dpi,
                pismo: Pismo::stonka(),
                hlavicka: None,
                fonty: Vec::new(),
                obraz: None,
                disky: Vec::new(),
                pracuje: false,
                vysledok: false,
                zrus: Arc::new(AtomicBool::new(false)),
                zavriet: false,
                dovol_virtualny,
                skuska,
                rozsirene: false,
                // H389: „Rozšírené…“ otvorí najprv ďalšie voľby zápisu (meno, Wi-Fi, server zberača …)
                uloha: U_ZAPIS,
                iso: None,
                rozbor: None,
                druh_prace: 0,
                setup: false,
                sposob_siet: false,
                sekcia: 0,
                jazyk: j,
                krabicky: Vec::new(),
                formular: None,
                siet_bezi: false,
                meno_sluzby: None,
                tokeny_po_zapise: 0,
                jazyk_karty_zmeneny: false,
                obce_ponuka: Vec::new(),
                z_obrazu: None,
                iptv_predvyplnene: false,
                predosly: None,
                bez_iptv: false,
                iptv_pred_bez: None,
                // H389: predvolené voľby „Pre používateľa“ – opýtať sa na hlásenia (áno), pribaliť údaje (áno)
                hlasenia: true,
                pribalit: true,
                skuska_volby,
            })
        });
        nastav_jazyk_priebehu(j);
        s_stavom(|s| {
            nastav_texty_jazyka(s);
            obnov_texty(s);
            nastav_iso(s, None);
            obnov_setup(s);
            rozloz(s);
            nastav_obraz(s, najdi_obraz());
            nacitaj_disky(s);
        });
        // H182: nastavenia krabičky zapamätané na tomto PC do karty Setup
        nacitaj_zapamatane(hwnd);
        ShowWindow(hwnd, 5);
        UpdateWindow(hwnd);
        if s_stavom(|s| s.skuska.is_some()).unwrap_or(false) {
            PostMessageW(hwnd, WM_SKUSKA, 0, 0);
        }
        // H389: skúška okna „Pre používateľa“ (CI) – otvorí ho cez tlačidlo, bez obrazu sa nič nepripraví
        if skuska_volby {
            PostMessageW(hwnd, WM_SKUSKA_VOLBY, 0, 0);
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
                && let Some(s) = s.take()
            {
                for f in s.fonty {
                    DeleteObject(f);
                }
            }
        });
        kod
    }
}
