//! **Plán sťahovania** (H467) – z čoho sa sťahuje, čo sa s tým stane a kam sa to uloží.
//!
//! - **VOD** (film, diel seriálu): adresa súboru z `lyra_iptv::xtream::adresa_filmu` / `adresa_dielu`; spôsob podľa
//!   prípony – `.ts` → prebalenie MPEG-TS → MKV ([`crate::Prebalovac`]), `.m3u8` → segmenty HLS (RFC 8216) a potom
//!   prebalenie, `.mkv`/`.webm`/`.mp4`/`.m4v`/`.mov` → stiahnutie súboru a prebalenie do MKV (H471,
//!   [`crate::prebal_subor`] – výber stôp, mená, príznaky, kapitoly), iné → uloženie bez zmeny
//!   ([`Spracovanie::PrebalenieNeskor`]).
//! - **Archív živej TV** podľa relácie EPG: okno = začiatok − predstih až koniec + presah, kontrola, či relácia už
//!   skončila a je ešte v archíve stanice (`tv_archive_duration` dní), kandidátske adresy Xtream v poradí
//!   `ts` → `timeshift.php` → `m3u8` ([`lyra_iptv::xtream::adresy_archivu`]); čas `start` je miestny čas servera
//!   (posun servera v minútach je parameter). Plán nesie aj orezanie pre prebaľovač.
//! - **Meno súboru** bezpečné pre Windows aj Linux ([`bezpecne_meno`]) – dočasné meno počas sťahovania; po
//!   dokončení sa súbor presunie do knižnice podľa [`PlanStiahnutia::kniznica`] (H480, [`crate::kniznica`]).
//!
//! Plán drží adresy len ako [`TajnaAdresa`] – `Debug` plánu meno ani heslo neukáže; do súboru stavu ide len
//! [`PlanStiahnutia::hlavicka`] (bez adries).

use crate::kniznica::{DruhTitulu, TitulKniznice};
use crate::znacky::ZnackyTitulu;
use lyra_iptv::xtream::{adresy_archivu, cas_archivu};
use lyra_iptv::{
    DielXtream, FilmXtream, PrihlasenieXtream, Relacia, TajnaAdresa, adresa_dielu, adresa_filmu,
};
use orchidea_pomocky::datum::datum_z_dni;

/// Najdlhšie meno súboru v znakoch (vrátane prípony).
pub const NAJDLHSIE_MENO_ZNAKOV: usize = 120;
/// Najdlhšie meno súboru v bajtoch UTF-8 – rezerva pre `.stav`/`.cast` do hranice 255 bajtov súborových systémov.
pub const NAJDLHSIE_MENO_BAJTOV: usize = 200;

/// Druh sťahovania.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhStiahnutia {
    /// film alebo diel seriálu
    Vod,
    /// archív živej TV podľa relácie EPG
    Archiv,
}

impl DruhStiahnutia {
    /// Slovo do riadku čiernej skrinky.
    pub fn slovo(self) -> &'static str {
        match self {
            DruhStiahnutia::Vod => "vod",
            DruhStiahnutia::Archiv => "archiv",
        }
    }
}

/// Forma zdroja.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Forma {
    /// súbor MPEG-TS (VOD `.ts`, archív `timeshift/…/.ts`)
    Ts,
    /// archív `streaming/timeshift.php` (MPEG-TS)
    Php,
    /// zoznam HLS so segmentmi MPEG-TS
    M3u8,
    /// súbor (MKV, MP4 – prebalí sa do MKV; iný sa uloží bez zmeny)
    Subor,
}

impl Forma {
    pub fn slovo(self) -> &'static str {
        match self {
            Forma::Ts => "ts",
            Forma::Php => "php",
            Forma::M3u8 => "m3u8",
            Forma::Subor => "subor",
        }
    }

    /// Prenáša sa jeden súbor (priamo, s pokračovaním cez Range) – nie zoznam segmentov.
    pub fn priamo(self) -> bool {
        self != Forma::M3u8
    }

    /// Obsah musí byť MPEG-TS (overí sa prvý bajt synchronizácie).
    pub fn ts(self) -> bool {
        matches!(self, Forma::Ts | Forma::Php | Forma::M3u8)
    }
}

/// Čo sa so stiahnutými bajtmi stane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spracovanie {
    /// MPEG-TS, MKV alebo MP4 → Matroska (všetky zvukové stopy a titulky; formát podľa obsahu)
    Prebalenie,
    /// uložiť bez zmeny (formát, ktorý sa neprebaľuje – AVI …)
    PrebalenieNeskor,
}

/// Jedna kandidátska adresa (archív ich má viac – skúšajú sa po poradí, vždy len jedna naraz).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kandidat {
    pub forma: Forma,
    pub adresa: TajnaAdresa,
}

/// Orezanie pre prebaľovač v sekundách od začiatku záznamu (význam ako [`crate::VolbyPrebalenia`]: `koniec_s` sa
/// počíta tiež od začiatku záznamu, nie od orezaného začiatku).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Orezanie {
    pub zaciatok_s: f64,
    pub koniec_s: f64,
}

/// Okno archívu (sekundy od 1970, UTC) – už zaokrúhlené na celé minúty, ako ich dostane server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OknoArchivu {
    pub zaciatok: i64,
    pub koniec: i64,
    /// `start` v adrese (miestny čas servera)
    pub start: i64,
    pub dlzka_min: i64,
}

impl OknoArchivu {
    pub fn trvanie_s(&self) -> i64 {
        self.koniec - self.zaciatok
    }
}

/// Plán jedného sťahovania.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanStiahnutia {
    pub druh: DruhStiahnutia,
    /// Stály kľúč bez hesla (`vod:film:501`, `archiv:42:1798300000`) – na zhodu so súborom stavu.
    pub kluc: String,
    /// Názov titulu alebo relácie (aj `Title` súboru MKV).
    pub nazov: String,
    /// Kandidáti v poradí skúšania.
    pub kandidati: Vec<Kandidat>,
    pub spracovanie: Spracovanie,
    /// Meno výstupného súboru (bez priečinka).
    pub meno_suboru: String,
    /// Orezanie pre prebaľovač (archív).
    pub orezanie: Option<Orezanie>,
    pub okno: Option<OknoArchivu>,
    /// Dátum do súboru MKV (`DateUTC`).
    pub datum_unix_s: Option<i64>,
    /// H479: vlastné značky titulu do MKV (`Tags` – názov, rok, TMDB, seriál, archív TV); nie sú v hlavičke plánu.
    pub znacky: ZnackyTitulu,
    /// H480: údaje na uloženie do knižnice (priečinok a meno podľa názvoslovia); nie sú v hlavičke plánu.
    pub kniznica: TitulKniznice,
}

impl PlanStiahnutia {
    /// Hlavička plánu bez adries – z nej je kontrolný súčet v súbore stavu (iný plán = začať odznova).
    pub fn hlavicka(&self) -> String {
        let formy: Vec<&str> = self.kandidati.iter().map(|k| k.forma.slovo()).collect();
        let okno = self.okno.map_or("-".to_string(), |o| format!("{}-{}", o.zaciatok, o.koniec));
        format!(
            "{}|{}|{}|{}|{:?}|{okno}",
            self.druh.slovo(),
            self.kluc,
            self.meno_suboru,
            formy.join(","),
            self.spracovanie
        )
    }

    /// Kontrolný súčet hlavičky (FNV-1a, 64 bitov) – len na rozpoznanie zmeny, nie na bezpečnosť.
    pub fn kontrolny_sucet(&self) -> u64 {
        fnv1a(self.hlavicka().as_bytes())
    }
}

/// FNV-1a 64 bitov (Fowler–Noll–Vo; posun 14695981039346656037, prvočíslo 1099511628211).
pub fn fnv1a(d: &[u8]) -> u64 {
    d.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// Prečo sa plán nedá zostaviť.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChybaPlanu {
    /// stanica nemá archív (`tv_archive_duration` = 0)
    BezArchivu,
    /// relácia nemá koniec alebo má zlé časy
    BezKonca,
    /// relácia sa ešte nezačala vysielať
    Nevysielana,
    /// relácia ešte beží – archív bude až po konci
    Bezi { do_konca_s: i64 },
    /// relácia je staršia ako archív stanice
    MimoArchivu,
}

impl std::fmt::Display for ChybaPlanu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ChybaPlanu::BezArchivu => write!(f, "stanica nemá archív"),
            ChybaPlanu::BezKonca => write!(f, "relácia nemá platný koniec"),
            ChybaPlanu::Nevysielana => write!(f, "relácia sa ešte nevysielala"),
            ChybaPlanu::Bezi { do_konca_s } => write!(f, "relácia ešte beží (koniec o {do_konca_s} s)"),
            ChybaPlanu::MimoArchivu => write!(f, "relácia už nie je v archíve stanice"),
        }
    }
}

impl std::error::Error for ChybaPlanu {}

// ------------------------------------------------------------------------------------------------- VOD

/// Prípona cesty adresy (bez otázky a úlomku), malými písmenami.
fn pripona_adresy(adresa: &str) -> String {
    let cesta = adresa.split(['?', '#']).next().unwrap_or("");
    let posledna = cesta.rsplit('/').next().unwrap_or("");
    posledna.rsplit_once('.').map(|(_, p)| p.to_ascii_lowercase()).unwrap_or_default()
}

/// Forma, spracovanie a prípona výstupu podľa prípony zdroja.
pub fn podla_pripony(pripona: &str) -> (Forma, Spracovanie, String) {
    let p = pripona.trim().to_ascii_lowercase();
    match p.as_str() {
        "ts" | "mts" | "m2ts" => (Forma::Ts, Spracovanie::Prebalenie, "mkv".into()),
        "m3u8" | "m3u" => (Forma::M3u8, Spracovanie::Prebalenie, "mkv".into()),
        // H471: MKV a MP4 sa prebalia (formát sa overí podľa obsahu)
        "mkv" | "mk3d" | "webm" | "mp4" | "m4v" | "mov" => {
            (Forma::Subor, Spracovanie::Prebalenie, "mkv".into())
        }
        _ => {
            // súbor bez zmeny si nechá svoju príponu (len písmená a číslice, inak „bin“)
            let ok = !p.is_empty() && p.len() <= 5 && p.bytes().all(|b| b.is_ascii_alphanumeric());
            (Forma::Subor, Spracovanie::PrebalenieNeskor, if ok { p } else { "bin".into() })
        }
    }
}

/// Plán VOD z ľubovoľnej adresy súboru: `kluc` bez hesla, `nazov` titulu; meno súboru z názvu a doplnku (rok).
pub fn plan_vod(adresa: TajnaAdresa, kluc: &str, nazov: &str, doplnok: Option<&str>) -> PlanStiahnutia {
    let (forma, spracovanie, pripona) = podla_pripony(&pripona_adresy(adresa.odkaz()));
    let rok = doplnok.and_then(|d| d.trim().parse::<u32>().ok()).filter(|r| (1870..=2100).contains(r));
    let zaklad = match doplnok {
        Some(d) if !d.trim().is_empty() => format!("{} ({})", nazov.trim(), d.trim()),
        _ => nazov.trim().to_string(),
    };
    PlanStiahnutia {
        druh: DruhStiahnutia::Vod,
        kluc: kluc.to_string(),
        nazov: nazov.trim().to_string(),
        kandidati: vec![Kandidat { forma, adresa }],
        spracovanie,
        meno_suboru: bezpecne_meno(&zaklad, &pripona),
        orezanie: None,
        okno: None,
        datum_unix_s: None,
        znacky: ZnackyTitulu { nazov: Some(nazov.trim().to_string()), ..ZnackyTitulu::default() },
        kniznica: TitulKniznice {
            druh: DruhTitulu::Film,
            nazov: nazov.trim().to_string(),
            rok,
            meno_zdroja: nazov.trim().to_string(),
            ..TitulKniznice::default()
        },
    }
}

/// Plán filmu Xtream (`Názov (rok).mkv`).
pub fn plan_filmu(p: &PrihlasenieXtream, f: &FilmXtream) -> PlanStiahnutia {
    let rok = f.rok.map(|r| r.to_string());
    let mut plan = plan_vod(adresa_filmu(p, f), &format!("vod:film:{}", f.id), &f.meno, rok.as_deref());
    plan.znacky.rok = f.rok;
    plan.znacky.tmdb = f.tmdb.clone().filter(|t| !t.trim().is_empty() && t.trim() != "0");
    plan.kniznica.rok = f.rok;
    plan.kniznica.tmdb = f.tmdb.as_deref().and_then(|t| t.trim().parse().ok()).filter(|&t| t > 0);
    plan
}

/// Plán dielu seriálu Xtream (`Seriál S01E05 Názov dielu.mkv`).
pub fn plan_dielu(p: &PrihlasenieXtream, serial: &str, d: &DielXtream) -> PlanStiahnutia {
    let epizoda = match d.cislo {
        Some(c) => format!("S{:02}E{c:02}", d.sezona),
        None => format!("S{:02}", d.sezona),
    };
    let mut nazov = format!("{} {epizoda}", serial.trim());
    if !d.meno.trim().is_empty() && d.meno.trim() != serial.trim() {
        nazov = format!("{nazov} {}", d.meno.trim());
    }
    let mut plan = plan_vod(adresa_dielu(p, d), &format!("vod:diel:{}", d.id), &nazov, None);
    plan.znacky = ZnackyTitulu {
        nazov: Some(if d.meno.trim().is_empty() { nazov.clone() } else { d.meno.trim().to_string() }),
        serial: Some(serial.trim().to_string()),
        seria: Some(d.sezona),
        diel: d.cislo,
        ..ZnackyTitulu::default()
    };
    plan.kniznica = TitulKniznice {
        druh: DruhTitulu::Diel { seria: d.sezona, diel: d.cislo },
        nazov: serial.trim().to_string(),
        meno_zdroja: d.meno.trim().to_string(),
        ..TitulKniznice::default()
    };
    plan
}

// ---------------------------------------------------------------------------------------------- archív

/// Voľby plánu archívu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VolbyArchivu {
    /// o koľko skôr začať (EPG nie je presné)
    pub predstih_s: i64,
    /// o koľko dlhšie nahrávať
    pub presah_s: i64,
    /// posun miestneho času servera voči UTC v minútach (čas `start` v adrese)
    pub posun_servera_min: i32,
    /// časové pásmo dátumu v mene súboru (minúty voči UTC; hostiteľ dá miestne)
    pub pasmo_mena_min: i32,
}

impl Default for VolbyArchivu {
    fn default() -> Self {
        VolbyArchivu { predstih_s: 300, presah_s: 600, posun_servera_min: 0, pasmo_mena_min: 0 }
    }
}

/// Dátum a čas na meno súboru `RRRR-MM-DD HH-MM` (bez dvojbodky – Windows ju v mene nedovolí).
pub fn datum_mena(t: i64) -> String {
    let (r, m, d) = datum_z_dni(t.div_euclid(86_400));
    let s = t.rem_euclid(86_400);
    format!("{r:04}-{m:02}-{d:02} {:02}-{:02}", s / 3600, s / 60 % 60)
}

/// Plán archívu relácie `r` stanice `stream_id` s archívom `archiv_dni` dní; `teraz` = sekundy od 1970 (UTC).
pub fn plan_archivu(
    p: &PrihlasenieXtream,
    stream_id: u64,
    archiv_dni: u32,
    r: &Relacia,
    teraz: i64,
    v: &VolbyArchivu,
) -> Result<PlanStiahnutia, ChybaPlanu> {
    if archiv_dni == 0 {
        return Err(ChybaPlanu::BezArchivu);
    }
    let koniec = r.koniec.filter(|&k| k > r.zaciatok).ok_or(ChybaPlanu::BezKonca)?;
    if teraz < r.zaciatok {
        return Err(ChybaPlanu::Nevysielana);
    }
    if teraz < koniec {
        return Err(ChybaPlanu::Bezi { do_konca_s: koniec - teraz });
    }
    let pociatok_archivu = teraz - i64::from(archiv_dni) * 86_400;
    if r.zaciatok < pociatok_archivu {
        return Err(ChybaPlanu::MimoArchivu);
    }
    // začiatok okna: predstih, nie pred začiatkom archívu, zaokrúhlený nadol na minútu (server berie minúty)
    let mut zaciatok = (r.zaciatok - v.predstih_s.max(0)).max(pociatok_archivu).div_euclid(60) * 60;
    if zaciatok < pociatok_archivu {
        zaciatok += 60;
    }
    let zaciatok = zaciatok.min(r.zaciatok);
    // koniec okna: presah, nie v budúcnosti
    let koniec_okna = (koniec + v.presah_s.max(0)).min(teraz).max(koniec);
    let dlzka_min = (koniec_okna - zaciatok + 59) / 60;
    let start = zaciatok + i64::from(v.posun_servera_min) * 60;
    let okno = OknoArchivu { zaciatok, koniec: zaciatok + dlzka_min * 60, start, dlzka_min };
    let kandidati = adresy_archivu(p, stream_id, &cas_archivu(start), dlzka_min)
        .into_iter()
        .map(|(f, adresa)| Kandidat {
            forma: match f {
                "ts" => Forma::Ts,
                "php" => Forma::Php,
                _ => Forma::M3u8,
            },
            adresa,
        })
        .collect();
    let zaciatok_s = (r.zaciatok - zaciatok) as f64;
    let miestny = r.zaciatok + i64::from(v.pasmo_mena_min) * 60;
    let zaklad = format!("{} {}", r.nazov.trim(), datum_mena(miestny));
    Ok(PlanStiahnutia {
        druh: DruhStiahnutia::Archiv,
        kluc: format!("archiv:{stream_id}:{}", r.zaciatok),
        nazov: r.nazov.trim().to_string(),
        kandidati,
        spracovanie: Spracovanie::Prebalenie,
        meno_suboru: bezpecne_meno(&zaklad, "mkv"),
        orezanie: Some(Orezanie { zaciatok_s, koniec_s: zaciatok_s + (koniec - r.zaciatok) as f64 }),
        okno: Some(okno),
        datum_unix_s: Some(r.zaciatok),
        znacky: ZnackyTitulu {
            nazov: Some(r.nazov.trim().to_string()),
            nahrate_unix_s: Some(r.zaciatok),
            ..ZnackyTitulu::default()
        },
        kniznica: titul_archivu(r, miestny),
    })
}

/// H480: relácia z archívu ako titul knižnice – diel seriálu podľa epizódy EPG (`S01E05`), film podľa kategórie
/// (`film`, `movie`), inak relácia (`TV archív`); dátum vysielania v miestnom čase.
pub fn titul_archivu(r: &Relacia, miestny: i64) -> TitulKniznice {
    let (rr, m, d) = datum_z_dni(miestny.div_euclid(86_400));
    let film = r.kategorie.iter().any(|k| {
        let k = k.to_lowercase();
        k.contains("film") || k.contains("movie")
    });
    let druh = match r.epizoda.as_deref().and_then(seria_a_diel) {
        Some((seria, diel)) => DruhTitulu::Diel { seria, diel },
        None if film => DruhTitulu::Film,
        None => DruhTitulu::Relacia,
    };
    TitulKniznice {
        druh,
        // epizóda „E05“ sériu neuvádza
        seria_odhad: matches!(druh, DruhTitulu::Diel { .. })
            && r.epizoda.as_deref().is_some_and(|e| !e.trim_start().starts_with(['s', 'S'])),
        nazov: r.nazov.trim().to_string(),
        vysielane: Some((rr as i32, m, d)),
        z_archivu: true,
        meno_zdroja: r.nazov.trim().to_string(),
        ..TitulKniznice::default()
    }
}

/// Séria a diel z epizódy EPG: `S01E05`, `S1 E5`, `s01e05` → (1, Some(5)); `E05` → (1, Some(5)); inak `None`.
pub fn seria_a_diel(t: &str) -> Option<(u32, Option<u32>)> {
    let t: String = t.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_uppercase();
    let cislo = |s: &str| -> (Option<u32>, usize) {
        let n = s.bytes().take_while(u8::is_ascii_digit).count();
        (s[..n].parse().ok(), n)
    };
    if let Some(r) = t.strip_prefix('S') {
        let (seria, n) = cislo(r);
        let seria = seria?;
        let diel = r[n..].strip_prefix('E').and_then(|e| cislo(e).0);
        return Some((seria, diel));
    }
    let r = t.strip_prefix('E')?;
    Some((1, Some(cislo(r).0?)))
}

// ------------------------------------------------------------------------------------------ meno súboru

/// Mená rezervované vo Windows (aj s príponou: `CON.mkv`).
const REZERVOVANE: [&str; 4] = ["CON", "PRN", "AUX", "NUL"];

pub(crate) fn rezervovane(kmen: &str) -> bool {
    let k = kmen.split('.').next().unwrap_or("").trim_end_matches([' ', '.']).to_ascii_uppercase();
    if REZERVOVANE.contains(&k.as_str()) {
        return true;
    }
    let b = k.as_bytes();
    b.len() == 4 && (k.starts_with("COM") || k.starts_with("LPT")) && (b'1'..=b'9').contains(&b[3])
}

/// Bezpečné meno súboru pre Windows aj Linux: zakázané znaky `<>:"/\|?*` a riadiace znaky → medzera (viac
/// medzier → jedna), bez koncových bodiek a medzier, rezervované mená (CON, PRN, AUX, NUL, COM1–9, LPT1–9) dostanú
/// `_`, najviac [`NAJDLHSIE_MENO_ZNAKOV`] znakov a [`NAJDLHSIE_MENO_BAJTOV`] bajtov vrátane prípony; diakritika
/// ostáva. Prázdne meno → `zaznam`.
pub fn bezpecne_meno(zaklad: &str, pripona: &str) -> String {
    let zakazany =
        |c: char| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*');
    let mut kmen = String::new();
    for c in zaklad.chars() {
        let c = if zakazany(c) || c.is_whitespace() { ' ' } else { c };
        if c == ' ' && (kmen.is_empty() || kmen.ends_with(' ')) {
            continue;
        }
        kmen.push(c);
    }
    let pripona: String = pripona.chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect();
    let rezerva_znakov = pripona.chars().count() + 1;
    let orez = |k: &str| k.trim_start_matches([' ', '.']).trim_end_matches([' ', '.']).to_string();
    let mut kmen = orez(&kmen);
    let mut bajtov = 0usize;
    let mut kratsi = String::new();
    for (n, c) in kmen.chars().enumerate() {
        if n + 1 + rezerva_znakov > NAJDLHSIE_MENO_ZNAKOV
            || bajtov + c.len_utf8() + rezerva_znakov > NAJDLHSIE_MENO_BAJTOV
        {
            break;
        }
        kratsi.push(c);
        bajtov += c.len_utf8();
    }
    kmen = orez(&kratsi);
    if kmen.is_empty() {
        kmen = "zaznam".into();
    }
    if rezervovane(&kmen) {
        kmen.push('_');
    }
    if pripona.is_empty() { kmen } else { format!("{kmen}.{pripona}") }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn fnv_znamy_vzor() {
        // vektory FNV-1a 64: "" a "a"
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
    }

    #[test]
    fn pripony() {
        assert_eq!(pripona_adresy("http://127.0.0.1/movie/a/b/5.MKV?x=1.ts"), "mkv");
        assert_eq!(podla_pripony("ts").0, Forma::Ts);
        assert_eq!(podla_pripony("m3u8").0, Forma::M3u8);
        assert_eq!(podla_pripony("mp4"), (Forma::Subor, Spracovanie::Prebalenie, "mkv".into()));
        assert_eq!(podla_pripony("avi"), (Forma::Subor, Spracovanie::PrebalenieNeskor, "avi".into()));
        assert_eq!(podla_pripony("../x").2, "bin");
    }

    #[test]
    fn epizoda_archivu() {
        assert_eq!(seria_a_diel("S01E05"), Some((1, Some(5))));
        assert_eq!(seria_a_diel("s2 e10"), Some((2, Some(10))));
        assert_eq!(seria_a_diel("S03"), Some((3, None)));
        assert_eq!(seria_a_diel("E07"), Some((1, Some(7))));
        assert_eq!(seria_a_diel("Sobota"), None);
        let mut r = Relacia {
            kanal: String::new(),
            zaciatok: 1_798_329_600,
            koniec: Some(1_798_333_200),
            nazov: "Lipka a Javor".into(),
            podnazov: None,
            popis: None,
            kategorie: vec!["Seriál".into()],
            epizoda: Some("S01E04".into()),
            ikona: None,
            archiv: true,
        };
        let t = titul_archivu(&r, r.zaciatok);
        assert_eq!(t.druh, DruhTitulu::Diel { seria: 1, diel: Some(4) });
        assert!(t.z_archivu && t.vysielane.is_some());
        r.epizoda = None;
        assert_eq!(titul_archivu(&r, r.zaciatok).druh, DruhTitulu::Relacia);
        r.kategorie = vec!["Film".into()];
        assert_eq!(titul_archivu(&r, r.zaciatok).druh, DruhTitulu::Film);
    }
}
