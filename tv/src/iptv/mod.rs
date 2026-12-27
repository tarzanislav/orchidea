//! Obrazovky IPTV v LÝRE (I3): pridanie zdroja (M3U, Xtream Codes); ďalej zoznam staníc, teraz/ďalej z EPG
//! a knižnica VOD. Ako `s3`: model a kreslenie nezávislé od hostiteľa (sieť, overenie a ukladanie robí KLÍČ – A, F).

pub mod archiv;
pub mod chyba;
pub mod cislo;
pub mod detail;
pub mod sprava;
pub mod stahovanie;
pub mod stanice;
pub mod vod;
pub mod zdroj;
pub mod ziva;

pub use archiv::{
    ArchivStanice, DenArchivu, OdozvaArchivu, PrikazArchivu, RelaciaArchivu, StavRelacieArchivu,
    UdajeArchivu, ZonaArchivu,
};
pub use chyba::{ChybaIptv, DruhChybyIptv, OdozvaChybyIptv, PrikazChybyIptv};
pub use cislo::{CisloStanice, LOGO_PANELA, PanelStanice, RozpisaneCislo, rez_relacie};
pub use detail::{
    DetailVod, DielVod, OdozvaDetailuVod, PrikazDetailuVod, StavPozeraniaVod, UdajeDetailuVod,
    UdalostDetailuVod, ZonaDetailuVod, text_casu,
};
pub use sprava::{
    OdozvaSpravyZdrojov, OknoSpravyZdrojov, PrikazSpravyZdrojov, SpravaZdrojov, UdalostSpravyZdrojov,
    ZdrojZoznamu,
};
pub use stahovanie::{
    AkciaStahovania, ObrazovkaStahovania, OdozvaStahovania, PolozkaStahovania, PrikazStahovania,
    StavStahovania, UdajeStahovania, VolbaNastaveni, ZalozkaStahovania, ZonaStahovania,
};
pub use stanice::{
    OdozvaStanic, PolozkaSkupin, PrikazStanic, RelaciaZoznamu, SkupinaZoznamu, StanicaZoznamu, UdajeStanic,
    UdalostStanic, ZonaStanic, ZoznamStanic,
};
pub use vod::{
    DruhVod, KATEGORIA_OBLUBENYCH, KategoriaVod, KniznicaVod, OdozvaVod, PolozkaKategorii, PolozkaVod,
    PrikazVod, UdajeVod, UdalostVod, ZiadostVod, ZonaVod, ziadost_oblubenych,
};
pub use zdroj::{
    ChybaZdroja, DruhZdroja, OdozvaZdroja, PoleZdroja, PridanieZdroja, PrikazZdroja, StavZdroja,
    UdalostZdroja, ZadanyZdroj,
};
pub use ziva::{CastIptv, KategoriaStanic, ZalozkaOblubenych, ZivaTv, ZonaZivej, menu_iptv};
