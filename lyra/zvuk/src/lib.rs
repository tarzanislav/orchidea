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

pub mod alsa;
pub mod cesta;
mod sys;
#[cfg(target_pointer_width = "64")]
pub mod vystup;

pub use sys::monotonny_ns;
