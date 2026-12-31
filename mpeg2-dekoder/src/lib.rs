// SPDX-License-Identifier: Apache-2.0
//! **Vlastný dekodér obrazu MPEG-2 a MPEG-1** podľa ITU-T H.262 | ISO/IEC 13818-2 a ISO/IEC 11172-2: staršie
//! televízne stanice, DVD a súbory MPG. Patenty na MPEG-2 v Európe aj v USA vypršali
//! (`ORCHIDEA/video-normy-licencie.md`).
//!
//! **Rozsah:** 8 bitov, 4:2:0, profily Simple a Main: obrazy I, P, B, snímky aj polia, všetky druhy predikcie pohybu
//! vrátane 16 × 8 a dual prime, prekladaná transformácia, obe tabuľky koeficientov a vlastné matice kvantovania.
//! Štúdiové 4:2:2, škálovanie a obrazy D nie; tok mimo rozsahu vráti chybu, ktorú možno ukázať človeku.
//!
//! [`Dekoder::paket`] dostane obrazy v poradí toku a vydá ich v poradí zobrazenia, [`Dekoder::koniec`] ostatné.
//!
//! - [`hlavicky`] – hlavičky sekvencie a obrazu, - [`rez`] – makrobloky a koeficienty,
//! - [`tabulky`] – kódy s premenlivou dĺžkou, - [`pohyb`] – predikcia, - [`transformacia`] – spätná DCT,
//! - [`dekoder`] – poradie obrazov, polia, chýbajúce časti.

#![forbid(unsafe_code)]

mod bity;
pub mod dekoder;
pub mod hlavicky;
#[doc(hidden)]
pub mod obraz;
mod pohyb;
mod rez;
mod tabulky;
mod transformacia;

pub use dekoder::Dekoder;
pub use obraz::Obraz;

/// Čo z tohto balíka používa aj dekodér MPEG-4 (`mpeg4-dekoder`).
#[doc(hidden)]
pub mod spolocne {
    pub use crate::bity::Bity;
    pub use crate::dekoder::useky;
    pub use crate::pohyb::{Blok, Predloha, predikuj, priemer};
    pub use crate::tabulky::{CIKCAK, Kody, PRE_POLIA};
    pub use crate::transformacia::spatna_nahor;
}

#[cfg(test)]
mod skusky;
