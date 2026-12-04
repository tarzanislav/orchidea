//! Chyby vrstvy IPTV – sieť, odpoveď služby, prihlásenie Xtream, program XMLTV, nastavenia a ich uloženie.
//!
//! **Žiadna chyba nenesie heslo ani meno účtu** – adresa sa do textu dostane len cez
//! [`orchidea_media::odkaz::bez_hesla`]; `Display` aj `Debug` sa smú dostať do záznamu krabičky.

use orchidea_media::odkaz::bez_hesla;
use orchidea_siet::http;

/// Chyba vrstvy IPTV.
#[derive(Debug)]
pub enum Chyba {
    /// neplatná adresa (zadaná vlastníkom alebo zo služby) – text bez prihlasovacích údajov
    Adresa(String),
    /// sieť zlyhala (spojenie, TLS, preklad mena, poškodená odpoveď HTTP) – text bez prihlasovacích údajov
    Siet(String),
    /// server odpovedal chybovým stavom HTTP (4xx, 5xx)
    Stav(u16),
    /// služba Xtream odmietla prihlásenie (`auth` = 0); stav účtu (`status`), ak ho uviedla – napr. `Expired`
    Prihlasenie(Option<String>),
    /// odpoveď nemá očakávaný tvar (nie je JSON, nie je zoznam M3U, chýba povinné pole)
    Odpoved(String),
    /// prekročený limit (veľkosť odpovede, počet položiek, veľkosť záznamu na karte)
    Limit(String),
    /// program XMLTV nie je správne XML (W3C XML 1.0) – riadok a popis
    Xml { riadok: u64, popis: String },
    /// uložené nastavenia (zdroje, obľúbené) majú neznámy formát alebo verziu, alebo zlý zdroj od vlastníka
    Nastavenia(String),
    /// nastavenia sa nepodarilo prečítať alebo uložiť (karta)
    Ulozenie(std::io::Error),
}

impl Chyba {
    /// Chyba siete `orchidea-siet` bez prihlasovacích údajov: adresy v texte idú cez [`bez_hesla`].
    pub fn zo_siete(e: http::Chyba) -> Chyba {
        match e {
            http::Chyba::ZlaAdresa(a) => Chyba::Adresa(format!("neplatná adresa „{}“", bez_hesla(&a))),
            http::Chyba::Zabezpecene(a) => Chyba::Siet(format!(
                "zabezpečené spojenie (HTTPS) sa nesmie znížiť ani obísť: {}",
                bez_hesla(&a)
            )),
            ine => Chyba::Siet(ine.to_string()),
        }
    }

    /// Chyba je dočasná – skúsiť neskôr má zmysel (sieť, preťažený server 408, 429, 5xx).
    pub fn docasna(&self) -> bool {
        match self {
            Chyba::Siet(_) => true,
            Chyba::Stav(s) => *s == 408 || *s == 429 || *s >= 500,
            _ => false,
        }
    }
}

impl From<orchidea_jadro::Chyba> for Chyba {
    /// Chyba rozboru z `orchidea-media` (JSON, M3U, Xtream) – texty rozborov adresy neobsahujú.
    fn from(e: orchidea_jadro::Chyba) -> Chyba {
        match e {
            orchidea_jadro::Chyba::Limit(t) => Chyba::Limit(t),
            ine => Chyba::Odpoved(ine.to_string()),
        }
    }
}

impl std::fmt::Display for Chyba {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Chyba::Adresa(a) => write!(f, "IPTV: {a}"),
            Chyba::Siet(c) => write!(f, "IPTV: sieť – {c}"),
            Chyba::Stav(s) => write!(f, "IPTV: server odpovedal stavom {s}"),
            Chyba::Prihlasenie(Some(s)) => write!(f, "IPTV: služba odmietla prihlásenie (účet: {s})"),
            Chyba::Prihlasenie(None) => write!(f, "IPTV: služba odmietla prihlásenie (meno alebo heslo)"),
            Chyba::Odpoved(c) => write!(f, "IPTV: nečakaná odpoveď – {c}"),
            Chyba::Limit(c) => write!(f, "IPTV: limit – {c}"),
            Chyba::Xml { riadok, popis } => write!(f, "IPTV: program XMLTV, riadok {riadok}: {popis}"),
            Chyba::Nastavenia(c) => write!(f, "IPTV: nastavenia – {c}"),
            Chyba::Ulozenie(e) => write!(f, "IPTV: nastavenia sa nepodarilo uložiť ani prečítať – {e}"),
        }
    }
}

impl std::error::Error for Chyba {}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn chyba_siete_bez_hesla() {
        let a = "http://iptv.example:8080/player_api.php?username=jan&password=Tajne123&action=x";
        for e in [
            Chyba::zo_siete(http::Chyba::ZlaAdresa(a.into())),
            Chyba::zo_siete(http::Chyba::Zabezpecene("http://iptv.example/live/jan/Tajne123/1.ts".into())),
        ] {
            let t = format!("{e} {e:?}");
            assert!(!t.contains("Tajne123") && !t.contains("jan&"), "{t}");
            assert!(t.contains("iptv.example"), "hostiteľ ostane – {t}");
        }
        assert!(Chyba::Stav(503).docasna() && !Chyba::Stav(404).docasna());
        assert!(matches!(Chyba::from(orchidea_jadro::Chyba::Limit("x".into())), Chyba::Limit(_)));
    }
}
