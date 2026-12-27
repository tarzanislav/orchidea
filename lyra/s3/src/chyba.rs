//! Chyby klienta S3 – sieť, odpoveď servera podľa RFC 9457, párovanie a uloženie tokenov.

use orchidea_siet::http;

use crate::typy::Problem;

/// Chyba klienta S3.
#[derive(Debug)]
pub enum Chyba {
    /// neplatná adresa servera alebo adresa, ktorú poslal server (podpísaná adresa média, obrázka, titulkov)
    Adresa(String),
    /// sieť zlyhala; `odoslane` = požiadavka už mohla prísť na server (spojenie bolo nadviazané) – vtedy sa
    /// jednorazové údaje (obnovovací token) už nesmú poslať znova
    Siet { chyba: http::Chyba, odoslane: bool },
    /// server odpovedal chybovým stavom (4xx, 5xx) – podrobnosti podľa RFC 9457
    Server(Box<Problem>),
    /// odpoveď nemá očakávaný tvar (nie je JSON, chýba povinné pole, príliš veľká)
    Odpoved(String),
    /// zariadenie ešte nie je spárované (žiadne tokeny) – treba párovanie kódom
    Nesparovane,
    /// obnovovací token už neplatí (server ho odmietol, napr. `refresh_token_reused`, alebo obnova skončila
    /// neisto) – tokeny sú zabudnuté, zariadenie treba spárovať znova
    Odhlasene(Option<Box<Problem>>),
    /// tokeny sa nepodarilo uložiť – nové tokeny sa nepoužijú, kým sa neuložia (ďalšie volanie to skúsi znova)
    Ulozenie(std::io::Error),
    /// požiadavka je odložená – server bol preťažený (429, 503) alebo by prekročila strop požiadaviek klienta
    /// (H460); skúsiť znova o uvedený čas
    Odlozene(std::time::Duration),
}

impl Chyba {
    /// Kód problému servera (`code` podľa RFC 9457), ak ho odpoveď mala.
    pub fn kod(&self) -> Option<&str> {
        match self {
            Chyba::Server(p) | Chyba::Odhlasene(Some(p)) => p.kod.as_deref(),
            _ => None,
        }
    }

    /// O koľko skúsiť znova: odklad obnovy alebo `Retry-After` chybovej odpovede servera.
    pub fn opakovat_po(&self) -> Option<std::time::Duration> {
        match self {
            Chyba::Odlozene(d) => Some(*d),
            Chyba::Server(p) => p.opakovat_po_s.map(std::time::Duration::from_secs),
            _ => None,
        }
    }

    /// Stavový kód HTTP chybovej odpovede servera.
    pub fn stav(&self) -> Option<u16> {
        match self {
            Chyba::Server(p) | Chyba::Odhlasene(Some(p)) => Some(p.stav),
            _ => None,
        }
    }
}

impl std::fmt::Display for Chyba {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Chyba::Adresa(a) => write!(f, "S3: neplatná adresa ({a})"),
            Chyba::Siet { chyba, odoslane } => {
                write!(f, "S3: sieť – {chyba}{}", if *odoslane { " (po odoslaní požiadavky)" } else { "" })
            }
            Chyba::Server(p) => write!(f, "S3: server – {p}"),
            Chyba::Odpoved(c) => write!(f, "S3: nečakaná odpoveď – {c}"),
            Chyba::Nesparovane => write!(f, "S3: zariadenie nie je spárované"),
            Chyba::Odhlasene(Some(p)) => write!(f, "S3: zariadenie je odhlásené, treba nové párovanie – {p}"),
            Chyba::Odhlasene(None) => write!(f, "S3: zariadenie je odhlásené, treba nové párovanie"),
            Chyba::Ulozenie(e) => write!(f, "S3: tokeny sa nepodarilo uložiť – {e}"),
            Chyba::Odlozene(d) => {
                write!(
                    f,
                    "S3: odložené (preťažený server alebo strop požiadaviek) – znova o {} s",
                    d.as_secs().max(1)
                )
            }
        }
    }
}

impl std::error::Error for Chyba {}
