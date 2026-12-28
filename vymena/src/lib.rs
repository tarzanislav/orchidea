//! **Výmena** medzi počítačmi jedného človeka: ORCHIDEA a Večernica si cez službu „výmena“ (Prometeum) odovzdávajú
//! šifrované záznamy. Služba nepozná ich obsah, zariadenia ani označenie domácnosti.
//!
//! | Modul | Čo |
//! |---|---|
//! | [`kod`] | tajomstvo domácnosti a kód na opísanie |
//! | [`obal`] | odvodené kľúče, šifrovaný obal `OV1`, pravidlá prijatia záznamu |
//! | [`klient`] | zosúladenie záznamov programu so službou vrátane výpadkov a obnovy |
//!
//! Tu nie je sieť, úschova tajomstva ani zdroj náhody – dodá ich program. Zmluvou pre ostatné programy sú vzory
//! v `tests/vzory/sifrovanie.json`; nezávisle ich overuje `nastroje/over_vzory_vymeny.mjs`.

#![forbid(unsafe_code)]

pub mod klient;
pub mod kod;
pub mod obal;

pub use klient::{
    Klient, Kolo, Metoda, Odpoved, Okolie, Sluzba, Stav, Volanie, Zalozenie, Zastavene, Zrusenie,
};
pub use kod::{ChybaKodu, Tajomstvo};
pub use obal::{Chyba, Kluce, Meno, Poradie, Posledny, Prijem};
