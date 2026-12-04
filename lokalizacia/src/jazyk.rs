//! Jazyk prostredia (R9): čeština, slovenčina, angličtina.

/// Jazyk prostredia. Predvolená je čeština – po prvom štarte (rozhodnutie vlastníka 28. 11. 2026).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Jazyk {
    #[default]
    Cs,
    Sk,
    En,
}

impl Jazyk {
    /// Všetky jazyky v poradí ponuky.
    pub const VSETKY: [Jazyk; 3] = [Jazyk::Cs, Jazyk::Sk, Jazyk::En];

    /// Kód jazyka podľa ISO 639-1 (`cs`, `sk`, `en`) – tak ho píše aj nastavenie karty (`jazyk=`).
    pub fn kod(self) -> &'static str {
        match self {
            Jazyk::Cs => "cs",
            Jazyk::Sk => "sk",
            Jazyk::En => "en",
        }
    }

    /// Jazyk z kódu: `cs`, `sk`, `en` bez ohľadu na veľkosť písmen a medzery okolo; prijme aj kód s krajinou
    /// (`cs-CZ`, `sk_SK`, `en-GB`). Neznámy kód = `None` (volajúci použije predvolený jazyk).
    pub fn z_kodu(kod: &str) -> Option<Jazyk> {
        let kod = kod.trim();
        let hlavny = kod.split(['-', '_']).next().unwrap_or(kod);
        Jazyk::VSETKY.into_iter().find(|j| hlavny.eq_ignore_ascii_case(j.kod()))
    }

    /// Meno jazyka v ňom samom (do ponuky jazykov – rovnaké v každom jazyku prostredia).
    pub fn nazov(self) -> &'static str {
        match self {
            Jazyk::Cs => "čeština",
            Jazyk::Sk => "slovenčina",
            Jazyk::En => "English",
        }
    }

    /// Desatinná čiarka (cs, sk) alebo bodka (en).
    pub fn desatinna_ciarka(self) -> bool {
        self != Jazyk::En
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn kody_jazykov_r9() {
        assert_eq!(Jazyk::default(), Jazyk::Cs, "čeština je predvolená (vlastník 28. 11. 2026)");
        for j in Jazyk::VSETKY {
            assert_eq!(Jazyk::z_kodu(j.kod()), Some(j));
        }
        assert_eq!(Jazyk::z_kodu(" SK "), Some(Jazyk::Sk));
        assert_eq!(Jazyk::z_kodu("en-GB"), Some(Jazyk::En));
        assert_eq!(Jazyk::z_kodu("cs_CZ"), Some(Jazyk::Cs));
        assert_eq!(Jazyk::z_kodu("de"), None);
        assert_eq!(Jazyk::z_kodu(""), None);
        assert_eq!(Jazyk::Sk.nazov(), "slovenčina");
        assert!(Jazyk::Cs.desatinna_ciarka() && !Jazyk::En.desatinna_ciarka());
    }
}
