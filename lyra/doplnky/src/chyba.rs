//! Chyby klienta doplnkov – adresa doplnku, sieť, odpoveď doplnku, manifest, zbierka a uloženie.
//!
//! **Žiadna chyba nevypíše adresu doplnku ani adresu z odpovede** – cesta adresy môže niesť nastavenia
//! používateľa a tokeny (popis protokolu, „User data“). Preto je aj `Debug` vlastný a chyba siete sa vypíše
//! bez adresy (chyby `orchidea_siet::http` s adresou sa nahradia všeobecným textom).

use orchidea_siet::http;

/// Chyba klienta doplnkov.
pub enum Chyba {
    /// neplatná alebo nepodporovaná adresa doplnku (iná schéma ako https a http, bez `/manifest.json`) alebo
    /// neplatná adresa z odpovede – len dôvod, nikdy adresa
    Adresa(&'static str),
    /// sieť zlyhala; `odoslane` = požiadavka už mohla prísť k doplnku (spojenie bolo nadviazané)
    Siet { chyba: http::Chyba, odoslane: bool },
    /// doplnok odpovedal chybovým stavom HTTP (4xx, 5xx) alebo presmerovaním bez cieľa
    Stav(u16),
    /// odpoveď nemá tvar podľa protokolu (nie je JSON, nie je objekt, príliš veľká) – bez obsahu odpovede
    Odpoved(String),
    /// manifest neprešiel kontrolou (chýba povinné pole)
    Manifest(&'static str),
    /// doplnok požiadavku nepodporuje (zdroj, typ, predpona identifikátora, katalóg, parameter katalógu)
    Nepodporovane(String),
    /// zbierka doplnkov: doplnok už je v zbierke, priveľa doplnkov, neplatný zápis zbierky
    Zbierka(String),
    /// zbierku sa nepodarilo načítať alebo uložiť
    Ulozenie(std::io::Error),
}

/// Chyba siete bez adresy (adresa môže niesť token doplnku).
fn siet_bez_adresy(c: &http::Chyba) -> String {
    match c {
        http::Chyba::ZlaAdresa(_) => "neplatná adresa".into(),
        http::Chyba::Zabezpecene(_) => "zabezpečené spojenie (HTTPS) sa nesmie znížiť ani obísť".into(),
        http::Chyba::Tls(e) => format!("TLS – {e}"),
        http::Chyba::Preklad(e) => format!("preklad mena – {e}"),
        http::Chyba::Spojenie(e) => format!("spojenie – {e}"),
        http::Chyba::Poskodena(c) => format!("poškodená odpoveď HTTP ({c})"),
        http::Chyba::Kodovanie(k) => format!("nepodporované kódovanie „{k}“"),
        http::Chyba::PrilisVelaPresmerovani => "priveľa presmerovaní".into(),
    }
}

impl Chyba {
    /// Stavový kód HTTP chybovej odpovede doplnku.
    pub fn stav(&self) -> Option<u16> {
        match self {
            Chyba::Stav(s) => Some(*s),
            _ => None,
        }
    }

    /// Chyba siete alebo dočasná chyba doplnku (429, 5xx) – má zmysel skúsiť neskôr.
    pub fn docasna(&self) -> bool {
        match self {
            Chyba::Siet { .. } => true,
            Chyba::Stav(s) => *s == 429 || *s >= 500,
            _ => false,
        }
    }
}

impl std::fmt::Display for Chyba {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Chyba::Adresa(c) => write!(f, "doplnok: neplatná adresa ({c})"),
            Chyba::Siet { chyba, odoslane } => write!(
                f,
                "doplnok: sieť – {}{}",
                siet_bez_adresy(chyba),
                if *odoslane { " (po odoslaní požiadavky)" } else { "" }
            ),
            Chyba::Stav(s) => write!(f, "doplnok odpovedal stavom {s}"),
            Chyba::Odpoved(c) => write!(f, "doplnok: nečakaná odpoveď – {c}"),
            Chyba::Manifest(c) => write!(f, "doplnok: neplatný manifest – {c}"),
            Chyba::Nepodporovane(c) => write!(f, "doplnok to nepodporuje – {c}"),
            Chyba::Zbierka(c) => write!(f, "zbierka doplnkov – {c}"),
            Chyba::Ulozenie(e) => write!(f, "zbierka doplnkov sa nedá načítať ani uložiť – {e}"),
        }
    }
}

/// `Debug` ako `Display` – nikdy nie surová chyba siete s adresou.
impl std::fmt::Debug for Chyba {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Chyba({self})")
    }
}

impl std::error::Error for Chyba {}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn chyba_siete_nevypise_adresu() {
        let tajna = "https://doplnok.example/tajny-token-123/manifest.json";
        for c in [
            Chyba::Siet { chyba: http::Chyba::ZlaAdresa(tajna.into()), odoslane: false },
            Chyba::Siet { chyba: http::Chyba::Zabezpecene(tajna.into()), odoslane: true },
        ] {
            assert!(!c.to_string().contains("tajny-token"), "{c}");
            assert!(!format!("{c:?}").contains("tajny-token"), "{c:?}");
        }
    }

    #[test]
    fn docasne_chyby() {
        assert!(Chyba::Stav(503).docasna());
        assert!(Chyba::Stav(429).docasna());
        assert!(!Chyba::Stav(404).docasna());
        assert!(!Chyba::Manifest("x").docasna());
        assert_eq!(Chyba::Stav(404).stav(), Some(404));
    }
}
