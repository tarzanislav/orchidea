// SPDX-License-Identifier: Apache-2.0
//! **Prehrávanie programu ORCHIDEA vo Windows** – obraz a zvuk, ktoré bežia pod rozhraním.
//!
//! Rozhranie (stránka vo WebView2) je priehľadné a obraz pod ním kreslí motor cez Direct3D 11. Stránka o obraze nič
//! nevie: pošle príkaz (prehrať, posun, hlasitosť) a dostane stav.
//!
//! * [`meranie`], [`umiestnenie`], [`rozlozenie`], [`miesta`], [`farby`], [`obnova`], [`karta_vie`],
//!   [`kontrola`], [`dxva`] a [`dxva_hevc`] sú čisté výpočty;
//! * [`dekodovanie`], [`softver`] a [`prehravac`] sú vlákno dekodéra, dekódovanie procesorom a slučka prehrávača;
//!   od systému poznajú len [`vystup`], preto sa skúšajú všade;
//! * [`odhad`] pred hraním odhadne hlasitosť skladby, ktorá ju nemá v značkách;
//! * `ukazky` (len s vlastnosťou `ukazky`) sú umelé toky, na ktorých sa overuje dekódovanie kartou;
//! * `windows` sú volania systému (len vo Windows): grafická karta, plocha obrazu, premietanie snímok,
//!   zvuk, záťaž.

pub mod citanie;
pub mod dekodovanie;
pub mod dxva;
pub mod dxva_hevc;
pub mod farby;
pub mod karta_vie;
pub mod kontrola;
pub mod meranie;
pub mod miesta;
pub mod obnova;
pub mod odhad;
pub mod prehravac;
pub mod pruhy;
pub mod rozlozenie;
pub mod softver;
#[cfg(any(test, feature = "ukazky"))]
pub mod ukazky;
pub mod umiestnenie;
pub mod vystup;

#[cfg(windows)]
#[allow(unsafe_code)]
pub mod windows;
