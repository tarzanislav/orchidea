// SPDX-License-Identifier: Apache-2.0
//! Vlastné volania Windows (kernel32, user32).

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThread() -> *mut c_void;
    fn SetThreadPriority(vlakno: *mut c_void, priorita: i32) -> i32;
    fn GetDiskFreeSpaceExW(
        cesta: *const u16,
        volne: *mut u64,
        celkom: *mut u64,
        volne_celkom: *mut u64,
    ) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetSystemMetrics(co: i32) -> i32;
}

/// Toto vlákno ustúpi všetkému ostatnému – procesorom aj diskom.
pub fn na_pozadi() {
    const THREAD_MODE_BACKGROUND_BEGIN: i32 = 0x0001_0000;
    // SAFETY: GetCurrentThread vracia vždy platný zástupný odkaz na toto vlákno
    unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
    }
}

/// Vypína sa počítač alebo sa človek odhlasuje?
pub fn vypina_sa() -> bool {
    const SM_SHUTTINGDOWN: i32 = 0x2000;
    // SAFETY: volanie bez predpokladov
    unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
}

pub fn volne_miesto(cesta: &Path) -> Option<u64> {
    let c: Vec<u16> = cesta.as_os_str().encode_wide().chain(Some(0)).collect();
    let (mut volne, mut celkom, mut vsetko) = (0u64, 0u64, 0u64);
    // SAFETY: cesta je UTF-16 zakončená nulou, výstupy sú platné ukazovatele na u64
    let ok = unsafe { GetDiskFreeSpaceExW(c.as_ptr(), &mut volne, &mut celkom, &mut vsetko) };
    (ok != 0).then_some(volne)
}
