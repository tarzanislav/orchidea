//! **Systém** – priečinky aplikácie, zadávanie hesla bez ozveny, zachytenie Ctrl+C počas sťahovania a posun
//! miestneho času. Volania systému Windows sú vlastné deklarácie `extern "system"` (kernel32), na Linuxe
//! `signal` zo štandardnej knižnice C – žiadne cudzie balíky.

use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

/// Žiadosť o zrušenie sťahovania (Ctrl+C) – číta ju vykonávač sťahovania.
pub static ZRUSIT: AtomicBool = AtomicBool::new(false);

/// Premenná prostredia, ktorá nahradí priečinok aplikácie (skúšky).
pub const PREMENNA_PRIECINKA: &str = "ORCHIDEA_STAHOVAC_PRIECINOK";

/// Program beží so skúšobnými údajmi (`--skuska`).
static SKUSKA: AtomicBool = AtomicBool::new(false);

/// Program bude mať vlastný priečinok údajov, sťahovania aj pozvánky, takže sa skutočných nedotkne (dohoda s Večernicou
/// 29. 12. 2026). Volá sa pred všetkým ostatným. Z ozajstných údajov sa pri prvom spustení vezme len zašifrovaný účet
/// IPTV, aby bolo čo skúšať.
pub fn zapni_skusku() {
    let ucet = priecinok_aplikacie().map(|p| p.join(crate::ucet::SUBOR_UCTU));
    SKUSKA.store(true, Ordering::SeqCst);
    if let (Some(z), Some(d)) = (ucet, priecinok_aplikacie())
        && !d.exists()
        && std::fs::create_dir_all(&d).is_ok()
        && z.is_file()
    {
        let _ = std::fs::copy(z, d.join(crate::ucet::SUBOR_UCTU));
    }
}

pub fn skuska() -> bool {
    SKUSKA.load(Ordering::SeqCst)
}

/// Priečinok aplikácie: Windows `%APPDATA%\ORCHIDEA\STAHOVAC` (skúšobné údaje `SKUSKA`), inak
/// `~/.config/orchidea/stahovac`.
pub fn priecinok_aplikacie() -> Option<PathBuf> {
    let p = priecinok_ozajstny()?;
    Some(if skuska() { p.with_file_name("SKUSKA") } else { p })
}

fn priecinok_ozajstny() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os(PREMENNA_PRIECINKA) {
        return Some(PathBuf::from(p));
    }
    if cfg!(windows) {
        std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("ORCHIDEA").join("STAHOVAC"))
    } else {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config").join("orchidea").join("stahovac"))
    }
}

/// Predvolený priečinok sťahovania: Windows známy priečinok Videá (`SHGetKnownFolderPath(FOLDERID_Videos)` – aj keď
/// je presunutý alebo má slovenské meno) + `ORCHIDEA`; inak `~/Videos/ORCHIDEA`.
pub fn predvoleny_priecinok_stahovania() -> PathBuf {
    if let Some(p) = priecinok_aplikacie().filter(|_| skuska()) {
        return p.join("videa");
    }
    #[cfg(windows)]
    if let Some(v) = win::priecinok_videi() {
        return v.join("ORCHIDEA");
    }
    let domov = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    domov.join("Videos").join("ORCHIDEA")
}

/// Čas v sekundách od 1970 (UTC).
pub fn teraz() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Riadok zo štandardného vstupu bez konca riadka; `None` = koniec vstupu.
pub fn citaj_riadok() -> Option<String> {
    let mut s = String::new();
    match io::stdin().lock().read_line(&mut s) {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(s.trim_end_matches(['\r', '\n']).to_string()),
    }
}

/// Riadok bez ozveny (heslo): vo Windows konzola bez `ENABLE_ECHO_INPUT`; inde (alebo keď vstup nie je konzola)
/// obyčajný riadok – na Linuxe sa heslo zadáva len premennou prostredia, táto cesta slúži skúškam.
pub fn citaj_tajne() -> Option<String> {
    let _ = io::stdout().flush();
    let r = bez_ozveny(citaj_riadok);
    // Enter bez ozveny neposunie kurzor – nový riadok dopíšeme sami
    println!();
    r
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    pub const STD_INPUT_HANDLE: u32 = -10i32 as u32;
    pub const ENABLE_ECHO_INPUT: u32 = 0x0004;
    pub const CTRL_C_EVENT: u32 = 0;
    pub const CTRL_BREAK_EVENT: u32 = 1;

    /// SYSTEMTIME (minwinbase.h) – rozloženie musí mať všetky polia, aj tie, ktoré sa nečítajú.
    #[repr(C)]
    #[allow(dead_code)]
    #[derive(Debug, Default, Clone, Copy)]
    pub struct SystemTime {
        pub rok: u16,
        pub mesiac: u16,
        pub den_tyzdna: u16,
        pub den: u16,
        pub hodina: u16,
        pub minuta: u16,
        pub sekunda: u16,
        pub milisekundy: u16,
    }

    pub type ObsluhaCtrl = unsafe extern "system" fn(u32) -> i32;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn GetStdHandle(ktory: u32) -> *mut c_void;
        pub fn GetConsoleMode(konzola: *mut c_void, rezim: *mut u32) -> i32;
        pub fn SetConsoleMode(konzola: *mut c_void, rezim: u32) -> i32;
        pub fn SetConsoleCtrlHandler(obsluha: Option<ObsluhaCtrl>, pridat: i32) -> i32;
        pub fn GetLocalTime(cas: *mut SystemTime);
        pub fn GetSystemTime(cas: *mut SystemTime);
        pub fn AllocConsole() -> i32;
    }

    /// GUID (guiddef.h).
    #[repr(C)]
    pub struct Guid {
        pub data1: u32,
        pub data2: u16,
        pub data3: u16,
        pub data4: [u8; 8],
    }

    /// FOLDERID_Videos {18989B1D-99B5-455B-841C-AB7C74E4DDFC} (KnownFolders.h).
    pub const FOLDERID_VIDEOS: Guid = Guid {
        data1: 0x1898_9B1D,
        data2: 0x99B5,
        data3: 0x455B,
        data4: [0x84, 0x1C, 0xAB, 0x7C, 0x74, 0xE4, 0xDD, 0xFC],
    };

    #[link(name = "shell32")]
    unsafe extern "system" {
        pub fn SHGetKnownFolderPath(
            id: *const Guid,
            priznaky: u32,
            token: isize,
            cesta: *mut *mut u16,
        ) -> i32;
    }

    #[link(name = "ole32")]
    unsafe extern "system" {
        pub fn CoTaskMemFree(p: *mut c_void);
    }

    /// Priečinok Videá používateľa.
    pub fn priecinok_videi() -> Option<std::path::PathBuf> {
        let mut p: *mut u16 = std::ptr::null_mut();
        // SAFETY: SHGetKnownFolderPath zapíše ukazovateľ na reťazec UTF-16 zakončený nulou, ktorý sa uvoľní cez
        // CoTaskMemFree (aj pri chybe, keď nie je nulový)
        unsafe {
            let hr = SHGetKnownFolderPath(&FOLDERID_VIDEOS, 0, 0, &mut p);
            if p.is_null() {
                return None;
            }
            let mut n = 0usize;
            while *p.add(n) != 0 {
                n += 1;
            }
            let t = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            CoTaskMemFree(p as *mut c_void);
            (hr >= 0 && !t.is_empty()).then(|| std::path::PathBuf::from(t))
        }
    }
}

/// Konzola pre skrytú voľbu `--konzola` (Windows: aplikácia s oknom konzolu nemá – vytvorí sa nová).
pub fn otvor_konzolu() {
    #[cfg(windows)]
    // SAFETY: AllocConsole len vytvorí konzolu procesu (už existujúca = chyba, ktorá nevadí)
    unsafe {
        win::AllocConsole();
    }
}

/// Vykoná `f` s vypnutou ozvenou konzoly (Windows); po skončení vráti pôvodný režim.
#[cfg(windows)]
fn bez_ozveny<T>(f: impl FnOnce() -> T) -> T {
    // SAFETY: GetStdHandle a GetConsoleMode len čítajú; rúčka sa nezatvára (patrí procesu). Keď vstup nie je
    // konzola, GetConsoleMode vráti 0 a režim sa nemení.
    unsafe {
        let h = win::GetStdHandle(win::STD_INPUT_HANDLE);
        let mut rezim = 0u32;
        if h.is_null() || win::GetConsoleMode(h, &mut rezim) == 0 {
            return f();
        }
        win::SetConsoleMode(h, rezim & !win::ENABLE_ECHO_INPUT);
        let r = f();
        win::SetConsoleMode(h, rezim);
        r
    }
}

#[cfg(not(windows))]
fn bez_ozveny<T>(f: impl FnOnce() -> T) -> T {
    f()
}

#[cfg(windows)]
unsafe extern "system" fn obsluha_ctrl(druh: u32) -> i32 {
    if druh == win::CTRL_C_EVENT || druh == win::CTRL_BREAK_EVENT {
        ZRUSIT.store(true, std::sync::atomic::Ordering::SeqCst);
        return 1;
    }
    0
}

/// Zapne (počas sťahovania) alebo vypne zachytávanie Ctrl+C: zapnuté Ctrl+C len nastaví [`ZRUSIT`] (sťahovanie
/// sa zastaví a stav ostane), vypnuté ukončí program ako zvyčajne.
#[cfg(windows)]
pub fn zachytavaj_ctrl_c(zapnut: bool) {
    // SAFETY: obsluha je statická funkcia s podpisom HandlerRoutine; len nastaví atómovú premennú.
    unsafe {
        win::SetConsoleCtrlHandler(Some(obsluha_ctrl), i32::from(zapnut));
    }
}

#[cfg(all(unix, not(windows)))]
mod unix {
    pub const SIGINT: i32 = 2;
    pub const SIG_DFL: usize = 0;
    unsafe extern "C" {
        pub fn signal(cislo: i32, obsluha: usize) -> usize;
    }
}

#[cfg(all(unix, not(windows)))]
extern "C" fn obsluha_signalu(_cislo: i32) {
    // len atómový zápis – bezpečné v obsluhe signálu
    ZRUSIT.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// Ako vo Windows: počas sťahovania SIGINT (Ctrl+C) len nastaví [`ZRUSIT`].
#[cfg(all(unix, not(windows)))]
pub fn zachytavaj_ctrl_c(zapnut: bool) {
    let obsluha = if zapnut { obsluha_signalu as extern "C" fn(i32) as usize } else { unix::SIG_DFL };
    // SAFETY: signal(2) s obsluhou, ktorá robí len atómový zápis, alebo s SIG_DFL.
    unsafe {
        unix::signal(unix::SIGINT, obsluha);
    }
}

#[cfg(not(any(windows, unix)))]
pub fn zachytavaj_ctrl_c(_zapnut: bool) {}

/// Posun miestneho času voči UTC v minútach (teraz), zaokrúhlený na 15 min. Windows: rozdiel `GetLocalTime`
/// a `GetSystemTime`; inde premenná `ORCHIDEA_STAHOVAC_PASMO_MIN` (inak 0).
pub fn posun_miestneho_casu_min() -> i32 {
    if let Some(m) = std::env::var("ORCHIDEA_STAHOVAC_PASMO_MIN").ok().and_then(|v| v.trim().parse().ok()) {
        return m;
    }
    posun_systemu()
}

#[cfg(windows)]
fn posun_systemu() -> i32 {
    let mut m = win::SystemTime::default();
    let mut u = win::SystemTime::default();
    // SAFETY: obe funkcie len zapíšu do štruktúry SYSTEMTIME, ktorú dostanú.
    unsafe {
        win::GetLocalTime(&mut m);
        win::GetSystemTime(&mut u);
    }
    let minuty = |t: &win::SystemTime| {
        let dni =
            orchidea_pomocky::datum::dni_z_datumu(i64::from(t.rok), u32::from(t.mesiac), u32::from(t.den));
        dni * 1440 + i64::from(t.hodina) * 60 + i64::from(t.minuta)
    };
    let rozdiel = minuty(&m) - minuty(&u);
    ((rozdiel as f64 / 15.0).round() as i64 * 15) as i32
}

#[cfg(not(windows))]
fn posun_systemu() -> i32 {
    0
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn predvoleny_priecinok_konci_orchidea() {
        let p = predvoleny_priecinok_stahovania();
        assert!(p.ends_with(PathBuf::from("Videos").join("ORCHIDEA")));
    }

    #[test]
    fn ctrl_c_zapni_vypni() {
        // len overí, že volanie systému nezlyhá (signál sa neposiela)
        zachytavaj_ctrl_c(true);
        zachytavaj_ctrl_c(false);
        assert!(posun_miestneho_casu_min().abs() <= 14 * 60);
    }
}
