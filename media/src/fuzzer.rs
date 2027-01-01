//! Spoločný začiatok skúšok s poškodenými údajmi vnútri čítačiek: bežne málo pokusov, v dlhom behu CI podľa
//! premenných ORCHIDEA_FUZZER a ORCHIDEA_FUZZER_SEMIENKO (ako `tests/fuzzer.rs`).

use orchidea_jadro::nahoda::Nahoda;

fn premenna(meno: &str) -> Option<u64> {
    std::env::var(meno).ok().and_then(|v| v.parse().ok())
}

/// Počet pokusov a náhoda. V dlhom behu je pokusov ORCHIDEA_FUZZER / `delitel`, najmenej však bežný počet.
pub(crate) fn pokusy(bezne: usize, delitel: u64, semienko: u64) -> (usize, Nahoda) {
    let pocet = premenna("ORCHIDEA_FUZZER").map_or(0, |v| (v / delitel) as usize).max(bezne);
    let ine = premenna("ORCHIDEA_FUZZER_SEMIENKO").unwrap_or(0).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    (pocet, Nahoda::zo_semienka(semienko ^ ine))
}
