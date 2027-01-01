//! **Jediný spustený program (Windows):** nové okno aj staré okno pracujú s tým istým priečinkom (účet, fronta,
//! rozpracované sťahovania) a s tým istým účtom služby – dve naraz by si prekážali. Druhé spustenie preto len
//! ukáže už otvorené okno. Vlastné volania Windows, žiadna knižnica.

use std::ffi::c_void;

/// Trieda starého okna ([`crate::okno_win`]).
const TRIEDA_STAREHO: &str = "Orchidea";
const MENO_ZAMKU: &str = "Local\\ORCHIDEA-program";
const ERROR_ALREADY_EXISTS: u32 = 183;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateMutexW(bezpecnost: *const c_void, vlastnit: i32, meno: *const u16) -> *mut c_void;
    fn GetLastError() -> u32;
    fn CloseHandle(h: *mut c_void) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn FindWindowW(trieda: *const u16, titulok: *const u16) -> isize;
    fn SetForegroundWindow(h: isize) -> i32;
    fn ShowWindow(h: isize, prikaz: i32) -> i32;
    fn MessageBoxW(h: isize, text: *const u16, titulok: *const u16, druh: u32) -> i32;
}

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Smie sa program spustiť? `false` = už beží (jeho okno sa ukázalo dopredu) alebo je otvorené staré okno.
/// `titulok` je názov okna nového programu.
pub fn smie_bezat(titulok: &str) -> bool {
    let trieda = w(TRIEDA_STAREHO);
    // SAFETY: všetky texty sú UTF-16 zakončené nulou a žijú počas volaní; zámok drží proces až do konca
    unsafe {
        let stare = FindWindowW(trieda.as_ptr(), std::ptr::null());
        if stare != 0 {
            sprava("Najprv zavri staré okno ORCHIDEA – obe pracujú s tým istým účtom a frontou sťahovania.");
            SetForegroundWindow(stare);
            return false;
        }
    }
    jedine_okno(MENO_ZAMKU, titulok)
}

/// Čo bráni spusteniu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zamok {
    /// nič, zámok je odteraz náš
    Nas,
    /// program má otvorené okno; ukázalo sa
    Okno,
    /// program beží bez okna: práve sa spúšťa alebo zatvára
    BezOkna,
}

/// Nový pokus o zámok programu po [`smie_bezat`].
pub fn skus_znova(titulok: &str) -> Zamok {
    zamkni(MENO_ZAMKU, titulok)
}

/// Beží s týmto zámkom len jedno okno: druhé spustenie ukáže to otvorené. Vlastný zámok má aj okno zberača, ktoré
/// s účtom ani frontou nepracuje a smie byť otvorené popri programe.
pub fn jedine_okno(zamok: &str, titulok: &str) -> bool {
    zamkni(zamok, titulok) == Zamok::Nas
}

fn zamkni(zamok: &str, titulok: &str) -> Zamok {
    let (meno, nase) = (w(zamok), w(titulok));
    // SAFETY: všetky texty sú UTF-16 zakončené nulou a žijú počas volaní; zámok drží proces až do konca
    unsafe {
        let drzadlo = CreateMutexW(std::ptr::null(), 0, meno.as_ptr());
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return Zamok::Nas;
        }
        // vlastné držadlo by zámok udržalo aj po skončení toho druhého programu
        CloseHandle(drzadlo);
        let okno = FindWindowW(std::ptr::null(), nase.as_ptr());
        if okno != 0 {
            // 9 = obnoviť z lišty
            ShowWindow(okno, 9);
            SetForegroundWindow(okno);
            return Zamok::Okno;
        }
        Zamok::BezOkna
    }
}

/// Správa pre človeka (keď okno ešte nie je alebo sa nedá otvoriť).
pub fn sprava(text: &str) {
    let (t, n) = (w(text), w("ORCHIDEA"));
    // SAFETY: texty sú UTF-16 zakončené nulou a žijú počas volania; 0x40 = ikona informácie
    unsafe {
        MessageBoxW(0, t.as_ptr(), n.as_ptr(), 0x40);
    }
}
