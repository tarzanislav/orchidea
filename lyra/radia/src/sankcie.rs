//! Skrytie ruských štátnych médií zo sankčného zoznamu EÚ (rozhodnutie vlastníka 25. 12. 2026).
//!
//! Podklad: nariadenie Rady (EÚ) č. 833/2014, článok 2f a príloha XV (zoznam médií so zákazom vysielania),
//! znenie po nariadeniach 2022/350, 2022/879, 2023/1214, 2024/1428 a po 16. balíku (február 2025).
//! Zoznam sa môže rozšíriť – pri obnove dopĺňa vlákno D.
//!
//! Porovnáva sa meno stanice (slová bez diakritiky, malými písmenami, latinka aj azbuka) a doména adresy.
//! Krátke alebo viacznačné mená (NTV, REN TV, Lenta) platia len pre stanice s krajinou RU,
//! aby sa neskryla iná stanica s rovnakým menom.

/// Mená (frázy po slovách) a či platia len pre krajinu RU.
const MENA: &[(&str, bool)] = &[
    ("russia today", false),
    ("rt news", false),
    ("rt english", false),
    ("rt uk", false),
    ("rt deutsch", false),
    ("rt de", false),
    ("rt france", false),
    ("rt en espanol", false),
    ("rt espanol", false),
    ("rt arabic", false),
    ("rt balkan", false),
    ("sputnik", false),
    ("спутник", false),
    ("rossiya rtr", false),
    ("rtr planeta", false),
    ("ртр планета", false),
    ("rossiya 24", false),
    ("russia 24", false),
    ("россия 24", false),
    ("rossiya 1", false),
    ("россия 1", false),
    ("tv centre international", false),
    ("ntv mir", false),
    ("нтв мир", false),
    ("ntv", true),
    ("нтв", true),
    ("ren tv", true),
    ("рен тв", true),
    ("pervyi kanal", false),
    ("pervy kanal", false),
    ("первый канал", false),
    ("channel one russia", false),
    ("oriental review", false),
    ("tsargrad", false),
    ("царьград", false),
    ("new eastern outlook", false),
    ("katehon", false),
    ("voice of europe", false),
    ("ria novosti", false),
    ("риа новости", false),
    ("izvestia", false),
    ("izvestiya", false),
    ("izvestija", false),
    ("известия", false),
    ("rossiiskaya gazeta", false),
    ("rossiiskaja gazeta", false),
    ("российская газета", false),
    ("eadaily", false),
    ("eurasia daily", false),
    ("fondsk", false),
    ("lenta", true),
    ("лента", true),
    ("newsfront", false),
    ("news front", false),
    ("rubaltic", false),
    ("southfront", false),
    ("south front", false),
    ("strategic culture foundation", false),
    ("krasnaya zvezda", false),
    ("красная звезда", false),
    ("tvzvezda", false),
    ("tv zvezda", false),
];

/// Domény (aj ich poddomény).
const DOMENY: &[&str] = &[
    "rt.com",
    "sputniknews.com",
    "ria.ru",
    "iz.ru",
    "rg.ru",
    "1tv.ru",
    "ntv.ru",
    "ren.tv",
    "tvzvezda.ru",
    "lenta.ru",
    "tsargrad.tv",
    "katehon.com",
    "eadaily.com",
    "fondsk.ru",
    "rubaltic.ru",
    "strategic-culture.su",
];

/// Je stanica médiom zo sankčného zoznamu EÚ? `krajina` = kód ISO (veľké písmená), `adresa` = adresa prúdu.
pub fn je_sankcionovana(meno: &str, krajina: &str, adresa: &str) -> bool {
    let slova = slova(meno);
    let ru = krajina == "RU";
    let podla_mena = MENA.iter().any(|&(fraza, len_ru)| (!len_ru || ru) && obsahuje(&slova, fraza));
    podla_mena
        || hostitel(adresa).is_some_and(|h| DOMENY.iter().any(|d| h == *d || h.ends_with(&format!(".{d}"))))
}

/// Slová mena: malé písmená, latinka bez diakritiky, oddeľovač je každý znak, ktorý nie je písmeno ani číslica.
fn slova(meno: &str) -> Vec<String> {
    let mut t = String::new();
    for c in meno.chars().flat_map(char::to_lowercase) {
        t.push(if c.is_alphanumeric() { bez_diakritiky(c) } else { ' ' });
    }
    t.split_whitespace().map(str::to_string).collect()
}

fn obsahuje(slova: &[String], fraza: &str) -> bool {
    let f: Vec<&str> = fraza.split(' ').collect();
    slova.windows(f.len()).any(|w| w.iter().zip(&f).all(|(a, b)| a == b))
}

/// Latinské písmená s diakritikou (stredoeurópske a bežné západné) na základné písmeno.
pub(crate) fn bez_diakritiky(c: char) -> char {
    match c {
        'á' | 'ä' | 'à' | 'â' | 'ã' | 'å' | 'ą' => 'a',
        'č' | 'ć' | 'ç' => 'c',
        'ď' => 'd',
        'é' | 'ě' | 'è' | 'ê' | 'ë' | 'ę' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ĺ' | 'ľ' | 'ł' => 'l',
        'ň' | 'ń' | 'ñ' => 'n',
        'ó' | 'ô' | 'ö' | 'ò' | 'õ' | 'ő' => 'o',
        'ŕ' | 'ř' => 'r',
        'š' | 'ś' => 's',
        'ť' => 't',
        'ú' | 'ů' | 'ü' | 'ù' | 'û' | 'ű' => 'u',
        'ý' | 'ÿ' => 'y',
        'ž' | 'ź' | 'ż' => 'z',
        'ё' => 'е',
        _ => c,
    }
}

/// Hostiteľ z adresy `http(s)://hostiteľ[:port]/…` malými písmenami.
fn hostitel(adresa: &str) -> Option<String> {
    let zvysok = adresa.split_once("://")?.1;
    let autorita = zvysok.split(['/', '?', '#']).next()?;
    let bez_uzivatela = autorita.rsplit('@').next()?;
    let h = bez_uzivatela.split(':').next()?.trim_end_matches('.');
    (!h.is_empty()).then(|| h.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mena_a_domeny() {
        assert!(je_sankcionovana("Radio Sputnik", "RU", "http://example.org/a"));
        assert!(je_sankcionovana("Радио Спутник", "", "http://example.org/a"));
        assert!(je_sankcionovana("RT Deutsch Live", "DE", "http://example.org/a"));
        assert!(je_sankcionovana("Rossiya 24", "RU", "http://example.org/a"));
        assert!(je_sankcionovana("NTV", "RU", "http://example.org/a"));
        assert!(je_sankcionovana("Hocičo", "XX", "https://stream.rt.com/live"));
        assert!(je_sankcionovana("Hocičo", "XX", "https://ria.ru:8443/x"));
        assert!(je_sankcionovana("Izvestija", "RU", "http://example.org/a"));
    }

    #[test]
    fn nevinne_stanice_ostanu() {
        // RT1 je nemecké miestne rádio, NTV mimo Ruska iná stanica, „Lenta“ v inej krajine iné slovo
        assert!(!je_sankcionovana("RT1 Nordschwaben", "DE", "https://example.org/a"));
        assert!(!je_sankcionovana("NTV Radyo", "TR", "https://example.org/a"));
        assert!(!je_sankcionovana("Lenta", "LV", "https://example.org/a"));
        assert!(!je_sankcionovana("Rádio Slovensko", "SK", "https://example.sk/a"));
        assert!(!je_sankcionovana("Smart", "XX", "https://heart.com/a"));
        assert!(!je_sankcionovana("Art Radio", "XX", "https://art.com/a"));
        assert!(!je_sankcionovana("ČRo Vltava", "CZ", "https://rozhlas.stream/vltava_high.aac"));
    }

    #[test]
    fn hostitel_z_adresy() {
        assert_eq!(
            hostitel("https://user:x@Stream.Example.ORG.:8000/a?b").as_deref(),
            Some("stream.example.org")
        );
        assert_eq!(hostitel("bez-schemy"), None);
    }
}
