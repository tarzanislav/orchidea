//! Pásma teploty podľa chladného systému a úlohy farby textu. Farby samotné má každé okno svoje (zberač
//! `farby::paleta`, program ORCHIDEA pre Windows v štýloch stránky).

/// Pásma teploty (chladný systém): cieľ 60 °C, strop 70 °C.
pub const TEPLA_C: f64 = 50.0;
pub const CIEL_C: f64 = 60.0;
pub const STROP_C: f64 = 70.0;

/// Úloha farby textu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Ton {
    #[default]
    Bezny,
    /// sivá – chýbajúca alebo vedľajšia hodnota („–“, „dekodér nenájdený“)
    Druhy,
    /// chyba, zlyhanie, „No space“, „bez správy“, teplota od stropu 70 °C
    Chyba,
    /// aktualizácia potvrdená, HOTOVÉ, ✓, teplota pod 50 °C, hodnotenie „Super“
    Uspech,
    /// hodnotenie „Vynikajúce“ (druhý odtieň zelenej)
    Vynikajuce,
    /// inštalácia zberača (modrá)
    Info,
    /// skúška filmu A6 (fialová)
    Film,
    /// teplota 50–60 °C
    Jantar,
    /// teplota 60–70 °C
    Oranzova,
}
