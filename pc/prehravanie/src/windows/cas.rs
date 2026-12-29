// SPDX-License-Identifier: Apache-2.0
//! Presné hodiny systému – tie isté, ktorými Windows označuje zobrazené snímky a zvuk.

use std::sync::OnceLock;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

fn za_sekundu() -> f64 {
    static F: OnceLock<f64> = OnceLock::new();
    *F.get_or_init(|| {
        let mut f = 0i64;
        // SAFETY: zapíše jedno číslo do platnej premennej; od Windows XP nezlyhá
        let _ = unsafe { QueryPerformanceFrequency(&mut f) };
        f.max(1) as f64
    })
}

/// Čas počítadla v sekundách.
pub fn z_pocitadla(qpc: i64) -> f64 {
    qpc as f64 / za_sekundu()
}

/// Teraz, v sekundách od spustenia systému.
pub fn teraz() -> f64 {
    let mut t = 0i64;
    // SAFETY: zapíše jedno číslo do platnej premennej
    let _ = unsafe { QueryPerformanceCounter(&mut t) };
    z_pocitadla(t)
}

/// Čas počítadla v nanosekundách, bez zaokrúhľovacej chyby.
pub fn ns_z_pocitadla(qpc: i64) -> i64 {
    (i128::from(qpc) * 1_000_000_000 / za_sekundu() as i128) as i64
}

/// Teraz v nanosekundách; rovnaké hodiny používa zvuková karta aj skladanie obrazovky.
pub fn teraz_ns() -> i64 {
    let mut t = 0i64;
    // SAFETY: zapíše jedno číslo do platnej premennej
    let _ = unsafe { QueryPerformanceCounter(&mut t) };
    ns_z_pocitadla(t)
}

/// Koľko milisekúnd prešlo od posledného pohybu myši alebo stlačenia (presnosť asi 16 ms). Povie len čas, nie čo to
/// bolo.
pub fn od_vstupu_ms() -> Option<u32> {
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: štruktúra má vyplnenú veľkosť a žije počas volania
    unsafe { GetLastInputInfo(&mut i).as_bool().then(|| GetTickCount().wrapping_sub(i.dwTime)) }
}
