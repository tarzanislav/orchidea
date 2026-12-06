//! **Vlastný softvérový dekodér H.264 (AVC)** podľa ITU-T H.264 – pre 06 RPi 5 a krabičky bez hardvérového
//! dekodéra H.264. Rozhranie snímok bude rovnaké ako pri `hevc-dekoder` (`zapis_nv12`, `id_paketu`, `popis`).
//!
//! Stav: krok H2a – rezy I s CAVLC: entropické dekódovanie ([`cavlc`]), makrobloky ([`makroblok`]),
//! vnútrosnímková predikcia ([`intra`]), škálovanie a spätná transformácia ([`transformacia`]).

pub mod cavlc;
pub mod dekoder;
pub mod inter;
pub mod intra;
pub mod makroblok;
pub mod odblokovanie;
pub mod pohyb;
pub mod transformacia;

pub use dekoder::{Dekoder, Obraz};

#[cfg(test)]
mod skusky;
