//! Disky na Windows cez vlastné väzby na kernel32 (CreateFileW, DeviceIoControl, ReadFile, WriteFile).
//! Jediné miesto SADIČA s nebezpečným kódom.

#![allow(unsafe_code)]

use crate::disk::{InfoDisku, Zbernica};
use crate::priprava;
use std::alloc::{Layout, alloc_zeroed, dealloc};
use std::collections::BTreeSet;
use std::ffi::c_void;
use std::io::{self, Write as _};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

type Handle = *mut c_void;
const NEPLATNY: Handle = -1isize as Handle;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateFileW(
        meno: *const u16,
        pristup: u32,
        zdielanie: u32,
        sa: *mut c_void,
        vytvorenie: u32,
        priznaky: u32,
        vzor: Handle,
    ) -> Handle;
    fn DeviceIoControl(
        h: Handle,
        kod: u32,
        vstup: *const c_void,
        vstup_dlzka: u32,
        vystup: *mut c_void,
        vystup_dlzka: u32,
        vratene: *mut u32,
        prekryv: *mut c_void,
    ) -> i32;
    fn ReadFile(h: Handle, buf: *mut c_void, n: u32, precitane: *mut u32, prekryv: *mut c_void) -> i32;
    fn WriteFile(h: Handle, buf: *const c_void, n: u32, zapisane: *mut u32, prekryv: *mut c_void) -> i32;
    fn SetFilePointerEx(h: Handle, vzdialenost: i64, nova: *mut i64, sposob: u32) -> i32;
    fn FlushFileBuffers(h: Handle) -> i32;
    fn CloseHandle(h: Handle) -> i32;
    fn FindFirstVolumeW(meno: *mut u16, dlzka: u32) -> Handle;
    fn FindNextVolumeW(h: Handle, meno: *mut u16, dlzka: u32) -> i32;
    fn FindVolumeClose(h: Handle) -> i32;
    fn GetSystemWindowsDirectoryW(buf: *mut u16, dlzka: u32) -> u32;
    fn GetLogicalDrives() -> u32;
    fn GetDriveTypeW(koren: *const u16) -> u32;
    fn GetDiskFreeSpaceExW(
        cesta: *const u16,
        volne: *mut u64,
        spolu: *mut u64,
        vsetky_volne: *mut u64,
    ) -> i32;
}

/// Riedky súbor (FSCTL_SET_SPARSE) – skúšky s obrazmi kariet niekoľkých GB, ktoré `set_len` na NTFS inak naozaj
/// zaberie (CI na Windows hlásilo „There is not enough space on the disk“, os error 112). Chyba sa ignoruje.
#[cfg(all(test, target_os = "windows"))]
pub fn riedky(f: &std::fs::File) {
    use std::os::windows::io::AsRawHandle;
    const FSCTL_SET_SPARSE: u32 = 0x0009_00C4;
    let mut vratene = 0u32;
    // SAFETY: rukoväť patrí otvorenému súboru `f` po celý čas volania; bez vstupu a výstupu (NULL, dĺžka 0).
    unsafe {
        DeviceIoControl(
            f.as_raw_handle().cast(),
            FSCTL_SET_SPARSE,
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
            0,
            &mut vratene,
            std::ptr::null_mut(),
        );
    }
}

/// H263: voľné bajty pre tohto používateľa na disku s priečinkom `p` (záloha údajov karty); `None` = nedá sa zistiť.
pub fn volne_miesto(p: &std::path::Path) -> Option<u64> {
    let cesta = siroky(&p.display().to_string());
    let (mut volne, mut spolu, mut vsetky) = (0u64, 0u64, 0u64);
    // SAFETY: cesta je reťazec UTF-16 zakončený nulou, výstupy sú platné ukazovatele na u64.
    let ok = unsafe { GetDiskFreeSpaceExW(cesta.as_ptr(), &mut volne, &mut spolu, &mut vsetky) };
    (ok != 0).then_some(volne)
}

#[link(name = "bcrypt")]
unsafe extern "system" {
    fn BCryptGenRandom(algoritmus: *mut c_void, buf: *mut u8, dlzka: u32, priznaky: u32) -> i32;
}

/// R247: náhodné bajty zo systémového generátora Windows (BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG).
pub fn nahodne(b: &mut [u8]) -> io::Result<()> {
    // SAFETY: buffer `b` je platný a zapisovateľný v celej dĺžke; algoritmus NULL so systémovým generátorom.
    let r = unsafe { BCryptGenRandom(std::ptr::null_mut(), b.as_mut_ptr(), b.len() as u32, 2) };
    if r == 0 { Ok(()) } else { Err(io::Error::other(format!("BCryptGenRandom zlyhal (0x{r:08x})"))) }
}

// ---- H182: DPAPI (šifrovanie nastavení krabičky na PC – rozsah používateľa Windows) ----

/// DATA_BLOB (dpapi.h): dĺžka a ukazovateľ.
#[repr(C)]
struct BlokDpapi {
    dlzka: u32,
    data: *mut u8,
}

#[link(name = "crypt32")]
unsafe extern "system" {
    fn CryptProtectData(
        vstup: *const BlokDpapi,
        popis: *const u16,
        entropia: *const BlokDpapi,
        rezervovane: *mut c_void,
        vyzva: *mut c_void,
        priznaky: u32,
        vystup: *mut BlokDpapi,
    ) -> i32;
    fn CryptUnprotectData(
        vstup: *const BlokDpapi,
        popis: *mut *mut u16,
        entropia: *const BlokDpapi,
        rezervovane: *mut c_void,
        vyzva: *mut c_void,
        priznaky: u32,
        vystup: *mut BlokDpapi,
    ) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LocalFree(h: *mut c_void) -> *mut c_void;
}

/// CRYPTPROTECT_UI_FORBIDDEN – nikdy nič nepýtať (aj bez prihláseného okna).
const DPAPI_BEZ_OKNA: u32 = 0x1;

/// Spoločné volanie DPAPI: `chran` = zašifrovať, inak rozšifrovať; výsledok sa skopíruje a blok systému uvoľní.
fn dpapi(data: &[u8], chran: bool) -> io::Result<Vec<u8>> {
    let mut vstup_kopia = data.to_vec();
    let mut entropia = crate::nastavenia_pc::ENTROPIA.to_vec();
    let vstup = BlokDpapi { dlzka: vstup_kopia.len() as u32, data: vstup_kopia.as_mut_ptr() };
    let ent = BlokDpapi { dlzka: entropia.len() as u32, data: entropia.as_mut_ptr() };
    let mut vystup = BlokDpapi { dlzka: 0, data: std::ptr::null_mut() };
    let popis = siroky("ORCHIDEA Zapisovač");
    // SAFETY: vstupné bloky ukazujú na živé vektory s udanou dĺžkou; výstupný blok vyplní systém (LocalAlloc).
    let ok = unsafe {
        if chran {
            CryptProtectData(
                &vstup,
                popis.as_ptr(),
                &ent,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                DPAPI_BEZ_OKNA,
                &mut vystup,
            )
        } else {
            CryptUnprotectData(
                &vstup,
                std::ptr::null_mut(),
                &ent,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                DPAPI_BEZ_OKNA,
                &mut vystup,
            )
        }
    };
    if ok == 0 || vystup.data.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: systém vrátil blok s dĺžkou `vystup.dlzka`; po skopírovaní ho vynuluje (H188 d8 – otvorený text nemá
    // ostať v pamäti) a uvoľní LocalFree (jediný vlastník).
    let v = unsafe {
        let blok = std::slice::from_raw_parts_mut(vystup.data, vystup.dlzka as usize);
        let v = blok.to_vec();
        blok.fill(0);
        LocalFree(vystup.data.cast());
        v
    };
    vstup_kopia.fill(0);
    Ok(v)
}

/// H182: zašifruje údaje DPAPI (rozsah používateľa – rozšifruje ich len ten istý používateľ na tom istom PC).
pub fn dpapi_zasifruj(data: &[u8]) -> io::Result<Vec<u8>> {
    dpapi(data, true)
}

/// H182: rozšifruje blok z [`dpapi_zasifruj`].
pub fn dpapi_rozsifruj(blok: &[u8]) -> io::Result<Vec<u8>> {
    dpapi(blok, false)
}

const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const ZDIELAJ_VSETKO: u32 = 1 | 2;
const OPEN_EXISTING: u32 = 3;
/// FILE_FLAG_NO_BUFFERING. H371: bez FILE_FLAG_WRITE_THROUGH – ten Windows prenáša do každého zápisu na kľúč ako
/// príznak FUA (zápis priamo do pamäte flash bez vyrovnávacej pamäte kľúča); bežné zapisovače rukoväť disku
/// otvárajú bez neho a zápis dokončia jedným vyprázdnením na konci ([`Disk::dokonci`]).
const BEZ_VYROVNAVANIA: u32 = 0x2000_0000;

const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;
const IOCTL_STORAGE_GET_DEVICE_NUMBER: u32 = 0x002D_1080;
const IOCTL_DISK_GET_DRIVE_GEOMETRY_EX: u32 = 0x0007_00A0;
const IOCTL_DISK_GET_DRIVE_LAYOUT_EX: u32 = 0x0007_0050;
const IOCTL_DISK_DELETE_DRIVE_LAYOUT: u32 = 0x0007_C100;
const IOCTL_DISK_GET_DISK_ATTRIBUTES: u32 = 0x0007_00F0;
const IOCTL_DISK_SET_DISK_ATTRIBUTES: u32 = 0x0007_C0F4;
const IOCTL_DISK_IS_WRITABLE: u32 = 0x0007_0024;
const IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS: u32 = 0x0056_0000;
const IOCTL_VOLUME_ONLINE: u32 = 0x0056_C008;
const IOCTL_VOLUME_OFFLINE: u32 = 0x0056_C00C;
const IOCTL_VOLUME_IS_OFFLINE: u32 = 0x0056_0010;
const FSCTL_LOCK_VOLUME: u32 = 0x0009_0018;
const FSCTL_DISMOUNT_VOLUME: u32 = 0x0009_0020;
const FSCTL_ALLOW_EXTENDED_DASD_IO: u32 = 0x0009_0083;
const IOCTL_DISK_UPDATE_PROPERTIES: u32 = 0x0007_0140;
const IOCTL_DISK_CREATE_DISK: u32 = 0x0007_C058;
/// H377: CTL_CODE(IOCTL_STORAGE_BASE 0x2D, 0x200, METHOD_BUFFERED, FILE_ANY_ACCESS) – „zmenilo sa médium / je
/// pripravené?“ pre rukoväť otvorenú s FILE_READ_ATTRIBUTES (ntddstor.h, WDK).
const IOCTL_STORAGE_CHECK_VERIFY2: u32 = 0x002D_0800;
/// H377: CTL_CODE(0x2D, 0x203, METHOD_BUFFERED, FILE_ANY_ACCESS) – načítať médium (po vysunutí), rukoväť
/// s FILE_READ_ATTRIBUTES (ntddstor.h, WDK).
const IOCTL_STORAGE_LOAD_MEDIA2: u32 = 0x002D_080C;
/// FILE_READ_ATTRIBUTES – prístup pre dotazy IOCTL_STORAGE_*2 (bez pripojenia súborového systému).
const CITAJ_ATRIBUTY: u32 = 0x0080;

/// DISK_ATTRIBUTE_OFFLINE | DISK_ATTRIBUTE_READ_ONLY.
const ATRIBUTY_OFFLINE_IBA_CITANIE: u64 = 1 | 2;

/// Najväčší kus jedného zápisu alebo čítania.
pub const KUS: usize = 4 << 20;

fn siroky(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

struct Rukovat(Handle);

impl Drop for Rukovat {
    fn drop(&mut self) {
        if self.0 != NEPLATNY {
            // SAFETY: platná rukoväť z CreateFileW, zatvára sa práve raz.
            unsafe { CloseHandle(self.0) };
        }
    }
}

fn otvor(meno: &str, pristup: u32, priznaky: u32) -> io::Result<Rukovat> {
    let w = siroky(meno);
    // SAFETY: meno je ukončený reťazec UTF-16; ostatné parametre sú hodnoty alebo NULL.
    let h = unsafe {
        CreateFileW(
            w.as_ptr(),
            pristup,
            ZDIELAJ_VSETKO,
            std::ptr::null_mut(),
            OPEN_EXISTING,
            priznaky,
            std::ptr::null_mut(),
        )
    };
    if h == NEPLATNY { Err(io::Error::last_os_error()) } else { Ok(Rukovat(h)) }
}

fn ioctl(h: &Rukovat, kod: u32, vstup: &[u8], vystup: &mut [u8]) -> io::Result<usize> {
    let mut vratene = 0u32;
    let (vstup_p, vystup_p): (*const c_void, *mut c_void) = (
        if vstup.is_empty() { std::ptr::null() } else { vstup.as_ptr().cast() },
        if vystup.is_empty() { std::ptr::null_mut() } else { vystup.as_mut_ptr().cast() },
    );
    // SAFETY: vstupný aj výstupný buffer sú platné po celej uvedenej dĺžke (prázdny = NULL a dĺžka 0).
    let ok = unsafe {
        DeviceIoControl(
            h.0,
            kod,
            vstup_p,
            vstup.len() as u32,
            vystup_p,
            vystup.len() as u32,
            &mut vratene,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 { Err(io::Error::last_os_error()) } else { Ok(vratene as usize) }
}

fn u32_na(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

fn u64_na(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(b[i..i + 8].try_into().expect("8 bajtov"))
}

// ---- H371: denník prípravy a zápisu kľúča (%APPDATA%\ORCHIDEA\zapisovac-dennik.txt, len na tomto PC) ----

static DENNIK: Mutex<Option<(Instant, PathBuf)>> = Mutex::new(None);

/// Cesta denníka (pre hlášky).
pub fn cesta_dennika() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("ORCHIDEA").join("zapisovac-dennik.txt"))
}

/// Začne nový denník (predošlý sa prepíše) – pri každom otvorení disku na zápis.
fn dennik_novy() {
    let Some(p) = cesta_dennika() else { return };
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(&p, "ORCHIDEA Zapisovač – denník prípravy a zápisu kľúča (H371)\n");
    if let Ok(mut g) = DENNIK.lock() {
        *g = Some((Instant::now(), p));
    }
}

/// Riadok denníka s časom od začiatku práce s kľúčom.
fn zaznam(riadok: &str) {
    let Ok(g) = DENNIK.lock() else { return };
    let Some((zaciatok, p)) = g.as_ref() else { return };
    let t = zaciatok.elapsed().as_millis();
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(p) {
        let _ = writeln!(f, "[{:>4}.{:03} s] {riadok}", t / 1000, t % 1000);
    }
}

fn vysledok<T>(r: &io::Result<T>) -> String {
    match r {
        Ok(_) => "áno".into(),
        Err(e) => format!("nie ({})", chyba_text(e)),
    }
}

fn chyba_text(e: &io::Error) -> String {
    match e.raw_os_error() {
        Some(k) => format!("chyba Windows {k}"),
        None => e.to_string(),
    }
}

// ---- zväzky ----

/// Disky zväzku z jeho rukoväte: rozsahy zväzku, inak číslo zariadenia; `None` = nedá sa zistiť.
fn disky_zvazku_h(h: &Rukovat) -> Option<BTreeSet<u32>> {
    let mut out = vec![0u8; 1024];
    if ioctl(h, IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS, &[], &mut out).is_ok() {
        let n = u32_na(&out, 0) as usize;
        return Some((0..n.min(40)).map(|i| u32_na(&out, 8 + 24 * i)).collect());
    }
    // H371: zväzok v stave offline rozsahy nevráti – číslo disku z popisu zariadenia (FILE_DEVICE_DISK = 7)
    let mut c = [0u8; 12];
    match ioctl(h, IOCTL_STORAGE_GET_DEVICE_NUMBER, &[], &mut c) {
        Ok(n) if n >= 8 && u32_na(&c, 0) == 7 => Some(BTreeSet::from([u32_na(&c, 4)])),
        _ => None,
    }
}

/// Čísla diskov, na ktorých leží zväzok (zväzok môže siahať na viac diskov).
pub(crate) fn disky_zvazku(meno: &str) -> BTreeSet<u32> {
    otvor(meno, 0, 0).ok().and_then(|h| disky_zvazku_h(&h)).unwrap_or_default()
}

/// Disky, na ktorých je Windows (zväzok so systémovým priečinkom); `None` = nedá sa zistiť. **H418 (audit Fable):**
/// predtým sa pri zlyhaní dotazu na zväzok vrátila prázdna množina – za systémový by sa nepovažoval žiadny disk;
/// teraz prázdna množina aj chyba dotazu = „nedá sa zistiť“.
fn systemove_disky_zistene() -> Option<BTreeSet<u32>> {
    let mut buf = [0u16; 260];
    // SAFETY: buffer má uvedenú dĺžku.
    let n = unsafe { GetSystemWindowsDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return None;
    }
    let priecinok = String::from_utf16_lossy(&buf[..n]);
    let pismeno = priecinok.get(..2).filter(|p| p.ends_with(':') && p.as_bytes()[0].is_ascii_alphabetic())?;
    let h = otvor(&format!(r"\\.\{pismeno}"), 0, 0).ok()?;
    disky_zvazku_h(&h).filter(|d| !d.is_empty())
}

/// Disky, na ktorých je Windows; ak sa to nedá zistiť, za systémový sa považuje **každý** disk (nič sa neponúkne –
/// zlyhanie do bezpečia).
fn systemove_disky() -> BTreeSet<u32> {
    systemove_disky_zistene().unwrap_or_else(|| (0..64).collect())
}

/// **H418:** dá sa zistiť, na ktorom disku je Windows? (Okno Zápisu obrazu inak nič neponúkne a povie prečo.)
pub fn systemovy_disk_zisteny() -> bool {
    systemove_disky_zistene().is_some()
}

/// **H418:** písmená jednotiek (`C`…`Z`) podľa čísla disku – do zoznamu okna, nech človek pozná svoj kľúč („E:“).
/// Jednotka bez média alebo s chybou dotazu sa vynechá (zoznam je len popis; o zápise rozhodujú poistky).
pub fn pismena_diskov() -> std::collections::BTreeMap<u32, Vec<char>> {
    // SAFETY: obyčajné volanie bez parametrov.
    let maska = unsafe { GetLogicalDrives() };
    let mut out: std::collections::BTreeMap<u32, Vec<char>> = std::collections::BTreeMap::new();
    for i in 2..26u32 {
        if maska & (1 << i) == 0 {
            continue;
        }
        let pismeno = (b'A' + i as u8) as char;
        // len vymeniteľné a pevné jednotky (2, 3) – sieťová jednotka by mohla dlho čakať
        let koren = siroky(&format!("{pismeno}:\\"));
        // SAFETY: koren je reťazec ukončený nulou.
        if !matches!(unsafe { GetDriveTypeW(koren.as_ptr()) }, 2 | 3) {
            continue;
        }
        let Ok(h) = otvor(&format!(r"\\.\{pismeno}:"), 0, 0) else { continue };
        for c in disky_zvazku_h(&h).unwrap_or_default() {
            out.entry(c).or_default().push(pismeno);
        }
    }
    out
}

/// Mená všetkých zväzkov počítača (`\\?\Volume{…}` bez koncovej lomky) – aj bez písmena.
fn mena_zvazkov() -> Vec<String> {
    let mut out = Vec::new();
    let mut meno = [0u16; 260];
    // SAFETY: buffer má uvedenú dĺžku; rukoväť hľadania sa zatvorí nižšie.
    let h = unsafe { FindFirstVolumeW(meno.as_mut_ptr(), meno.len() as u32) };
    if h == NEPLATNY {
        return out;
    }
    loop {
        let dlzka = meno.iter().position(|&c| c == 0).unwrap_or(meno.len());
        out.push(String::from_utf16_lossy(&meno[..dlzka]).trim_end_matches('\\').to_string());
        // SAFETY: platná rukoväť hľadania a buffer s uvedenou dĺžkou.
        if unsafe { FindNextVolumeW(h, meno.as_mut_ptr(), meno.len() as u32) } == 0 {
            break;
        }
    }
    // SAFETY: rukoväť z FindFirstVolumeW.
    unsafe { FindVolumeClose(h) };
    out
}

/// Popis všetkých zväzkov: disky a stav offline.
fn popis_zvazkov() -> Vec<priprava::Zvazok> {
    mena_zvazkov()
        .into_iter()
        .map(|meno| {
            let (disky, offline) = match otvor(&meno, 0, 0) {
                Ok(h) => (disky_zvazku_h(&h), ioctl(&h, IOCTL_VOLUME_IS_OFFLINE, &[], &mut []).is_ok()),
                Err(_) => (None, false),
            };
            priprava::Zvazok { meno, disky, offline }
        })
        .collect()
}

/// Všetky zväzky (oddiely s písmenom aj bez neho) na disku.
pub(crate) fn zvazky_na_disku(cislo: u32) -> Vec<String> {
    priprava::vyber_zvazky(&popis_zvazkov(), cislo).0
}

/// Zväzky v stave offline na iných diskoch (už raz overené – znova sa nedávajú online).
static CUDZIE_OFFLINE: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// Zväzky disku vrátane tých v stave offline, ktorých disk sa nedá zistiť: tie sa na chvíľu dajú online, a ak
/// nie sú na tomto disku, vrátia sa do stavu offline (cudzí disk ostane, ako bol).
fn zvazky_disku_aj_offline(cislo: u32) -> Vec<String> {
    let popis = popis_zvazkov();
    let (mut nase, nezname) = priprava::vyber_zvazky(&popis, cislo);
    for z in &popis {
        zaznam(&format!(
            "zväzok {}: disky {:?}, offline {}",
            z.meno,
            z.disky.as_ref().map(|d| d.iter().copied().collect::<Vec<_>>()),
            if z.offline { "áno" } else { "nie" }
        ));
    }
    for m in nezname {
        if CUDZIE_OFFLINE.lock().is_ok_and(|c| c.contains(&m)) {
            continue;
        }
        let Ok(h) = otvor(&m, GENERIC_READ | GENERIC_WRITE, 0) else { continue };
        let r = ioctl(&h, IOCTL_VOLUME_ONLINE, &[], &mut []);
        zaznam(&format!("zväzok {m} (offline, disk neznámy): online {}", vysledok(&r)));
        if r.is_err() {
            continue;
        }
        std::thread::sleep(Duration::from_millis(300));
        let disky = disky_zvazku_h(&h).or_else(|| otvor(&m, 0, 0).ok().and_then(|h2| disky_zvazku_h(&h2)));
        if disky.as_ref().is_some_and(|d| d.contains(&cislo)) {
            zaznam(&format!("zväzok {m} je na disku {cislo} – ostáva online a uzamkne sa"));
            nase.push(m);
        } else {
            let r = ioctl(&h, IOCTL_VOLUME_OFFLINE, &[], &mut []);
            zaznam(&format!("zväzok {m} je na inom disku – späť offline {}", vysledok(&r)));
            if let Ok(mut c) = CUDZIE_OFFLINE.lock() {
                c.insert(m);
            }
        }
    }
    nase
}

/// Uzamkne a odpojí zväzok; ak ho niekto drží, odpojí ho násilne (všetky dáta disku sa aj tak prepíšu – používateľ
/// to potvrdil). Zväzok v stave offline sa najprv dá online.
fn zamkni_zvazok(z: &str) -> io::Result<Option<Rukovat>> {
    let mut h = None;
    let mut posledna = None;
    for _ in 0..12 {
        match otvor(z, GENERIC_READ | GENERIC_WRITE, 0) {
            Ok(r) => {
                h = Some(r);
                break;
            }
            // zväzok medzitým zmizol – nie je čo zamykať
            Err(e) if matches!(e.raw_os_error(), Some(2 | 3 | 1167)) => return Ok(None),
            Err(e) if priprava::druh(e.raw_os_error()) == priprava::Druh::Chraneny => {
                return Err(priprava::ChybaKluca::Chraneny(priprava::podrobnosti(
                    &e,
                    &format!("oddiel {z}"),
                ))
                .do_io());
            }
            Err(e) => {
                posledna = Some(e);
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    }
    let Some(h) = h else {
        let e = posledna.unwrap_or_else(|| io::Error::other("neznáma chyba"));
        zaznam(&format!("zväzok {z}: otvorenie – {}", chyba_text(&e)));
        return Err(priprava::ChybaKluca::Drzany(priprava::podrobnosti(
            &e,
            &format!("otvorenie oddielu {z}"),
        ))
        .do_io());
    };
    if ioctl(&h, IOCTL_VOLUME_IS_OFFLINE, &[], &mut []).is_ok() {
        let r = ioctl(&h, IOCTL_VOLUME_ONLINE, &[], &mut []);
        zaznam(&format!("zväzok {z}: bol offline – online {}", vysledok(&r)));
    }
    let r = ioctl(&h, FSCTL_ALLOW_EXTENDED_DASD_IO, &[], &mut []);
    zaznam(&format!("zväzok {z}: FSCTL_ALLOW_EXTENDED_DASD_IO {}", vysledok(&r)));
    let mut zamknute = Err(io::Error::other("nezamknuté"));
    for _ in 0..20 {
        zamknute = ioctl(&h, FSCTL_LOCK_VOLUME, &[], &mut []);
        if zamknute.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    let odpojene = ioctl(&h, FSCTL_DISMOUNT_VOLUME, &[], &mut []);
    zaznam(&format!("zväzok {z}: uzamknutie {}, odpojenie {}", vysledok(&zamknute), vysledok(&odpojene)));
    if let (Err(e), Err(_)) = (&zamknute, &odpojene) {
        return Err(priprava::ChybaKluca::Drzany(priprava::podrobnosti(
            e,
            &format!("uzamknutie oddielu {z}"),
        ))
        .do_io());
    }
    Ok(Some(h))
}

// ---- disky ----

/// Údaje o disku z jeho rukoväte: info, veľkosť sektora a sériové číslo.
fn citaj_info(cislo: u32, h: &Rukovat, systemove: &BTreeSet<u32>) -> io::Result<(InfoDisku, u32, String)> {
    let dotaz = [0u8; 12]; // StorageDeviceProperty, PropertyStandardQuery
    let mut opis = vec![0u8; 1024];
    let n = ioctl(h, IOCTL_STORAGE_QUERY_PROPERTY, &dotaz, &mut opis)?;
    let text = |posun: u32| -> String {
        let p = posun as usize;
        if p == 0 || p >= n {
            return String::new();
        }
        let koniec = opis[p..n].iter().position(|&c| c == 0).map_or(n, |k| p + k);
        String::from_utf8_lossy(&opis[p..koniec]).trim().to_string()
    };
    let model = [text(u32_na(&opis, 12)), text(u32_na(&opis, 16))]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    // STORAGE_DEVICE_DESCRIPTOR.SerialNumberOffset
    let seriove = text(u32_na(&opis, 24));
    let mut geo = vec![0u8; 256];
    let (velkost, sektor) = match ioctl(h, IOCTL_DISK_GET_DRIVE_GEOMETRY_EX, &[], &mut geo) {
        Ok(_) => (u64_na(&geo, 24), u32_na(&geo, 20).max(512)),
        Err(_) => (0, 512), // médium nie je vložené
    };
    Ok((
        InfoDisku {
            cislo,
            model: if model.is_empty() { "neznámy disk".into() } else { model },
            velkost,
            zbernica: Zbernica::z_windows(u32_na(&opis, 28)),
            vymenitelny: opis[10] != 0,
            systemovy: systemove.contains(&cislo),
        },
        sektor,
        seriove,
    ))
}

fn identita(info: &InfoDisku, seriove: &str) -> priprava::Identita {
    priprava::Identita {
        model: info.model.clone(),
        seriove: seriove.to_string(),
        velkost: info.velkost,
        zbernica: info.zbernica,
    }
}

/// Všetky fyzické disky počítača.
pub fn disky() -> Vec<InfoDisku> {
    let systemove = systemove_disky();
    (0..64)
        .filter_map(|c| {
            let h = otvor(&format!(r"\\.\PhysicalDrive{c}"), 0, 0).ok()?;
            citaj_info(c, &h, &systemove).ok().map(|(i, ..)| i)
        })
        .collect()
}

/// Všetky disky počítača ako kandidáti pri hľadaní kľúča.
fn kandidati() -> Vec<priprava::Kandidat> {
    let systemove = systemove_disky();
    (0..64)
        .filter_map(|c| {
            let h = otvor(&format!(r"\\.\PhysicalDrive{c}"), 0, 0).ok()?;
            let (i, _, s) = citaj_info(c, &h, &systemove).ok()?;
            Some(priprava::Kandidat { cislo: c, identita: identita(&i, &s), systemovy: i.systemovy })
        })
        .collect()
}

/// Číslo disku, ktorý je ten istý kľúč (po výpadku sa číslo môže zmeniť).
fn najdi_kluc(hladany: &priprava::Identita) -> Option<u32> {
    priprava::najdi(&kandidati(), hladany)
}

/// H377: číslo disku toho istého kľúča aj bez pripraveného média (veľkosť 0) – „je kľúč ešte pripojený?“.
fn najdi_kluc_aj_bez_media(hladany: &priprava::Identita) -> Option<u32> {
    priprava::najdi_aj_bez_media(&kandidati(), hladany)
}

/// Rozloženie disku pre denník: štýl a počet oddielov s nenulovou dĺžkou.
fn popis_rozlozenia(h: &Rukovat) -> String {
    let mut out = vec![0u8; 48 + 144 * 128];
    match ioctl(h, IOCTL_DISK_GET_DRIVE_LAYOUT_EX, &[], &mut out) {
        Ok(n) => {
            let styl = match u32_na(&out, 0) {
                0 => "MBR",
                1 => "GPT",
                2 => "bez rozloženia (RAW)",
                _ => "neznáme",
            };
            let pocet = (u32_na(&out, 4) as usize).min(128);
            let oddielov =
                (0..pocet).filter(|i| 48 + 144 * i + 24 <= n && u64_na(&out, 48 + 144 * i + 16) > 0).count();
            format!("{styl}, oddielov {oddielov}")
        }
        Err(e) => format!("nedá sa zistiť ({e})"),
    }
}

/// Buffer zarovnaný na stránku (zápis bez vyrovnávacej pamäte to vyžaduje).
struct Zarovnany {
    ptr: *mut u8,
    vrstva: Layout,
}

impl Zarovnany {
    fn novy() -> Zarovnany {
        let vrstva = Layout::from_size_align(KUS, 4096).expect("platné rozloženie");
        // SAFETY: rozloženie má nenulovú veľkosť.
        let ptr = unsafe { alloc_zeroed(vrstva) };
        assert!(!ptr.is_null(), "nedostatok pamäte");
        Zarovnany { ptr, vrstva }
    }

    fn kus(&mut self, n: usize) -> &mut [u8] {
        assert!(n <= KUS);
        // SAFETY: ptr ukazuje na KUS inicializovaných bajtov, ktoré vlastní tento buffer.
        unsafe { std::slice::from_raw_parts_mut(self.ptr, n) }
    }
}

impl Drop for Zarovnany {
    fn drop(&mut self) {
        // SAFETY: ptr bol alokovaný s týmto rozložením.
        unsafe { dealloc(self.ptr, self.vrstva) };
    }
}

/// Krátko zopakuje operáciu, kým disk hlási, že nie je pripravený (ERROR_NOT_READY 21, ERROR_IO_DEVICE 1117) –
/// najviac asi 2 s (napr. Windows práve znovu číta tabuľku oddielov). Dlhší výpadok rieši obnova spojenia.
fn znova(mut f: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    let mut pokus = 0;
    loop {
        match f() {
            Err(e) if pokus < 8 && matches!(e.raw_os_error(), Some(21) | Some(1117)) => {
                pokus += 1;
                std::thread::sleep(Duration::from_millis(250));
            }
            r => return r,
        }
    }
}

/// Otvorený fyzický disk. Pri zápise drží uzamknuté a odpojené všetky jeho zväzky.
pub struct Disk {
    h: Rukovat,
    pub info: InfoDisku,
    pub sektor: u32,
    /// Uzamknuté zväzky (meno, rukoväť).
    zamky: Vec<(String, Rukovat)>,
    buf: Zarovnany,
    cislo: u32,
    na_zapis: bool,
    /// H371: totožnosť kľúča – po výpadku sa hľadá ten istý.
    identita: priprava::Identita,
    /// H371: počet obnov spojenia počas práce s kľúčom.
    obnov: u32,
    /// H371 (len skúška v CI, `SADIC_SKUSKA_VYPADOK=<MiB>`): umelý výpadok pri zápise bloku presne na tomto mieste.
    skuska_vypadku: Option<u64>,
    /// H377 (len skúška v CI, `SADIC_SKUSKA_NEODPOVEDA=<počet>`): toľko skúšobných zápisov sektora 0 vráti chybu 21
    /// ERROR_NOT_READY, hoci kľúč je pripojený (prípad vlastníka 23. 12.).
    skuska_neodpoveda: u32,
}

impl std::fmt::Debug for Disk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Disk").field("info", &self.info).field("sektor", &self.sektor).finish_non_exhaustive()
    }
}

impl Disk {
    /// Otvorí disk; pri `na_zapis` najprv zruší atribúty offline a iba na čítanie a uzamkne a odpojí všetky jeho
    /// zväzky (Windows do nich potom nezapisuje). Disk sa potom skúšobne prečíta (pri zápise sa prvý sektor aj
    /// zapíše späť nezmenený); ak neodpovedá, čaká sa na ten istý kľúč a otvorí sa znova (H371). **H377:** ak kľúč
    /// hlási „nie je pripravený“ a je stále v zozname diskov, najprv sa čaká a prebúdza
    /// ([`priprava::pockaj_na_pripravenost`]); neodpovedá ani potom → [`priprava::ChybaKluca::Neodpoveda`].
    pub fn otvor(cislo: u32, na_zapis: bool) -> io::Result<Disk> {
        if na_zapis {
            dennik_novy();
        }
        let mut d = Disk::otvor_raz(cislo, na_zapis).map_err(|e| {
            zaznam(&format!("otvorenie disku {cislo}: {}", chyba_text(&e)));
            match priprava::druh(e.raw_os_error()) {
                priprava::Druh::Chraneny => {
                    priprava::ChybaKluca::Chraneny(priprava::podrobnosti(&e, "otvorenie disku na zápis"))
                        .do_io()
                }
                _ => e,
            }
        })?;
        let kde = if na_zapis {
            "skúšobné čítanie a zápis sektora 0"
        } else {
            "skúšobné čítanie sektora 0"
        };
        loop {
            match d.skusobna() {
                Ok(()) => return Ok(d),
                Err(e) => match priprava::druh(e.raw_os_error()) {
                    priprava::Druh::Vypadok => {
                        // H371: kľúč (alebo VHD) len na čítanie hlási pri skúšobnom zápise niekedy 1117/21, nie 19 –
                        // najprv sa opýtať, či je zapisovateľný, a dať jasnú hlášku namiesto „odpojil sa“
                        if na_zapis {
                            let w = ioctl(&d.h, IOCTL_DISK_IS_WRITABLE, &[], &mut []);
                            zaznam(&format!("disk je zapisovateľný: {}", vysledok(&w)));
                            if let Err(w) = w
                                && matches!(priprava::druh(w.raw_os_error()), priprava::Druh::Chraneny)
                            {
                                return Err(priprava::ChybaKluca::Chraneny(priprava::podrobnosti(
                                    &w,
                                    "kontrola ochrany proti zápisu",
                                ))
                                .do_io());
                            }
                        }
                        // H377: kľúč je pripojený, ale „nie je pripravený“ – čakať a prebudiť (nie 4 rýchle obnovy)
                        if priprava::nepripraveny(e.raw_os_error())
                            && d.pritomny_kluc()
                            && priprava::pockaj_na_pripravenost(&mut d, &e, kde, |d| d.skusobna_bez_inej())?
                        {
                            return Ok(d);
                        }
                        priprava::obnov_alebo_chyba(&mut d, &e, kde)?;
                    }
                    priprava::Druh::Chraneny => {
                        return Err(priprava::ChybaKluca::Chraneny(priprava::podrobnosti(
                            &e,
                            "skúšobný zápis sektora 0",
                        ))
                        .do_io());
                    }
                    // iná chyba (ako doteraz) skúšku nezastaví – ukáže sa pri skutočnom zápise alebo čítaní
                    priprava::Druh::Ina => return Ok(d),
                },
            }
        }
    }

    /// H377: skúšobné čítanie sektora 0 a pri zápise aj zápis toho istého obsahu späť – v denníku každé zvlášť
    /// (23. 12. jeden riadok pre oboje nepovedal, ktoré z nich zlyhalo).
    fn skusobna(&mut self) -> io::Result<()> {
        let n = self.sektor as usize;
        let r = self.citaj_buf(0, n, n);
        zaznam(&format!("skúšobné čítanie sektora 0: {}", vysledok(&r)));
        r?;
        if !self.na_zapis {
            return Ok(());
        }
        let r = if self.skuska_neodpoveda > 0 {
            // skúška v CI: kľúč je pripojený, ale zápis hlási „zariadenie nie je pripravené“
            self.skuska_neodpoveda -= 1;
            zaznam(&format!("SKÚŠKA: kľúč neodpovedá (umelá chyba 21, ešte {})", self.skuska_neodpoveda));
            Err(io::Error::from_raw_os_error(21))
        } else {
            self.zapis_buf(0, 0, n)
        };
        zaznam(&format!("skúšobný zápis sektora 0 (nezmenený): {}", vysledok(&r)));
        r
    }

    /// [`Disk::skusobna`] pri prebúdzaní: iná chyba (nie výpadok ani ochrana) skúšku nezastaví – ako v [`Disk::otvor`].
    fn skusobna_bez_inej(&mut self) -> io::Result<()> {
        match self.skusobna() {
            Err(e) if priprava::druh(e.raw_os_error()) == priprava::Druh::Ina => Ok(()),
            r => r,
        }
    }

    /// H377: je ten istý kľúč ešte v zozname diskov počítača (aj bez pripraveného média)?
    fn pritomny_kluc(&self) -> bool {
        let c = najdi_kluc_aj_bez_media(&self.identita);
        zaznam(&format!(
            "kľúč v zozname diskov: {}",
            c.map_or_else(|| "nie".to_string(), |c| format!("áno, disk {c}"))
        ));
        c.is_some()
    }

    /// H377: `pokus`-té prebudenie kľúča, ktorý je pripojený, ale neodpovedá (každý krok a výsledok do denníka):
    /// 1. `IOCTL_STORAGE_CHECK_VERIFY2` – je médium pripravené (TEST UNIT READY);
    /// 2. ak nie, `IOCTL_STORAGE_LOAD_MEDIA2` – načítať médium (kľúč po vysunutí alebo „bezpečnom odobratí“);
    /// 3. od 3. pokusu `IOCTL_DISK_UPDATE_PROPERTIES` – Windows disk znovu vyhodnotí;
    /// 4. nová rukoväť k tomu istému kľúču (aj zámky zväzkov).
    fn prebud_kluc(&mut self, pokus: usize) -> io::Result<()> {
        let c = najdi_kluc_aj_bez_media(&self.identita).unwrap_or(self.cislo);
        match otvor(&format!(r"\\.\PhysicalDrive{c}"), CITAJ_ATRIBUTY, 0) {
            Ok(h) => {
                let r = ioctl(&h, IOCTL_STORAGE_CHECK_VERIFY2, &[], &mut []);
                zaznam(&format!(
                    "prebudenie {pokus}: IOCTL_STORAGE_CHECK_VERIFY2 (médium pripravené): {}",
                    vysledok(&r)
                ));
                if r.is_err() {
                    let r = ioctl(&h, IOCTL_STORAGE_LOAD_MEDIA2, &[], &mut []);
                    zaznam(&format!(
                        "prebudenie {pokus}: IOCTL_STORAGE_LOAD_MEDIA2 (načítanie média): {}",
                        vysledok(&r)
                    ));
                }
                if pokus >= 3 {
                    let r = ioctl(&h, IOCTL_DISK_UPDATE_PROPERTIES, &[], &mut []);
                    zaznam(&format!("prebudenie {pokus}: IOCTL_DISK_UPDATE_PROPERTIES: {}", vysledok(&r)));
                    std::thread::sleep(Duration::from_millis(300));
                }
            }
            Err(e) => {
                zaznam(&format!("prebudenie {pokus}: otvorenie disku {c} na dotaz: {}", chyba_text(&e)))
            }
        }
        self.nova_rukovat(c)
    }

    /// H377: nová rukoväť k tomu istému kľúču (disk `c`) bez skúšobného čítania – stará rukoväť a zámky sa najprv
    /// zavrú. Údaje o disku (veľkosť, model) ostávajú zo začiatku práce.
    fn nova_rukovat(&mut self, c: u32) -> io::Result<()> {
        self.zamky.clear();
        self.h = Rukovat(NEPLATNY);
        let d = Disk::otvor_raz(c, self.na_zapis);
        zaznam(&format!("nová rukoväť k disku {c}: {}", vysledok(&d)));
        let d = d?;
        self.h = d.h;
        self.zamky = d.zamky;
        self.cislo = c;
        self.info.cislo = c;
        Ok(())
    }

    fn otvor_raz(cislo: u32, na_zapis: bool) -> io::Result<Disk> {
        let systemove = systemove_disky();
        let pristup = if na_zapis { GENERIC_READ | GENERIC_WRITE } else { GENERIC_READ };
        let h = otvor(&format!(r"\\.\PhysicalDrive{cislo}"), pristup, BEZ_VYROVNAVANIA)?;
        let (info, sektor, seriove) = citaj_info(cislo, &h, &systemove)?;
        let identita = identita(&info, &seriove);
        let skuska_vypadku = std::env::var("SADIC_SKUSKA_VYPADOK")
            .ok()
            .filter(|_| std::env::var_os("SADIC_SKUSKA").is_some())
            .and_then(|m| m.trim().parse::<u64>().ok())
            .map(|m| m << 20);
        let mut d = Disk {
            h,
            info,
            sektor,
            zamky: Vec::new(),
            buf: Zarovnany::novy(),
            cislo,
            na_zapis,
            identita,
            obnov: 0,
            skuska_vypadku,
            skuska_neodpoveda: std::env::var("SADIC_SKUSKA_NEODPOVEDA")
                .ok()
                .filter(|_| std::env::var_os("SADIC_SKUSKA").is_some())
                .and_then(|n| n.trim().parse::<u32>().ok())
                .unwrap_or(0),
        };
        if na_zapis {
            zaznam(&format!(
                "disk {cislo}: {}, {} B, sektor {sektor} B, {}; rozloženie: {}",
                d.info.model,
                d.info.velkost,
                d.info.zbernica.popis(),
                popis_rozlozenia(&d.h)
            ));
            // atribúty offline a iba na čítanie najprv (zväzky disku offline Windows po zmene pripojí – uzamknú sa nižšie)
            let _ = d.zrus_atributy_disku();
            d.uzamkni_zvazky()?;
        }
        Ok(d)
    }

    /// Uzamkne a odpojí zväzky disku, ktoré ešte nedrží. Hneď po predchádzajúcom zápise Windows oddiely ešte len
    /// pripája – počká sa, kým je zoznam zväzkov rovnaký dvakrát po sebe (najviac asi 3 s).
    fn uzamkni_zvazky(&mut self) -> io::Result<()> {
        let mut zvazky = zvazky_disku_aj_offline(self.cislo);
        for _ in 0..10 {
            std::thread::sleep(Duration::from_millis(300));
            let znova = zvazky_na_disku(self.cislo);
            if znova.iter().all(|z| zvazky.contains(z)) {
                break;
            }
            for z in znova {
                if !zvazky.contains(&z) {
                    zvazky.push(z);
                }
            }
        }
        zaznam(&format!("zväzkov na disku {}: {}", self.cislo, zvazky.len()));
        for z in zvazky {
            if self.zamky.iter().any(|(m, _)| *m == z) {
                continue;
            }
            if let Some(h) = zamkni_zvazok(&z)? {
                self.zamky.push((z, h));
            }
        }
        Ok(())
    }

    /// Zruší atribúty disku offline a iba na čítanie (natrvalo – kľúč má byť zapisovateľný); ochranu v samotnom
    /// kľúči to nezmení (tú zistí [`priprava::Priprava::zapisovatelny`]).
    fn zrus_atributy_disku(&mut self) -> io::Result<()> {
        let mut out = [0u8; 16];
        let r = ioctl(&self.h, IOCTL_DISK_GET_DISK_ATTRIBUTES, &[], &mut out);
        zaznam(&format!(
            "atribúty disku: {}",
            match &r {
                Ok(_) => format!("0x{:x}", u64_na(&out, 8)),
                Err(_) => vysledok(&r),
            }
        ));
        r?;
        if u64_na(&out, 8) & ATRIBUTY_OFFLINE_IBA_CITANIE == 0 {
            return Ok(());
        }
        // SET_DISK_ATTRIBUTES: Version (veľkosť 40), Persist, Attributes, AttributesMask
        let mut vstup = [0u8; 40];
        vstup[0..4].copy_from_slice(&40u32.to_le_bytes());
        vstup[4] = 1;
        vstup[16..24].copy_from_slice(&ATRIBUTY_OFFLINE_IBA_CITANIE.to_le_bytes());
        let r = ioctl(&self.h, IOCTL_DISK_SET_DISK_ATTRIBUTES, &vstup, &mut []);
        zaznam(&format!("zrušenie atribútov offline a iba na čítanie: {}", vysledok(&r)));
        r?;
        let _ = ioctl(&self.h, IOCTL_DISK_UPDATE_PROPERTIES, &[], &mut []);
        std::thread::sleep(Duration::from_millis(500));
        Ok(())
    }

    fn posun(&self, posun: u64) -> io::Result<()> {
        // SAFETY: platná rukoväť; nová poloha sa nevracia (NULL).
        if unsafe { SetFilePointerEx(self.h.0, posun as i64, std::ptr::null_mut(), 0) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// Zapíše dáta od posunu (dĺžka sa doplní nulami na celé sektory) po blokoch 1 MiB. Ak kľúč prestane
    /// odpovedať, počká sa na návrat toho istého kľúča a zápis pokračuje od bloku, ktorý zlyhal (H371).
    pub fn zapis(&mut self, posun: u64, data: &[u8]) -> io::Result<()> {
        let s = self.sektor as usize;
        let n = data.len().div_ceil(s) * s;
        let kus = self.buf.kus(n);
        kus[..data.len()].copy_from_slice(data);
        kus[data.len()..].fill(0);
        priprava::zapis_s_obnovou(self, posun, n).inspect_err(|e| zaznam(&format!("zápis na {posun}: {e}")))
    }

    /// Pripraví kľúč na zápis obrazu (H371, pozri [`priprava`]): atribúty, zväzky, zmazanie rozloženia,
    /// vynulovanie začiatku a konca, nové vyhodnotenie disku Windows a nové otvorenie. Volá sa až po potvrdení
    /// a kontrole, že ide o ten istý disk (a po zálohe údajov starej karty).
    pub fn priprav_na_zapis(&mut self) -> io::Result<()> {
        zaznam("príprava kľúča");
        let r = priprava::priprav(self);
        zaznam(&format!("príprava kľúča: {}; rozloženie: {}", vysledok(&r), popis_rozlozenia(&self.h)));
        r
    }

    /// Zavrie disk aj zámky zväzkov, počká na ten istý kľúč (najviac `cakaj`) a otvorí ho znova vrátane zámkov.
    fn pripoj_znova(&mut self, cakaj: Duration) -> io::Result<()> {
        self.zamky.clear();
        self.h = Rukovat(NEPLATNY);
        let koniec = Instant::now() + cakaj;
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let chyba = match najdi_kluc(&self.identita) {
                Some(c) => {
                    let r = Disk::otvor_raz(c, self.na_zapis).and_then(|mut d| {
                        let n = d.sektor as usize;
                        d.citaj_buf(0, n, n).map(|_| d)
                    });
                    match r {
                        Ok(d) => {
                            zaznam(&format!("kľúč je späť ako disk {c} – otvorený znova"));
                            self.h = d.h;
                            self.zamky = d.zamky;
                            self.cislo = c;
                            self.info.cislo = c;
                            return Ok(());
                        }
                        Err(e) if priprava::je_chyba_kluca(&e) => return Err(e),
                        Err(e) => e,
                    }
                }
                None => io::Error::other("kľúč nie je v zozname diskov počítača"),
            };
            if Instant::now() >= koniec {
                zaznam(&format!("kľúč sa do {} s nevrátil: {chyba}", cakaj.as_secs()));
                return Err(chyba);
            }
        }
    }

    /// Zapíše `n` bajtov buffera od `od` na posun.
    fn zapis_buf(&mut self, posun: u64, od: usize, n: usize) -> io::Result<()> {
        assert!(od + n <= KUS);
        self.posun(posun)?;
        let mut zapisane = 0u32;
        // SAFETY: buffer je zarovnaný (od je násobok sektora) a má od + n bajtov.
        if unsafe {
            WriteFile(self.h.0, self.buf.ptr.add(od).cast(), n as u32, &mut zapisane, std::ptr::null_mut())
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        if zapisane as usize != n {
            return Err(io::Error::other(format!("zapísaných {zapisane} z {n} bajtov")));
        }
        Ok(())
    }

    /// Prečíta `ciel.len()` bajtov od posunu; ak kľúč prestane odpovedať, obnoví spojenie a číta znova.
    pub fn citaj(&mut self, posun: u64, ciel: &mut [u8]) -> io::Result<()> {
        let s = self.sektor as usize;
        let n = ciel.len().div_ceil(s) * s;
        let len = ciel.len();
        loop {
            match znova(|| self.citaj_buf(posun, n, len)) {
                Ok(()) => break,
                Err(e) if priprava::druh(e.raw_os_error()) == priprava::Druh::Vypadok => {
                    let kde = format!("čítanie na {} MiB od začiatku disku", posun >> 20);
                    zaznam(&format!("{kde}: {}", chyba_text(&e)));
                    // H377: pripojený kľúč, ktorý „nie je pripravený“ – najprv čakať a prebudiť
                    if priprava::nepripraveny(e.raw_os_error())
                        && self.pritomny_kluc()
                        && priprava::pockaj_na_pripravenost(self, &e, &kde, |d| {
                            znova(|| d.citaj_buf(posun, n, len))
                        })?
                    {
                        break;
                    }
                    priprava::obnov_alebo_chyba(self, &e, &kde)?;
                }
                Err(e) => return Err(e),
            }
        }
        ciel.copy_from_slice(&self.buf.kus(n)[..len]);
        Ok(())
    }

    fn citaj_buf(&mut self, posun: u64, n: usize, treba: usize) -> io::Result<()> {
        self.posun(posun)?;
        let mut precitane = 0u32;
        // SAFETY: buffer je zarovnaný a má aspoň n bajtov.
        if unsafe { ReadFile(self.h.0, self.buf.ptr.cast(), n as u32, &mut precitane, std::ptr::null_mut()) }
            == 0
        {
            return Err(io::Error::last_os_error());
        }
        if (precitane as usize) < treba {
            return Err(io::Error::other(format!("prečítaných {precitane} z {treba} bajtov")));
        }
        Ok(())
    }

    /// Dokončí zápis (všetko je fyzicky na médiu – vyprázdnenie vyrovnávacej pamäte kľúča).
    pub fn dokonci(&mut self) -> io::Result<()> {
        // SAFETY: platná rukoväť.
        if unsafe { FlushFileBuffers(self.h.0) } == 0 {
            let e = io::Error::last_os_error();
            zaznam(&format!("vyprázdnenie: {}", chyba_text(&e)));
            if priprava::druh(e.raw_os_error()) == priprava::Druh::Vypadok {
                return Err(
                    priprava::ChybaKluca::Odpojil(priprava::podrobnosti(&e, "dokončenie zápisu")).do_io()
                );
            }
            return Err(e);
        }
        Ok(())
    }

    /// Povie Windows, aby znovu prečítal tabuľku oddielov – až po overení, lebo Windows po pripojení
    /// oddielu FAT32 doň sám zapisuje (napr. priečinok System Volume Information). H371: nové zväzky v stave
    /// offline sa dajú online.
    pub fn ohlas_nove_oddiely(&mut self) {
        let r = ioctl(&self.h, IOCTL_DISK_UPDATE_PROPERTIES, &[], &mut []);
        zaznam(&format!(
            "ohlásenie nových oddielov: {}; rozloženie: {}",
            vysledok(&r),
            popis_rozlozenia(&self.h)
        ));
        if !self.na_zapis {
            return;
        }
        for _ in 0..12 {
            std::thread::sleep(Duration::from_millis(250));
            if !zvazky_na_disku(self.cislo).is_empty() {
                break;
            }
        }
        for z in zvazky_na_disku(self.cislo) {
            let Ok(h) = otvor(&z, GENERIC_READ | GENERIC_WRITE, 0) else { continue };
            if ioctl(&h, IOCTL_VOLUME_IS_OFFLINE, &[], &mut []).is_ok() {
                let r = ioctl(&h, IOCTL_VOLUME_ONLINE, &[], &mut []);
                zaznam(&format!("nový zväzok {z} bol offline – online {}", vysledok(&r)));
            }
        }
    }
}

impl priprava::Zapis for Disk {
    fn zapis_raz(&mut self, posun: u64, od: usize, n: usize) -> io::Result<()> {
        if let Some(m) = self.skuska_vypadku
            && posun == m
        {
            // skúška v CI: rukoväť sa zavrie ako pri odpojení kľúča a ohlási sa „zariadenie nie je pripojené“
            // (H377: ERROR_DEVICE_NOT_CONNECTED 1167 – obnova spojenia; „nie je pripravený“ 21 skúša
            // `SADIC_SKUSKA_NEODPOVEDA` cez prebúdzanie)
            self.skuska_vypadku = None;
            self.zamky.clear();
            self.h = Rukovat(NEPLATNY);
            zaznam(&format!("SKÚŠKA: umelý výpadok na {} MiB", posun >> 20));
            return Err(io::Error::from_raw_os_error(1167));
        }
        let r = znova(|| self.zapis_buf(posun, od, n));
        if let Err(e) = &r {
            zaznam(&format!("zápis {n} B na {posun} ({} MiB): {}", posun >> 20, chyba_text(e)));
        }
        r
    }

    fn obnov(&mut self) -> io::Result<()> {
        zaznam(&format!("výpadok – čakám na návrat kľúča (obnova {})", self.obnov));
        self.pripoj_znova(Duration::from_millis(priprava::CAKANIE_NA_NAVRAT_MS))
    }

    fn obnovy(&mut self) -> &mut u32 {
        &mut self.obnov
    }

    fn pritomny(&mut self) -> bool {
        self.pritomny_kluc()
    }

    fn prebud(&mut self, pokus: usize) -> io::Result<()> {
        self.prebud_kluc(pokus)
    }

    fn cakaj(&mut self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }

    fn zaznamenaj(&mut self, riadok: &str) {
        zaznam(riadok);
    }
}

impl priprava::Priprava for Disk {
    fn zrus_atributy(&mut self) -> io::Result<()> {
        self.zrus_atributy_disku()
    }

    fn zapisovatelny(&mut self) -> io::Result<()> {
        let r = ioctl(&self.h, IOCTL_DISK_IS_WRITABLE, &[], &mut []).map(|_| ());
        zaznam(&format!("disk je zapisovateľný: {}", vysledok(&r)));
        r
    }

    fn odpoj_zvazky(&mut self) -> io::Result<()> {
        self.uzamkni_zvazky()
    }

    fn zmaz_rozlozenie(&mut self) {
        let r = ioctl(&self.h, IOCTL_DISK_DELETE_DRIVE_LAYOUT, &[], &mut []);
        zaznam(&format!("IOCTL_DISK_DELETE_DRIVE_LAYOUT: {}", vysledok(&r)));
        let mut vstup = [0u8; 24];
        vstup[0..4].copy_from_slice(&2u32.to_le_bytes()); // PARTITION_STYLE_RAW
        let r = ioctl(&self.h, IOCTL_DISK_CREATE_DISK, &vstup, &mut []);
        zaznam(&format!("IOCTL_DISK_CREATE_DISK (RAW): {}", vysledok(&r)));
    }

    fn vynuluj(&mut self, posun: u64, dlzka: u64) -> io::Result<()> {
        let nuly = vec![0u8; KUS];
        let mut p = 0;
        while p < dlzka {
            let n = (KUS as u64).min(dlzka - p) as usize;
            self.zapis(posun + p, &nuly[..n])?;
            p += n as u64;
        }
        self.dokonci()?;
        zaznam(&format!("vynulované {dlzka} B od {posun}"));
        Ok(())
    }

    fn ohlas_a_pockaj(&mut self) {
        // zámky starých zväzkov sa uvoľnia – ich oddiely už nie sú (rozloženie zmazané, začiatok aj koniec vynulované)
        self.zamky.clear();
        let r = ioctl(&self.h, IOCTL_DISK_UPDATE_PROPERTIES, &[], &mut []);
        zaznam(&format!("IOCTL_DISK_UPDATE_PROPERTIES: {}", vysledok(&r)));
        for _ in 0..20 {
            if zvazky_na_disku(self.cislo).is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    fn otvor_znova(&mut self) -> io::Result<()> {
        zaznam("nové otvorenie kľúča po vyčistení rozloženia");
        // čerstvá rukoväť na disk, ktorý Windows práve znovu vyhodnotil (číslo disku sa môže zmeniť)
        self.pripoj_znova(Duration::from_millis(priprava::CAKANIE_NA_NAVRAT_MS))
    }

    fn velkost(&self) -> u64 {
        self.info.velkost
    }

    fn sektor(&self) -> u32 {
        self.sektor
    }
}

impl crate::ciel::Ciel for Disk {
    fn sektor(&self) -> u32 {
        self.sektor
    }
    fn velkost(&self) -> u64 {
        self.info.velkost
    }
    fn zapis(&mut self, posun: u64, data: &[u8]) -> io::Result<()> {
        Disk::zapis(self, posun, data)
    }
    fn citaj(&mut self, posun: u64, ciel: &mut [u8]) -> io::Result<()> {
        Disk::citaj(self, posun, ciel)
    }
    fn dokonci(&mut self) -> io::Result<()> {
        Disk::dokonci(self)
    }
}
