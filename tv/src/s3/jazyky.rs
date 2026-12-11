//! **H168 – mená jazykov stôp v jazyku rozhrania** (vlastník 9. 12., bod 12: zvuk v ponuke „Čeština – Fran?ais“ –
//! meno z metadát stopy a „?“ namiesto „ç“; má byť po slovensky „Francúzština“).
//!
//! - Meno jazyka sa berie **z kódu jazyka** stopy (ISO 639-1, ISO 639-2/B aj /T, značka BCP 47 – podľa ISO 639-2:1998
//!   a RFC 5646 §2.2.1: prvá časť značky je kód jazyka) v jazyku obrazovky (cs, sk, en) – [`meno_jazyka`]. Predtým
//!   vlastné meno jazyka (endonym: „Français“) a v OSD najprv názov stopy zo servera.
//! - **Názov stopy** (title z kontajnera alebo servera) len ako doplnok, keď nesie niečo navyše – napr. „Režisérsky
//!   komentár“ ([`doplnok_nazvu`]); názov len z mien jazykov, kodekov a kanálov („Čeština – Français“, „English
//!   AC3 5.1“) sa nepíše. Stopa bez kódu jazyka: jazyk z názvu stopy, ak je to meno jazyka ([`jazyk_z_nazvu`]).
//! - **„?“ namiesto „ç“** nebola chyba kódovania: písmo `orchidea_pismo` znak „ç“ nemá a kreslí „?“ (skúška
//!   `kazdy_znak_katalogu_je_v_pisme` stráži len katalóg textov). Doplnok názvu preto prepíše písmená, ktoré písmo
//!   nemá, na základné písmeno ([`do_pisma`]: „ç“ → „c“, „ñ“ → „n“, „ß“ → „ss“).

use crate::texty::Jazyk;

/// Jazyky stôp: (ISO 639-1, ISO 639-2/B, ISO 639-2/T, česky, slovensky, anglicky, vlastné meno jazyka). Vlastné
/// meno slúži len na rozpoznanie v názve stopy (nekreslí sa).
const MENA: [(&str, &str, &str, &str, &str, &str, &str); 48] = [
    ("cs", "cze", "ces", "Čeština", "Čeština", "Czech", "čeština"),
    ("sk", "slo", "slk", "Slovenština", "Slovenčina", "Slovak", "slovenčina"),
    ("en", "eng", "eng", "Angličtina", "Angličtina", "English", "english"),
    ("de", "ger", "deu", "Němčina", "Nemčina", "German", "deutsch"),
    ("fr", "fre", "fra", "Francouzština", "Francúzština", "French", "français"),
    ("es", "spa", "spa", "Španělština", "Španielčina", "Spanish", "español"),
    ("it", "ita", "ita", "Italština", "Taliančina", "Italian", "italiano"),
    ("pt", "por", "por", "Portugalština", "Portugalčina", "Portuguese", "português"),
    ("nl", "dut", "nld", "Nizozemština", "Holandčina", "Dutch", "nederlands"),
    ("pl", "pol", "pol", "Polština", "Poľština", "Polish", "polski"),
    ("hu", "hun", "hun", "Maďarština", "Maďarčina", "Hungarian", "magyar"),
    ("ru", "rus", "rus", "Ruština", "Ruština", "Russian", "русский"),
    ("uk", "ukr", "ukr", "Ukrajinština", "Ukrajinčina", "Ukrainian", "українська"),
    ("be", "bel", "bel", "Běloruština", "Bieloruština", "Belarusian", "беларуская"),
    ("hr", "hrv", "hrv", "Chorvatština", "Chorvátčina", "Croatian", "hrvatski"),
    ("sr", "srp", "srp", "Srbština", "Srbčina", "Serbian", "srpski"),
    ("bs", "bos", "bos", "Bosenština", "Bosniačtina", "Bosnian", "bosanski"),
    ("sl", "slv", "slv", "Slovinština", "Slovinčina", "Slovenian", "slovenščina"),
    ("mk", "mac", "mkd", "Makedonština", "Macedónčina", "Macedonian", "македонски"),
    ("bg", "bul", "bul", "Bulharština", "Bulharčina", "Bulgarian", "български"),
    ("ro", "rum", "ron", "Rumunština", "Rumunčina", "Romanian", "română"),
    ("el", "gre", "ell", "Řečtina", "Gréčtina", "Greek", "ελληνικά"),
    ("tr", "tur", "tur", "Turečtina", "Turečtina", "Turkish", "türkçe"),
    ("sv", "swe", "swe", "Švédština", "Švédčina", "Swedish", "svenska"),
    ("da", "dan", "dan", "Dánština", "Dánčina", "Danish", "dansk"),
    ("no", "nor", "nor", "Norština", "Nórčina", "Norwegian", "norsk"),
    ("nb", "nob", "nob", "Norština", "Nórčina", "Norwegian", "bokmål"),
    ("fi", "fin", "fin", "Finština", "Fínčina", "Finnish", "suomi"),
    ("is", "ice", "isl", "Islandština", "Islandčina", "Icelandic", "íslenska"),
    ("et", "est", "est", "Estonština", "Estónčina", "Estonian", "eesti"),
    ("lv", "lav", "lav", "Lotyština", "Lotyština", "Latvian", "latviešu"),
    ("lt", "lit", "lit", "Litevština", "Litovčina", "Lithuanian", "lietuvių"),
    ("sq", "alb", "sqi", "Albánština", "Albánčina", "Albanian", "shqip"),
    ("ca", "cat", "cat", "Katalánština", "Katalánčina", "Catalan", "català"),
    ("ga", "gle", "gle", "Irština", "Írčina", "Irish", "gaeilge"),
    ("ja", "jpn", "jpn", "Japonština", "Japončina", "Japanese", "日本語"),
    ("zh", "chi", "zho", "Čínština", "Čínština", "Chinese", "中文"),
    ("ko", "kor", "kor", "Korejština", "Kórejčina", "Korean", "한국어"),
    ("hi", "hin", "hin", "Hindština", "Hindčina", "Hindi", "हिन्दी"),
    ("ar", "ara", "ara", "Arabština", "Arabčina", "Arabic", "العربية"),
    ("he", "heb", "heb", "Hebrejština", "Hebrejčina", "Hebrew", "עברית"),
    ("fa", "per", "fas", "Perština", "Perzština", "Persian", "فارسی"),
    ("th", "tha", "tha", "Thajština", "Thajčina", "Thai", "ไทย"),
    ("vi", "vie", "vie", "Vietnamština", "Vietnamčina", "Vietnamese", "tiếng việt"),
    ("id", "ind", "ind", "Indonéština", "Indonézština", "Indonesian", "bahasa indonesia"),
    ("ms", "may", "msa", "Malajština", "Malajčina", "Malay", "bahasa melayu"),
    ("ta", "tam", "tam", "Tamilština", "Tamilčina", "Tamil", "தமிழ்"),
    ("la", "lat", "lat", "Latina", "Latinčina", "Latin", "latina"),
];

type Zaznam =
    (&'static str, &'static str, &'static str, &'static str, &'static str, &'static str, &'static str);

/// Záznam jazyka pre kód (ISO 639-1, 639-2/B, 639-2/T, značka BCP 47 – len prvá časť, veľkosť písmen nerozhoduje).
fn zaznam(kod: &str) -> Option<&'static Zaznam> {
    let k = kod.trim().split(['-', '_']).next().unwrap_or("").to_ascii_lowercase();
    MENA.iter().find(|z| k == z.0 || k == z.1 || k == z.2)
}

fn meno(j: Jazyk, z: &Zaznam) -> &'static str {
    match j {
        Jazyk::Cs => z.3,
        Jazyk::Sk => z.4,
        Jazyk::En => z.5,
    }
}

/// Meno jazyka podľa kódu stopy v jazyku obrazovky `j` („fre“, „fra“, „fr“, „fr-CA“ → sk „Francúzština“, cs
/// „Francouzština“, en „French“); neznámy kód veľkými písmenami (ako doteraz).
pub(crate) fn meno_jazyka(j: Jazyk, kod: &str) -> String {
    match zaznam(kod) {
        Some(z) => meno(j, z).to_string(),
        None => kod.trim().to_uppercase(),
    }
}

/// **H194:** kód ISO 639-1 („cs“, „sk“ …) pre kód stopy v ktoromkoľvek tvare tabuľky („cze“, „ces“, „cs-CZ“);
/// neznámy `None`.
pub(crate) fn kod_639_1(kod: &str) -> Option<&'static str> {
    zaznam(kod).map(|z| z.0)
}

/// Slová názvu stopy (písmená a číslice; ostatné znaky delia), malými písmenami.
fn slova(nazov: &str) -> Vec<String> {
    nazov.split(|c: char| !c.is_alphanumeric()).filter(|s| !s.is_empty()).map(str::to_lowercase).collect()
}

/// Slovo je meno alebo kód jazyka z tabuľky (v ktoromkoľvek jazyku tabuľky, aj vlastné meno).
fn je_jazyk(s: &str) -> bool {
    MENA.iter().any(|z| {
        [z.0, z.1, z.2].contains(&s)
            || [z.3, z.4, z.5].iter().any(|m| m.to_lowercase() == s)
            || z.6.split(' ').any(|m| m == s)
    })
}

/// Technické slová v názvoch stôp (kodek, kanály, druh) – nič navyše oproti tomu, čo ponuka už ukazuje.
const TECHNICKE: [&str; 36] = [
    "ac3",
    "eac3",
    "ac",
    "dd",
    "ddp",
    "dolby",
    "digital",
    "plus",
    "dts",
    "hd",
    "ma",
    "x",
    "truehd",
    "atmos",
    "aac",
    "he",
    "lc",
    "flac",
    "opus",
    "mp3",
    "mp2",
    "pcm",
    "lpcm",
    "stereo",
    "mono",
    "surround",
    "ch",
    "audio",
    "track",
    "default",
    "forced",
    "sdh",
    "cc",
    "full",
    "subtitles",
    "subs",
];

/// **H168:** názov stopy ako doplnok k menu jazyka – len keď nesie niečo navyše (iné slovo ako meno či kód jazyka,
/// kodek, kanály a čísla, napr. „Režisérsky komentár“, „Commentary“); prepísaný do písma ([`do_pisma`]). `None` =
/// nič navyše (alebo prázdny).
pub(crate) fn doplnok_nazvu(nazov: Option<&str>) -> Option<String> {
    let n = nazov?.trim();
    let navyse = slova(n).iter().any(|s| {
        s.chars().count() >= 2
            && !s.chars().all(|c| c.is_ascii_digit())
            && !je_jazyk(s)
            && !TECHNICKE.contains(&s.as_str())
    });
    // kontrola H178 d1: znak, ktorý písmo nemá ani po prepise (azbuka, gréčtina, CJK) – doplnok preč, meno jazyka
    // stačí (inak samé „?“)
    let t = do_pisma(n);
    (navyse && v_pisme(&t)).then_some(t)
}

thread_local! {
    /// Písmo obrazovky raz na vlákno (len otázka, či znak má; `Pismo` drží pamäť masiek – nie je `Sync`).
    static PISMO: orchidea_pismo::Pismo = orchidea_pismo::Pismo::stonka();
}

/// Každý znak textu (okrem medzier) má písmo obrazovky.
fn v_pisme(t: &str) -> bool {
    PISMO.with(|p| t.chars().all(|c| c.is_whitespace() || p.ma(c)))
}

/// **H168:** kód jazyka z názvu stopy bez kódu jazyka („Français“, „Czech“ → „fr“, „cs“) – prvé slovo, ktoré je
/// meno jazyka (nie kód: „DE“ v názve môže byť čokoľvek).
pub(crate) fn jazyk_z_nazvu(nazov: Option<&str>) -> Option<&'static str> {
    slova(nazov?).iter().find_map(|s| {
        MENA.iter()
            .find(|z| [z.3, z.4, z.5].iter().any(|m| m.to_lowercase() == *s) || z.6 == s.as_str())
            .map(|z| z.0)
    })
}

/// **H168:** meno stopy pre ponuku: meno jazyka v jazyku obrazovky (z kódu, inak z názvu stopy) a názov stopy ako
/// doplnok („Francúzština · Režisérsky komentár“); bez jazyka aj doplnku `None` (volajúci dá „Stopa N“).
pub(crate) fn meno_stopy(j: Jazyk, jazyk: Option<&str>, nazov: Option<&str>) -> Option<String> {
    let kod = jazyk.map(str::trim).filter(|k| !k.is_empty() && *k != "und").or_else(|| jazyk_z_nazvu(nazov));
    let doplnok = doplnok_nazvu(nazov);
    match (kod.map(|k| meno_jazyka(j, k)), doplnok) {
        (Some(m), Some(d)) => Some(format!("{m} · {d}")),
        (Some(m), None) => Some(m),
        (None, d) => d,
    }
}

/// **H168:** písmená, ktoré písmo `orchidea_pismo` nemá (kreslilo by „?“), na základné písmeno – latinka západnej
/// a strednej Európy; slovenské a české písmená písmo má (ostávajú).
pub(crate) fn do_pisma(t: &str) -> String {
    let mut v = String::with_capacity(t.len());
    for c in t.chars() {
        let n: &str = match c {
            'à' | 'â' | 'ã' | 'å' | 'ā' | 'ą' | 'ă' => "a",
            'À' | 'Â' | 'Ã' | 'Å' | 'Ā' | 'Ą' | 'Ă' => "A",
            'æ' => "ae",
            'Æ' => "AE",
            'ç' | 'ć' => "c",
            'Ç' | 'Ć' => "C",
            'è' | 'ê' | 'ë' | 'ē' | 'ę' => "e",
            'È' | 'Ê' | 'Ë' | 'Ē' | 'Ę' => "E",
            'ì' | 'î' | 'ï' | 'ī' => "i",
            'Ì' | 'Î' | 'Ï' | 'Ī' | 'İ' => "I",
            'ñ' | 'ń' => "n",
            'Ñ' | 'Ń' => "N",
            'ò' | 'õ' | 'ø' | 'ō' | 'ő' => "o",
            'Ò' | 'Õ' | 'Ø' | 'Ō' | 'Ő' => "O",
            'œ' => "oe",
            'Œ' => "OE",
            'ù' | 'û' | 'ū' | 'ű' => "u",
            'Ù' | 'Û' | 'Ū' | 'Ű' => "U",
            'ÿ' => "y",
            'Ÿ' => "Y",
            'ß' => "ss",
            'ł' => "l",
            'Ł' => "L",
            'ś' | 'ş' | 'ș' => "s",
            'Ś' | 'Ş' | 'Ș' => "S",
            'ź' | 'ż' => "z",
            'Ź' | 'Ż' => "Z",
            'ğ' => "g",
            'Ğ' => "G",
            'ţ' | 'ț' => "t",
            'Ţ' | 'Ț' => "T",
            'đ' | 'ð' => "d",
            'Đ' | 'Ð' => "D",
            // kontrola H178 d1: typografické znaky a pobaltské písmená (písmo ich nemá)
            '’' | '‘' | '‚' | '′' => "'",
            '“' | '”' | '„' | '«' | '»' | '″' => "\"",
            '—' | '−' => "–",
            '¿' | '¡' => "",
            'þ' => "th",
            'Þ' => "Th",
            'ė' => "e",
            'Ė' => "E",
            'į' => "i",
            'Į' => "I",
            'ų' | 'ŭ' => "u",
            'Ų' | 'Ŭ' => "U",
            'ģ' => "g",
            'Ģ' => "G",
            'ķ' => "k",
            'Ķ' => "K",
            'ļ' => "l",
            'Ļ' => "L",
            'ņ' => "n",
            'Ņ' => "N",
            'ŗ' => "r",
            'Ŗ' => "R",
            _ => {
                v.push(c);
                continue;
            }
        };
        v.push_str(n);
    }
    v
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Bod 12 (vlastník 9. 12.): mená jazykov v jazyku rozhrania z kódu (639-1, 639-2/B, /T, BCP 47).
    #[test]
    fn h168_mena_jazykov_v_jazyku_rozhrania() {
        for k in ["fre", "fra", "fr", "FR", "fr-CA"] {
            assert_eq!(meno_jazyka(Jazyk::Sk, k), "Francúzština", "{k}");
            assert_eq!(meno_jazyka(Jazyk::Cs, k), "Francouzština", "{k}");
            assert_eq!(meno_jazyka(Jazyk::En, k), "French", "{k}");
        }
        assert_eq!(meno_jazyka(Jazyk::Sk, "cze"), "Čeština");
        assert_eq!(meno_jazyka(Jazyk::Cs, "slk"), "Slovenština");
        assert_eq!(meno_jazyka(Jazyk::Sk, "hin"), "Hindčina");
        assert_eq!(meno_jazyka(Jazyk::En, "deu"), "German");
        assert_eq!(meno_jazyka(Jazyk::Sk, "xyz"), "XYZ", "neznámy kód ako doteraz");
    }

    /// Názov stopy len ako doplnok, keď nesie niečo navyše; „Čeština – Français“ (bod 12) nič navyše nenesie.
    #[test]
    fn h168_nazov_stopy_len_ked_nesie_viac() {
        assert_eq!(doplnok_nazvu(Some("Čeština – Français")), None);
        assert_eq!(doplnok_nazvu(Some("English AC3 5.1")), None);
        assert_eq!(doplnok_nazvu(Some("DTS-HD MA 7.1")), None);
        assert_eq!(doplnok_nazvu(Some("  ")), None);
        assert_eq!(doplnok_nazvu(Some("Režisérsky komentár")).as_deref(), Some("Režisérsky komentár"));
        assert_eq!(
            doplnok_nazvu(Some("Commentaire du réalisateur")).as_deref(),
            Some("Commentaire du réalisateur")
        );
        assert_eq!(
            meno_stopy(Jazyk::Sk, Some("fre"), Some("Čeština – Français")).as_deref(),
            Some("Francúzština")
        );
        assert_eq!(
            meno_stopy(Jazyk::Sk, Some("eng"), Some("Director's commentary")).as_deref(),
            Some("Angličtina · Director's commentary")
        );
        // bez kódu jazyka: jazyk z názvu stopy
        assert_eq!(meno_stopy(Jazyk::Sk, None, Some("Français")).as_deref(), Some("Francúzština"));
        assert_eq!(meno_stopy(Jazyk::Cs, Some("und"), Some("Czech")).as_deref(), Some("Čeština"));
        assert_eq!(meno_stopy(Jazyk::Sk, None, None), None);
    }

    /// „?“ namiesto „ç“ (bod 12): písmo znak nemá – mená z tabuľky sú celé v písme, doplnok sa prepíše.
    #[test]
    fn h168_mena_a_doplnky_v_pisme() {
        let p = orchidea_pismo::Pismo::stonka();
        for z in MENA {
            for m in [z.3, z.4, z.5] {
                assert!(m.chars().all(|c| p.ma(c) || c == ' '), "{m}: znak mimo písma");
            }
        }
        let t = do_pisma("Français, Español, Straße, Łódź, Ærø");
        assert_eq!(t, "Francais, Espanol, Strasse, Lódz, AEro");
        assert!(t.chars().all(|c| p.ma(c) || c == ' '), "{t}");
        // kontrola H178 d1: typografický apostrof a úvodzovky, pomlčka, pobaltské písmená
        let t = do_pisma("Director’s “Cut” — «¿Qué?» þing ė į ų ģ ķ ļ ņ ŗ ŭ ð");
        assert_eq!(t, "Director's \"Cut\" – \"Qué?\" thing e i u g k l n r u d");
        assert!(t.chars().all(|c| p.ma(c) || c == ' '), "{t}");
        assert_eq!(doplnok_nazvu(Some("Director’s Commentary")).as_deref(), Some("Director's Commentary"));
        // znaky mimo písma aj po prepise (azbuka) – doplnok preč, len meno jazyka
        assert_eq!(doplnok_nazvu(Some("Комментарий режиссёра")), None);
        assert_eq!(meno_stopy(Jazyk::Sk, Some("rus"), Some("Комментарий")).as_deref(), Some("Ruština"));
    }
}
