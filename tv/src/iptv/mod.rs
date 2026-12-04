//! Obrazovky IPTV v LÝRE (I3): pridanie zdroja (M3U, Xtream Codes); ďalej zoznam staníc, teraz/ďalej z EPG
//! a knižnica VOD. Ako `s3`: model a kreslenie nezávislé od hostiteľa (sieť, overenie a ukladanie robí KLÍČ – A, F).

pub mod zdroj;

pub use zdroj::{
    ChybaZdroja, DruhZdroja, OdozvaZdroja, PoleZdroja, PridanieZdroja, PrikazZdroja, StavZdroja,
    UdalostZdroja, ZadanyZdroj,
};
