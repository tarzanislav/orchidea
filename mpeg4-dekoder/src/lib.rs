// SPDX-License-Identifier: Apache-2.0
//! **Vlastný dekodér obrazu MPEG-4 časť 2** podľa ISO/IEC 14496-2: filmy DivX (od verzie 4) a Xvid, staršie kamery a
//! telefóny. Patenty z portfólia MPEG-4 Visual vypršali, posledný 19. 7. 2026 (`plan-formatov.md`, bod A7).
//!
//! **Rozsah:** obdĺžnikový obraz, 8 bitov, 4:2:0, profily Simple a Advanced Simple: obrazy I, P, B a S (GMC), štyri
//! vektory v makrobloku, pohyb na štvrť bodu, prekladaný obraz, oba spôsoby kvantovania, vlastné matice a deliace
//! značky. Nerobí tvarované objekty, statické sprajty, škálovanie, rozdelené údaje a krátku hlavičku (H.263); taký
//! tok vráti chybu, ktorú možno ukázať človeku.
//!
//! [`Dekoder::paket`] dostane obrazy v poradí toku a vydá ich v poradí zobrazenia, [`Dekoder::koniec`] ostatné.
//!
//! - [`hlavicky`] – hlavičky toku a obrazu, - [`makrobloky`] – makrobloky, vektory a predikcia koeficientov,
//! - [`tabulky`] – kódy s premenlivou dĺžkou, - [`pohyb`] – predikcia, - [`gmc`] – pohyb celého obrazu,
//! - [`dekoder`] – poradie obrazov a chýbajúce časti.

#![forbid(unsafe_code)]

pub mod dekoder;
mod gmc;
pub mod hlavicky;
mod makrobloky;
mod pohyb;
mod tabulky;

pub use dekoder::Dekoder;
pub use orchidea_mpeg2_dekoder::Obraz;

#[cfg(test)]
mod skusky;
