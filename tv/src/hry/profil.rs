//! **Profily obťažnosti** (H436, kap. 4.3): neutrálne mená, profil vyberie hráč alebo ho zamkne učiteľ či rodič.
//!
//! | Profil | Pre koho (odporúčanie) | Čo mení |
//! |---|---|---|
//! | Pokojné tempo | začiatočníci, mladší, špeciálne školy | bez času, 2–3 možnosti, nápoveda po chybe, žiadne mínusové body |
//! | Základ | ZŠ 2. stupeň | 4 možnosti, čas voliteľný |
//! | Pokročilé | ZŠ 8.–9. ročník, SŠ | kratší čas, ťažšie úrovne |
//! | Expert | SŠ, súťaživí | všetko + séria bez chyby, rebríček |

/// Profil obťažnosti.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Profil {
    PokojneTempo,
    #[default]
    Zaklad,
    Pokrocile,
    Expert,
}

impl Profil {
    pub const VSETKY: [Profil; 4] = [Profil::PokojneTempo, Profil::Zaklad, Profil::Pokrocile, Profil::Expert];

    /// Kľúč textu s menom profilu.
    pub fn kluc_textu(self) -> &'static str {
        match self {
            Profil::PokojneTempo => "hry.profil.pokojne",
            Profil::Zaklad => "hry.profil.zaklad",
            Profil::Pokrocile => "hry.profil.pokrocile",
            Profil::Expert => "hry.profil.expert",
        }
    }

    /// Kód do súborov (rebríček, nastavenia).
    pub fn kod(self) -> &'static str {
        match self {
            Profil::PokojneTempo => "pokojne",
            Profil::Zaklad => "zaklad",
            Profil::Pokrocile => "pokrocile",
            Profil::Expert => "expert",
        }
    }

    pub fn z_kodu(k: &str) -> Option<Profil> {
        Self::VSETKY.into_iter().find(|p| p.kod() == k)
    }

    /// Smie mať kolo čas? (Pokojné tempo nikdy.)
    pub fn cas_povoleny(self) -> bool {
        self != Profil::PokojneTempo
    }

    /// Počet možností v kvíze.
    pub fn moznosti(self) -> usize {
        if self == Profil::PokojneTempo { 3 } else { 4 }
    }

    /// Bonus za sériu (nie v Pokojnom tempe).
    pub fn bonus_za_seriu(self) -> bool {
        self != Profil::PokojneTempo
    }

    /// Zapisuje sa do rebríčka? (Pokojné tempo len osobný pokrok, bez poradia.)
    pub fn rebricek(self) -> bool {
        self != Profil::PokojneTempo
    }

    /// Klaviatúra (H435): rozsah rýchlosti skladby v percentách (krok 10 %).
    pub fn tempo_percent(self) -> (u8, u8) {
        match self {
            Profil::PokojneTempo => (20, 100),
            Profil::Zaklad => (60, 100),
            Profil::Pokrocile | Profil::Expert => (80, 120),
        }
    }

    /// Klaviatúra: hrá sa bez hodnotenia času (nota čaká)?
    pub fn nota_caka(self) -> bool {
        self == Profil::PokojneTempo
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn profily_a_kody() {
        for p in Profil::VSETKY {
            assert_eq!(Profil::z_kodu(p.kod()), Some(p));
        }
        assert_eq!(Profil::z_kodu("specialna"), None);
        let pokojne = Profil::PokojneTempo;
        assert!(
            !pokojne.cas_povoleny()
                && !pokojne.bonus_za_seriu()
                && !pokojne.rebricek()
                && pokojne.nota_caka()
        );
        assert_eq!(pokojne.moznosti(), 3);
        assert_eq!(pokojne.tempo_percent(), (20, 100));
        assert!(Profil::Expert.rebricek() && Profil::Zaklad.cas_povoleny());
        assert_eq!(Profil::default(), Profil::Zaklad);
    }
}
