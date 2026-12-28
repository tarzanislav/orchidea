//! **Pravidlá stôp** (H471) – úloha, poradie, príznaky a mená stôp pred zápisom MKV. Rovnaké pravidlá platia pre
//! prebalenie MPEG-TS, MKV aj MP4 a pre sondu stôp („Návrh k stiahnutiu“ ukáže to isté, čo bude v súbore).
//!
//! Prevzaté pravidlá (pravidlá, nie kód – zdroje a dôvody v `docs/stiahnutie-pravidla-stop.md`):
//! - **UNIVERSUM, pravidlá stôp** (`Rules/UniversumRules`, `docs/PRAVIDLA-TITULKY.md` časti 2–4):
//!   - úloha stopy z príznaku, z mena (slová bez ohľadu na veľkosť písmen a diakritiku – celé slová) a pri
//!     titulkoch z **množstva** (vynútené = najviac 15 % titulkov aj bajtov najväčšej stopy rovnakého druhu,
//!     úplné = aspoň polovica; bez porovnania podľa titulkov na minútu filmu),
//!   - **poradie** v rámci druhu: komentár nakoniec, potom podľa poradia preferovaných jazykov, potom vynútené pred
//!     úplnými a tie pred titulkami pre nepočujúcich, potom poradie v zdroji,
//!   - **zvuk:** predvolená je práve jedna stopa – prvá bežná po zoradení (komentár nikdy),
//!   - **titulky:** aktívne vynútené sú len vynútené titulky v preferovanom jazyku (najlepšom podľa poradia) –
//!     `FlagForced` 1; zvuk v preferovanom jazyku (dabing) → tie sú zároveň predvolené; **cudzí zvuk** → predvolené
//!     sú úplné titulky v najlepšom preferovanom jazyku (inak pre nepočujúcich v ňom) a vynútené ostanú len vynútené;
//!     ostatné titulky nie sú predvolené ani vynútené, príznak pre nepočujúcich ostane.
//! - **Kometa** (`media/spajac.rs`, `media/mkv.rs`): predvolené je prvé video; pôvodný jazyk a dabing ako
//!   `FlagOriginal`; mená stôp podľa slovenského mena jazyka (register jazykov).
//! - **ORCHIDEA navyše:** meno „Jazyk – kodek rozloženie“ (napr. „Slovenčina – AC-3 5.1“), zvuk pre nevidiacich
//!   (opis obrazu) sa predvolí len, ak nie je iný; odstránenie stôp podľa jazyka z UNIVERSUM sa **nepreberá** –
//!   v návrhu k stiahnutiu sú označené všetky stopy a odznačí ich používateľ.

use crate::jazyky;
use crate::mkv::{DruhMkv, PopisStopy};

/// Slová vynútených titulkov (UNIVERSUM `ForcedKeywords`).
pub const SLOVA_VYNUTENE: &[&str] = &["forced", "vynucene", "vynutene", "nucene", "nutene"];
/// Slová titulkov pre nepočujúcich (UNIVERSUM `HearingImpairedKeywords`).
pub const SLOVA_PRE_NEPOCUJUCICH: &[&str] =
    &["sdh", "cc", "hoh", "pre nepocujucich", "pro neslysici", "nepocujuci", "neslysici", "hearing impaired"];
/// Slová komentára (UNIVERSUM `CommentaryKeywords`).
pub const SLOVA_KOMENTAR: &[&str] = &["commentary", "comments", "komentar", "komentare"];
/// Slová zvuku s opisom obrazu pre nevidiacich (ORCHIDEA – UNIVERSUM ich nemá).
pub const SLOVA_PRE_NEVIDIACICH: &[&str] = &[
    "pre nevidiacich",
    "pro nevidome",
    "nevidiaci",
    "nevidomi",
    "pre zrakovo postihnutych",
    "pro zrakove postizene",
    "zvukovy opis",
    "zvukovy popis",
    "audiopopis",
    "audio popis",
    "audioopis",
    "audiodeskripcia",
    "audiodeskripce",
    "audiokomentar",
    "ad",
    "audio description",
    "audiodescription",
    "described video",
    "descriptive audio",
    "visually impaired",
    "audiodeskription",
    "horfilm",
    "audiodeskrypcja",
    "audionarracio",
];

/// Jazyky titulkov za preferovanými (UNIVERSUM časť 4: CZ, SK, EN, PL, HU, RU, potom jazyky zvuku).
pub const JAZYKY_TITULKOV: &[&str] = &["ces", "slk", "eng", "pol", "hun", "rus"];
/// Vynútené titulky majú najviac tento podiel titulkov (aj bajtov) najväčšej stopy rovnakého druhu (H479: 30 % podľa
/// UNIVERSUM `docs/PRAVIDLA-TITULKY.md` časť 2; H471 malo 15 %).
pub const PODIEL_VYNUTENE: f64 = 0.30;
/// Vynútené titulky bez plnej stopy na porovnanie: menej ako toľko titulkov za minútu filmu (UNIVERSUM časť 2).
pub const ZA_MINUTU_VYNUTENE: f64 = 1.5;
/// Meno každej stopy vynútených titulkov (UNIVERSUM časť 3: Track name = „Forced“; vlastník H479).
pub const MENO_VYNUTENYCH: &str = "Forced";
/// Jazyková časť mena zvuku s príznakom pôvodného zvuku bez určeného jazyka (HLS `LANGUAGE="org"`, H479).
pub const MENO_POVODNEHO: &str = "Pôvodný zvuk";
/// Úplné titulky majú aspoň tento podiel.
pub const PODIEL_UPLNE: f64 = 0.5;
/// Najväčšia stopa musí mať aspoň toľko titulkov, aby sa s ňou dalo porovnať.
pub const NAJMENEJ_UPLNYCH: u64 = 100;

/// Úloha stopy podľa pravidiel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Uloha {
    /// video, bežný zvuk alebo úplné titulky
    #[default]
    Hlavna,
    /// titulky len pre cudziu reč a nápisy
    Vynutene,
    /// titulky pre nepočujúcich (SDH) alebo zvuk pre nepočujúcich
    PreNepocujucich,
    /// zvuk s opisom obrazu
    PreNevidiacich,
    /// komentár – nikdy predvolený, vždy nakoniec
    Komentar,
}

/// Stopa pred zápisom: popis Matroska a údaje, ktoré potrebujú pravidlá.
#[derive(Debug, Clone)]
pub struct StopaNaZapis {
    /// PID (MPEG-TS), `TrackNumber` (MKV) alebo `track_ID` (MP4) – kľúč výberu stôp.
    pub id: u64,
    /// Poradie v zdroji.
    pub poradie: usize,
    pub popis: PopisStopy,
    /// Čitateľné meno kodeku („AC-3“, „H.264“, „DVB“).
    pub kodek: String,
    pub meno_zdroja: Option<String>,
    /// Počet titulkov a ich bajty (MP4 z tabuliek vzoriek) – rozpoznanie vynútených titulkov podľa množstva.
    pub titulkov: Option<u64>,
    pub bajtov: Option<u64>,
    /// Textové titulky (nie obrázkové) – porovnáva sa len rovnaký druh.
    pub textove: bool,
    /// Zvuk má basový kanál (LFE), ak je to známe.
    pub basy: Option<bool>,
    pub uloha: Uloha,
}

impl StopaNaZapis {
    pub fn nova(id: u64, poradie: usize, popis: PopisStopy, kodek: &str) -> StopaNaZapis {
        StopaNaZapis {
            id,
            poradie,
            popis,
            kodek: kodek.into(),
            meno_zdroja: None,
            titulkov: None,
            bajtov: None,
            textove: false,
            basy: None,
            uloha: Uloha::Hlavna,
        }
    }
}

/// Text na porovnanie: malé písmená bez diakritiky, slová oddelené jednou medzerou.
pub fn normalizuj(text: &str) -> String {
    let mut v = String::with_capacity(text.len());
    let mut medzera = false;
    for c in text.chars().flat_map(char::to_lowercase) {
        let c = bez_diakritiky(c);
        if c.is_alphanumeric() {
            if medzera && !v.is_empty() {
                v.push(' ');
            }
            medzera = false;
            v.push(c);
        } else {
            medzera = true;
        }
    }
    v
}

/// Písmeno bez diakritiky (stredoeurópske a západoeurópske latinské písmená).
fn bez_diakritiky(c: char) -> char {
    match c {
        'á' | 'ä' | 'à' | 'â' | 'ã' | 'å' | 'ą' | 'ă' => 'a',
        'č' | 'ć' | 'ç' => 'c',
        'ď' | 'đ' => 'd',
        'é' | 'ě' | 'è' | 'ê' | 'ë' | 'ę' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ĺ' | 'ľ' | 'ł' => 'l',
        'ň' | 'ń' | 'ñ' => 'n',
        'ó' | 'ô' | 'ö' | 'ò' | 'õ' | 'ő' => 'o',
        'ŕ' | 'ř' => 'r',
        'š' | 'ś' | 'ș' | 'ş' => 's',
        'ť' | 'ț' => 't',
        'ú' | 'ů' | 'ü' | 'ù' | 'û' | 'ű' => 'u',
        'ý' | 'ÿ' => 'y',
        'ž' | 'ź' | 'ż' => 'z',
        c => c,
    }
}

/// Text obsahuje niektorú frázu ako celé slová (bez ohľadu na veľkosť písmen a diakritiku).
pub fn obsahuje(text: Option<&str>, frazy: &[&str]) -> bool {
    let Some(t) = text else { return false };
    let t = format!(" {} ", normalizuj(t));
    frazy.iter().any(|f| {
        let f = normalizuj(f);
        !f.is_empty() && t.contains(&format!(" {f} "))
    })
}

/// Výrok množstva titulkov (UNIVERSUM `ForcedSubtitles`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mnozstvo {
    Nevie,
    Vynutene,
    Uplne,
}

/// Čo hovorí množstvo titulkov stopy `i` oproti najväčšej stope rovnakého druhu a dĺžke filmu.
pub fn mnozstvo(stopy: &[StopaNaZapis], i: usize, trvanie_ms: Option<i64>) -> Mnozstvo {
    let s = &stopy[i];
    let Some(n) = s.titulkov.filter(|&n| n > 0) else { return Mnozstvo::Nevie };
    let najvacsia = stopy
        .iter()
        .enumerate()
        .filter(|(j, t)| *j != i && t.popis.druh == DruhMkv::Titulky && t.textove == s.textove)
        .filter_map(|(_, t)| t.titulkov.map(|n| (n, t.bajtov)))
        .max_by_key(|x| x.0);
    if let Some((plna, plne_bajty)) = najvacsia.filter(|x| x.0 >= NAJMENEJ_UPLNYCH) {
        let podiel = n as f64 / plna as f64;
        let podiel_b = match (s.bajtov, plne_bajty) {
            (Some(b), Some(p)) if p > 0 => Some(b as f64 / p as f64),
            _ => None,
        };
        if podiel <= PODIEL_VYNUTENE && podiel_b.is_none_or(|p| p <= PODIEL_VYNUTENE) {
            return Mnozstvo::Vynutene;
        }
        if podiel >= PODIEL_UPLNE || podiel_b.is_some_and(|p| p >= PODIEL_UPLNE) {
            return Mnozstvo::Uplne;
        }
        // H479: plná stopa na porovnanie je – titulky na minútu sa už neposudzujú (UNIVERSUM časť 2)
        return Mnozstvo::Nevie;
    }
    // bez plnej stopy jej druhu: titulky na minútu filmu (obrázkové titulky majú zobrazenie a zmazanie – dva rámce
    // na titulok); UNIVERSUM: menej ako 1,5 za minútu = vynútené
    let minut = trvanie_ms.unwrap_or(0) as f64 / 60_000.0;
    let bajtov = s.bajtov.unwrap_or(0);
    if minut >= 1.0 {
        let titulkov = if s.textove { n } else { n.div_ceil(2) };
        let za_minutu = titulkov as f64 / minut;
        if za_minutu < ZA_MINUTU_VYNUTENE {
            return Mnozstvo::Vynutene;
        }
        if za_minutu >= 4.0 || (s.textove && bajtov >= 30_000) {
            return Mnozstvo::Uplne;
        }
    } else if s.textove && bajtov >= 30_000 {
        return Mnozstvo::Uplne;
    }
    Mnozstvo::Nevie
}

/// Určí úlohy stôp z príznakov, mien a množstva titulkov.
pub fn rozpoznaj_ulohy(stopy: &mut [StopaNaZapis], trvanie_ms: Option<i64>) {
    let vyroky: Vec<Mnozstvo> = (0..stopy.len()).map(|i| mnozstvo(stopy, i, trvanie_ms)).collect();
    for (s, vyrok) in stopy.iter_mut().zip(vyroky) {
        let meno = s.meno_zdroja.as_deref();
        let p = &s.popis;
        let komentar = p.komentar || obsahuje(meno, SLOVA_KOMENTAR);
        s.uloha = match p.druh {
            DruhMkv::Video => Uloha::Hlavna,
            // pred komentárom: „komentár pre nevidiacich“ je zvukový opis
            DruhMkv::Zvuk if p.pre_nevidiacich || obsahuje(meno, SLOVA_PRE_NEVIDIACICH) => {
                Uloha::PreNevidiacich
            }
            _ if komentar => Uloha::Komentar,
            DruhMkv::Zvuk if p.pre_nepocujucich => Uloha::PreNepocujucich,
            DruhMkv::Zvuk => Uloha::Hlavna,
            DruhMkv::Titulky => {
                let vynutene = match vyrok {
                    Mnozstvo::Vynutene => true,
                    Mnozstvo::Uplne => false,
                    Mnozstvo::Nevie => p.vynutena || obsahuje(meno, SLOVA_VYNUTENE),
                };
                if vynutene {
                    Uloha::Vynutene
                } else if p.pre_nepocujucich || obsahuje(meno, SLOVA_PRE_NEPOCUJUCICH) {
                    Uloha::PreNepocujucich
                } else {
                    Uloha::Hlavna
                }
            }
        };
    }
}

/// Poradie jazyka v zozname preferovaných (menej = skôr); jazyk mimo zoznamu `usize::MAX`.
fn priorita(jazyk: Option<&str>, preferovane: &[String]) -> usize {
    let Some(j) = jazyk else { return usize::MAX };
    preferovane.iter().position(|p| jazyky::rovnaky(j, p)).unwrap_or(usize::MAX)
}

/// Zoradí stopy (video, zvuk, titulky; v rámci druhu podľa UNIVERSUM) a nastaví `FlagDefault`, `FlagForced`,
/// príznaky pre nepočujúcich, nevidiacich a komentár podľa úloh. `predvolene_titulky` = pri cudzom zvuku sa smú
/// predvoliť úplné titulky.
pub fn zorad_a_predvol(stopy: &mut [StopaNaZapis], preferovane: &[String], predvolene_titulky: bool) {
    let druh = |d: DruhMkv| match d {
        DruhMkv::Video => 0,
        DruhMkv::Zvuk => 1,
        DruhMkv::Titulky => 2,
    };
    let uloha = |u: Uloha| match u {
        Uloha::Vynutene => 0,
        Uloha::Hlavna => 1,
        _ => 2,
    };
    // H479: poradie titulkov podľa UNIVERSUM (časť 4): preferované jazyky, potom CZ, SK, EN, PL, HU, RU, potom jazyky
    // zvukových stôp, potom ostatné v poradí zdroja
    let mut poradie_titulkov: Vec<String> = preferovane.to_vec();
    for j in JAZYKY_TITULKOV {
        if !poradie_titulkov.iter().any(|p| jazyky::rovnaky(p, j)) {
            poradie_titulkov.push(j.to_string());
        }
    }
    for s in stopy.iter().filter(|s| s.popis.druh == DruhMkv::Zvuk) {
        if let Some(j) = s.popis.jazyk.as_deref().filter(|j| !jazyky::neurceny(Some(j)))
            && !poradie_titulkov.iter().any(|p| jazyky::rovnaky(p, j))
        {
            poradie_titulkov.push(j.to_string());
        }
    }
    stopy.sort_by_key(|s| {
        let video = s.popis.druh == DruhMkv::Video;
        let zoznam = if s.popis.druh == DruhMkv::Titulky { &poradie_titulkov[..] } else { preferovane };
        (
            druh(s.popis.druh),
            !video && s.uloha == Uloha::Komentar,
            if video { 0 } else { priorita(s.popis.jazyk.as_deref(), zoznam) },
            uloha(s.uloha),
            s.poradie,
        )
    });
    for s in stopy.iter_mut() {
        let p = &mut s.popis;
        p.predvolena = false;
        p.vynutena = false;
        p.komentar = s.uloha == Uloha::Komentar;
        p.pre_nevidiacich = s.uloha == Uloha::PreNevidiacich;
        p.pre_nepocujucich = s.uloha == Uloha::PreNepocujucich;
    }
    if let Some(v) = stopy.iter_mut().find(|s| s.popis.druh == DruhMkv::Video) {
        v.popis.predvolena = true;
    }
    let zvuk = |s: &StopaNaZapis| s.popis.druh == DruhMkv::Zvuk;
    let predvoleny_zvuk = stopy
        .iter()
        .position(|s| zvuk(s) && matches!(s.uloha, Uloha::Hlavna | Uloha::PreNepocujucich))
        .or_else(|| stopy.iter().position(|s| zvuk(s) && s.uloha != Uloha::Komentar))
        .or_else(|| stopy.iter().position(zvuk));
    if let Some(i) = predvoleny_zvuk {
        stopy[i].popis.predvolena = true;
    }
    let pri = |s: &StopaNaZapis| priorita(s.popis.jazyk.as_deref(), preferovane);
    let dabing = stopy.iter().any(|s| zvuk(s) && s.uloha != Uloha::Komentar && pri(s) != usize::MAX);
    let titulky = |s: &StopaNaZapis| s.popis.druh == DruhMkv::Titulky && pri(s) != usize::MAX;
    let najlepsie = |f: &dyn Fn(&StopaNaZapis) -> bool| {
        stopy
            .iter()
            .enumerate()
            .filter(|(_, s)| titulky(s) && f(s))
            .min_by_key(|(_, s)| (pri(s), s.poradie))
            .map(|x| x.0)
    };
    let aktivne_vynutene = najlepsie(&|s| s.uloha == Uloha::Vynutene);
    let predvolene = if dabing || !predvolene_titulky {
        None
    } else {
        najlepsie(&|s| s.uloha == Uloha::Hlavna).or_else(|| najlepsie(&|s| s.uloha == Uloha::PreNepocujucich))
    };
    if let Some(i) = predvolene {
        stopy[i].popis.predvolena = true;
    }
    if let Some(i) = aktivne_vynutene {
        stopy[i].popis.vynutena = true;
        stopy[i].popis.predvolena = predvolene.is_none();
    }
}

/// Rozloženie kanálov na meno („5.1“, „2.0“).
pub fn rozlozenie(kanalov: u8, basy: Option<bool>) -> String {
    let basy = basy.unwrap_or(matches!(kanalov, 6 | 8) || kanalov > 8);
    match (kanalov, basy) {
        (0, _) => String::new(),
        (1, _) => "1.0".into(),
        (n, true) => format!("{}.1", n - 1),
        (n, false) => format!("{n}.0"),
    }
}

/// Meno jazyka stopy (slovenské meno, inak kód, bez jazyka „Neurčený jazyk“).
pub fn meno_jazyka(jazyk: Option<&str>) -> String {
    match jazyk {
        Some(j) if !jazyky::neurceny(Some(j)) => {
            jazyky::nazov_sk(j).map(str::to_string).unwrap_or_else(|| j.trim().to_ascii_lowercase())
        }
        _ => "Neurčený jazyk".into(),
    }
}

/// Meno stopy podľa pravidiel: video „H.264 1920×1080“, zvuk „Slovenčina – AC-3 5.1“ (+ „ – komentár“ …),
/// titulky „Slovenčina – vynútené (SRT)“.
pub fn meno(s: &StopaNaZapis) -> String {
    let p = &s.popis;
    let mut jazyk = meno_jazyka(p.jazyk.as_deref());
    // H479: pôvodný zvuk bez určeného jazyka (HLS „org“) – „Pôvodný zvuk – AAC 2.0“
    if p.druh == DruhMkv::Zvuk && p.povodna == Some(true) && jazyky::neurceny(p.jazyk.as_deref()) {
        jazyk = MENO_POVODNEHO.into();
    }
    let pripona = match s.uloha {
        Uloha::Hlavna => "",
        Uloha::Vynutene => " – vynútené",
        Uloha::PreNepocujucich => " – pre nepočujúcich",
        // H479: tradičný pojem pre opis obrazu pre nevidiacich (HLS `qad`, CHARACTERISTICS describes-video)
        Uloha::PreNevidiacich => " – zvukový opis",
        Uloha::Komentar => " – komentár",
    };
    match p.druh {
        DruhMkv::Video => match (p.sirka, p.vyska) {
            (Some(w), Some(h)) if w > 0 && h > 0 => format!("{} {w}×{h}", s.kodek),
            _ => s.kodek.clone(),
        },
        DruhMkv::Zvuk => {
            let r = rozlozenie(p.kanalov.unwrap_or(0), s.basy);
            let kodek = if r.is_empty() { s.kodek.clone() } else { format!("{} {r}", s.kodek) };
            format!("{jazyk} – {kodek}{pripona}")
        }
        // H479: všetky vynútené titulky sa volajú presne „Forced“ (UNIVERSUM časť 3, vlastník)
        DruhMkv::Titulky if s.uloha == Uloha::Vynutene => MENO_VYNUTENYCH.into(),
        DruhMkv::Titulky => format!("{jazyk}{pripona} ({})", s.kodek),
    }
}

/// Celé pravidlá: úlohy, poradie, príznaky a mená (meno zo zdroja ostane pri `ponechat_mena`, ak nejaké je).
pub fn uprav(
    stopy: &mut [StopaNaZapis],
    preferovane: &[String],
    predvolene_titulky: bool,
    ponechat_mena: bool,
    trvanie_ms: Option<i64>,
) {
    rozpoznaj_ulohy(stopy, trvanie_ms);
    zorad_a_predvol(stopy, preferovane, predvolene_titulky);
    for s in stopy.iter_mut() {
        let zdroj = s.meno_zdroja.clone().filter(|m| ponechat_mena && !m.trim().is_empty());
        s.popis.meno = Some(zdroj.unwrap_or_else(|| meno(s)));
    }
}

/// Čitateľné meno kodeku z Matroska `CodecID` (RFC 9559 §12, zoznam kodekov Matroska).
pub fn kodek_z_codec_id(id: &str) -> String {
    let m = match id {
        "V_MPEG4/ISO/AVC" => "H.264",
        "V_MPEGH/ISO/HEVC" => "HEVC",
        "V_AV1" => "AV1",
        "V_VP9" => "VP9",
        "V_VP8" => "VP8",
        "V_MPEG2" | "V_MPEG1" => "MPEG-2",
        "V_MS/VFW/FOURCC" => "VfW",
        "A_AC3" => "AC-3",
        "A_EAC3" => "E-AC-3",
        "A_DTS" => "DTS",
        "A_TRUEHD" => "TrueHD",
        "A_OPUS" => "Opus",
        "A_FLAC" => "FLAC",
        "A_VORBIS" => "Vorbis",
        "A_MPEG/L3" => "MP3",
        "A_MPEG/L2" => "MP2",
        "A_MPEG/L1" => "MP1",
        "S_TEXT/UTF8" => "SRT",
        "S_TEXT/ASS" | "S_TEXT/SSA" | "S_ASS" | "S_SSA" => "ASS",
        "S_TEXT/WEBVTT" => "WebVTT",
        "S_HDMV/PGS" => "PGS",
        "S_VOBSUB" => "VobSub",
        "S_DVBSUB" => "DVB",
        "S_HDMV/TEXTST" => "TextST",
        i if i.starts_with("A_AAC") => "AAC",
        i if i.starts_with("A_PCM") => "PCM",
        i if i.starts_with("V_MPEG4/ISO/") => "MPEG-4",
        i => return i.trim_start_matches(['V', 'A', 'S', '_']).to_string(),
    };
    m.into()
}

/// Titulky v texte (nie obrázky) podľa `CodecID`.
pub fn textove_titulky(codec_id: &str) -> bool {
    codec_id.starts_with("S_TEXT") || matches!(codec_id, "S_ASS" | "S_SSA" | "S_HDMV/TEXTST")
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn stopa(id: u64, druh: DruhMkv, jazyk: &str, meno: Option<&str>) -> StopaNaZapis {
        let mut p = PopisStopy::novy(druh, "X");
        p.jazyk = Some(jazyk.into());
        p.kanalov = Some(6);
        let mut s =
            StopaNaZapis::nova(id, id as usize, p, if druh == DruhMkv::Zvuk { "AC-3" } else { "SRT" });
        s.meno_zdroja = meno.map(str::to_string);
        s.textove = true;
        s
    }

    #[test]
    fn slova_bez_diakritiky_a_cele() {
        assert!(obsahuje(Some("Slovenské VYNÚTENÉ"), SLOVA_VYNUTENE));
        assert!(obsahuje(Some("English [SDH]"), SLOVA_PRE_NEPOCUJUCICH));
        assert!(!obsahuje(Some("accent"), SLOVA_PRE_NEPOCUJUCICH), "cc len ako celé slovo");
        assert!(obsahuje(Some("Titulky pre  nepočujúcich"), SLOVA_PRE_NEPOCUJUCICH));
        assert!(!obsahuje(None, SLOVA_KOMENTAR));
        assert_eq!(normalizuj("  Ťažké–ľúbostné  "), "tazke lubostne");
    }

    #[test]
    fn dabing_vynutene_predvolene() {
        let pref = vec!["slk".to_string(), "ces".to_string()];
        let mut v = vec![
            stopa(1, DruhMkv::Video, "und", None),
            stopa(2, DruhMkv::Zvuk, "eng", None),
            stopa(3, DruhMkv::Zvuk, "eng", Some("Director's commentary")),
            stopa(4, DruhMkv::Zvuk, "slo", None),
            stopa(5, DruhMkv::Titulky, "eng", None),
            stopa(6, DruhMkv::Titulky, "cze", Some("Forced")),
            stopa(7, DruhMkv::Titulky, "slk", None),
        ];
        uprav(&mut v, &pref, true, false, None);
        let ids: Vec<u64> = v.iter().map(|s| s.id).collect();
        assert_eq!(ids, [1, 4, 2, 3, 7, 6, 5]);
        let pred: Vec<u64> = v.iter().filter(|s| s.popis.predvolena).map(|s| s.id).collect();
        // slovenský dabing → predvolené sú aktívne vynútené (české, slovenské vynútené nie sú)
        assert_eq!(pred, [1, 4, 6]);
        assert!(v.iter().find(|s| s.id == 6).unwrap().popis.vynutena);
        assert!(v.iter().find(|s| s.id == 3).unwrap().popis.komentar);
        let mena: Vec<&str> = v.iter().map(|s| s.popis.meno.as_deref().unwrap()).collect();
        assert_eq!(mena[1], "Slovenčina – AC-3 5.1");
        assert_eq!(mena[3], "Angličtina – AC-3 5.1 – komentár");
        assert_eq!(mena[5], "Forced", "H479: vynútené titulky = presne „Forced“");
    }

    #[test]
    fn cudzi_zvuk_uplne_titulky() {
        let pref = vec!["slk".to_string()];
        let mut v = vec![
            stopa(1, DruhMkv::Zvuk, "eng", None),
            stopa(2, DruhMkv::Titulky, "slk", Some("forced")),
            stopa(3, DruhMkv::Titulky, "slk", Some("SDH")),
            stopa(4, DruhMkv::Titulky, "slk", None),
        ];
        uprav(&mut v, &pref, true, false, None);
        let s = |id: u64| v.iter().find(|s| s.id == id).unwrap().popis.clone();
        assert!(s(4).predvolena && !s(4).vynutena);
        assert!(!s(2).predvolena && s(2).vynutena);
        assert!(s(3).pre_nepocujucich && !s(3).predvolena);
        // bez úplných titulkov sú predvolené vynútené
        let mut v =
            vec![stopa(1, DruhMkv::Zvuk, "eng", None), stopa(2, DruhMkv::Titulky, "slk", Some("forced"))];
        uprav(&mut v, &pref, true, false, None);
        assert!(v[1].popis.predvolena && v[1].popis.vynutena);
    }

    #[test]
    fn vynutene_podla_mnozstva() {
        let mut v =
            vec![stopa(1, DruhMkv::Titulky, "eng", None), stopa(2, DruhMkv::Titulky, "eng", Some("Forced"))];
        v[0].titulkov = Some(1200);
        v[0].bajtov = Some(60_000);
        v[1].titulkov = Some(40);
        v[1].bajtov = Some(2000);
        rozpoznaj_ulohy(&mut v, Some(100 * 60_000));
        assert_eq!((v[0].uloha, v[1].uloha), (Uloha::Hlavna, Uloha::Vynutene));
        // úplné titulky chybne označené ako vynútené sa podľa množstva opravia
        v[1].titulkov = Some(1100);
        v[1].bajtov = Some(55_000);
        rozpoznaj_ulohy(&mut v, Some(100 * 60_000));
        assert_eq!(v[1].uloha, Uloha::Hlavna);
    }

    /// H479: prah vynútených 30 % (UNIVERSUM časť 2) a „Forced“; bez plnej stopy menej ako 1,5 titulku za minútu.
    #[test]
    fn vynutene_30_percent_a_za_minutu() {
        let mut v = vec![stopa(1, DruhMkv::Titulky, "eng", None), stopa(2, DruhMkv::Titulky, "slk", None)];
        v[0].titulkov = Some(1000);
        v[0].bajtov = Some(50_000);
        v[1].titulkov = Some(250);
        v[1].bajtov = Some(12_000);
        rozpoznaj_ulohy(&mut v, Some(90 * 60_000));
        assert_eq!(v[1].uloha, Uloha::Vynutene, "25 % < 30 %");
        v[1].titulkov = Some(400);
        v[1].bajtov = Some(20_000);
        rozpoznaj_ulohy(&mut v, Some(90 * 60_000));
        assert_eq!(v[1].uloha, Uloha::Hlavna, "40 % – plná stopa je, za minútu sa neposudzuje");
        // bez plnej stopy: 100 titulkov za 90 min = 1,1 za minútu → vynútené
        let mut v = vec![stopa(1, DruhMkv::Titulky, "slk", None)];
        v[0].titulkov = Some(100);
        v[0].bajtov = Some(40_000);
        uprav(&mut v, &["slk".to_string()], true, false, Some(90 * 60_000));
        assert_eq!(v[0].popis.meno.as_deref(), Some("Forced"));
    }

    /// H479: tri príznaky podľa UNIVERSUM časť 3 – dabing a cudzí zvuk.
    #[test]
    fn tri_priznaky_dabing_a_cudzi_zvuk() {
        let pref = vec!["ces".to_string(), "slk".to_string()];
        let zostav = |zvuk: &str| {
            let mut v = vec![
                stopa(1, DruhMkv::Zvuk, zvuk, None),
                stopa(2, DruhMkv::Titulky, "cze", Some("Forced")),
                stopa(3, DruhMkv::Titulky, "slk", Some("Forced")),
                stopa(4, DruhMkv::Titulky, "eng", Some("Forced")),
                stopa(5, DruhMkv::Titulky, "cze", None),
            ];
            uprav(&mut v, &pref, true, false, None);
            v
        };
        let p = |v: &[StopaNaZapis], id: u64| {
            let s = &v.iter().find(|s| s.id == id).unwrap().popis;
            (s.predvolena, s.vynutena)
        };
        // dabing CZ: aktívne CZ forced Default+Forced, ostatné forced nie, úplné CZ nie
        let v = zostav("ces");
        assert_eq!(
            [p(&v, 2), p(&v, 3), p(&v, 4), p(&v, 5)],
            [(true, true), (false, false), (false, false), (false, false)]
        );
        // cudzí zvuk: úplné CZ predvolené, aktívne CZ forced len Forced
        let v = zostav("eng");
        assert_eq!(
            [p(&v, 2), p(&v, 3), p(&v, 4), p(&v, 5)],
            [(false, true), (false, false), (false, false), (true, false)]
        );
        assert!(
            v.iter()
                .filter(|s| s.uloha == Uloha::Vynutene)
                .all(|s| s.popis.meno.as_deref() == Some("Forced"))
        );
    }

    #[test]
    fn rozlozenie_kanalov() {
        assert_eq!(rozlozenie(6, None), "5.1");
        assert_eq!(rozlozenie(2, None), "2.0");
        assert_eq!(rozlozenie(3, Some(true)), "2.1");
        assert_eq!(rozlozenie(8, None), "7.1");
        assert_eq!(meno_jazyka(Some("und")), "Neurčený jazyk");
        assert_eq!(kodek_z_codec_id("A_AAC/MPEG4/LC"), "AAC");
    }
}
