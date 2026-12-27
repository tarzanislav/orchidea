//! **LÝRA – Moje médiá** (H424, posudok Fable 25. 12., časť 8): aplikácia na vlastné fotky, videá a hudbu z USB
//! zariadení, karty a z krabičky samotnej (rodinný album a hudba nahraté z telefónu či počítača).
//!
//! - [`media`] – hlavná obrazovka: záložky v ľavom menu (Rádiá · Hudba · Videá · Fotky · Hry a Priečinky – Rádiá a
//!   Hry pridajú samostatné úlohy, obrazovka s nimi ráta), miesta v rade nad obsahom, fotky v mriežke s náhľadmi,
//!   ostatné v zozname;
//! - [`fotka`] – fotka na celej obrazovke a prezentácia;
//! - [`hudba`] – stmavená obrazovka prehrávania hudby (aj rádia – H430);
//! - [`radia`] – texty záložky Rádiá (skupiny staníc a druhý údaj riadku stanice; stanice dodáva hostiteľ – H430).
//!
//! Obrazovky sú čisté modely ako inde v balíku: udalosť dnu, „čo prekresliť“ a príkaz pre hostiteľa von; nič
//! nečítajú a nemajú časovač. Súbory, náhľady, prehrávač a pamäť polohy sú u hostiteľa (KLÍČ –
//! `tv_obrazovka/lyra_media.rs`). Video hrá existujúci prehrávač s rovnakým panelom ako film zo servera médií.

pub mod fotka;
pub mod hudba;
pub mod media;
pub mod merac;
pub mod radia;
pub(crate) mod texty;
pub mod vizualizer;

pub use fotka::{ChybaFotky, OdozvaFotky, PopisFotky, PrehliadacFotiek, PrikazFotky, UdalostFotky};
pub use hudba::{PopisSkladby, PrehravaHudbu, PrikazHudby, StavHudby};
pub use media::{
    DruhMiesta, DruhPolozky, Hlasenie, KrokCesty, MIESTO_BEZ_ZARIADENIA, Miesto, MojeMedia, Obsah, Odozva,
    Polozka, Prekreslenie, Prikaz, PrvokRadu, Udalost, Zalozka, Ziadost, Zona, Zoradenie,
};
pub use merac::{IstotaLadenia, OknoMeraca, PrikazMeraca, UdajeMeraca};
pub use vizualizer::{PohladZvuku, UdajeVizualizacie, Vizualizer};
