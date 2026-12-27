//! **Kódy jazykov** pre stopy Matroska.
//!
//! - MPEG-TS (deskriptor jazyka ISO 639 0x0A, titulky DVB 0x59, teletext 0x56 – ETSI EN 300 468) nesie kód
//!   ISO 639-2, a to raz bibliografický („slo“, „cze“, „ger“), inokedy terminologický („slk“, „ces“, „deu“).
//! - Matroska `Language` (RFC 9559 §5.1.4.1.19 a §12) chce ISO 639-2 v **bibliografickom** tvare,
//!   `LanguageBCP47` (§5.1.4.1.20) značku BCP 47 (RFC 5646 §2.2.1: najkratší kód ISO 639 – dvojpísmenový
//!   ISO 639-1, ak je, inak terminologický kód ISO 639-2).
//!
//! Tabuľka nižšie obsahuje všetkých 20 jazykov, ktorých bibliografický a terminologický kód sa líšia
//! (ISO 639-2), a bežné jazyky európskeho vysielania s kódom ISO 639-1. Neznámy trojpísmenový kód ostane
//! taký, aký prišiel.

/// (ISO 639-2/B, ISO 639-2/T, ISO 639-1 alebo prázdne).
const TABULKA: &[(&str, &str, &str)] = &[
    // jazyky s odlišným kódom B a T (ISO 639-2)
    ("alb", "sqi", "sq"),
    ("arm", "hye", "hy"),
    ("baq", "eus", "eu"),
    ("bur", "mya", "my"),
    ("chi", "zho", "zh"),
    ("cze", "ces", "cs"),
    ("dut", "nld", "nl"),
    ("fre", "fra", "fr"),
    ("geo", "kat", "ka"),
    ("ger", "deu", "de"),
    ("gre", "ell", "el"),
    ("ice", "isl", "is"),
    ("mac", "mkd", "mk"),
    ("mao", "mri", "mi"),
    ("may", "msa", "ms"),
    ("per", "fas", "fa"),
    ("rum", "ron", "ro"),
    ("slo", "slk", "sk"),
    ("tib", "bod", "bo"),
    ("wel", "cym", "cy"),
    // rovnaký kód B a T
    ("ara", "ara", "ar"),
    ("bel", "bel", "be"),
    ("bos", "bos", "bs"),
    ("bul", "bul", "bg"),
    ("cat", "cat", "ca"),
    ("dan", "dan", "da"),
    ("eng", "eng", "en"),
    ("epo", "epo", "eo"),
    ("est", "est", "et"),
    ("fin", "fin", "fi"),
    ("gla", "gla", "gd"),
    ("gle", "gle", "ga"),
    ("glg", "glg", "gl"),
    ("heb", "heb", "he"),
    ("hin", "hin", "hi"),
    ("hrv", "hrv", "hr"),
    ("hun", "hun", "hu"),
    ("ind", "ind", "id"),
    ("ita", "ita", "it"),
    ("jpn", "jpn", "ja"),
    ("kor", "kor", "ko"),
    ("lat", "lat", "la"),
    ("lav", "lav", "lv"),
    ("lit", "lit", "lt"),
    ("ltz", "ltz", "lb"),
    ("mlt", "mlt", "mt"),
    ("nor", "nor", "no"),
    ("pol", "pol", "pl"),
    ("por", "por", "pt"),
    ("rus", "rus", "ru"),
    ("slv", "slv", "sl"),
    ("spa", "spa", "es"),
    ("srp", "srp", "sr"),
    ("swe", "swe", "sv"),
    ("tha", "tha", "th"),
    ("tur", "tur", "tr"),
    ("ukr", "ukr", "uk"),
    ("vie", "vie", "vi"),
    ("yid", "yid", "yi"),
    // osobitné kódy ISO 639-2 bez ISO 639-1
    ("rom", "rom", ""),
    ("mul", "mul", ""),
    ("und", "und", ""),
    ("zxx", "zxx", ""),
    ("mis", "mis", ""),
];

fn najdi(kod: &str) -> Option<&'static (&'static str, &'static str, &'static str)> {
    let k = kod.trim().to_ascii_lowercase();
    TABULKA.iter().find(|(b, t, j)| *b == k || *t == k || (!j.is_empty() && *j == k))
}

/// Kódy pre Matroska: (`Language` – ISO 639-2/B, `LanguageBCP47`). Prázdny alebo neplatný kód = „und“.
pub fn kody_matrosky(kod: Option<&str>) -> (String, String) {
    let k = kod.map(|s| s.trim().to_ascii_lowercase()).unwrap_or_default();
    if let Some((b, t, j)) = najdi(&k) {
        return (b.to_string(), if j.is_empty() { t.to_string() } else { j.to_string() });
    }
    if k.len() == 3 && k.bytes().all(|c| c.is_ascii_lowercase()) {
        return (k.clone(), k);
    }
    ("und".into(), "und".into())
}

/// Jednotný tvar kódu na porovnanie (terminologický ISO 639-2 alebo kód, ako prišiel, malými písmenami).
pub fn jednotny(kod: &str) -> String {
    match najdi(kod) {
        Some((_, t, _)) => t.to_string(),
        None => kod.trim().to_ascii_lowercase(),
    }
}

/// Ten istý jazyk bez ohľadu na tvar kódu („slo“ = „slk“ = „sk“).
pub fn rovnaky(a: &str, b: &str) -> bool {
    !a.trim().is_empty() && jednotny(a) == jednotny(b)
}

/// Slovenské meno jazyka (H471 – meno stopy „Slovenčina – AC-3 5.1“) podľa terminologického kódu ISO 639-2; kód
/// sa najprv zjednotí ([`jednotny`]), takže platí „slo“, „slk“ aj „sk“. Neznámy jazyk = `None`.
pub fn nazov_sk(kod: &str) -> Option<&'static str> {
    Some(match jednotny(kod).as_str() {
        "sqi" => "Albánčina",
        "hye" => "Arménčina",
        "eus" => "Baskičtina",
        "mya" => "Barmčina",
        "zho" => "Čínština",
        "ces" => "Čeština",
        "nld" => "Holandčina",
        "fra" => "Francúzština",
        "kat" => "Gruzínčina",
        "deu" => "Nemčina",
        "ell" => "Gréčtina",
        "isl" => "Islandčina",
        "mkd" => "Macedónčina",
        "mri" => "Maorijčina",
        "msa" => "Malajčina",
        "fas" => "Perzština",
        "ron" => "Rumunčina",
        "slk" => "Slovenčina",
        "bod" => "Tibetčina",
        "cym" => "Waleština",
        "ara" => "Arabčina",
        "bel" => "Bieloruština",
        "bos" => "Bosniačtina",
        "bul" => "Bulharčina",
        "cat" => "Katalánčina",
        "dan" => "Dánčina",
        "eng" => "Angličtina",
        "epo" => "Esperanto",
        "est" => "Estónčina",
        "fin" => "Fínčina",
        "gla" => "Škótska gaelčina",
        "gle" => "Írčina",
        "glg" => "Galícijčina",
        "heb" => "Hebrejčina",
        "hin" => "Hindčina",
        "hrv" => "Chorvátčina",
        "hun" => "Maďarčina",
        "ind" => "Indonézština",
        "ita" => "Taliančina",
        "jpn" => "Japončina",
        "kor" => "Kórejčina",
        "lat" => "Latinčina",
        "lav" => "Lotyština",
        "lit" => "Litovčina",
        "ltz" => "Luxemburčina",
        "mlt" => "Maltčina",
        "nor" => "Nórčina",
        "pol" => "Poľština",
        "por" => "Portugalčina",
        "rus" => "Ruština",
        "slv" => "Slovinčina",
        "spa" => "Španielčina",
        "srp" => "Srbčina",
        "swe" => "Švédčina",
        "tha" => "Thajčina",
        "tur" => "Turečtina",
        "ukr" => "Ukrajinčina",
        "vie" => "Vietnamčina",
        "yid" => "Jidiš",
        "rom" => "Rómčina",
        "mul" => "Viac jazykov",
        "zxx" => "Bez reči",
        _ => return None,
    })
}

/// Jazyk je neurčený (žiadny kód, „und“, „mis“ alebo neplatný tvar).
pub fn neurceny(kod: Option<&str>) -> bool {
    kody_matrosky(kod).0 == "und" || kod.is_some_and(|k| jednotny(k) == "mis")
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn bibliograficky_a_bcp47() {
        assert_eq!(kody_matrosky(Some("slk")), ("slo".into(), "sk".into()));
        assert_eq!(kody_matrosky(Some("SLO")), ("slo".into(), "sk".into()));
        assert_eq!(kody_matrosky(Some("ces")), ("cze".into(), "cs".into()));
        assert_eq!(kody_matrosky(Some("eng")), ("eng".into(), "en".into()));
        assert_eq!(kody_matrosky(Some("qaa")), ("qaa".into(), "qaa".into()));
        assert_eq!(kody_matrosky(Some("rom")), ("rom".into(), "rom".into()));
        assert_eq!(kody_matrosky(None), ("und".into(), "und".into()));
        assert_eq!(kody_matrosky(Some("x1")), ("und".into(), "und".into()));
    }

    #[test]
    fn porovnanie() {
        assert!(rovnaky("slo", "slk"));
        assert!(rovnaky("cs", "cze"));
        assert!(!rovnaky("slk", "ces"));
        assert!(!rovnaky("", ""));
    }

    #[test]
    fn slovenske_mena() {
        assert_eq!(nazov_sk("slo"), Some("Slovenčina"));
        assert_eq!(nazov_sk("sk"), Some("Slovenčina"));
        assert_eq!(nazov_sk("CZE"), Some("Čeština"));
        assert_eq!(nazov_sk("ger"), Some("Nemčina"));
        assert_eq!(nazov_sk("qaa"), None);
        assert!(neurceny(None) && neurceny(Some("und")) && neurceny(Some("x1")));
        assert!(!neurceny(Some("eng")));
    }
}
