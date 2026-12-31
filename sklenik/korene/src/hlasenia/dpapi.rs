//! Ochrana súboru systémom Windows (DPAPI – `CryptProtectData`/`CryptUnprotectData`, dokumentácia Microsoft
//! dpapi.h): obsah otvorí len ten istý používateľ Windows na tom istom počítači. Bez okna, bez otázok.
#![allow(unsafe_code)]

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
}

/// CRYPTPROTECT_UI_FORBIDDEN – nikdy nič nepýtať.
const BEZ_OKNA: u32 = 0x1;

/// `chran` = zašifrovať, inak rozšifrovať; `ucel` oddeľuje naše bloky od blokov iných programov.
fn volaj(data: &[u8], ucel: &[u8], chran: bool) -> io::Result<Vec<u8>> {
    let mut kopia = data.to_vec();
    let mut ucel = ucel.to_vec();
    let vstup = Blok { dlzka: kopia.len() as u32, data: kopia.as_mut_ptr() };
    let entropia = Blok { dlzka: ucel.len() as u32, data: ucel.as_mut_ptr() };
    let mut vystup = Blok { dlzka: 0, data: std::ptr::null_mut() };
    let (nic, bez_mena) = (std::ptr::null_mut(), std::ptr::null_mut());
    // SAFETY: vstupné bloky ukazujú na živé vektory s udanou dĺžkou; výstupný blok vyplní systém (LocalAlloc);
    // popis je nepovinný (NULL).
    let ok = unsafe {
        if chran {
            CryptProtectData(&vstup, std::ptr::null(), &entropia, nic, nic, BEZ_OKNA, &mut vystup)
        } else {
            CryptUnprotectData(&vstup, bez_mena, &entropia, nic, nic, BEZ_OKNA, &mut vystup)
        }
    };
    let chyba = io::Error::last_os_error();
    super::oh2::vymaz(&mut kopia);
    if ok == 0 || vystup.data.is_null() {
        return Err(chyba);
    }
    // SAFETY: systém vrátil blok s dĺžkou `vystup.dlzka`; po skopírovaní sa vynuluje a uvoľní práve raz.
    let v = unsafe {
        let blok = std::slice::from_raw_parts_mut(vystup.data, vystup.dlzka as usize);
        let v = blok.to_vec();
        super::oh2::vymaz(blok);
        LocalFree(vystup.data.cast());
        v
    };
    Ok(v)
}

/// Zašifruje obsah pre terajšieho používateľa Windows.
pub fn chran(data: &[u8], ucel: &[u8]) -> io::Result<Vec<u8>> {
    volaj(data, ucel, true)
}

/// Otvorí obsah zašifrovaný [`chran`] s tým istým účelom.
pub fn otvor(blok: &[u8], ucel: &[u8]) -> io::Result<Vec<u8>> {
    volaj(blok, ucel, false)
}
