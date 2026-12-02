//! # Výstup zvuku ALSA (LÝRA)
//!
//! Vlastný zápis zvuku do zvukovej karty cez rozhranie jadra Linuxu (`/dev/snd/pcmC*D*p`, ovládacie prvky
//! `/dev/snd/controlC*`) bez knižníc – pre jadro prehrávania LÝRA (R5d) v `lyra-mpv` a v ďalších prehrávačoch.
//! Kód je prevzatý z KLÍČA (R226, R229, R230, R261, R263 – overený na krabičkách), aby ho mohli používať aj
//! balíky nad vrstvou 2. Rozhranie pre prehrávač: [`vystup::najdi_vystup`] → [`vystup::PrudZvuku::otvor`] →
//! [`vystup::PrudZvuku::zapis_hdmi`] (`ZvukHdmi` z jadra prehrávania) a [`vystup::PrudZvuku::meranie`]
//! (`MeranieZvuku` pre hodiny prehrávania).
//!
//! **Chladný systém:** zápis je neblokujúci (deskriptor do `poll` – `PrudZvuku::fd`), perióda 20–250 ms a buffer
//! 0,4–1 s – zvuková karta budí procesor zriedka.

#![deny(unsafe_code)]

// Rozhranie jadra Linuxu (ALSA, `ioctl`) – na iných systémoch (Windows, WebAssembly, macOS) je balík prázdny,
// aby sa pracovný priestor prekladal všade. Výstup (`vystup`) je zatiaľ len pre 64-bitové jadro (ako v KLÍČI);
// štruktúry `alsa` pre 32-bitové jadro sú overené kontrolou veľkostí, ale bez výstupu ich nič nepoužíva.
#[cfg(target_os = "linux")]
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub mod alsa;
#[cfg(target_os = "linux")]
pub mod cesta;
#[cfg(target_os = "linux")]
mod sys;
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
pub mod vystup;

#[cfg(target_os = "linux")]
pub use sys::monotonny_ns;
