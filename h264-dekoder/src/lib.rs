//! **Vlastný softvérový dekodér H.264 (AVC)** podľa ITU-T H.264 – pre 06 RPi 5 a krabičky bez hardvérového
//! dekodéra H.264. Rozhranie snímok bude rovnaké ako pri `hevc-dekoder` (`zapis_nv12`, `id_paketu`, `popis`).
//!
//! Stav (6. 12.): kroky H2 a H3 – profily Baseline (bez FMO/ASO), Main a High s 8 bitmi 4:2:0 a
//! snímkami: rezy I, P, B ([`makroblok`], [`pohyb`]), vnútrosnímková predikcia 4 × 4, 8 × 8, 16 × 16 ([`intra`]),
//! interpolácia ([`inter`]), priama, dvojsmerná a vážená predikcia, transformácie 4 × 4 a 8 × 8 s maticami
//! kvantovania ([`transformacia`]), odblokovanie ([`odblokovanie`]). Entropické dekódovanie CAVLC aj CABAC
//! ([`entropia`], [`cabac`], tabuľky [`cabac_init`]). Chýbajú polia/MBAFF a viac ako 8 bitov.

pub mod cabac;
pub mod cabac_init;
pub mod cavlc;
pub mod dekoder;
pub mod entropia;
pub mod inter;
pub mod intra;
pub mod makroblok;
#[cfg(target_arch = "aarch64")]
mod neon;
pub mod obraz;
pub mod odblokovanie;
pub mod pohyb;
pub mod transformacia;

pub use dekoder::{Dekoder, Obraz, Statistika};

#[cfg(test)]
mod skusky;
