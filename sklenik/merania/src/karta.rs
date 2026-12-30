//! Hlásenia krabičky o karte: plná karta pri aktualizácii a voľné miesto z kontroly karty.

/// Hlásenie starého KLÍČA o plnej karte: „aktualizácia V zlyhala: … (os error 28) …“ → V.
pub fn plna_karta(text: &str) -> Option<&str> {
    let (v, zvysok) = text.strip_prefix("aktualizácia ")?.split_once(" zlyhala: ")?;
    (zvysok.contains("(os error 28)") && !v.is_empty() && !v.contains(' ')).then_some(v)
}

/// Hlásenie kontroly karty („kontrola karty – SD karta: 1. oddiel FAT32 ✓ · voľných 37 MB; 2. oddiel …“) → voľné
/// miesto 1. oddielu v bajtoch (tam sa ukladá aktualizácia).
pub fn volne_z_kontroly(text: &str) -> Option<u64> {
    let prvy = text.strip_prefix("kontrola karty – ")?.split_once("1. oddiel")?.1.split(';').next()?;
    let mb = prvy.split_once("voľných ")?.1.split_once(" MB")?.0.trim();
    mb.parse::<u64>().ok().map(|m| m << 20)
}
