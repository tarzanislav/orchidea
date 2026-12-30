//! H306: druh chyby alebo anomálie z riadku hlásenia krabičky. Denník a súhrn chýb zapisuje zberač
//! (`sklenik/zberac/src/chyby.rs`).

/// Druh chyby z riadku hlásenia krabičky (`None` = nie je to chyba ani anomália).
pub fn druh(text: &str) -> Option<&'static str> {
    let t = text;
    if t.contains("PANIKA_VLAKNA") {
        Some("panika_vlakna")
    } else if t.contains("ZAMOK_OTRAVENY") {
        Some("zamok_otraveny")
    } else if (t.starts_with("HYFA ") || t.starts_with("ROBOT ")) && t.contains(" s3_nedostupne ") {
        Some("s3_nedostupne")
    } else if (t.starts_with("HYFA ") || t.starts_with("ROBOT ")) && t.contains(" anomalia ") {
        Some("hyfa_anomalia")
    } else if t.starts_with("HYFA stav_hyfy udalost=pad")
        || t.starts_with("HYFA stav_hyfy udalost=nespustila_sa")
    {
        Some("hyfa_pad")
    } else if t.starts_with("SIET_POISTKA") {
        Some("siet_poistka")
    } else if t.contains("dovod=nudza") || t.contains("prerusene_nudza") || t.contains("nudza=ano") {
        Some("nudza_tepla")
    } else if t.contains("Domov skončil n=") {
        Some("pad_domova")
    } else {
        None
    }
}
