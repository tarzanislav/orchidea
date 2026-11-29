//! R271: druhý oddiel karty – spoločný kód je v KORENIACH ([`sklenik_korene::oddiel`], R274 – používa ho aj
//! Zapisovač). Tu len mená, ktoré používa správca systému (server zberača, hybridný obraz).

pub use sklenik_korene::oddiel::{MENOVKA, SEKTOR, citaj_sektor, je_nas_zvazok, meno_oddielu, vytvor};
