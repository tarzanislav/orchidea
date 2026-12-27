//! **Názvoslovie súborov** (H480) – časti mena stiahnutého súboru podľa pravidiel projektu UNIVERSUM:
//!
//! - **názvoslovie č. 2** (predvolené, „bodky“ podľa zvyklostí scény): `Nazov.Rok.[Edicia.]Rozlisenie.[Zdroj.]Kodek.
//!   Zvuk.Jazyky[-Skupina]` – názov bez diakritiky, len písmená a číslice, slová oddelené bodkou;
//! - **názvoslovie č. 1** (Jellyfin): `Názov (rok) - CZ EN FHD H264 BIG` – jazyky, kvalita, kódek a veľkostná trieda.
//!
//! Rozlíšenie, kódek obrazu, zvuk a jazyky sa berú zo **stôp výsledku** ([`StopaVysledku`] – z hlavičky hotového
//! MKV), edícia, PROPER/REPACK a skupina len z **pôvodného mena od servera**, ak v ňom sú – nič sa nepridáva samo
//! a nikdy sa nepíše nič o poskytovateľovi, účte ani o programe, ktorý súbor stiahol.
//!
//! Vlastný kód podľa opisu pravidiel (UNIVERSUM `docs/ARCHITECTURE.md`, časť Library); prepis znakov bez
//! diakritiky je vlastná tabuľka (latinka, Latin-1, Latin Extended-A, bežné znaky Extended-B a vietnamčiny).

use crate::jazyky;

/// Druh stopy výsledku.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhVysledku {
    Video,
    Zvuk,
    Titulky,
}

/// Stopa hotového súboru – len to, čo treba na meno.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopaVysledku {
    pub druh: DruhVysledku,
    /// Matroska `CodecID` (`V_MPEG4/ISO/AVC`, `A_EAC3` …)
    pub kodek: String,
    pub sirka: Option<u64>,
    pub vyska: Option<u64>,
    pub kanalov: Option<u64>,
    /// kód jazyka (ISO 639-2 alebo BCP 47); `None` alebo `und` = neurčený
    pub jazyk: Option<String>,
    /// meno stopy (DTS-HD MA, Atmos …)
    pub meno: Option<String>,
    pub komentar: bool,
    pub vynutena: bool,
}

impl StopaVysledku {
    /// Nová stopa daného druhu a kódeku (ostatné prázdne).
    pub fn nova(druh: DruhVysledku, kodek: &str) -> StopaVysledku {
        StopaVysledku {
            druh,
            kodek: kodek.into(),
            sirka: None,
            vyska: None,
            kanalov: None,
            jazyk: None,
            meno: None,
            komentar: false,
            vynutena: false,
        }
    }
}

/// Stopy z rozboru MKV (typ 1 video, 2 zvuk, 17 titulky – RFC 9559 §5.1.4.1.3).
pub fn stopy_z_mkv(stopy: &[crate::citanie::StopaMkv]) -> Vec<StopaVysledku> {
    stopy
        .iter()
        .filter_map(|s| {
            let druh = match s.typ {
                1 => DruhVysledku::Video,
                2 => DruhVysledku::Zvuk,
                17 => DruhVysledku::Titulky,
                _ => return None,
            };
            Some(StopaVysledku {
                druh,
                kodek: s.kodek.clone(),
                sirka: s.sirka,
                vyska: s.vyska,
                kanalov: s.kanalov,
                jazyk: s.jazyk_bcp47.clone().filter(|j| !j.is_empty()).or_else(|| s.jazyk.clone()),
                meno: s.meno.clone(),
                komentar: s.komentar,
                vynutena: s.vynutena,
            })
        })
        .collect()
}

// --------------------------------------------------------------------------------------------- bodky

/// Prepis jedného písmena bez diakritiky (malé písmeno); `None` = nie je v tabuľke.
fn zaklad_maleho(c: char) -> Option<&'static str> {
    const SKUPINY: &[(&str, &str)] = &[
        ("àáâãäåāăąǎạảấầẩẫậắằẳẵặ", "a"),
        ("çćĉċč", "c"),
        ("ďđð", "d"),
        ("èéêëēĕėęěẹẻẽếềểễệ", "e"),
        ("ĝğġģ", "g"),
        ("ĥħ", "h"),
        ("ìíîïĩīĭįıǐỉị", "i"),
        ("ĵ", "j"),
        ("ķ", "k"),
        ("ĺļľŀł", "l"),
        ("ñńņňŉ", "n"),
        ("òóôõöøōŏőǒọỏốồổỗộớờởỡợơ", "o"),
        ("ŕŗř", "r"),
        ("śŝşšș", "s"),
        ("ţťŧț", "t"),
        ("ùúûüũūŭůűųǔưụủứừửữự", "u"),
        ("ŵ", "w"),
        ("ýÿŷỳỵỷỹ", "y"),
        ("źżž", "z"),
        ("ß", "ss"),
        ("æ", "ae"),
        ("œ", "oe"),
        ("þ", "th"),
        ("ĳ", "ij"),
    ];
    SKUPINY.iter().find(|(z, _)| z.contains(c)).map(|(_, b)| *b)
}

/// Prepis znaku bez diakritiky so zachovaním veľkosti (`Æ` → `AE`, `Þ` → `Th`, `ł` → `l`); iné písmená `None`.
pub fn bez_diakritiky_znak(c: char) -> Option<String> {
    if c.is_ascii_alphanumeric() {
        return Some(c.to_string());
    }
    let male = c.to_lowercase().next().unwrap_or(c);
    let z = zaklad_maleho(male)?;
    if male == c {
        return Some(z.into());
    }
    Some(match z {
        "th" => "Th".into(),
        z => z.to_ascii_uppercase(),
    })
}

/// Text s bodkami (názvoslovie č. 2): bez diakritiky, len písmená a číslice, slová oddelené bodkou a s veľkým
/// začiatočným písmenom (ako píše scéna), `&` → `and`, apostrofy vypustené
/// („Lipka & Javor’s – časť 2“ → `Lipka.and.Javors.Cast.2`).
pub fn bodky(text: &str) -> String {
    let mut s = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\'' | '’' | '‘' | '`' | 'ʼ' | '´' => {}
            // „and“ za & ostáva malými písmenami
            '&' => s.push_str(" \u{1} "),
            c => match bez_diakritiky_znak(c) {
                Some(z) => s.push_str(&z),
                None => s.push(' '),
            },
        }
    }
    s.split_whitespace()
        .map(|w| match w {
            "\u{1}" => "and".to_string(),
            w => {
                let mut z = w.chars();
                z.next().map_or_else(String::new, |p| p.to_ascii_uppercase().to_string() + z.as_str())
            }
        })
        .collect::<Vec<_>>()
        .join(".")
}

// ------------------------------------------------------------------------------------- obraz a zvuk

fn video(stopy: &[StopaVysledku]) -> Option<&StopaVysledku> {
    stopy.iter().find(|s| s.druh == DruhVysledku::Video)
}

fn rozmery(stopy: &[StopaVysledku]) -> Option<(u64, u64)> {
    let v = video(stopy)?;
    Some((v.sirka.filter(|&w| w > 0)?, v.vyska.filter(|&h| h > 0)?))
}

/// Rozlíšenie `2160p`/`1080p`/`720p`/`576p`/`480p` podľa obrazu – orezaný široký obraz podľa šírky
/// (1920×800 = `1080p`); bez videa prázdne.
pub fn rozlisenie(stopy: &[StopaVysledku]) -> &'static str {
    match rozmery(stopy) {
        None => "",
        Some((w, h)) if w >= 3200 || h >= 1800 => "2160p",
        Some((w, h)) if w >= 1600 || h >= 1000 => "1080p",
        Some((w, h)) if w >= 1100 || h >= 650 => "720p",
        Some((_, h)) if h >= 540 => "576p",
        Some(_) => "480p",
    }
}

/// Kvalita do názvoslovia č. 1: `4K`, `FHD`, `HD`, `SD` (rovnaké prahy ako [`rozlisenie`]).
pub fn kvalita(stopy: &[StopaVysledku]) -> &'static str {
    match rozlisenie(stopy) {
        "" => "",
        "2160p" => "4K",
        "1080p" => "FHD",
        "720p" => "HD",
        _ => "SD",
    }
}

/// Kódek obrazu: `H264`, `HEVC`, `AV1`, `VP9`, `MPEG2` …
pub fn kodek_obrazu(stopy: &[StopaVysledku]) -> String {
    let Some(v) = video(stopy) else { return String::new() };
    let id = v.kodek.as_str();
    match id {
        "V_MPEG4/ISO/AVC" => "H264".into(),
        "V_MPEGH/ISO/HEVC" => "HEVC".into(),
        "V_AV1" => "AV1".into(),
        "V_VP9" => "VP9".into(),
        "V_VP8" => "VP8".into(),
        "V_MPEG2" => "MPEG2".into(),
        "V_MPEG1" => "MPEG1".into(),
        "V_THEORA" => "THEORA".into(),
        i if i.starts_with("V_MPEG4/ISO/") => "MPEG4".into(),
        i => i.trim_start_matches("V_").chars().filter(char::is_ascii_alphanumeric).collect(),
    }
}

fn obsahuje_bez_velkosti(text: &str, co: &str) -> bool {
    text.to_ascii_lowercase().contains(&co.to_ascii_lowercase())
}

/// Zvuk prvej zvukovej stopy výsledku: `AAC2.0`, `DD5.1`, `DDP5.1`, `TrueHD.7.1.Atmos`, `DTS-HD.MA.5.1`,
/// `Opus2.0` … (krátke mená s číslom priamo, bodkované s bodkou). Atmos aj podľa pôvodného mena (`tokeny`).
pub fn zvuk(stopy: &[StopaVysledku], tokeny: &[String]) -> String {
    let Some(a) = stopy.iter().find(|s| s.druh == DruhVysledku::Zvuk) else { return String::new() };
    let id = a.kodek.as_str();
    let meno = a.meno.as_deref().unwrap_or("");
    let kodek: String = match id {
        "A_AC3" => "DD".into(),
        "A_EAC3" => "DDP".into(),
        "A_TRUEHD" | "A_MLP" => "TrueHD".into(),
        "A_DTS"
            if obsahuje_bez_velkosti(meno, "master audio") || obsahuje_bez_velkosti(meno, "dts-hd ma") =>
        {
            "DTS-HD.MA".into()
        }
        "A_DTS"
            if obsahuje_bez_velkosti(meno, "high resolution") || obsahuje_bez_velkosti(meno, "dts-hd hr") =>
        {
            "DTS-HD.HRA".into()
        }
        "A_DTS" if obsahuje_bez_velkosti(meno, ":x") => "DTS-X".into(),
        "A_DTS" => "DTS".into(),
        "A_OPUS" => "Opus".into(),
        "A_FLAC" => "FLAC".into(),
        "A_VORBIS" => "Vorbis".into(),
        "A_MPEG/L3" => "MP3".into(),
        "A_MPEG/L2" => "MP2".into(),
        i if i.starts_with("A_AAC") => "AAC".into(),
        i if i.starts_with("A_PCM") => "LPCM".into(),
        i => i.trim_start_matches("A_").chars().filter(char::is_ascii_alphanumeric).collect(),
    };
    let kanaly = match a.kanalov.unwrap_or(0) {
        0 => String::new(),
        1 => "1.0".into(),
        2 => "2.0".into(),
        3 => "2.1".into(),
        6 => "5.1".into(),
        7 => "6.1".into(),
        8 => "7.1".into(),
        n => format!("{n}.0"),
    };
    let kratke = matches!(kodek.as_str(), "DD" | "DDP" | "AAC" | "DTS" | "Opus" | "FLAC" | "LPCM" | "MP3");
    let zvuk = match (kanaly.is_empty(), kratke) {
        (true, _) => kodek.clone(),
        (false, true) => format!("{kodek}{kanaly}"),
        (false, false) => format!("{kodek}.{kanaly}"),
    };
    let atmos = obsahuje_bez_velkosti(meno, "atmos")
        || (matches!(kodek.as_str(), "TrueHD" | "DDP")
            && tokeny.iter().any(|t| t.eq_ignore_ascii_case("atmos")));
    if atmos && !kodek.is_empty() { format!("{zvuk}.Atmos") } else { zvuk }
}

// ------------------------------------------------------------------------------------------- jazyky

/// Kód jazyka v mene: čeština `CZ`, inak dvojpísmenový kód ISO 639-1 veľkými písmenami (`SK`, `EN`); jazyk bez
/// ISO 639-1 ostane trojpísmenový (`ROM`).
pub fn kod_jazyka(kod: &str) -> String {
    let (_, bcp) = jazyky::kody_matrosky(Some(kod.split('-').next().unwrap_or(kod)));
    if bcp == "cs" { "CZ".into() } else { bcp.to_ascii_uppercase() }
}

/// Jazyky zvuku v poradí stôp bez komentárov a bez neurčeného jazyka (každý raz).
fn jazyky_zvuku(stopy: &[StopaVysledku]) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for s in stopy.iter().filter(|s| s.druh == DruhVysledku::Zvuk && !s.komentar) {
        let Some(j) =
            s.jazyk.as_deref().filter(|j| !jazyky::neurceny(Some(j.split('-').next().unwrap_or(j))))
        else {
            continue;
        };
        if !v.iter().any(|x| jazyky::rovnaky(x, j.split('-').next().unwrap_or(j))) {
            v.push(j.split('-').next().unwrap_or(j).to_string());
        }
    }
    v
}

/// Prvý preferovaný jazyk, ktorý má plné titulky (nie vynútené, nie komentár) – len keď žiadny zvuk nie je
/// v preferovanom jazyku.
fn titulky_namiesto_zvuku(stopy: &[StopaVysledku], preferovane: &[String]) -> Option<String> {
    let zvuk = jazyky_zvuku(stopy);
    if zvuk.iter().any(|j| preferovane.iter().any(|p| jazyky::rovnaky(p, j))) {
        return None;
    }
    preferovane
        .iter()
        .find(|p| {
            stopy.iter().any(|s| {
                s.druh == DruhVysledku::Titulky
                    && !s.vynutena
                    && !s.komentar
                    && s.jazyk
                        .as_deref()
                        .is_some_and(|j| jazyky::rovnaky(p, j.split('-').next().unwrap_or(j)))
            })
        })
        .cloned()
}

/// Jazyky do názvoslovia č. 2: `CZ.SK.EN`; bez zvuku v preferovanom jazyku sa pridajú plné titulky prvého
/// preferovaného jazyka (`EN.CZ.Sub`).
pub fn jazyky_bodky(stopy: &[StopaVysledku], preferovane: &[String]) -> String {
    let mut v: Vec<String> = jazyky_zvuku(stopy).iter().map(|j| kod_jazyka(j)).collect();
    if let Some(p) = titulky_namiesto_zvuku(stopy, preferovane) {
        v.push(format!("{}.Sub", kod_jazyka(&p)));
    }
    v.join(".")
}

/// Jazyky do názvoslovia č. 1: `CZ EN`; bez zvuku v preferovanom jazyku plné titulky prvého preferovaného jazyka
/// (`CZ titulky`), bez nich jazyky zvuku.
pub fn jazyky_medzery(stopy: &[StopaVysledku], preferovane: &[String], slovo_titulky: &str) -> String {
    if let Some(p) = titulky_namiesto_zvuku(stopy, preferovane) {
        return format!("{} {slovo_titulky}", kod_jazyka(&p));
    }
    jazyky_zvuku(stopy).iter().map(|j| kod_jazyka(j)).collect::<Vec<_>>().join(" ")
}

// ------------------------------------------------------------------------------------ veľkostná trieda

/// Veľkostná trieda názvoslovia č. 1 (UNIVERSUM `SizeClasses`, 1 GB = 1024³ bajtov ako vo Windows): do 2 GB
/// `SMALL`, do 14 GB `BIG`, do 30 GB `BluRay`, inak `BluRay BIG` – rovnaké prahy pre filmy aj diely.
pub fn trieda_velkosti(bajtov: u64) -> &'static str {
    let gb = bajtov as f64 / f64::from(1u32 << 30);
    if gb <= 2.0 {
        "SMALL"
    } else if gb <= 14.0 {
        "BIG"
    } else if gb <= 30.0 {
        "BluRay"
    } else {
        "BluRay BIG"
    }
}

// --------------------------------------------------------------------------- pôvodné meno od servera

/// Značky scény, ktoré názov titulu takmer nemá (od nich začína technická časť pôvodného mena).
const ISTE_ZNACKY: &[&str] = &[
    "2160p", "1080p", "1080i", "720p", "576p", "480p", "4K", "x264", "x265", "H264", "H265", "HEVC", "AVC",
    "AV1", "BluRay", "BDRip", "BRRip", "WEB-DL", "WEBDL", "WEBRip", "HDTV", "DVDRip", "REMUX", "10bit",
    "HDR10", "TrueHD", "DDP5", "DD5",
];

fn ista_znacka(t: &str) -> bool {
    ISTE_ZNACKY.iter().any(|z| z.eq_ignore_ascii_case(t)) || znacka_dielu(t)
}

/// `S01E04`, `S01E01-E02`, `S01E01E02`, `S01`.
fn znacka_dielu(t: &str) -> bool {
    let b = t.as_bytes();
    if b.len() < 2 || !b[0].eq_ignore_ascii_case(&b'S') {
        return false;
    }
    let mut i = 1;
    let cisla = |i: &mut usize| {
        let z = *i;
        while *i < b.len() && b[*i].is_ascii_digit() {
            *i += 1;
        }
        *i - z
    };
    if !(1..=2).contains(&cisla(&mut i)) {
        return false;
    }
    while i < b.len() {
        if b[i] == b'-' {
            i += 1;
        }
        if i >= b.len() || !b[i].eq_ignore_ascii_case(&b'E') {
            return false;
        }
        i += 1;
        if !(1..=3).contains(&cisla(&mut i)) {
            return false;
        }
    }
    true
}

/// Časti mena oddelené bodkami, medzerami, podčiarkovníkmi a zátvorkami.
pub fn tokeny(meno: &str) -> Vec<String> {
    meno.split(|c: char| c == '.' || c.is_whitespace() || matches!(c, '_' | '[' | ']' | '(' | ')'))
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

/// Skupina za posledným `-` mena scény (`…x264-Skupina`): len písmená a číslice (2 – 20), meno musí mať bodky
/// scény a pred skupinou istú značku scény (nie „Film - CZ“ názvoslovia č. 1, nie „WEB-DL“).
pub fn skupina(meno: &str) -> Option<String> {
    if !meno.contains('.') || meno.contains(" - ") {
        return None;
    }
    let (pred, s) = meno.rsplit_once('-')?;
    if !(2..=20).contains(&s.len()) || !s.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let zle = matches!(s.to_ascii_uppercase().as_str(), "DL" | "HD" | "RAY" | "RIP");
    (tokeny(pred).iter().any(|t| ista_znacka(t)) && !zle && !ista_znacka(s)).then(|| s.to_string())
}

/// Edícia a značky opráv z pôvodného mena (len veľkými písmenami, ako ich píše scéna, a len keď meno má
/// technickú časť): `EXTENDED`, `UNRATED`, `UNCUT`, `REMASTERED`, `THEATRICAL`, `IMAX`, `CRITERION`,
/// `DIRECTORS.CUT`, `PROPER`, `REPACK`, `INTERNAL` – v tomto poradí.
pub fn edicia(meno: &str) -> Vec<&'static str> {
    let t = tokeny(meno);
    let Some(technicka) = t.iter().position(|x| ista_znacka(x)) else { return Vec::new() };
    // od roka alebo dielu pred technickou časťou (slová medzi nimi môžu byť názov dielu)
    let zac = t[..technicka]
        .iter()
        .rposition(|x| {
            znacka_dielu(x) || (x.len() == 4 && x.parse::<u32>().is_ok_and(|r| (1870..2100).contains(&r)))
        })
        .map_or(0, |i| i + 1);
    let cast = &t[zac..];
    let mut v = Vec::new();
    for z in ["EXTENDED", "UNRATED", "UNCUT", "REMASTERED", "THEATRICAL", "IMAX", "CRITERION"] {
        if cast.iter().any(|x| x == z) {
            v.push(z);
        }
    }
    if cast.windows(2).any(|w| w[0].eq_ignore_ascii_case("DIRECTORS") && w[1].eq_ignore_ascii_case("CUT")) {
        v.push("DIRECTORS.CUT");
    }
    for z in ["PROPER", "REPACK", "INTERNAL"] {
        if cast.iter().any(|x| x == z) {
            v.push(z);
        }
    }
    v
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn video(w: u64, h: u64, kodek: &str) -> StopaVysledku {
        StopaVysledku { sirka: Some(w), vyska: Some(h), ..StopaVysledku::nova(DruhVysledku::Video, kodek) }
    }

    fn zvuk_s(kodek: &str, kanalov: u64, jazyk: Option<&str>) -> StopaVysledku {
        StopaVysledku {
            kanalov: Some(kanalov),
            jazyk: jazyk.map(str::to_string),
            ..StopaVysledku::nova(DruhVysledku::Zvuk, kodek)
        }
    }

    fn titulky(jazyk: &str, vynutena: bool) -> StopaVysledku {
        StopaVysledku {
            jazyk: Some(jazyk.into()),
            vynutena,
            ..StopaVysledku::nova(DruhVysledku::Titulky, "S_TEXT/UTF8")
        }
    }

    #[test]
    fn bodky_diakritika_and_apostrof() {
        assert_eq!(bodky("Vymyslená sága - Časť 2"), "Vymyslena.Saga.Cast.2");
        assert_eq!(bodky("Lipka & Javor"), "Lipka.and.Javor");
        assert_eq!(bodky("Javor’s ‘Night’ O'Brezová"), "Javors.Night.OBrezova");
        assert_eq!(bodky("Straße Æble Øre Łąka þorn"), "Strasse.AEble.Ore.Laka.Thorn");
        assert_eq!(bodky("Ďateľ: ŽLTÝ / Ťava?"), "Datel.ZLTY.Tava");
        assert_eq!(bodky("  "), "");
    }

    #[test]
    fn rozlisenie_aj_orezany_obraz() {
        assert_eq!(rozlisenie(&[video(1920, 800, "V_MPEG4/ISO/AVC")]), "1080p");
        assert_eq!(rozlisenie(&[video(3840, 1600, "V_MPEGH/ISO/HEVC")]), "2160p");
        assert_eq!(rozlisenie(&[video(1280, 534, "V_MPEG4/ISO/AVC")]), "720p");
        assert_eq!(rozlisenie(&[video(720, 576, "V_MPEG2")]), "576p");
        assert_eq!(rozlisenie(&[video(704, 400, "V_MPEG2")]), "480p");
        assert_eq!(rozlisenie(&[]), "");
        assert_eq!(kvalita(&[video(1920, 1080, "V_AV1")]), "FHD");
        assert_eq!(kodek_obrazu(&[video(1920, 1080, "V_MPEGH/ISO/HEVC")]), "HEVC");
        assert_eq!(kodek_obrazu(&[video(1920, 1080, "V_MPEG4/ISO/AVC")]), "H264");
    }

    #[test]
    fn zvuk_prvej_stopy() {
        assert_eq!(zvuk(&[zvuk_s("A_AAC", 2, None)], &[]), "AAC2.0");
        assert_eq!(zvuk(&[zvuk_s("A_AC3", 6, None), zvuk_s("A_AAC", 2, None)], &[]), "DD5.1");
        assert_eq!(zvuk(&[zvuk_s("A_EAC3", 6, None)], &[]), "DDP5.1");
        assert_eq!(zvuk(&[zvuk_s("A_EAC3", 6, None)], &["Atmos".into()]), "DDP5.1.Atmos");
        assert_eq!(zvuk(&[zvuk_s("A_TRUEHD", 8, None)], &["ATMOS".into()]), "TrueHD.7.1.Atmos");
        let mut ma = zvuk_s("A_DTS", 6, None);
        ma.meno = Some("Angličtina – DTS-HD MA 5.1".into());
        assert_eq!(zvuk(&[ma], &[]), "DTS-HD.MA.5.1");
        assert_eq!(zvuk(&[zvuk_s("A_OPUS", 2, None)], &[]), "Opus2.0");
        assert_eq!(zvuk(&[], &[]), "");
    }

    #[test]
    fn jazyky_und_vynechany_a_titulky() {
        let pref = ["slk".to_string(), "ces".to_string()];
        let s = [
            zvuk_s("A_AAC", 2, Some("cze")),
            zvuk_s("A_AAC", 2, Some("sk")),
            zvuk_s("A_AAC", 2, Some("und")),
            zvuk_s("A_AAC", 2, Some("eng")),
            zvuk_s("A_AAC", 2, None),
        ];
        assert_eq!(jazyky_bodky(&s, &pref), "CZ.SK.EN");
        assert_eq!(jazyky_medzery(&s, &pref, "titulky"), "CZ SK EN");
        // komentár sa nepočíta
        let mut k = zvuk_s("A_AAC", 2, Some("deu"));
        k.komentar = true;
        let e = [zvuk_s("A_AAC", 2, Some("eng")), k, titulky("sk", true), titulky("cs", false)];
        assert_eq!(jazyky_bodky(&e, &pref), "EN.CZ.Sub", "vynútené slovenské titulky nie sú plné");
        assert_eq!(jazyky_medzery(&e, &pref, "titulky"), "CZ titulky");
        let len_und = [zvuk_s("A_AAC", 2, Some("und"))];
        assert_eq!(jazyky_bodky(&len_und, &pref), "");
    }

    #[test]
    fn trieda_a_znacky_zdroja() {
        assert_eq!(trieda_velkosti(2 << 30), "SMALL");
        assert_eq!(trieda_velkosti(3 << 30), "BIG");
        assert_eq!(trieda_velkosti(20 << 30), "BluRay");
        assert_eq!(trieda_velkosti(40 << 30), "BluRay BIG");
        assert_eq!(skupina("Lipka.a.Javor.2021.1080p.WEB-DL.H264-Skupina"), Some("Skupina".into()));
        assert_eq!(skupina("Lipka a Javor - CZ"), None);
        assert_eq!(skupina("Lipka.a.Javor.2021.1080p.WEB-DL"), None);
        assert_eq!(skupina("Lipka-Javor"), None, "bez istej značky scény nie je skupina");
        assert_eq!(edicia("Lipka.a.Javor.2021.EXTENDED.PROPER.1080p.BluRay"), ["EXTENDED", "PROPER"]);
        assert_eq!(edicia("Lipka.S02E05.Extended.Family.1080p"), Vec::<&str>::new());
        assert_eq!(edicia("Lipka Directors Cut 4K"), ["DIRECTORS.CUT"]);
        assert_eq!(edicia("Lipka EXTENDED"), Vec::<&str>::new(), "bez technickej časti nič");
        assert!(znacka_dielu("S01E01-E02") && znacka_dielu("s1") && !znacka_dielu("Sova"));
    }
}
