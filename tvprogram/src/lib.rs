//! **TV program** (H472) – jadro televízneho programu podľa skúšobných vzorov vlastníkovho projektu Večernica
//! (`03-data/vektory`, spôsob „vlastný kód podľa vzorov“, `03-data/ROZHRANIE.md`). Vzory sú zmluva: kód je
//! vlastný v Ruste, nič nie je preložené ani skopírované; skúšky `tests/vektory.rs` overia, že sa jadro správa
//! rovnako (desatinné čísla na 4 miesta).
//!
//! ```text
//! XMLTV (lyra-iptv) ─┐                     ┌─▶ filter / sito ─▶ obrazovky TV programu (iný pomocník)
//! Xtream EPG ────────┼─▶ zdroje ─▶ Program ┼─▶ témy, forma, krajina, párovanie, reklamy
//! neutrálny JSON ────┘   spojenie, archív  ├─▶ večer, jedálniček, časová os
//!                                          └─▶ Oznacene (vyber-relacii.json) ─▶ plán archívu (lyra-stiahnutie)
//!                                                                              └─▶ sekcia „Návrh k stiahnutiu“
//! ```
//!
//! Zásady: **prenosné** (krabička aj Windows – žiadne API len pre Linux, žiadna sieť, súbory len ako text, ktorý
//! zapíše hostiteľ), **čas na hodinách** cez [`cas::Pasmo`] (SEČ/SELČ), **bez vlastného klienta služby
//! sledovania** – videné a „chcem vidieť“ dodá [`filter::ZoznamyDivaka`] (neskôr `lyra-pozrete`).
#![forbid(unsafe_code)]

pub mod cas;
pub mod filter;
pub mod jedalnicek;
pub mod json;
pub mod krajiny;
pub mod model;
pub mod nastavenia;
pub mod odporucania;
pub mod ovladac;
pub mod oznacene;
pub mod parovanie;
pub mod pohyb;
pub mod reklamy;
pub mod rozpoznanie;
pub mod slovnik;
pub mod spojenie;
pub mod stanice;
pub mod stav_titulov;
pub mod temy;
pub mod text;
pub mod vecer;
pub mod zdroje;

pub use cas::{Pasmo, Sosovka, kluc_dna};
pub use filter::{Filter, Kontext, Priznak, Sito, ZoznamyDivaka, kluc_casti, kluc_titulu, sito, vyhovuje};
pub use jedalnicek::{CHODY, Chod, Jedlo, ZadanieJedalnicka, zloz_jedalnicek};
pub use json::{ChybaSuboru, citaj_json_programu, zapis_json_programu};
pub use krajiny::{je_produkcia, najdi_krajiny, vyroba_z_opisu};
pub use model::{Druh, DruhTitulu, Program, Relacia, Stanica, Titul};
pub use nastavenia::NastaveniaTvProgramu;
pub use ovladac::{Klaves, Povel, Smer, Zobrazenie, povel};
pub use oznacene::{ChybaOznacenia, OznacenaRelacia, Oznacene};
pub use parovanie::{Index, dopln_relaciu};
pub use pohyb::{Plocha, najblizsi};
pub use reklamy::{Odhad, odhad_reklam};
pub use spojenie::{pripoj_starsie, rozdel_na_dni, spoj_programy};
pub use stanice::{KatalogStanic, StanicaPoskytovatela, TrvaleOznacenie};
pub use temy::{Forma, Tema, forma, temy_relacie};
pub use vecer::{Povaha, Vecer, Zadanie, zloz_vecer};
