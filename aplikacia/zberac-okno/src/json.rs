//! Pomôcky na skladanie odpovedí JSON.

use orchidea_media::json::Json;

pub fn obj(v: Vec<(&str, Json)>) -> Json {
    Json::Objekt(v.into_iter().map(|(k, h)| (k.to_string(), h)).collect())
}

/// Text alebo `null`.
pub fn vol<T: Into<Json>>(v: Option<T>) -> Json {
    v.map_or(Json::Null, Into::into)
}

/// Číslo na najviac `d` miest; nečíslo je `null`.
pub fn des(v: f64, d: usize) -> Json {
    if v.is_finite() { Json::Cislo(format!("{v:.d$}")) } else { Json::Null }
}

pub fn pole(v: impl IntoIterator<Item = Json>) -> Json {
    Json::Pole(v.into_iter().collect())
}

/// Riadok tabuľky „čo – hodnota“: znak (`ok`, `pozor`, `zasah`), hodnota a vysvetlenie pod ňou.
pub fn fakt(co: &str, znak: Option<&str>, hodnota: impl Into<String>, pozn: &str) -> Json {
    obj(vec![
        ("co", co.into()),
        ("znak", vol(znak)),
        ("hodnota", hodnota.into().into()),
        ("pozn", vol(Some(pozn).filter(|p| !p.is_empty()))),
    ])
}
