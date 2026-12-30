// SPDX-License-Identifier: Apache-2.0
//! Volania systému Windows. Nebezpečný kód je len tu; navonok sú bezpečné typy.

pub mod bdenie;
pub mod budik;
pub mod cas;
pub mod dekoder;
pub mod grafika;
pub mod h264;
pub mod hevc;
pub mod karta;
pub mod kontrola;
pub mod moznosti;
pub mod obraz;
pub mod obrazovka;
pub mod platno;
pub mod plocha;
pub mod prehravac;
pub mod premietac;
pub mod shader;
#[cfg(any(test, feature = "ukazky"))]
pub mod skuska_karty;
pub mod strazca_zvuku;
pub mod titulky;
pub mod vzor;
pub mod zataz;
pub mod zataz_karty;
pub mod zvuk;

pub use ::windows::Win32::Foundation::HWND;
pub use ::windows::core::Result;
