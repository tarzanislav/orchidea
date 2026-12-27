//! **TV program** (H473) – obrazovky podľa vlastníkovho projektu Večernica (dizajn a správanie z podkladov
//! `03-data/zobrazenie`: tokeny, rozloženie šiestich zobrazení, ovládanie, nastavenia) nad jadrom
//! `orchidea-tvprogram`; sekcia IPTV, neskôr celého prehrávača ORCHIDEA (Kinovňa, LÝRA). Model a kreslenie sú
//! nezávislé od hostiteľa – program EPG, katalóg staníc a ukladanie výberu robí hostiteľ (aplikácia ORCHIDEA pre
//! Windows; krabička až keď ho KLÍČ zapne).
//!
//! - [`obrazovka`] – zobrazenia Teraz, Prehľad, Stĺpce, Témy, Zoznam (Jedálniček zatiaľ oznam), detail relácie,
//!   označovanie (žlté / O), lišta označených; [`kreslenie`] – vzhľad a stavy prvkov,
//! - [`stopy`] – Návrh k stiahnutiu: výber stôp položky (všetky zaškrtnuté, odznačiť nechcené),
//! - [`volby`] – Nastavenia TV programu (voľba – hodnota),
//! - [`rozlozenie`] a [`tokeny`] – miery a farby Večernice (1280 × 720, na 1920 × 1080 × 1,5).

pub mod kreslenie;
pub mod obrazovka;
pub mod rozlozenie;
pub mod stopy;
pub mod tokeny;
pub mod volby;

pub use obrazovka::{
    Ciel, DruhPrvku, ObrazovkaTvProgramu, OdozvaTvProgramu, Ozdoba, PrikazTvProgramu, Prvok, Rozvrh,
    StanicaTv, VolbyZobrazenia, dovod_oznacenia,
};
pub use stopy::{DruhStopyNavrhu, ObrazovkaStop, OdozvaStop, PrikazStop, RiadokStopy, StavSondy, UdajeStop};
pub use volby::{ObrazovkaVolieb, PrikazVolieb};

/// Texty TV programu: kľúč, čeština, slovenčina, angličtina (pripája sa ku `texty::text`).
pub const KATALOG: &[(&str, &str, &str, &str)] =
    &[("menu.tv_program", "TV program", "TV program", "TV guide")];
