//! **Vlastný softvérový dekodér H.264 (AVC)** podľa ITU-T H.264 – pre 06 RPi 5 a krabičky bez hardvérového
//! dekodéra H.264. Rozhranie snímok bude rovnaké ako pri `hevc-dekoder` (`zapis_nv12`, `id_paketu`, `popis`).
//!
//! Stav: krok H2 – entropické dekódovanie CAVLC ([`cavlc`]).

pub mod cavlc;
