//! **Rozbor syntaxe H.264 (AVC)** – základ vlastného softvérového dekodéra H.264 (06 RPi 5 a krabičky bez
//! hardvérového dekodéra).
//!
//! Podľa normy ITU-T H.264: jednotky NAL ([`nal`]), parametrické sady SPS a PPS s VUI a maticami kvantovania
//! ([`parametre`]), hlavička rezu, úložisko sád ([`rez`]). Tok Annex B a odstránenie bajtov ochrany proti
//! emulácii sú rovnaké ako pri HEVC (balík `hevc`). Každá hodnota sa kontroluje voči hraniciam normy.

pub mod nal;
pub mod obrazy;
pub mod parametre;
pub mod rez;

pub use nal::HlavickaNal;
pub use obrazy::{Odkaz, SpravaObrazov, Udalost};
pub use parametre::{Pps, Sps};
pub use rez::{HlavickaRezu, Sady, TypRezu};

#[cfg(test)]
mod skusky;
