//! Windows: ochrana súboru DPAPI (`dpapi.h`) a heslo z konzoly bez zobrazenia (`consoleapi.h`). Vlastné deklarácie.
#![allow(unsafe_code)]

use orchidea_kryptografia::zotri;
use std::ffi::c_void;
use std::io;

/// DATA_BLOB (dpapi.h): dĺžka a ukazovateľ.
#[repr(C)]
struct Blok {
    dlzka: u32,
    data: *mut u8,
}

#[link(name = "crypt32")]
unsafe extern "system" {
    fn CryptProtectData(
        vstup: *const Blok,
        popis: *const u16,
        entropia: *const Blok,
        rezervovane: *mut c_void,
        vyzva: *mut c_void,
        priznaky: u32,
        vystup: *mut Blok,
    ) -> i32;
    fn CryptUnprotectData(
        vstup: *const Blok,
        popis: *mut *mut u16,
        entropia: *const Blok,
        rezervovane: *mut c_void,
        vyzva: *mut c_void,
        priznaky: u32,
        vystup: *mut Blok,
    ) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LocalFree(h: *mut c_void) -> *mut c_void;
    fn AttachConsole(proces: u32) -> i32;
    fn AllocConsole() -> i32;
    fn CreateFileW(
        meno: *const u16,
        pristup: u32,
        zdielanie: u32,
        bezpecnost: *mut c_void,
        otvorenie: u32,
        priznaky: u32,
        sablona: isize,
    ) -> isize;
    fn CloseHandle(h: isize) -> i32;
    fn GetConsoleMode(h: isize, rezim: *mut u32) -> i32;
    fn SetConsoleMode(h: isize, rezim: u32) -> i32;
    fn ReadConsoleW(h: isize, von: *mut u16, znakov: u32, precitane: *mut u32, riadenie: *mut c_void) -> i32;
    fn WriteConsoleW(
        h: isize,
        text: *const u16,
        znakov: u32,
        zapisane: *mut u32,
        rezerva: *mut c_void,
    ) -> i32;
}

/// CRYPTPROTECT_UI_FORBIDDEN – nikdy nič nepýtať.
const BEZ_OKNA: u32 = 0x1;
/// Entropia oddeľuje naše bloky od blokov iných programov toho istého používateľa.
const UCEL: &[u8] = b"ORCHIDEA H500 kluce kanala";

fn dpapi(data: &[u8], sifrovat: bool) -> io::Result<Vec<u8>> {
    let mut kopia = data.to_vec();
    let mut ucel = UCEL.to_vec();
    let vstup = Blok { dlzka: kopia.len() as u32, data: kopia.as_mut_ptr() };
    let entropia = Blok { dlzka: ucel.len() as u32, data: ucel.as_mut_ptr() };
    let mut vystup = Blok { dlzka: 0, data: std::ptr::null_mut() };
    let nic = std::ptr::null_mut();
    // SAFETY: vstupné bloky ukazujú na živé vektory s udanou dĺžkou; výstup vyplní systém (LocalAlloc), popis je
    // nepovinný (NULL).
    let ok = unsafe {
        if sifrovat {
            CryptProtectData(&vstup, std::ptr::null(), &entropia, nic, nic, BEZ_OKNA, &mut vystup)
        } else {
            CryptUnprotectData(&vstup, std::ptr::null_mut(), &entropia, nic, nic, BEZ_OKNA, &mut vystup)
        }
    };
    let chyba = io::Error::last_os_error();
    zotri(&mut kopia);
    if ok == 0 || vystup.data.is_null() {
        return Err(chyba);
    }
    // SAFETY: systém vrátil blok s dĺžkou `vystup.dlzka`; po skopírovaní sa vynuluje a uvoľní práve raz.
    unsafe {
        let blok = std::slice::from_raw_parts_mut(vystup.data, vystup.dlzka as usize);
        let v = blok.to_vec();
        zotri(blok);
        LocalFree(vystup.data.cast());
        Ok(v)
    }
}

pub fn chran(data: &[u8]) -> io::Result<Vec<u8>> {
    dpapi(data, true)
}

pub fn otvor(blok: &[u8]) -> io::Result<Vec<u8>> {
    dpapi(blok, false)
}

/// Rúčka konzoly (`CONIN$`, `CONOUT$`); pri zahodení sa zatvorí.
struct Konzola(isize);

impl Konzola {
    fn otvor(meno: &str) -> io::Result<Konzola> {
        let m: Vec<u16> = meno.encode_utf16().chain([0]).collect();
        // SAFETY: meno je reťazec UTF-16 ukončený nulou, ktorý žije počas volania (čítanie a zápis, zdieľané,
        // OPEN_EXISTING).
        let h = unsafe { CreateFileW(m.as_ptr(), 0xC000_0000, 3, std::ptr::null_mut(), 3, 0, 0) };
        if h == 0 || h == -1 { Err(io::Error::last_os_error()) } else { Ok(Konzola(h)) }
    }

    fn napis(&self, t: &str) {
        let v: Vec<u16> = t.encode_utf16().collect();
        let mut n = 0;
        // SAFETY: ukazovateľ a počet znakov patria živému vektoru.
        unsafe { WriteConsoleW(self.0, v.as_ptr(), v.len() as u32, &mut n, std::ptr::null_mut()) };
    }
}

impl Drop for Konzola {
    fn drop(&mut self) {
        // SAFETY: platná rúčka z CreateFileW, zatvára sa raz.
        unsafe { CloseHandle(self.0) };
    }
}

/// Riadok z konzoly bez zobrazenia. Program je v podsystéme okna, preto sa najprv pripojí ku konzole, z ktorej bol
/// spustený (`.bat`), a keď žiadna nie je, otvorí novú. Vstup ide priamo z konzoly – presmerovanie výstupu nevadí.
pub fn heslo(vyzva: &str) -> io::Result<String> {
    const RODIC: u32 = u32::MAX;
    const ENABLE_PROCESSED_INPUT: u32 = 0x1;
    const ENABLE_LINE_INPUT: u32 = 0x2;
    let vstup = Konzola::otvor("CONIN$").or_else(|_| {
        // SAFETY: bez predpokladov; už pripojená konzola je len chyba, ktorá nevadí.
        unsafe {
            if AttachConsole(RODIC) == 0 {
                AllocConsole();
            }
        }
        Konzola::otvor("CONIN$")
    })?;
    let vystup = Konzola::otvor("CONOUT$")?;
    let mut rezim = 0;
    // SAFETY: platná rúčka konzoly, zapíše sa jedno číslo.
    if unsafe { GetConsoleMode(vstup.0, &mut rezim) } == 0 {
        return Err(io::Error::last_os_error());
    }
    vystup.napis(vyzva);
    let mut buf = [0u16; 512];
    let mut n = 0u32;
    // SAFETY: vyrovnávacia pamäť má uvedený počet znakov; pôvodný režim konzoly sa vždy vráti.
    let ok = unsafe {
        // bez ENABLE_ECHO_INPUT – písané znaky sa nezobrazia
        if SetConsoleMode(vstup.0, ENABLE_PROCESSED_INPUT | ENABLE_LINE_INPUT) == 0 {
            return Err(io::Error::last_os_error());
        }
        let ok = ReadConsoleW(vstup.0, buf.as_mut_ptr(), buf.len() as u32, &mut n, std::ptr::null_mut());
        SetConsoleMode(vstup.0, rezim);
        ok
    };
    vystup.napis("\r\n");
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    let n = (n as usize).min(buf.len());
    let cely = buf[..n].iter().any(|&z| z == u16::from(b'\n'));
    let t = String::from_utf16(&buf[..n]).map(|t| t.trim_end_matches(['\r', '\n']).to_string());
    buf.fill(0);
    std::hint::black_box(&buf);
    if !cely {
        return Err(io::Error::other("priveľmi dlhé alebo prerušené zadanie"));
    }
    t.map_err(|_| io::Error::other("neplatné znaky"))
}
