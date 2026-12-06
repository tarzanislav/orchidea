//! Obrazovky LÝRY pre domáci mediálny server **S3** (fáza S3-3, `claude/lyra-s3.md`): párovanie televízora kódom,
//! domov, knižnica, detail, sezóny a diely, hľadanie, OSD prehrávača, nastavenia.
//!
//! Ako domovská obrazovka TV: **model** (stav, zameranie, odozva na kláves a na údaje zo servera) a **kreslenie** do
//! plátna – nezávisle od hostiteľa (KLÍČ na KMS alebo okno LÝRY). Sieť nerobí táto knižnica: hostiteľ volá
//! rozhranie servera (balík `lyra-s3`), výsledky pošle obrazovke a vykoná [`AkciaS3`]. Meno ani adresa servera sa
//! na obrazovke nepíšu – v textoch je „server médií“.
//!
//! **Chladný systém:** obrazovky nemajú vlastný časovač ani animáciu; prekreslí sa len to, čo sa zmenilo.

pub mod adresa;
pub mod detail;
pub mod domov;
pub mod kniznica;
pub mod nastavenia;
pub mod navigacia;
pub mod osd;
pub mod parovanie;
pub mod plagat;
pub mod prepojenie;
pub mod titulky;
pub mod titulky_pgs;
pub mod zoznamy;

pub use adresa::{AdresaServera, ObrazovkaAdresy, UdalostAdresy};
pub use detail::{DetailS3, UdalostDetailuS3, Zona as ZonaDetailu};
pub use domov::{DomovS3, UdalostDomovaS3};
pub use kniznica::{KniznicaS3, Triedenie, UdalostKniznice, Zalozka, ZonaKniznice};
pub use nastavenia::{
    NastaveniaS3, OdozvaNastaveni, OknoNastaveni, PrikazNastaveni, RiadokNastaveni, SluzbaNastaveni,
    UdajeNastaveni, UdalostNastaveni, VelkostTitulkov,
};
pub use navigacia::{NavigaciaS3, OdozvaNavigacie, PolozkaNavigacie, PrikazNavigacie, UdalostNavigacie};
pub use osd::{
    KapitolaOsd, OdozvaOsd, OsdS3, PrikazOsd, StopaTitulkovOsd, StopaZvukuOsd, TlacidloOsd, UdajeOsd,
    UdalostOsd, ZonaOsd, argb_roviny,
};
pub use parovanie::{ObrazovkaParovania, StavObrazovkyParovania, UdalostParovania};
pub use plagat::{Plagat, plagat_z_bajtov, rozmaz};
pub use prepojenie::{ObrazovkaPrepojenia, StavObrazovkyPrepojenia, UdalostPrepojenia};
pub use titulky::{TitulkyS3, UdalostTitulkov};
pub use titulky_pgs::TitulkyPgs;
pub use zoznamy::{
    CielZoznamov, DruhZoznamu, OdozvaZoznamov, PrikazZoznamov, UdalostZoznamov, ZameranieZoznamov,
    ZoznamTitulov, ZoznamyS3,
};

use crate::navigacia::Obdlznik;

/// Čo má hostiteľ urobiť po udalosti na obrazovke S3.
#[derive(Debug, Clone, PartialEq)]
pub enum AkciaS3 {
    /// nič sa nezmenilo – neprekresľovať
    Nic,
    /// prekresliť oblasť (body 1920 × 1080)
    Prekresli(Obdlznik),
    /// párovanie: požiadať server o nový kód (`POST /auth/pair/start`)
    NovyKod,
    /// párovanie schválené – tokeny sú uložené, prejsť na domov S3
    Prihlaseny,
    /// zavrieť obrazovku (Späť) – návrat na predošlú
    Zavriet,
    /// otvoriť detail položky (identifikátor)
    Otvor(String),
    /// prehrať položku (film, diel; pri seriáli ďalší diel alebo seriál – vyberie server); `od_zaciatku` = nie od
    /// uloženej pozície
    Prehraj { id: String, od_zaciatku: bool },
    /// adresa servera zo zadania (Hotovo) – hostiteľ ju overí; neplatnú vráti `UdalostAdresy::Neplatna`
    Adresa(AdresaServera),
    /// karta „Zobraziť všetko“ na konci radu domova – celý rad ako mriežka (identifikátor bloku; hostiteľ
    /// otvorí knižnicu s triedením alebo zoznam podľa bloku – A 7456077686)
    ZobrazVsetko(String),
}

/// Obrázok, ktorý má hostiteľ stiahnuť (`Klient::adresa_obrazka(odkaz, Some(šírka × mierka))` + `otvor`),
/// dekódovať ([`plagat_z_bajtov`]) a poslať obrazovke.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZiadostObrazka {
    /// identifikátor položky
    pub id: String,
    /// podpísaná relatívna adresa obrázka zo servera
    pub odkaz: String,
    /// šírka karty v bodoch
    pub sirka: u32,
}

/// Meno jazyka podľa kódu ISO 639 (vlastné meno jazyka); neznámy kód veľkými písmenami.
pub(crate) fn meno_jazyka(kod: &str) -> String {
    match kod.to_ascii_lowercase().as_str() {
        "sk" | "slk" | "slo" => "Slovenčina".into(),
        "cs" | "ces" | "cze" => "Čeština".into(),
        "en" | "eng" => "English".into(),
        "de" | "deu" | "ger" => "Deutsch".into(),
        "pl" | "pol" => "Polski".into(),
        "hu" | "hun" => "Magyar".into(),
        "it" | "ita" => "Italiano".into(),
        "nl" | "nld" | "dut" => "Nederlands".into(),
        "fr" | "fra" | "fre" => "Français".into(),
        _ => kod.to_uppercase(),
    }
}
