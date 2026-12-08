//! Obrazovky doplnkov LÝRY (`claude/lyra-doplnky.md`, časť 4 – C): správa doplnkov; ďalej katalógy, detail
//! a prúdy. Model a kreslenie nezávislé od hostiteľa (sieť, uloženie a klient doplnkov robí KLÍČ – A, F). Meno
//! protokolu ani aplikácie sa nikde nepíše (pravidlo S2).

pub mod detail;
pub mod prehlad;
pub mod prudy;
pub mod sprava;

pub use detail::{
    DetailDoplnku, DielDoplnku, OdozvaDetailuDoplnku, PrikazDetailuDoplnku, UdajeDetailuDoplnku,
    UdalostDetailuDoplnku,
};
pub use prehlad::{
    KartaDoplnku, OdozvaPrehladu, PrehladDoplnkov, PrikazPrehladu, RiadokKatalogu, TvarKarty,
    UdalostPrehladu, ZameraniePrehladu, ZiadostRiadku,
};
pub use prudy::{DovodPrudu, OdozvaPrudov, PrikazPrudov, PrudZoznamu, UdalostPrudov, ZoznamPrudov};
pub use sprava::{
    AkciaDoplnku, ChybaDoplnku, DoplnokZoznamu, OdozvaDoplnkov, PrikazDoplnkov, SpravaDoplnkov, StavDoplnkov,
    UdalostDoplnkov,
};

/// Časť ľavého menu Doplnkov LÝRY.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastDoplnkov {
    /// prehľad katalógov
    Domov,
    Hladat,
    Filmy,
    Serialy,
    /// správa doplnkov (pridať, odobrať, poradie)
    Spravovat,
}

/// **Ľavé menu Doplnkov** (spoločné `LaveMenu` ako IPTV a server médií – vlastník 6. 12. 14:08): Domov · Hľadať |
/// Filmy · Seriály | dole Spravovať doplnky, prepínač ikony / názvy. Obrazovky dostanú
/// `nastav_lavy_okraj(menu.sirka())`.
pub fn menu_doplnkov(
    st: orchidea_vzhlad::miery::StupnicaTv,
    aktivna: CastDoplnkov,
    rozbalene: bool,
) -> crate::lave_menu::LaveMenu<CastDoplnkov> {
    use crate::lave_menu::{LaveMenu, PolozkaMenu};
    use orchidea_vzhlad::ikony::Ikona;
    let p = |id, ikona, kluc, skupina, dole| PolozkaMenu { id, ikona, kluc, skupina, dole };
    let mut m = LaveMenu::nove(
        st,
        vec![
            p(CastDoplnkov::Domov, Ikona::Domov, "menu.domov", 0, false),
            p(CastDoplnkov::Hladat, Ikona::Hladat, "menu.hladat", 0, false),
            p(CastDoplnkov::Filmy, Ikona::Film, "menu.filmy", 1, false),
            p(CastDoplnkov::Serialy, Ikona::Serial, "menu.serialy", 1, false),
            p(CastDoplnkov::Spravovat, Ikona::Nastavenia, "doplnky.spravovat", 2, true),
        ],
        aktivna,
        rozbalene,
    );
    // H116: obsah po bezpečnú plochu akcie (3,5 %) ako knižnica S3 a Živá TV
    m.nastav_uzke(1920.0 - orchidea_vzhlad::miery::TV_AKCIA_X - m.sirka_s_nazvami() < st.rozmer(1150.0));
    m
}
