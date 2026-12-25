//! **H390 – okno programu ORCHIDEA Zápis obrazu** (Windows 10 a 11): 1 Obraz (Vybrať… alebo pretiahnuť myšou),
//! 2 USB kľúč alebo SD karta (zoznam len vymeniteľných diskov, Obnoviť), jedno veľké tlačidlo **Zapísať**, priebeh
//! a stav. Žiadne iné voľby – obraz sa zapíše presne tak, ako je ([`crate::zapis_obrazu`]).
//!
//! Zápis beží vo vlastnom vlákne cez to isté jadro ako Zapisovač (`platforma::vykonaj_presne`). Kontroly obrazu
//! a kľúča (veľkosť, 2. oddiel) prebehnú **pred** otázkou: jadro sa okna opýta synchrónne ([`WM_POTVRD`]) až vtedy,
//! keď sa naozaj dá zapisovať – človek nepotvrdí zmazanie kľúča, ktorý by potom aj tak bol malý.
//!
//! Väzby na user32, gdi32, comctl32, comdlg32 a shell32 sú vlastné (ako v okne Zapisovača – len to, čo toto okno
//! potrebuje); hlavička je nakreslená vlastným písmom STONKA. Jazyk okna podľa Windows (čeština, slovenčina,
//! angličtina).

#![allow(unsafe_code)]

use crate::Faza;
use crate::disk::InfoDisku;
use crate::platforma;
use crate::texty::{self, Jazyk};
use crate::zapis_obrazu::{self as zo, t, ts};
use orchidea_pismo::{Pismo, Platno};
use std::cell::RefCell;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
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
const WS_EX_CONTROLPARENT: u32 = 0x1_0000;
const CBS_DROPDOWNLIST: u32 = 0x3;
const BS_DEFPUSHBUTTON: u32 = 0x1;
const SS_NOPREFIX: u32 = 0x80;
const SS_PATHELLIPSIS: u32 = 0x8000;
const CW_USEDEFAULT: i32 = 0x8000_0000u32 as i32;
const WM_DESTROY: u32 = 0x2;
const WM_PAINT: u32 = 0xF;
const WM_CLOSE: u32 = 0x10;
const WM_SETFONT: u32 = 0x30;
const WM_COMMAND: u32 = 0x111;
const WM_TIMER: u32 = 0x113;
const WM_CTLCOLORSTATIC: u32 = 0x138;
const WM_DEVICECHANGE: u32 = 0x219;
const WM_DPICHANGED: u32 = 0x2E0;
const WM_DROPFILES: u32 = 0x233;
const WM_APP: u32 = 0x8000;
/// Priebeh z vlákna zápisu (wparam = promile).
const WM_PRIEBEH: u32 = WM_APP + 1;
/// Práca dobehla ([`VYSLEDOK`]).
const WM_HOTOVO: u32 = WM_APP + 2;
/// Skúška v CI: vyplní obraz a kľúč a stlačí Zapísať.
const WM_SKUSKA: u32 = WM_APP + 3;
/// Otázka jadra (vlákno zápisu, `SendMessageW` – synchrónne): lparam = `*const InfoDisku`; 1 = zapísať.
const WM_POTVRD: u32 = WM_APP + 4;
const CB_ADDSTRING: u32 = 0x143;
const CB_GETCURSEL: u32 = 0x147;
const CB_RESETCONTENT: u32 = 0x14B;
const CB_SETCURSEL: u32 = 0x14E;
const CBN_SELCHANGE: usize = 1;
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
const IDOK: i32 = 1;
const IDYES: i32 = 6;

// prvky okna
const ID_KROK_OBRAZ: i32 = 201;
const ID_OBRAZ: i32 = 202;
const ID_VYBER: i32 = 203;
const ID_OBRAZ_INFO: i32 = 204;
const ID_KROK_KLUC: i32 = 205;
const ID_KLUC: i32 = 206;
const ID_OBNOV: i32 = 207;
const ID_ZAPIS: i32 = 208;
const ID_PRIEBEH: i32 = 209;
const ID_STAV: i32 = 210;

/// Rozmery okna a hlavičky pri 96 DPI.
const SIRKA: i32 = 600;
const VYSKA: i32 = 440;
const HLAVICKA: i32 = 92;

/// Farby textu (COLORREF 0x00BBGGRR) – rovnaké ako v okne Zapisovača.
const FARBA_BEZNA: u32 = 0x0030_3030;
const FARBA_RADA: u32 = 0x0050_6070;
const FARBA_OK: u32 = 0x0028_8A2E;
const FARBA_CHYBA: u32 = 0x0020_20C8;

/// Rozloženie prvkov (id, x, y, šírka, výška) pri 96 DPI.
const ROZLOZENIE: [(i32, i32, i32, i32, i32); 10] = [
    (ID_KROK_OBRAZ, 24, 108, 552, 22),
    (ID_OBRAZ, 24, 138, 428, 22),
    (ID_VYBER, 464, 132, 112, 32),
    (ID_OBRAZ_INFO, 24, 168, 552, 20),
    (ID_KROK_KLUC, 24, 204, 552, 22),
    (ID_KLUC, 24, 234, 428, 300),
    (ID_OBNOV, 464, 232, 112, 32),
    (ID_ZAPIS, 24, 284, 552, 46),
    (ID_PRIEBEH, 24, 344, 552, 18),
    (ID_STAV, 24, 372, 552, 60),
];

/// Ako sa práca vo vlákne skončila.
enum Koniec {
    /// Zapísané a overené – odtlačok BLAKE3.
    Hotovo(String),
    /// Text chyby jadra.
    Chyba(String),
    /// Človek otázku pred zápisom nepotvrdil – nič sa nezačalo.
    Nepotvrdene,
}

struct Stav {
    hwnd: Hwnd,
    dpi: u32,
    jazyk: Jazyk,
    pismo: Pismo,
    hlavicka: Option<Platno>,
    fonty: Vec<isize>,
    obraz: Option<PathBuf>,
    rozbor: Option<Result<zo::Obraz, zo::ChybaObrazu>>,
    disky: Vec<InfoDisku>,
    /// **H418:** písmená jednotiek podľa čísla disku (popis v zozname a v potvrdení).
    pismena: std::collections::BTreeMap<u32, Vec<char>>,
    /// **H418:** disk, ktorý človek v zozname sám vybral (po obnovení zoznamu ostane, len ak je to ten istý disk).
    vybral_clovek: Option<InfoDisku>,
    /// **H418:** prečo sa nič neponúka (systémový disk sa nedá zistiť) – kľúč textu.
    chyba_diskov: Option<&'static str>,
    pracuje: bool,
    /// Na obrazovke je výsledok zápisu – po opätovnom rozpoznaní kľúča Windowsom ostane čitateľný.
    vysledok: bool,
    zrus: Arc<AtomicBool>,
    zavriet: bool,
    dovol_virtualny: bool,
    /// Skúška v CI: obraz a číslo disku (`ZAPIS_SKUSKA_OKNA=obraz|disk`).
    skuska: Option<(String, u32)>,
}

thread_local! {
    static STAV: RefCell<Option<Stav>> = const { RefCell::new(None) };
}

static VYSLEDOK: Mutex<Option<Koniec>> = Mutex::new(None);
static TEXT_PRIEBEHU: Mutex<String> = Mutex::new(String::new());
/// Farby textu stavu a riadku pod obrazom – čítajú sa pri kreslení prvku bez požičania stavu okna.
static FARBA_STAVU: AtomicU32 = AtomicU32::new(FARBA_BEZNA);
static FARBA_INFO: AtomicU32 = AtomicU32::new(FARBA_RADA);

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn s_stavom<T>(f: impl FnOnce(&mut Stav) -> T) -> Option<T> {
    STAV.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(f)))
}

fn prvok(hwnd: Hwnd, id: i32) -> Hwnd {
    // SAFETY: obyčajné volanie Win32 s platným oknom.
    unsafe { GetDlgItem(hwnd, id) }
}

fn nastav_text(h: Hwnd, text: &str) {
    let t = w(text);
    // SAFETY: t je reťazec ukončený nulou, žije počas volania.
    unsafe { SetWindowTextW(h, t.as_ptr()) };
}

/// Správa (modálna) – stav okna sa počas nej nepožičiava.
fn sprava(hwnd: Hwnd, j: Jazyk, text: &str, typ: u32) -> i32 {
    let (obsah, nadpis) = (w(text), w(t(j, "zapis.nazov")));
    // SAFETY: reťazce sú ukončené nulou a žijú počas modálneho okna.
    unsafe { MessageBoxW(hwnd, obsah.as_ptr(), nadpis.as_ptr(), typ) }
}

fn skaluj(v: i32, dpi: u32) -> i32 {
    (v as i64 * dpi as i64 / 96) as i32
}

fn stav(s: &Stav, text: &str, farba: u32) {
    FARBA_STAVU.store(farba, Ordering::Relaxed);
    nastav_text(prvok(s.hwnd, ID_STAV), text);
}

fn nakresli_hlavicku(s: &mut Stav, sirka: i32) {
    let v = skaluj(HLAVICKA, s.dpi);
    let k = s.dpi as f32 / 96.0;
    let mut p = Platno::nove(sirka.max(1) as usize, v.max(1) as usize, 0x0F1C15);
    p.text(&s.pismo, t(s.jazyk, "zapis.nazov"), 24.0 * k, 48.0 * k, 28.0 * k, 3.6 * k, 0x6FD08C);
    p.text(&s.pismo, t(s.jazyk, "zapis.podtitul"), 24.0 * k, 75.0 * k, 12.5 * k, 1.5 * k, 0xE8F0EA);
    s.hlavicka = Some(p);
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
    s.fonty = vec![font(15, 400), font(16, 600), font(19, 600), font(14, 400)];
}

fn rozloz(s: &mut Stav) {
    vytvor_fonty(s);
    for (id, x, y, sirka, vyska) in ROZLOZENIE {
        let h = prvok(s.hwnd, id);
        let font = match id {
            ID_KROK_OBRAZ | ID_KROK_KLUC => s.fonty[1],
            ID_ZAPIS => s.fonty[2],
            ID_OBRAZ_INFO | ID_STAV => s.fonty[3],
            _ => s.fonty[0],
        };
        let d = s.dpi;
        // SAFETY: platné okná; písmo žije, kým ho nenahradíme.
        unsafe {
            MoveWindow(h, skaluj(x, d), skaluj(y, d), skaluj(sirka, d), skaluj(vyska, d), 1);
            SendMessageW(h, WM_SETFONT, font as usize, 1);
        }
    }
    let mut r = Rect::default();
    // SAFETY: platné okno a štruktúra.
    unsafe { GetClientRect(s.hwnd, &mut r) };
    nakresli_hlavicku(s, r.r - r.l);
    // SAFETY: platné okno.
    unsafe { InvalidateRect(s.hwnd, std::ptr::null(), 1) };
}

/// Stav pod tlačidlom, keď sa nepracuje: čo treba urobiť ďalej.
fn stav_pripravy(s: &Stav) {
    let j = s.jazyk;
    if !matches!(s.rozbor, Some(Ok(_))) {
        stav(s, t(j, "zapis.stav.vyberte_obraz"), FARBA_RADA);
    } else if let Some(k) = s.chyba_diskov {
        stav(s, t(j, k), FARBA_CHYBA);
    } else if s.disky.is_empty() {
        stav(s, t(j, "zapis.stav.vlozte"), FARBA_RADA);
    } else if vybrany_disk(s).is_none() {
        stav(s, t(j, "zapis.stav.vyberte_kluc"), FARBA_RADA);
    } else {
        stav(s, t(j, "zapis.stav.pripravene"), FARBA_BEZNA);
    }
}

/// **H418:** zoznam diskov podľa [`zo::ponuka`]: poistky Zapisovača a navyše žiadny veľký pevný USB disk; ak sa
/// systémový disk nedá zistiť, nič; pri viacerých diskoch nič predvybraté (vyberie človek); písmená jednotiek.
fn nacitaj_disky(s: &mut Stav) {
    let zoznam = prvok(s.hwnd, ID_KLUC);
    let zisteny = crate::windows::systemovy_disk_zisteny();
    let p = zo::ponuka(crate::windows::disky(), zisteny, s.dovol_virtualny, s.vybral_clovek.as_ref());
    s.pismena = if p.disky.is_empty() { Default::default() } else { crate::windows::pismena_diskov() };
    s.disky = p.disky;
    s.chyba_diskov = p.chyba;
    if p.vyber.is_none() {
        // výber človeka už neplatí (disk vytiahnutý alebo vymenený)
        s.vybral_clovek = None;
    }
    // SAFETY: zoznam je náš prvok; reťazce žijú počas volania.
    unsafe {
        SendMessageW(zoznam, CB_RESETCONTENT, 0, 0);
        for d in &s.disky {
            let pismena = s.pismena.get(&d.cislo).map_or(&[][..], Vec::as_slice);
            let t = w(&zo::riadok_zoznamu(s.jazyk, d, pismena));
            SendMessageW(zoznam, CB_ADDSTRING, 0, t.as_ptr() as isize);
        }
        // -1 = nič vybraté
        SendMessageW(zoznam, CB_SETCURSEL, p.vyber.unwrap_or(usize::MAX), 0);
    }
    if !s.pracuje && !s.vysledok {
        stav_pripravy(s);
    }
}

fn vybrany_disk(s: &Stav) -> Option<InfoDisku> {
    // SAFETY: zoznam je náš prvok.
    let i = unsafe { SendMessageW(prvok(s.hwnd, ID_KLUC), CB_GETCURSEL, 0, 0) };
    if i < 0 {
        return None;
    }
    s.disky.get(i as usize).cloned()
}

fn nastav_obraz(s: &mut Stav, p: Option<PathBuf>) {
    s.rozbor = p.as_deref().map(zo::rozober);
    s.obraz = p;
    s.vysledok = false;
    let j = s.jazyk;
    let cesta = s.obraz.as_ref().map_or(t(j, "zapis.ziadny_obraz").to_string(), |p| p.display().to_string());
    nastav_text(prvok(s.hwnd, ID_OBRAZ), &cesta);
    let (info, farba) = match &s.rozbor {
        Some(r) => (zo::popis_obrazu(j, r), if r.is_ok() { FARBA_OK } else { FARBA_CHYBA }),
        None => (String::new(), FARBA_RADA),
    };
    FARBA_INFO.store(farba, Ordering::Relaxed);
    nastav_text(prvok(s.hwnd, ID_OBRAZ_INFO), &info);
    if !s.pracuje {
        stav_pripravy(s);
    }
}

fn vyber_subor(hwnd: Hwnd, j: Jazyk, priecinok: Option<PathBuf>) -> Option<PathBuf> {
    let mut buf = vec![0u16; 1024];
    let filter =
        format!("{}\0*.img;*.zip\0{}\0*.*\0\0", t(j, "zapis.subor.obraz"), t(j, "zapis.subor.vsetky"));
    let filter: Vec<u16> = filter.encode_utf16().collect();
    let nadpis = w(t(j, "zapis.subor.nadpis"));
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
        // OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_HIDEREADONLY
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
    for id in [ID_VYBER, ID_KLUC, ID_OBNOV] {
        // SAFETY: naše prvky.
        unsafe { EnableWindow(prvok(s.hwnd, id), (!pracuje) as i32) };
    }
    let k = if pracuje { "zapis.zrusit" } else { "zapis.zapisat" };
    nastav_text(prvok(s.hwnd, ID_ZAPIS), t(s.jazyk, k));
}

fn cas(sekundy: f64) -> String {
    let s = sekundy.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

fn text_fazy(j: Jazyk, f: Faza) -> &'static str {
    t(
        j,
        match f {
            Faza::Rozbalenie => "zapis.faza.priprava",
            Faza::Zapis | Faza::Citanie => "zapis.faza.zapis",
            Faza::Overenie => "zapis.faza.overenie",
            Faza::Kopirovanie => "zapis.faza.kopirovanie",
            _ => "zapis.faza.ina",
        },
    )
}

/// Zápis vo vlákne: jadro Zapisovača bez úprav obrazu; otázka pred zápisom cez [`WM_POTVRD`].
fn spusti_pracu(
    hwnd: Hwnd,
    j: Jazyk,
    obraz: String,
    disk: InfoDisku,
    dovol_virtualny: bool,
    zrus: Arc<AtomicBool>,
) {
    zrus.store(false, Ordering::Relaxed);
    std::thread::spawn(move || {
        let mut nepotvrdene = false;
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
                Faza::Overenie => 600 + (podiel * 350.0) as i64,
                Faza::Kopirovanie => 950 + (podiel * 50.0) as i64,
                _ => (podiel * 1000.0) as i64,
            };
            if f == posledny.0 && promile == posledny.1 && posledny.2.elapsed().as_millis() < 250 {
                return;
            }
            let tt = start.elapsed().as_secs_f64().max(0.001);
            let zostava = if podiel > 0.01 { tt * (1.0 - podiel) / podiel } else { 0.0 };
            let text = match f {
                Faza::Rozbalenie => t(j, "zapis.faza.priprava").to_string(),
                _ => ts(
                    j,
                    "zapis.priebeh",
                    &[
                        ("faza", text_fazy(j, f)),
                        ("percent", &format!("{:.0}", podiel * 100.0)),
                        ("rychlost", &format!("{:.0}", hotovo as f64 / 1e6 / tt)),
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
        let r = {
            let mut potvrd = |d: &InfoDisku| {
                // okno sa medzitým zatvára (zrušené počas prípravy obrazu) – bez otázky, nič sa nezačne
                if zrus.load(Ordering::Relaxed) {
                    nepotvrdene = true;
                    return false;
                }
                // ten istý kľúč, aký človek vybral (inak jadro povie „disk sa medzitým zmenil“) – potom otázka
                if d.model != disk.model || d.velkost != disk.velkost {
                    return false;
                }
                // SAFETY: SendMessageW je synchrónne – `d` žije, kým okno neodpovie; okno ho len prečíta.
                let ano = unsafe { SendMessageW(hwnd, WM_POTVRD, 0, d as *const InfoDisku as isize) } == 1;
                nepotvrdene = !ano;
                ano
            };
            platforma::vykonaj_presne(&obraz, disk.cislo, dovol_virtualny, &mut potvrd, &mut priebeh, &zrus)
        };
        let koniec = match r {
            Ok(h) => Koniec::Hotovo(h),
            Err(_) if nepotvrdene => Koniec::Nepotvrdene,
            Err(crate::Chyba(_, e)) if e.starts_with("nepotvrdené") => {
                Koniec::Chyba("disk sa medzitým zmenil (vymenená karta?) – nič sa nezapísalo".into())
            }
            Err(crate::Chyba(_, e)) => Koniec::Chyba(e),
        };
        if let Ok(mut g) = VYSLEDOK.lock() {
            *g = Some(koniec);
        }
        // SAFETY: ako vyššie.
        unsafe { PostMessageW(hwnd, WM_HOTOVO, 0, 0) };
    });
}

fn klik_zapis(hwnd: Hwnd) {
    let Some((pracuje, j, skuska)) = s_stavom(|s| (s.pracuje, s.jazyk, s.skuska.is_some())) else { return };
    if pracuje {
        // počas zápisu tlačidlo ruší
        if sprava(hwnd, j, t(j, "zapis.zrusit_otazka"), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES {
            s_stavom(|s| s.zrus.store(true, Ordering::Relaxed));
        }
        return;
    }
    let priprava = s_stavom(|s| match (&s.obraz, &s.rozbor) {
        (None, _) | (_, None) => Err(t(j, "zapis.chyba.ziadny_obraz").to_string()),
        (Some(_), Some(Err(e))) => Err(zo::popis_obrazu(j, &Err(*e))),
        (Some(p), Some(Ok(_))) => match vybrany_disk(s) {
            Some(d) => Ok((p.display().to_string(), d, s.dovol_virtualny, s.zrus.clone())),
            None => Err(t(
                j,
                match s.chyba_diskov {
                    Some(k) => k,
                    None if s.disky.is_empty() => "zapis.chyba.ziadny_kluc",
                    None => "zapis.chyba.vyberte_kluc",
                },
            )
            .to_string()),
        },
    });
    let Some(priprava) = priprava else { return };
    let (obraz, disk, dovol, zrus) = match priprava {
        Ok(p) => p,
        Err(e) => {
            if skuska {
                println!("okno: ❌ odmietnuté – {e}");
                // SAFETY: koniec skúšky.
                unsafe { PostQuitMessage(1) };
            } else {
                sprava(hwnd, j, &e, MB_ICONWARNING);
            }
            return;
        }
    };
    s_stavom(|s| {
        s.pracuje = true;
        s.vysledok = false;
        zamkni(s, true);
        // SAFETY: náš ukazovateľ priebehu.
        unsafe {
            SendMessageW(prvok(s.hwnd, ID_PRIEBEH), PBM_SETSTATE, 1, 0);
            SendMessageW(prvok(s.hwnd, ID_PRIEBEH), PBM_SETPOS, 0, 0);
        }
        stav(s, t(j, "zapis.stav.zaciatok"), FARBA_BEZNA);
    });
    if skuska {
        println!("okno: zapisujem {obraz} na disk {} ({})", disk.cislo, zo::popis_disku(j, &disk));
    }
    spusti_pracu(hwnd, j, obraz, disk, dovol, zrus);
}

fn hotovo(hwnd: Hwnd) {
    let r = VYSLEDOK.lock().ok().and_then(|mut g| g.take());
    let Some((skuska, zavriet, j)) = s_stavom(|s| {
        s.pracuje = false;
        zamkni(s, false);
        let ok = matches!(r, Some(Koniec::Hotovo(_)));
        // SAFETY: náš ukazovateľ priebehu.
        unsafe {
            let pb = prvok(s.hwnd, ID_PRIEBEH);
            SendMessageW(
                pb,
                PBM_SETSTATE,
                if ok || matches!(r, Some(Koniec::Nepotvrdene)) { 1 } else { 2 },
                0,
            );
            SendMessageW(pb, PBM_SETPOS, if ok { 1000 } else { 0 }, 0);
        }
        let j = s.jazyk;
        match &r {
            Some(Koniec::Hotovo(_)) => {
                s.vysledok = true;
                stav(s, t(j, "zapis.hotovo"), FARBA_OK);
            }
            Some(Koniec::Chyba(e)) => {
                s.vysledok = true;
                let v = zo::vysvetli_chybu(j, e);
                stav(s, &format!("✗ {}", v.lines().next().unwrap_or("")), FARBA_CHYBA);
            }
            Some(Koniec::Nepotvrdene) | None => {
                s.vysledok = false;
                stav_pripravy(s);
            }
        }
        (s.skuska.is_some(), s.zavriet, j)
    }) else {
        return;
    };
    if skuska {
        let kod = match &r {
            Some(Koniec::Hotovo(h)) => {
                println!("okno: ✅ zapísané a overené – odtlačok {h}");
                for g in [&platforma::DRUHY_ODDIEL, &platforma::DOMOV_KARTY] {
                    if let Some(riadok) = g.lock().ok().and_then(|g| g.clone()) {
                        println!("okno: {riadok}");
                    }
                }
                0
            }
            Some(Koniec::Chyba(e)) => {
                println!("okno: ❌ {e}");
                println!("okno: pre človeka – {}", zo::vysvetli_chybu(j, e).replace('\n', " "));
                1
            }
            Some(Koniec::Nepotvrdene) => {
                println!("okno: ❌ nepotvrdené");
                1
            }
            None => {
                println!("okno: ❌ bez výsledku");
                1
            }
        };
        // SAFETY: koniec skúšky – návratový kód podľa výsledku.
        unsafe { PostQuitMessage(kod) };
        return;
    }
    if zavriet {
        // SAFETY: naše okno.
        unsafe { DestroyWindow(hwnd) };
        return;
    }
    match r {
        Some(Koniec::Hotovo(_)) => {
            let text =
                format!("{}\n\n{}", t(j, "zapis.hotovo.sprava"), texty::text(j, "okno.rada_umiestnenie"));
            sprava(hwnd, j, &text, MB_ICONINFORMATION);
        }
        Some(Koniec::Chyba(e)) => {
            sprava(hwnd, j, &zo::vysvetli_chybu(j, &e), MB_ICONERROR);
        }
        Some(Koniec::Nepotvrdene) | None => {}
    }
}

/// Skúška v CI: vyplní obraz a kľúč a stlačí Zapísať (otázka pred zápisom sa potvrdí sama).
fn spusti_skusku(hwnd: Hwnd) {
    let ok = s_stavom(|s| {
        let Some((obraz, disk)) = s.skuska.clone() else { return false };
        nastav_obraz(s, Some(PathBuf::from(obraz)));
        if let Some(r) = &s.rozbor {
            println!("okno: obraz – {}", zo::popis_obrazu(s.jazyk, r));
        }
        nacitaj_disky(s);
        println!(
            "okno: v zozname {} disk(y): {:?}",
            s.disky.len(),
            s.disky.iter().map(|d| zo::popis_disku(s.jazyk, d)).collect::<Vec<_>>()
        );
        let Some(i) = s.disky.iter().position(|d| d.cislo == disk) else { return false };
        // SAFETY: náš prvok.
        unsafe { SendMessageW(prvok(s.hwnd, ID_KLUC), CB_SETCURSEL, i, 0) };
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
}

fn nakresli(hwnd: Hwnd) {
    let mut ps =
        PaintStruct { hdc: 0, zmaz: 0, rc: Rect::default(), obnov: 0, prirastok: 0, rezerva: [0; 32] };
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
}

extern "system" fn okno_proc(hwnd: Hwnd, m: u32, wp: usize, lp: isize) -> isize {
    match m {
        WM_PAINT => {
            nakresli(hwnd);
            0
        }
        WM_CTLCOLORSTATIC => {
            let farba = if lp == prvok(hwnd, ID_STAV) {
                Some(FARBA_STAVU.load(Ordering::Relaxed))
            } else if lp == prvok(hwnd, ID_OBRAZ_INFO) {
                Some(FARBA_INFO.load(Ordering::Relaxed))
            } else {
                None
            };
            // SAFETY: wp je kontext kreslenia prvku zo správy; vrátime systémový štetec.
            unsafe {
                if let Some(f) = farba {
                    SetTextColor(wp as isize, f);
                }
                SetBkColor(wp as isize, GetSysColor(COLOR_WINDOW));
                GetSysColorBrush(COLOR_WINDOW)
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
                    .unwrap_or((Jazyk::En, None));
                    // dialóg je modálny – stav okna sa počas neho nepožičiava
                    if let Some(p) = vyber_subor(hwnd, j, priecinok) {
                        s_stavom(|s| nastav_obraz(s, Some(p)));
                    }
                }
                (ID_OBNOV, 0) => {
                    s_stavom(|s| {
                        s.vysledok = false;
                        nacitaj_disky(s);
                    });
                }
                (ID_ZAPIS, 0) => klik_zapis(hwnd),
                // H418: človek vybral disk v zozname – zapamätá sa (obnovenie zoznamu ho nezmení)
                (ID_KLUC, CBN_SELCHANGE) => {
                    s_stavom(|s| {
                        s.vybral_clovek = vybrany_disk(s);
                        if !s.pracuje && !s.vysledok {
                            stav_pripravy(s);
                        }
                    });
                }
                _ => {}
            }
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
                s_stavom(|s| {
                    if !s.pracuje {
                        nastav_obraz(s, Some(p));
                    }
                });
            }
            0
        }
        WM_DEVICECHANGE => {
            // kľúč pripojený alebo odpojený – zoznam sa obnoví o chvíľu (Windows ho ešte pripravuje)
            if wp == 0x8000 || wp == 0x8004 || wp == 0x7 {
                // SAFETY: časovač nášho okna.
                unsafe { SetTimer(hwnd, 1, 1200, std::ptr::null()) };
            }
            1
        }
        WM_TIMER => {
            // SAFETY: časovač nášho okna.
            unsafe { KillTimer(hwnd, wp) };
            s_stavom(|s| {
                if !s.pracuje {
                    // po zápise Windows kľúč znova rozpozná – výsledok musí ostať čitateľný
                    nacitaj_disky(s);
                }
            });
            0
        }
        WM_PRIEBEH => {
            let text = TEXT_PRIEBEHU.lock().map(|g| g.clone()).unwrap_or_default();
            s_stavom(|s| {
                // SAFETY: náš ukazovateľ priebehu.
                unsafe { SendMessageW(prvok(s.hwnd, ID_PRIEBEH), PBM_SETPOS, wp, 0) };
                stav(s, &text, FARBA_BEZNA);
            });
            0
        }
        WM_POTVRD => {
            // SAFETY: lp ukazuje na InfoDisku vo vlákne zápisu, ktoré čaká na odpoveď (SendMessageW je synchrónne).
            let d = unsafe { &*(lp as *const InfoDisku) };
            let (j, skuska, pismena) = s_stavom(|s| {
                (s.jazyk, s.skuska.is_some(), s.pismena.get(&d.cislo).cloned().unwrap_or_default())
            })
            .unwrap_or((Jazyk::En, false, Vec::new()));
            let text = zo::potvrdenie(j, d, &pismena);
            if skuska {
                println!("okno: potvrdenie – {}", text.replace('\n', " "));
                return 1;
            }
            (sprava(hwnd, j, &text, MB_OKCANCEL | MB_ICONWARNING | MB_DEFBUTTON2) == IDOK) as isize
        }
        WM_HOTOVO => {
            hotovo(hwnd);
            0
        }
        WM_SKUSKA => {
            spusti_skusku(hwnd);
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
            let (pracuje, j) = s_stavom(|s| (s.pracuje, s.jazyk)).unwrap_or((false, Jazyk::En));
            if !pracuje {
                // SAFETY: naše okno.
                unsafe { DestroyWindow(hwnd) };
            } else if sprava(hwnd, j, t(j, "zapis.zavriet_otazka"), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2)
                == IDYES
            {
                s_stavom(|s| {
                    s.zavriet = true;
                    s.zrus.store(true, Ordering::Relaxed);
                });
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

fn prvok_novy(rodic: Hwnd, trieda: &str, styl: u32, id: i32) -> Hwnd {
    let (t, x) = (w(trieda), w(""));
    // SAFETY: reťazce žijú počas volania; poloha sa nastaví v `rozloz`.
    unsafe {
        CreateWindowExW(
            0,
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

/// Otvorí okno programu Zápis obrazu a vráti sa až po jeho zatvorení (návratový kód programu).
pub fn spusti(dovol_virtualny: bool) -> i32 {
    // skúška v CI: „obraz|číslo disku“
    let skuska = std::env::var("ZAPIS_SKUSKA_OKNA").ok().and_then(|v| {
        let (obraz, disk) = v.rsplit_once('|')?;
        Some((obraz.to_string(), disk.trim().parse().unwrap_or(u32::MAX)))
    });
    let j = texty::jazyk_systemu();
    // SAFETY: obyčajné volania Win32 pri štarte; štruktúry žijú počas volaní.
    unsafe {
        // spustené dvojklikom: konzolové okno, ktoré Windows otvorilo len pre nás, zatvoríme
        let mut procesy = [0u32; 2];
        if skuska.is_none() && GetConsoleProcessList(procesy.as_mut_ptr(), 2) == 1 {
            FreeConsole();
        }
        SetProcessDpiAwarenessContext(-4);
        InitCommonControlsEx(&InitCommonControls { velkost: 8, triedy: 0x20 | 0x4000 | 0xFF });
        let inst = GetModuleHandleW(std::ptr::null());
        let trieda = w("OrchideaZapisObrazu");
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
        let nazov = w(t(j, "zapis.nazov"));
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
            eprintln!("{}: {}", t(j, "zapis.nazov"), t(j, "zapis.nevytvorene"));
            return 1;
        }
        let dpi = GetDpiForWindow(hwnd).max(96);
        prvok_novy(hwnd, "STATIC", SS_NOPREFIX, ID_KROK_OBRAZ);
        prvok_novy(hwnd, "STATIC", SS_NOPREFIX | SS_PATHELLIPSIS, ID_OBRAZ);
        prvok_novy(hwnd, "BUTTON", WS_TABSTOP, ID_VYBER);
        prvok_novy(hwnd, "STATIC", SS_NOPREFIX, ID_OBRAZ_INFO);
        prvok_novy(hwnd, "STATIC", SS_NOPREFIX, ID_KROK_KLUC);
        prvok_novy(hwnd, "COMBOBOX", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST, ID_KLUC);
        prvok_novy(hwnd, "BUTTON", WS_TABSTOP, ID_OBNOV);
        prvok_novy(hwnd, "BUTTON", WS_TABSTOP | BS_DEFPUSHBUTTON, ID_ZAPIS);
        let pb = prvok_novy(hwnd, "msctls_progress32", 0, ID_PRIEBEH);
        SendMessageW(pb, PBM_SETRANGE32, 0, 1000);
        prvok_novy(hwnd, "STATIC", SS_NOPREFIX, ID_STAV);
        for (id, k) in [
            (ID_KROK_OBRAZ, "zapis.krok_obraz"),
            (ID_VYBER, "zapis.vybrat"),
            (ID_KROK_KLUC, "zapis.krok_kluc"),
            (ID_OBNOV, "zapis.obnovit"),
            (ID_ZAPIS, "zapis.zapisat"),
        ] {
            nastav_text(prvok(hwnd, id), t(j, k));
        }
        DragAcceptFiles(hwnd, 1);
        let s_testom = skuska.is_some();
        STAV.with(|s| {
            *s.borrow_mut() = Some(Stav {
                hwnd,
                dpi,
                jazyk: j,
                pismo: Pismo::stonka(),
                hlavicka: None,
                fonty: Vec::new(),
                obraz: None,
                rozbor: None,
                disky: Vec::new(),
                pismena: Default::default(),
                vybral_clovek: None,
                chyba_diskov: None,
                pracuje: false,
                vysledok: false,
                zrus: Arc::new(AtomicBool::new(false)),
                zavriet: false,
                dovol_virtualny,
                skuska,
            })
        });
        s_stavom(|s| {
            rozloz(s);
            // pri skúške obraz vyplní WM_SKUSKA (nie najnovší z priečinka programu)
            let obraz = if s_testom { None } else { zo::najdi_obraz(&zo::miesta_hladania()) };
            nastav_obraz(s, obraz);
            nacitaj_disky(s);
        });
        ShowWindow(hwnd, 5);
        UpdateWindow(hwnd);
        if s_testom {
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
