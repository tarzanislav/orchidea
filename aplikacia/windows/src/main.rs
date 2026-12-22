//! **Orchidea pre Windows 10/11 64-bit** (H368) – server médií S3 a živá TV (IPTV) s ľavým menu ako na TV.
//! `orchidea` – okno; `orchidea --samotest <výstup.png> [kroky …]` – samotest v CI (`orchidea_aplikacia::samotest`).
//!
//! Okno ([`okno`]) a trezor DPAPI ([`dpapi`]) sú vlastné väzby na user32, gdi32, kernel32 a crypt32; všetko ostatné
//! je jadro `orchidea-aplikacia` (rovnaké pre Android). Nastavenia: `%APPDATA%\Orchidea`.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(any(windows, kontrola_win))]
mod dpapi;
#[cfg(any(windows, kontrola_win))]
mod okno;

fn main() {
    let argumenty: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(any(windows, kontrola_win))]
    {
        std::process::exit(okno::spusti(&argumenty));
    }
    #[cfg(not(any(windows, kontrola_win)))]
    {
        let _ = argumenty;
        eprintln!(
            "Orchidea: táto aplikácia je pre Windows 10/11 (64-bit). Jadro sa skúša všade: \
             cargo test -p orchidea-aplikacia"
        );
        std::process::exit(1);
    }
}
