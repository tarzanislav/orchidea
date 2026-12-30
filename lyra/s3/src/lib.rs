//! **LÝRA – klient domáceho mediálneho servera S3** (fáza S3-1): vlastný kód podľa popisu rozhrania servera,
//! bez cudzích knižníc. Sieť je vlastná (`orchidea-siet`: HTTP/1.1, TLS 1.3), JSON tiež
//! (`orchidea_media::json`, RFC 8259).
//!
//! ```text
//! Domov (KLÍČ, TV) ─▶ Klient ─▶ párovanie kódom · tokeny (atomicky na karte) · profil schopností
//!                         │     domov · knižnica · detail · sezóny a diely · udalosti
//!                         ▼
//!                  plán prehrávania ─▶ podpísaná adresa: priamy prúd (HTTP Range) alebo HLS fMP4 ─▶ LÝRA
//!                         ▲
//!                  hlásenie priebehu (10 s, pauza, posun, koniec)
//! ```
//!
//! Zásady:
//! - **čisté časti oddelené od siete** – [`ziadosti`] skladá požiadavky, [`typy`] rozoberá odpovede,
//!   [`udalosti`] číta prúd udalostí, [`schopnosti`] skladá profil; všetko sa skúša bez siete a v CI proti
//!   vlastnému skúšobnému serveru (nikdy proti skutočnému),
//! - **adresa servera len od volajúceho** – nikde napísaná, `Debug` ju nevypíše; tokeny tiež nie,
//! - **tokeny bezpečne** – nová dvojica sa uloží skôr, ako sa použije; obnovovací token sa nikdy nepošle dvakrát
//!   ([`Klient`]),
//! - **dopredu zlučiteľné** – neznáme polia a hodnoty nezlomia rozbor (novší server),
//! - **chladne** – jedno spojenie na požiadavku, nič nebeží naprázdno; priebeh sa hlási raz za 10 s.
//!
//! Body označené **\[H\]** sú hypotézy o rozhraní, ktoré overí až skúšobné pripojenie vlastníka.
#![forbid(unsafe_code)]

pub mod chyba;
pub mod kandidati;
pub mod klient;
pub mod obrazky;
pub mod schopnosti;
pub mod tituly;
pub mod tokeny;
pub mod typy;
pub mod udalosti;
pub mod ziadosti;

pub use chyba::Chyba;
pub use kandidati::{
    CastFiltra, ChybaKandidatov, HodnotyFiltra, KrokZberu, ZberKandidatov, kod_jazyka, vyber_navrhy,
};
pub use klient::{
    Doplnok, DovodOdhlasenia, Klient, ObrazokZoServera, Odpoved, OverenieSiriek, PLATFORMA, PREDPONA, Prenos,
    PrenosSiete, PrudUdalosti, RozsahObsahu, ZdrojObnovy,
};
pub use obrazky::SirkyServera;
pub use schopnosti::{Schopnosti, TitulkySchopnost, VideoSchopnost, ZvukSchopnost};
pub use tituly::{Krok as KrokTitulov, StranaTitulov, TitulServera, Zapnute as ZapnuteTituly, ZoznamTitulov};
pub use tokeny::{PametTokenov, SuborTokenov, UlozenieTokenov, ZamokTokenov};
pub use typy::{
    Blok, BlokRozlozenia, DetailPolozky, Domov, DorucenieTitulkov, DruhBloku, DruhPolozky, DruhPrudu,
    DruhUseku, DruhZoznamuServera, ExternaStopa, Hratelnost, KodPrepojenia, KontrolaSluzby,
    MetodaPrehravania, MoznostZvuku, NastavenieServera, Obrazky, Osoba, OverenieSluzby, Oznacenia, Parovanie,
    Plan, PoliaOznaceni, Pouzivatel, PrepojenieUctu, Prihlasenie, Problem, PrudSuboru, RezimZvuku,
    SkupinaSluzby, StavParovania, StavPrepojenia, StavServera, StavVerzie, StranaPoloziek, SuhrnPolozky,
    TitulkyPlanu, TitulyZoznamu, Tokeny, UdajePouzivatela, Usek, Verzia, VideoPlanu, ViditelnostZoznamu,
    ZanerKniznice, ZoznamServera, ZvukPlanu,
};
pub use udalosti::{CitacUdalosti, Udalost};
pub use ziadosti::{FilterPoloziek, INTERVAL_PRIEBEHU, PlanZiadost, Priebeh, UdalostPriebehu};
