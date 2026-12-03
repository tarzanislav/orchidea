//! **LÝRA – klient služby sledovania pozretého** (rozhranie podobné Trakt): vlastný kód podľa opisu rozhrania,
//! bez cudzích knižníc. Sieť je vlastná (`orchidea-siet`: HTTP/1.1, TLS 1.3), JSON tiež
//! (`orchidea_media::json`, RFC 8259).
//!
//! Pre obsah **mimo servera S3** (karta, USB, IPTV a Xtream VOD, sieťové priečinky) hlási LÝRA pozreté priamo
//! službe; obsah zo S3 sleduje server S3 sám.
//!
//! ```text
//! meno súboru ─▶ rozpoznanie (názov, rok, S01E02, {tmdb-…}) ─▶ katalóg (hľadanie, preklad id) ─▶ Cieľ
//!                                                                                        │
//! prehrávač: start · pause · stop (percentá) ─▶ Klient::nahlas ─▶ služba  (sieť nejde ─▶ fronta na karte)
//!                                                                                        │
//! Domov LÝRY ◀─ rozpozerané · ďalší diel · čoskoro · chcem vidieť · obľúbené · hodnotenia · zoznamy
//! ```
//!
//! Zásady:
//! - **adresa služby a osobný token len od volajúceho** (nastavenia krabičky; token prenesie zberač z PC) –
//!   nikde napísané; `Debug` a chyby ich nevypíšu, tajné texty z odpovedí sa zo surového JSON odstránia,
//! - **čisté časti oddelené od siete** – [`ziadosti`] skladá požiadavky, [`typy`] rozoberá odpovede,
//!   [`fronta`] drží hlásenia bez siete, [`rozpoznanie`] číta mená súborov; v CI proti vlastnému skúšobnému
//!   serveru (nikdy proti skutočnej službe),
//! - **zhovievavý rozbor** – mená polí odpovedí rozhranie neuvádza: známe sa odhadujú, celý objekt ostáva
//!   v `surovy`,
//! - **šetrne a chladne** – jedna požiadavka naraz, `limit` do stropu koncového bodu, pri 429 odstup podľa
//!   `Retry-After`; počas prehrávania sa nehlási každých pár sekúnd (start, pause, stop),
//! - do zberača meraní **len čísla** ([`TrvalaFronta::suhrn`]) – nikdy tituly ani token.
//!
//! Body označené **\[H\]** sú hypotézy o rozhraní, ktoré overí až skúšobné pripojenie vlastníka.
#![forbid(unsafe_code)]

pub mod chyba;
pub mod fronta;
pub mod klient;
pub mod rozpoznanie;
pub mod typy;
pub mod ziadosti;

pub use chyba::Chyba;
pub use fronta::{
    Fronta, Hlasenie, NAJVIAC_VO_FRONTE, PametFronty, STARY_START_S, SuborFronty, TrvalaFronta,
    UdalostFronty, UlozenieFronty, VysledokFronty, ZaznamFronty,
};
pub use klient::{
    Klient, NAJVIAC_V_DAVKE, Odpoved, PREDPONA, Prenos, PrenosSiete, rozober_retry_after, vsetky_strany,
};
pub use rozpoznanie::{Rozpoznany, rozpoznaj};
pub use typy::{
    Akcia, Ciel, DetailSerialu, DetailZoznamu, DielPolozky, DruhMedia, Hodnotenie, Identifikatory, NovyToken,
    OdpovedScrobble, Polozka, Pouzivatel, Problem, SezonaKatalogu, Statistiky, StavTitulu, StavZaradenia,
    Tajomstvo, TokenRozhrania, Viditelnost, VysledokSync, Zaner, Zoznam,
};
pub use ziadosti::{
    DruhKatalogu, ExterneId, FilterKatalogu, HromadnePozrete, Objav, PolozkaZoznamu, Rozpozerane,
    STROP_CHCEM_VIDIET, STROP_DALSICH_DIELOV, STROP_HISTORIE, STROP_HLADANIA_ZOZNAMOV, STROP_HODNOTENI,
    STROP_NEZNAMY, STROP_POLOZIEK_ZOZNAMU, STROP_ROZPOZERANYCH, Strana, Strop, UdajeZoznamu, VnutornyCiel,
    VnutornyTitul,
};
