//! Volania jadra Linuxu (jediný modul s `unsafe`): `ioctl` so štruktúrou a monotónny čas.

#![allow(unsafe_code)]

use std::ffi::{c_int, c_ulong, c_void};
use std::io;

unsafe extern "C" {
    fn ioctl(fd: c_int, poziadavka: c_ulong, ...) -> c_int;
    fn clock_gettime(hodiny: c_int, cas: *mut CasJadra) -> c_int;
}

/// `struct timespec` knižnice C (sekundy a nanosekundy v šírke `long` – na 32-bitových systémoch 32 bitov).
#[repr(C)]
struct CasJadra {
    sekundy: std::ffi::c_long,
    nanosekundy: std::ffi::c_long,
}

/// `ioctl` so štruktúrou `T` (veľkosť je zakódovaná v požiadavke); pri prerušení signálom (EINTR) znova.
pub fn ioctl_raz<T: Copy>(fd: c_int, poziadavka: c_ulong, s: &mut T) -> io::Result<()> {
    loop {
        // SAFETY: `s` je platná štruktúra s veľkosťou z požiadavky; ukazovatele v nej zaručuje volajúci
        if unsafe { ioctl(fd, poziadavka, s as *mut T as *mut c_void) } >= 0 {
            return Ok(());
        }
        let e = io::Error::last_os_error();
        if e.raw_os_error() != Some(4) {
            return Err(e);
        }
    }
}

/// H118: `ioctl` s celým číslom **hodnotou** (nie ukazovateľ) – napr. `SNDRV_PCM_IOCTL_PAUSE`, ktorého argument jadro
/// berie priamo ako `push` (`snd_pcm_common_ioctl`); pri prerušení signálom (EINTR) znova.
// H132: volá ho len `vystup` (zostavuje sa len pre 64 bitov) – na 32-bitovom ARM (ARMv6, ARMv7) inak dead_code
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn ioctl_hodnotou(fd: c_int, poziadavka: c_ulong, hodnota: c_ulong) -> io::Result<()> {
    loop {
        // SAFETY: argument je celé číslo (hodnota), nie ukazovateľ; deskriptor kontroluje jadro
        if unsafe { ioctl(fd, poziadavka, hodnota) } >= 0 {
            return Ok(());
        }
        let e = io::Error::last_os_error();
        if e.raw_os_error() != Some(4) {
            return Err(e);
        }
    }
}

/// Monotónny čas (CLOCK_MONOTONIC) v ns – ten istý zdroj ako časové značky ALSA a hodiny prehrávania.
// `long` je na 32-bitových systémoch i32 – prevod tam treba
#[allow(clippy::unnecessary_cast)]
pub fn monotonny_ns() -> i64 {
    let mut t = CasJadra { sekundy: 0, nanosekundy: 0 };
    // SAFETY: CLOCK_MONOTONIC (1) a ukazovateľ na platnú štruktúru, ktorá žije počas volania
    if unsafe { clock_gettime(1, &mut t) } != 0 {
        return 0;
    }
    (t.sekundy as i64).saturating_mul(1_000_000_000).saturating_add(t.nanosekundy as i64)
}
