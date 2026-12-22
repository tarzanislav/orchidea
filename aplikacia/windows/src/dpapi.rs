//! Trezor tajomstiev vo Windows – **DPAPI** (`CryptProtectData` / `CryptUnprotectData`, crypt32): kľúč odvodí
//! Windows z prihlásenia používateľa, súbor teda prečíta len ten istý účet Windows. Navyše vlastná
//! entropia aplikácie (iný program toho istého účtu súbor bez nej neodomkne len tak). Bez okna s otázkou
//! (`CRYPTPROTECT_UI_FORBIDDEN`).

#![allow(unsafe_code)]

use orchidea_aplikacia::Trezor;
use std::ffi::c_void;
use std::io;

#[repr(C)]
struct DataBlob {
    velkost: u32,
    data: *mut u8,
}

#[link(name = "crypt32")]
unsafe extern "system" {
    fn CryptProtectData(
        vstup: *const DataBlob,
        popis: *const u16,
        entropia: *const DataBlob,
        rezerva: *mut c_void,
        vyzva: *mut c_void,
        priznaky: u32,
        vystup: *mut DataBlob,
    ) -> i32;
    fn CryptUnprotectData(
        vstup: *const DataBlob,
        popis: *mut *mut u16,
        entropia: *const DataBlob,
        rezerva: *mut c_void,
        vyzva: *mut c_void,
        priznaky: u32,
        vystup: *mut DataBlob,
    ) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LocalFree(h: *mut c_void) -> *mut c_void;
    fn GetLastError() -> u32;
}

const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;
/// Entropia aplikácie (nie je tajomstvo – len oddelí súbory Orchidey od iných programov s DPAPI bez entropie).
const ENTROPIA: &[u8] = b"ORCHIDEA aplikacia H368 v1";

/// DPAPI pre súčasný účet Windows.
#[derive(Debug, Clone, Copy, Default)]
pub struct TrezorDpapi;

fn blob(d: &[u8]) -> DataBlob {
    DataBlob { velkost: d.len() as u32, data: d.as_ptr() as *mut u8 }
}

/// Prevezme výstup DPAPI do `Vec` a uvoľní pamäť systému.
fn prevezmi(b: &DataBlob) -> Vec<u8> {
    if b.data.is_null() {
        return Vec::new();
    }
    // SAFETY: DPAPI vrátila `velkost` bajtov na `data` (LocalAlloc) – skopírujú sa a pamäť sa uvoľní
    unsafe {
        let v = std::slice::from_raw_parts(b.data, b.velkost as usize).to_vec();
        LocalFree(b.data as *mut c_void);
        v
    }
}

impl Trezor for TrezorDpapi {
    fn zamkni(&self, data: &[u8]) -> io::Result<Vec<u8>> {
        let (vstup, entropia) = (blob(data), blob(ENTROPIA));
        let mut vystup = DataBlob { velkost: 0, data: std::ptr::null_mut() };
        let popis: Vec<u16> = "Orchidea".encode_utf16().chain(Some(0)).collect();
        // SAFETY: vstupné bloky ukazujú na živé rezy (DPAPI ich len číta), výstup vyplní systém
        let ok = unsafe {
            CryptProtectData(
                &vstup,
                popis.as_ptr(),
                &entropia,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut vystup,
            )
        };
        if ok == 0 {
            // SAFETY: bez parametrov
            let e = unsafe { GetLastError() };
            return Err(io::Error::other(format!("DPAPI: zamknutie zlyhalo (kód {e})")));
        }
        Ok(prevezmi(&vystup))
    }

    fn odomkni(&self, data: &[u8]) -> io::Result<Vec<u8>> {
        let (vstup, entropia) = (blob(data), blob(ENTROPIA));
        let mut vystup = DataBlob { velkost: 0, data: std::ptr::null_mut() };
        // SAFETY: ako pri zamknutí; popis netreba (null)
        let ok = unsafe {
            CryptUnprotectData(
                &vstup,
                std::ptr::null_mut(),
                &entropia,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut vystup,
            )
        };
        if ok == 0 {
            // SAFETY: bez parametrov
            let e = unsafe { GetLastError() };
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("DPAPI: súbor sa nedá odomknúť (iný účet alebo počítač?, kód {e})"),
            ));
        }
        Ok(prevezmi(&vystup))
    }
}

/// Skúška trezora pri samoteste: zamknuté nesmie obsahovať pôvodný text a musí sa dať odomknúť.
pub fn skuska() -> bool {
    let t = TrezorDpapi;
    let d = b"skuska-trezora-orchidea";
    match t.zamkni(d) {
        Ok(z) => !z.windows(d.len()).any(|w| w == d) && t.odomkni(&z).ok().as_deref() == Some(&d[..]),
        Err(_) => false,
    }
}
