//! Spoločné pomôcky rozboru JSON (RFC 8259, [`orchidea_media::json`]) – zhovievavé: chýbajúce pole alebo iný
//! typ hodnoty = „nie je“, nikdy pád.

use orchidea_media::json::{self, Json};

use crate::chyba::Chyba;

/// Rozloží telo odpovede JSON; chyba nesie len miesto (bajt), nie obsah.
pub(crate) fn rozober_json(telo: &[u8]) -> Result<Json, Chyba> {
    json::rozober(telo).map_err(|e| Chyba::Odpoved(e.to_string()))
}

/// Neprázdny text poľa `k` (číslo sa prevedie na text).
pub(crate) fn text(j: &Json, k: &str) -> Option<String> {
    match j.kluc(k) {
        Some(v @ (Json::Text(_) | Json::Cislo(_))) => v.neprazdny_text(),
        _ => None,
    }
}

/// Texty poľa `k`: pole textov alebo jeden text; prázdne a iné hodnoty sa vynechajú.
pub(crate) fn texty(j: &Json, k: &str) -> Vec<String> {
    match j.kluc(k) {
        Some(Json::Pole(p)) => p
            .iter()
            .filter(|v| matches!(v, Json::Text(_) | Json::Cislo(_)))
            .filter_map(Json::neprazdny_text)
            .collect(),
        Some(v @ Json::Text(_)) => v.neprazdny_text().into_iter().collect(),
        _ => Vec::new(),
    }
}

/// Texty poľa `k`, ak pole je (aj prázdne); chýbajúce = `None`.
pub(crate) fn texty_ak_su(j: &Json, k: &str) -> Option<Vec<String>> {
    match j.kluc(k) {
        None | Some(Json::Null) => None,
        Some(_) => Some(texty(j, k)),
    }
}

/// Logická hodnota poľa `k` (chýba alebo nie je logická = `false`).
pub(crate) fn logicka(j: &Json, k: &str) -> bool {
    j.kluc(k).and_then(Json::logicka).unwrap_or(false)
}

/// Logická hodnota poľa `k`, ak je.
pub(crate) fn logicka_ak_je(j: &Json, k: &str) -> Option<bool> {
    j.kluc(k).and_then(Json::logicka)
}

/// Celé nezáporné číslo poľa `k` v rozsahu typu `T`.
pub(crate) fn cislo<T: TryFrom<u64>>(j: &Json, k: &str) -> Option<T> {
    j.kluc(k).and_then(Json::cele).and_then(|v| T::try_from(v).ok())
}

/// Objekt JSON z dvojíc; `None` sa vynechá.
pub(crate) fn objekt(polia: Vec<(&str, Option<Json>)>) -> Json {
    Json::Objekt(polia.into_iter().filter_map(|(k, v)| Some((k.to_string(), v?))).collect())
}

/// Pole textov JSON.
pub(crate) fn pole_textov(t: &[String]) -> Json {
    Json::Pole(t.iter().map(|s| Json::Text(s.clone())).collect())
}

/// Text JSON, ak je.
pub(crate) fn volitelny_text(t: &Option<String>) -> Option<Json> {
    t.as_ref().map(|s| Json::Text(s.clone()))
}
