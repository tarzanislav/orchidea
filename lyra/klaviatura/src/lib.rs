//! **Klaviatúra** (H435, vlákno D) – hudobná hra v LÝRE (záložka Hry → Hudba). Návrh:
//! `docs/lyra-hra-klaviatura.md` (vetva `a-h435-klaviatura`). Tento balík je **hudobný stroj** bez obrazovky:
//!
//! - [`ladenie`] – frekvencia tónu v rovnomerne temperovanom ladení s a¹ = 440 Hz (predvolené) alebo 432 Hz;
//! - [`klavir`] – syntéza klavíra: aditívna s neharmonickosťou tuhej struny (Fletcher 1964), dvojstupňový útlm,
//!   úder podľa sily, tlmič pri pustení; polyfónia 16 hlasov, stereo podľa výšky, obmedzovač na konci;
//! - [`abc`] – zápis skladieb v podmnožine textovej notácie **ABC 2.1** (učiteľ ho prečíta aj upraví v Poznámkovom
//!   bloku) → noty s časom v tikoch (480 na štvrťovú notu);
//! - [`klavesy`] – USB klávesnica ako klavír podľa **fyzickej polohy klávesu** (kód evdev), nie podľa písmena –
//!   na slovenskom QWERTZ aj anglickom QWERTY rovnako.
//!
//! Obrazovky (štýly Dážď nôt, Maják …), profily, skóre a režim pre triedu sú v spoločnom hernom rámci (H436).
//! Všetko deterministické (rovnaký vstup = rovnaký zvuk), bez vlákien a bez pamäte počas hrania.

pub mod abc;
pub mod akordy;
pub mod hra;
pub mod kalibracia;
pub mod klavesy;
pub mod klavir;
pub mod ladenie;
pub mod sprievod;

/// Vzorkovacia frekvencia výstupu (ako HDMI).
pub const FS: f64 = 48_000.0;

/// Vstavané skladby (meno súboru, zápis ABC) – len voľné diela vo vlastnej úprave.
pub const SKLADBY: &[(&str, &str)] = &[
    ("ticha-noc", include_str!("../skladby/ticha-noc.abc")),
    ("oda-na-radost", include_str!("../skladby/oda-na-radost.abc")),
    ("kanon-d", include_str!("../skladby/kanon-d.abc")),
];

#[cfg(test)]
mod skusky_skladieb;
