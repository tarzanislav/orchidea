//! Chyby klienta služby sledovania pozretého – sieť, odpoveď služby, odklad po preťažení a neplatný vstup.
//!
//! **Žiadna chyba nenesie token ani adresu služby** – `Display` aj `Debug` sa smú dostať do záznamu krabičky.

use std::time::Duration;

use orchidea_siet::http;

use crate::typy::Problem;

/// Chyba klienta služby sledovania pozretého.
#[derive(Debug)]
pub enum Chyba {
    /// neplatná adresa služby (zadaná volajúcim) alebo cesta – text adresu neobsahuje
    Adresa(&'static str),
    /// chýba osobný token alebo je neplatný (prázdny, riadiace znaky) – token sám v chybe nie je
    Token,
    /// neplatný vstup volajúceho (napr. hodnotenie mimo 1–10, prázdny identifikátor) – nič sa neposlalo
    Vstup(&'static str),
    /// sieť zlyhala; `odoslane` = požiadavka už mohla prísť do služby (spojenie bolo nadviazané)
    Siet { chyba: http::Chyba, odoslane: bool },
    /// služba odpovedala chybovým stavom (4xx, 5xx)
    Server(Box<Problem>),
    /// odpoveď nemá očakávaný tvar (nie je JSON, chýba povinné pole, príliš veľká)
    Odpoved(String),
    /// služba požiadala o odstup (429 s `Retry-After`) a ten ešte neuplynul – nič sa neposlalo
    Odlozene(Duration),
    /// frontu hlásení sa nepodarilo uložiť na kartu
    Ulozenie(std::io::Error),
}

impl Chyba {
    /// Stavový kód HTTP chybovej odpovede služby.
    pub fn stav(&self) -> Option<u16> {
        match self {
            Chyba::Server(p) => Some(p.stav),
            _ => None,
        }
    }

    /// Token služba neprijala (401) – treba nový osobný token (prenesie ho zberač z PC).
    pub fn neprihlasene(&self) -> bool {
        self.stav() == Some(401)
    }

    /// O koľko skúsiť znova: odstup po 429 alebo `Retry-After` chybovej odpovede.
    pub fn opakovat_po(&self) -> Option<Duration> {
        match self {
            Chyba::Odlozene(d) => Some(*d),
            Chyba::Server(p) => p.opakovat_po_s.map(Duration::from_secs),
            _ => None,
        }
    }

    /// Chyba je dočasná (sieť, preťaženie, chyba služby 5xx) – udalosť z fronty sa skúsi neskôr.
    pub fn docasna(&self) -> bool {
        match self {
            Chyba::Siet { .. } | Chyba::Odlozene(_) => true,
            Chyba::Server(p) => p.stav == 429 || p.stav == 408 || p.stav >= 500,
            _ => false,
        }
    }
}

/// Popis chyby siete bez adresy (adresa služby nepatrí do záznamov).
fn siet_bez_adresy(c: &http::Chyba) -> String {
    match c {
        http::Chyba::ZlaAdresa(_) => "neplatná adresa".into(),
        http::Chyba::Zabezpecene(_) => "zabezpečené spojenie (HTTPS) sa nesmie znížiť ani obísť".into(),
        ine => ine.to_string(),
    }
}

impl std::fmt::Display for Chyba {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Chyba::Adresa(c) => write!(f, "sledovanie: neplatná adresa ({c})"),
            Chyba::Token => write!(f, "sledovanie: chýba alebo je neplatný osobný token"),
            Chyba::Vstup(c) => write!(f, "sledovanie: neplatný vstup – {c}"),
            Chyba::Siet { chyba, odoslane } => write!(
                f,
                "sledovanie: sieť – {}{}",
                siet_bez_adresy(chyba),
                if *odoslane { " (po odoslaní požiadavky)" } else { "" }
            ),
            Chyba::Server(p) => write!(f, "sledovanie: služba – {p}"),
            Chyba::Odpoved(c) => write!(f, "sledovanie: nečakaná odpoveď – {c}"),
            Chyba::Odlozene(d) => {
                write!(f, "sledovanie: služba žiada odstup, znova o {} s", d.as_secs().max(1))
            }
            Chyba::Ulozenie(e) => write!(f, "sledovanie: frontu sa nepodarilo uložiť – {e}"),
        }
    }
}

impl std::error::Error for Chyba {}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn bez_adresy_a_druhy() {
        let c = Chyba::Siet {
            chyba: http::Chyba::Zabezpecene("https://sluzba.priklad/x".into()),
            odoslane: false,
        };
        assert!(!c.to_string().contains("priklad"), "adresa služby nejde do záznamu");
        assert!(c.docasna());
        let p = Problem { stav: 429, opakovat_po_s: Some(7), ..Problem::default() };
        let c = Chyba::Server(Box::new(p));
        assert_eq!((c.docasna(), c.opakovat_po()), (true, Some(Duration::from_secs(7))));
        let c = Chyba::Server(Box::new(Problem { stav: 401, ..Problem::default() }));
        assert!(c.neprihlasene() && !c.docasna());
        assert!(!Chyba::Server(Box::new(Problem { stav: 404, ..Problem::default() })).docasna());
    }
}
