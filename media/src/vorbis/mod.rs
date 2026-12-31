//! **Vorbis** – vlastný dekodér podľa verejnej normy Vorbis I (Xiph.Org): súbory `.ogg`, WebM a staršie MKV.
//!
//! Blok: podlaha každého kanála × zvyšok → spektrum → spätná MDCT → prekrytie so susedom. Prvý blok po začiatku
//! alebo posune nedá nič, každý ďalší štvrtinu súčtu dĺžok svojho a predošlého bloku. Nastavenie (knihy kódov,
//! podlahy, zvyšky) nesie každý súbor sám.

mod bity;
pub mod dekoder;
pub mod hlavicky;
mod kniha;
mod podlaha;
#[cfg(test)]
pub(crate) mod skusky;
mod zvysok;

use orchidea_jadro::Chyba;

fn zle(co: &str) -> Chyba {
    Chyba::PoskodeneData(format!("Vorbis: {co}"))
}
