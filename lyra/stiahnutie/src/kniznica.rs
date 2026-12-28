//! **Knižnica** (H480) – kam a pod akým menom sa uloží hotový súbor (priečinky ako UNIVERSUM, Jellyfin):
//!
//! - film: `MOVIES\Názov (rok)\…`, seriál: `TVSHOWS\Názov (rok)\Season 01\…` (špeciály `Season 00`),
//!   relácia z TV archívu, ktorá nie je film ani diel seriálu: `TV archív\Názov relácie\…`;
//! - názov priečinka = **pôvodný názov**, keď je latinkou, inak anglický názov a ` [tmdbid-ID]` (ako UNIVERSUM
//!   `TitleInfo`); bez údajov z TMDB alebo Večernice meno od poskytovateľa **očistené od predpôn**
//!   ([`bez_znaciek_poskytovatela`] – „SK |“, „[CZ]“, „|EN|“, „4K“ …);
//! - meno súboru podľa názvoslovia č. 2 (bodky, predvolené) alebo č. 1 ([`Nazvoslovie`], [`meno_suboru`]); určí sa
//!   až zo stôp hotového súboru ([`uloz_do_kniznice`] prečíta hlavičku MKV), rovnaké meno už existuje → ` (2)`.
//!
//! Znaky zakázané vo Windows (`<>:"/\|?*`, riadiace) sa vynechajú, rezervované mená (CON, PRN, AUX, NUL,
//! COM1–9, LPT1–9) dostanú `_`, bodka a medzera na konci sa odstránia.

use crate::nazvoslovie::{self as n, StopaVysledku};
use crate::plan::{NAJDLHSIE_MENO_BAJTOV, bezpecne_meno, rezervovane};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// Priečinok filmov.
pub const PRIECINOK_FILMOV: &str = "MOVIES";
/// Priečinok seriálov.
pub const PRIECINOK_SERIALOV: &str = "TVSHOWS";
/// Priečinok relácií z TV archívu, ktoré nie sú film ani diel seriálu.
pub const PRIECINOK_ARCHIVU: &str = "TV archív";
/// Najdlhší názov priečinka titulu (znaky) – rezerva pre cestu do 260 znakov vo Windows.
pub const NAJDLHSI_PRIECINOK: usize = 100;
/// Koľko bajtov zo začiatku súboru sa číta na hlavičku MKV (Info, Tracks).
pub const HLAVICKA_BAJTOV: u64 = 4 << 20;

/// Čo sa ukladá.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DruhTitulu {
    /// film (`MOVIES`)
    Film,
    /// diel seriálu (`TVSHOWS`); séria 0 = špeciály
    Diel { seria: u32, diel: Option<u32> },
    /// relácia z TV archívu (`TV archív`)
    #[default]
    Relacia,
}

/// Údaje titulu na meno v knižnici (nie sú v hlavičke plánu – zmena nespôsobí sťahovanie odznova).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TitulKniznice {
    pub druh: DruhTitulu,
    /// sériu zdroj neuviedol; priečinok knižnice ju berie ako prvú, iným programom sa ako známa nehlási
    pub seria_odhad: bool,
    /// názov filmu, seriálu alebo relácie od poskytovateľa alebo z programu EPG (pri pomenovaní sa očistí)
    pub nazov: String,
    /// rok premiéry (film, prvý diel seriálu)
    pub rok: Option<u32>,
    /// TMDB ID (film `movie/…`, seriál `tv/…`)
    pub tmdb: Option<u64>,
    /// pôvodný názov (TMDB, Večernica)
    pub povodny: Option<String>,
    /// anglický názov (TMDB) – na priečinok titulu, ktorého pôvodný názov nie je latinkou
    pub anglicky: Option<String>,
    /// TV archív: dátum vysielania (rok, mesiac, deň – miestny čas)
    pub vysielane: Option<(i32, u32, u32)>,
    /// zdroj je TV archív (zdroj `HDTV` v názvosloví č. 2)
    pub z_archivu: bool,
    /// pôvodné meno od servera (edícia, PROPER, skupina – len ak v ňom sú)
    pub meno_zdroja: String,
}

impl TitulKniznice {
    /// Prevezme údaje zo zapamätaného titulu (druh okrem relácie, rok, TMDB, pôvodný a anglický názov).
    pub fn prevezmi(&mut self, z: &TitulKniznice) {
        if z.druh != DruhTitulu::Relacia {
            self.druh = z.druh;
            self.seria_odhad = z.seria_odhad;
        }
        self.rok = z.rok.or(self.rok);
        self.tmdb = z.tmdb.or(self.tmdb);
        if z.povodny.is_some() {
            self.povodny.clone_from(&z.povodny);
        }
        if z.anglicky.is_some() {
            self.anglicky.clone_from(&z.anglicky);
        }
    }

    /// Je to seriál (pri hľadaní v TMDB `tv`, inak `movie`)?
    pub fn serial(&self) -> bool {
        matches!(self.druh, DruhTitulu::Diel { .. })
    }

    /// Názov na hľadanie (TMDB): meno od poskytovateľa bez predpôn a bez roka.
    pub fn nazov_na_hladanie(&self) -> (String, Option<u32>) {
        let (nazov, rok) = nazov_a_rok(&bez_znaciek_poskytovatela(&self.nazov));
        (nazov, self.rok.or(rok))
    }
}

/// Názvoslovie mena súboru.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Nazvoslovie {
    /// č. 1 (Jellyfin): `Názov (rok) - CZ EN FHD H264 BIG.mkv`
    Klasicke,
    /// č. 2 (bodky): `Nazov.Rok.1080p.H264.DD5.1.CZ.EN.mkv`
    #[default]
    Bodky,
}

/// Voľby pomenovania.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolbyKniznice {
    pub nazvoslovie: Nazvoslovie,
    /// preferované jazyky dabingu (ISO 639-2 v poradí) – titulky namiesto zvuku (`EN.CZ.Sub`)
    pub preferovane: Vec<String>,
    /// slovo za kódom jazyka, keď sú v preferovanom jazyku len titulky (č. 1: `CZ titulky`)
    pub slovo_titulky: String,
}

impl Default for VolbyKniznice {
    fn default() -> Self {
        VolbyKniznice {
            nazvoslovie: Nazvoslovie::Bodky,
            preferovane: Vec::new(),
            slovo_titulky: "titulky".into(),
        }
    }
}

// --------------------------------------------------------------------------------- čistenie mien

/// Vynechá znaky zakázané vo Windows (`<>:"/\|?*`) a riadiace znaky bez náhrady, zlúči biele miesto do jednej
/// medzery a odstráni bodky a medzery na začiatku a na konci.
pub fn ocisti(text: &str) -> String {
    let mut s = String::with_capacity(text.len());
    let mut medzera = false;
    for c in text.chars() {
        if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
            continue;
        }
        if c.is_whitespace() {
            medzera = !s.is_empty();
            continue;
        }
        if medzera {
            s.push(' ');
            medzera = false;
        }
        s.push(c);
    }
    s.trim_start_matches(['.', ' ']).trim_end_matches(['.', ' ']).to_string()
}

/// Názov priečinka: [`ocisti`], najviac [`NAJDLHSI_PRIECINOK`] znakov, rezervované meno dostane `_`, prázdne
/// `Bez názvu`.
pub fn meno_priecinka(text: &str) -> String {
    let s: String = ocisti(text).chars().take(NAJDLHSI_PRIECINOK).collect();
    let mut s = s.trim_end_matches(['.', ' ']).to_string();
    if s.is_empty() {
        s = "Bez názvu".into();
    }
    if rezervovane(&s) {
        s.push('_');
    }
    s
}

/// Všetky písmená sú latinkou (s diakritikou aj bez nej); číslice a interpunkcia sa nerátajú.
pub fn je_latinka(text: &str) -> bool {
    text.chars().filter(|c| c.is_alphabetic()).all(|c| {
        let k = c as u32;
        c.is_ascii_alphabetic()
            || matches!(k,
                0xAA | 0xBA
                | 0xC0..=0x24F
                | 0x250..=0x2AF
                | 0x300..=0x36F
                | 0x1E00..=0x1EFF
                | 0x2C60..=0x2C7F
                | 0xA720..=0xA7FF
                | 0xAB30..=0xAB6F
                | 0xFB00..=0xFB06
                | 0xFF21..=0xFF3A
                | 0xFF41..=0xFF5A)
                && !matches!(k, 0xD7 | 0xF7)
    })
}

/// Značky kvality a zdroja, ktoré poskytovatelia pridávajú k menu.
const ZNACKY_KVALITY: &[&str] = &[
    "4K", "8K", "UHD", "FHD", "HD", "SD", "HEVC", "H265", "H.265", "H264", "HDR", "VOD", "MULTI", "MULTISUB",
    "DUAL",
];

fn je_kod_alebo_znacka(t: &str) -> bool {
    let t = t.trim();
    ZNACKY_KVALITY.iter().any(|z| z.eq_ignore_ascii_case(t))
        || ((2..=3).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_uppercase()))
}

/// Obsah krátkej značky v zátvorkách (`SK`, `SK/CZ`, `4K`, `EN-SUB`) – len veľké písmená, číslice a oddeľovače.
fn kratka_znacka(t: &str) -> bool {
    let t = t.trim();
    !t.is_empty()
        && t.len() <= 9
        && t.bytes().any(|b| b.is_ascii_alphabetic())
        && t.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b" /+-,&".contains(&b))
}

const ODDELOVACE: &[char] = &['|', ':', '-', '–', '—', '•', '/', '·'];

/// Odstráni jednu predponu poskytovateľa zo začiatku; `None` = nič.
fn predpona(s: &str) -> Option<&str> {
    let s = s.trim_start();
    // [SK], (CZ), |EN|
    for (o, z) in [('[', ']'), ('(', ')'), ('|', '|'), ('{', '}')] {
        if let Some(r) = s.strip_prefix(o)
            && let Some((v, zvysok)) = r.split_once(z)
            && kratka_znacka(v)
        {
            return Some(zvysok.trim_start_matches(ODDELOVACE).trim_start());
        }
    }
    // „SK |“, „CZ -“, „EN:“, „4K •“, „SK|“
    let koniec = s.find(|c: char| c.is_whitespace() || ODDELOVACE.contains(&c))?;
    let (slovo, zvysok) = s.split_at(koniec);
    if !je_kod_alebo_znacka(slovo) {
        return None;
    }
    let zvysok_bez = zvysok.trim_start();
    if let Some(z) = zvysok_bez.strip_prefix(ODDELOVACE) {
        return Some(z.trim_start_matches(ODDELOVACE).trim_start());
    }
    // „4K Názov“ – len značky kvality, nie kód jazyka (názov môže začínať skratkou)
    ZNACKY_KVALITY.iter().any(|z| z.eq_ignore_ascii_case(slovo)).then_some(zvysok_bez)
}

/// Odstráni jednu príponu poskytovateľa z konca; `None` = nič.
fn pripona(s: &str) -> Option<&str> {
    let s = s.trim_end();
    for (o, z) in [('[', ']'), ('(', ')'), ('|', '|'), ('{', '}')] {
        if let Some(r) = s.strip_suffix(z)
            && let Some((zvysok, v)) = r.rsplit_once(o)
            && kratka_znacka(v)
            && !zvysok.trim().is_empty()
        {
            return Some(zvysok.trim_end().trim_end_matches(ODDELOVACE).trim_end());
        }
    }
    let zac = s.rfind(|c: char| c.is_whitespace() || ODDELOVACE.contains(&c))?;
    let (zvysok, slovo) = s.split_at(zac);
    let slovo = &slovo[slovo.chars().next().map_or(0, char::len_utf8)..];
    if zvysok.trim().is_empty() || !je_kod_alebo_znacka(slovo) {
        return None;
    }
    let zvysok_bez = zvysok.trim_end();
    if let Some(z) = zvysok_bez.strip_suffix(ODDELOVACE) {
        return Some(z.trim_end_matches(ODDELOVACE).trim_end());
    }
    ZNACKY_KVALITY.iter().any(|z| z.eq_ignore_ascii_case(slovo)).then_some(zvysok_bez)
}

/// Meno od poskytovateľa bez predpôn a prípon typu „SK |“, „CZ -“, „[SK]“, „|EN|“, „4K“, „- SK“ (opakovane);
/// keby z mena nič neostalo, vráti ho len orezané.
pub fn bez_znaciek_poskytovatela(meno: &str) -> String {
    let mut s = meno.trim();
    for _ in 0..8 {
        match predpona(s).or_else(|| pripona(s)) {
            Some(z) if !z.trim().is_empty() => s = z.trim(),
            _ => break,
        }
    }
    s.to_string()
}

/// Rok na konci mena: `Názov (2021)`, `Názov [2021]`, `Názov - 2021` → (`Názov`, 2021).
pub fn nazov_a_rok(meno: &str) -> (String, Option<u32>) {
    let s = meno.trim();
    let rok = |t: &str| t.parse::<u32>().ok().filter(|r| t.len() == 4 && (1870..=2100).contains(r));
    for (o, z) in [('(', ')'), ('[', ']')] {
        if let Some(r) = s.strip_suffix(z)
            && let Some((zvysok, t)) = r.rsplit_once(o)
            && let Some(y) = rok(t.trim())
            && !zvysok.trim().is_empty()
        {
            return (zvysok.trim().trim_end_matches(ODDELOVACE).trim().to_string(), Some(y));
        }
    }
    if let Some((zvysok, t)) = s.rsplit_once(" - ")
        && let Some(y) = rok(t.trim())
        && !zvysok.trim().is_empty()
    {
        return (zvysok.trim().to_string(), Some(y));
    }
    (s.to_string(), None)
}

// --------------------------------------------------------------------------------- názov a priečinky

/// Názov titulu v knižnici (ako UNIVERSUM `TitleInfo`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NazovKniznice {
    pub nazov: String,
    pub rok: Option<u32>,
    pub tmdb: Option<u64>,
    /// priečinok nesie `[tmdbid-…]` (pôvodný názov nie je latinkou)
    pub s_id: bool,
}

impl NazovKniznice {
    /// `Názov (rok)` alebo `Názov (rok) [tmdbid-ID]`.
    pub fn priecinok(&self) -> String {
        let mut s = ocisti(&self.nazov);
        if let Some(r) = self.rok {
            s = format!("{s} ({r})");
        }
        if self.s_id
            && let Some(id) = self.tmdb
        {
            s = format!("{s} [tmdbid-{id}]");
        }
        meno_priecinka(&s)
    }
}

/// Názov titulu: pôvodný, keď je latinkou; inak anglický s TMDB ID; inak meno od poskytovateľa bez predpôn.
pub fn nazov_kniznice(t: &TitulKniznice) -> NazovKniznice {
    let (od_poskytovatela, rok_z_mena) = nazov_a_rok(&bez_znaciek_poskytovatela(&t.nazov));
    let rok = t.rok.or(rok_z_mena);
    fn platny(s: &Option<String>) -> Option<&str> {
        s.as_deref().map(str::trim).filter(|s| !ocisti(s).is_empty())
    }
    if let Some(p) = platny(&t.povodny) {
        if je_latinka(p) {
            return NazovKniznice { nazov: p.into(), rok, tmdb: t.tmdb, s_id: false };
        }
        if let Some(a) = platny(&t.anglicky).filter(|a| je_latinka(a)) {
            return NazovKniznice { nazov: a.into(), rok, tmdb: t.tmdb, s_id: t.tmdb.is_some() };
        }
    }
    NazovKniznice { nazov: od_poskytovatela, rok, tmdb: t.tmdb, s_id: false }
}

/// Priečinky pod priečinkom sťahovania: `MOVIES\Názov (rok)`, `TVSHOWS\Názov (rok)\Season 01`,
/// `TV archív\Názov relácie`.
pub fn priecinky(t: &TitulKniznice, nk: &NazovKniznice) -> Vec<String> {
    match t.druh {
        DruhTitulu::Film => vec![PRIECINOK_FILMOV.into(), nk.priecinok()],
        DruhTitulu::Diel { seria, .. } => {
            vec![PRIECINOK_SERIALOV.into(), nk.priecinok(), format!("Season {seria:02}")]
        }
        DruhTitulu::Relacia => vec![PRIECINOK_ARCHIVU.into(), meno_priecinka(&nk.nazov)],
    }
}

fn znacka_dielu(seria: u32, diel: Option<u32>) -> String {
    match diel {
        Some(d) => format!("S{seria:02}E{d:02}"),
        None => format!("S{seria:02}"),
    }
}

/// Bodky názvu; názov bez latinky (žiadne písmeno ostane) si nechá svoje písmená oddelené bodkami.
fn bodky_nazvu(nazov: &str) -> String {
    let b = n::bodky(nazov);
    if !b.is_empty() {
        return b;
    }
    ocisti(nazov).split_whitespace().collect::<Vec<_>>().join(".")
}

/// Kmeň mena súboru (bez čísla duplicity a prípony) podľa názvoslovia.
pub fn meno_suboru(
    t: &TitulKniznice,
    nk: &NazovKniznice,
    stopy: &[StopaVysledku],
    bajtov: u64,
    v: &VolbyKniznice,
) -> String {
    match v.nazvoslovie {
        Nazvoslovie::Bodky => meno_bodky(t, nk, stopy, &v.preferovane),
        Nazvoslovie::Klasicke => meno_klasicke(t, nk, stopy, bajtov, v),
    }
}

/// Názvoslovie č. 2: `Nazov.Rok.[Edicia.]Rozlisenie.[Zdroj.]Kodek.Zvuk.Jazyky[-Skupina]`; diel `Nazov.S01E04.…`,
/// relácia z archívu `Nazov.Relacie.RRRR.MM.DD.…`.
pub fn meno_bodky(t: &TitulKniznice, nk: &NazovKniznice, stopy: &[StopaVysledku], pref: &[String]) -> String {
    let nazov = bodky_nazvu(&nk.nazov);
    let mut casti = vec![match t.druh {
        DruhTitulu::Film => match nk.rok {
            Some(r) => format!("{nazov}.{r}"),
            None => nazov,
        },
        DruhTitulu::Diel { seria, diel } => format!("{nazov}.{}", znacka_dielu(seria, diel)),
        DruhTitulu::Relacia => match t.vysielane {
            Some((r, m, d)) => format!("{nazov}.{r:04}.{m:02}.{d:02}"),
            None => nazov,
        },
    }];
    casti.extend(n::edicia(&t.meno_zdroja).into_iter().map(str::to_string));
    casti.push(n::rozlisenie(stopy).into());
    if t.z_archivu {
        casti.push("HDTV".into());
    }
    casti.push(n::kodek_obrazu(stopy));
    casti.push(n::zvuk(stopy, &n::tokeny(&t.meno_zdroja)));
    casti.push(n::jazyky_bodky(stopy, pref));
    let kmen = casti.into_iter().filter(|c| !c.is_empty()).collect::<Vec<_>>().join(".");
    match n::skupina(&t.meno_zdroja) {
        Some(s) => format!("{kmen}-{s}"),
        None => kmen,
    }
}

/// Názvoslovie č. 1: film `Názov (rok) - CZ EN FHD H264 BIG`, diel `Názov S01E04 - …`, relácia
/// `Názov relácie RRRR-MM-DD - …`.
pub fn meno_klasicke(
    t: &TitulKniznice,
    nk: &NazovKniznice,
    stopy: &[StopaVysledku],
    bajtov: u64,
    v: &VolbyKniznice,
) -> String {
    let nazov = ocisti(&nk.nazov);
    let zaciatok = match t.druh {
        DruhTitulu::Film => nk.priecinok(),
        DruhTitulu::Diel { seria, diel } => format!("{nazov} {}", znacka_dielu(seria, diel)),
        DruhTitulu::Relacia => match t.vysielane {
            Some((r, m, d)) => format!("{nazov} {r:04}-{m:02}-{d:02}"),
            None => nazov,
        },
    };
    let opis: Vec<String> = [
        n::jazyky_medzery(stopy, &v.preferovane, &v.slovo_titulky),
        n::kvalita(stopy).to_string(),
        n::kodek_obrazu(stopy),
        n::trieda_velkosti(bajtov).to_string(),
    ]
    .into_iter()
    .filter(|c| !c.is_empty())
    .collect();
    format!("{zaciatok} - {}", opis.join(" "))
}

/// Meno súboru s číslom duplicity (`… (2).mkv`); kmeň sa skráti tak, aby sa číslo a prípona vždy zmestili.
pub fn meno_s_cislom(kmen: &str, cislo: u32, pripona: &str) -> String {
    let doplnok = if cislo > 1 { format!(" ({cislo})") } else { String::new() };
    let rezerva = doplnok.len() + pripona.len() + 1;
    let mut k = String::new();
    for c in ocisti(kmen).chars() {
        if k.len() + c.len_utf8() + rezerva > NAJDLHSIE_MENO_BAJTOV {
            break;
        }
        k.push(c);
    }
    let k = k.trim_end_matches(['.', ' ', '-']);
    bezpecne_meno(&format!("{k}{doplnok}"), pripona)
}

// ----------------------------------------------------------------------------------------- uloženie

/// Stopy hotového súboru z hlavičky MKV (prvé [`HLAVICKA_BAJTOV`] bajtov); iný formát = žiadne stopy.
pub fn stopy_suboru(subor: &Path) -> Vec<StopaVysledku> {
    let mut d = Vec::new();
    if fs::File::open(subor).and_then(|f| f.take(HLAVICKA_BAJTOV).read_to_end(&mut d)).is_err() {
        return Vec::new();
    }
    crate::citanie::hlavicka(&d).map(|r| n::stopy_z_mkv(&r.stopy)).unwrap_or_default()
}

/// Cieľ v knižnici: priečinky pod `koren` a kmeň mena (bez čísla a prípony).
pub fn ciel(t: &TitulKniznice, stopy: &[StopaVysledku], bajtov: u64, v: &VolbyKniznice) -> (PathBuf, String) {
    let nk = nazov_kniznice(t);
    let p: PathBuf = priecinky(t, &nk).iter().collect();
    (p, meno_suboru(t, &nk, stopy, bajtov, v))
}

/// Presunie hotový `subor` do knižnice pod priečinkom `koren` (priečinky podľa titulu, meno podľa názvoslovia zo
/// stôp výsledku); rovnaké meno už existuje → ` (2)`, ` (3)` … Na rovnakom disku je to premenovanie, inak kópia
/// a zmazanie. Vráti novú cestu.
pub fn uloz_do_kniznice(
    subor: &Path,
    koren: &Path,
    t: &TitulKniznice,
    v: &VolbyKniznice,
) -> io::Result<PathBuf> {
    let bajtov = fs::metadata(subor)?.len();
    let stopy = stopy_suboru(subor);
    let (priecinky, kmen) = ciel(t, &stopy, bajtov, v);
    let pripona = subor.extension().and_then(|p| p.to_str()).unwrap_or("mkv").to_ascii_lowercase();
    let cielovy = koren.join(priecinky);
    fs::create_dir_all(&cielovy)?;
    for cislo in 1..=999 {
        let cesta = cielovy.join(meno_s_cislom(&kmen, cislo, &pripona));
        if cesta == subor {
            return Ok(cesta);
        }
        if cesta.exists() {
            continue;
        }
        if fs::rename(subor, &cesta).is_err() {
            fs::copy(subor, &cesta)?;
            fs::remove_file(subor)?;
        }
        return Ok(cesta);
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists, "v knižnici je priveľa súborov s rovnakým menom"))
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::nazvoslovie::DruhVysledku;

    fn stopy() -> Vec<StopaVysledku> {
        let v = StopaVysledku {
            sirka: Some(1920),
            vyska: Some(800),
            ..StopaVysledku::nova(DruhVysledku::Video, "V_MPEG4/ISO/AVC")
        };
        let a = |j: &str, kodek: &str, k: u64| StopaVysledku {
            jazyk: Some(j.into()),
            kanalov: Some(k),
            ..StopaVysledku::nova(DruhVysledku::Zvuk, kodek)
        };
        vec![v, a("cze", "A_AC3", 6), a("eng", "A_AAC", 2)]
    }

    fn volby() -> VolbyKniznice {
        VolbyKniznice { preferovane: vec!["slk".into(), "ces".into()], ..VolbyKniznice::default() }
    }

    #[test]
    fn predpony_poskytovatela() {
        assert_eq!(bez_znaciek_poskytovatela("SK | Vymyslený film (2021)"), "Vymyslený film (2021)");
        assert_eq!(bez_znaciek_poskytovatela("CZ - Lipka a Javor"), "Lipka a Javor");
        assert_eq!(bez_znaciek_poskytovatela("[SK] Lipka a Javor [4K]"), "Lipka a Javor");
        assert_eq!(bez_znaciek_poskytovatela("|EN| Večer s Brezou"), "Večer s Brezou");
        assert_eq!(bez_znaciek_poskytovatela("4K: SK| Vymyslený film"), "Vymyslený film");
        assert_eq!(bez_znaciek_poskytovatela("4K Vymyslený film - SK"), "Vymyslený film");
        assert_eq!(bez_znaciek_poskytovatela("Vymyslený film - Časť 2"), "Vymyslený film - Časť 2");
        assert_eq!(bez_znaciek_poskytovatela("SK |"), "SK |");
        assert_eq!(nazov_a_rok("Vymyslený film (2021)"), ("Vymyslený film".into(), Some(2021)));
        assert_eq!(nazov_a_rok("Vymyslený film 2049"), ("Vymyslený film 2049".into(), None));
    }

    #[test]
    fn zakazane_znaky_a_rezervovane_mena() {
        assert_eq!(ocisti("Lipka: <Javor>/ \"Breza\"?* | ."), "Lipka Javor Breza");
        assert_eq!(meno_priecinka("CON"), "CON_");
        assert_eq!(meno_priecinka("lpt9."), "lpt9_");
        assert_eq!(meno_priecinka("COM1 (2021)"), "COM1 (2021)");
        assert_eq!(meno_priecinka("???"), "Bez názvu");
        assert_eq!(meno_s_cislom("NUL", 1, "mkv"), "NUL_.mkv");
    }

    #[test]
    fn nelatinkovy_nazov_anglicky_s_tmdbid() {
        let t = TitulKniznice {
            druh: DruhTitulu::Film,
            nazov: "SK | Vymyslený film".into(),
            rok: Some(2020),
            tmdb: Some(4242),
            povodny: Some("Выдуманный фильм".into()),
            anglicky: Some("Invented Film".into()),
            ..TitulKniznice::default()
        };
        let nk = nazov_kniznice(&t);
        assert_eq!(nk.priecinok(), "Invented Film (2020) [tmdbid-4242]");
        assert_eq!(priecinky(&t, &nk), ["MOVIES", "Invented Film (2020) [tmdbid-4242]"]);
        // latinkový pôvodný názov bez ID
        let l = TitulKniznice { povodny: Some("Lipka & Javor".into()), ..t.clone() };
        assert_eq!(nazov_kniznice(&l).priecinok(), "Lipka & Javor (2020)");
        // bez TMDB: meno od poskytovateľa bez predpôn
        let b = TitulKniznice { povodny: None, anglicky: None, tmdb: None, rok: None, ..t };
        assert_eq!(nazov_kniznice(&b).priecinok(), "Vymyslený film");
    }

    #[test]
    fn film_diel_relacia_bodky() {
        let v = volby();
        let film = TitulKniznice {
            druh: DruhTitulu::Film,
            nazov: "SK | Vymyslený film (2021)".into(),
            meno_zdroja: "SK | Vymyslený film (2021)".into(),
            ..TitulKniznice::default()
        };
        let (p, m) = ciel(&film, &stopy(), 1 << 30, &v);
        assert_eq!(p, ["MOVIES", "Vymyslený film (2021)"].iter().collect::<PathBuf>());
        assert_eq!(m, "Vymysleny.Film.2021.1080p.H264.DD5.1.CZ.EN");
        let diel = TitulKniznice {
            druh: DruhTitulu::Diel { seria: 1, diel: Some(4) },
            nazov: "Lipka a Javor (2019)".into(),
            ..TitulKniznice::default()
        };
        let (p, m) = ciel(&diel, &stopy(), 1 << 30, &v);
        assert_eq!(p, ["TVSHOWS", "Lipka a Javor (2019)", "Season 01"].iter().collect::<PathBuf>());
        assert_eq!(m, "Lipka.A.Javor.S01E04.1080p.H264.DD5.1.CZ.EN");
        let spec = TitulKniznice { druh: DruhTitulu::Diel { seria: 0, diel: Some(1) }, ..diel };
        assert!(ciel(&spec, &stopy(), 1, &v).0.ends_with("Season 00"));
        let rel = TitulKniznice {
            druh: DruhTitulu::Relacia,
            nazov: "Večer s Brezou".into(),
            vysielane: Some((2026, 12, 24)),
            z_archivu: true,
            ..TitulKniznice::default()
        };
        let (p, m) = ciel(&rel, &stopy(), 1 << 30, &v);
        assert_eq!(p, ["TV archív", "Večer s Brezou"].iter().collect::<PathBuf>());
        assert_eq!(m, "Vecer.S.Brezou.2026.12.24.1080p.HDTV.H264.DD5.1.CZ.EN");
    }

    #[test]
    fn edicia_a_skupina_len_zo_zdroja() {
        let film = TitulKniznice {
            druh: DruhTitulu::Film,
            nazov: "Vymyslený film".into(),
            rok: Some(2021),
            meno_zdroja: "Vymysleny.Film.2021.EXTENDED.1080p.WEB-DL.H264-Skupina".into(),
            ..TitulKniznice::default()
        };
        let (_, m) = ciel(&film, &stopy(), 1, &volby());
        assert_eq!(m, "Vymysleny.Film.2021.EXTENDED.1080p.H264.DD5.1.CZ.EN-Skupina");
    }

    #[test]
    fn prepinac_nazvoslovie_1() {
        let v = VolbyKniznice { nazvoslovie: Nazvoslovie::Klasicke, ..volby() };
        let film = TitulKniznice {
            druh: DruhTitulu::Film,
            nazov: "Vymyslený film".into(),
            rok: Some(2021),
            ..TitulKniznice::default()
        };
        assert_eq!(ciel(&film, &stopy(), 3 << 30, &v).1, "Vymyslený film (2021) - CZ EN FHD H264 BIG");
        let diel = TitulKniznice {
            druh: DruhTitulu::Diel { seria: 2, diel: Some(5) },
            nazov: "Lipka a Javor".into(),
            ..TitulKniznice::default()
        };
        assert_eq!(ciel(&diel, &stopy(), 1 << 30, &v).1, "Lipka a Javor S02E05 - CZ EN FHD H264 SMALL");
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI bez dočasného priečinka")]
    fn duplicita_a_presun() {
        let d =
            (if cfg!(target_family = "wasm") { std::path::PathBuf::from(".") } else { std::env::temp_dir() })
                .join(format!("orchidea-h480-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let film = TitulKniznice {
            druh: DruhTitulu::Film,
            nazov: "Vymyslený film".into(),
            rok: Some(2021),
            ..TitulKniznice::default()
        };
        let mut cesty = Vec::new();
        for i in 0..3 {
            let s = d.join(format!("docasny{i}.mkv"));
            fs::write(&s, b"nie je MKV").unwrap();
            cesty.push(uloz_do_kniznice(&s, &d, &film, &VolbyKniznice::default()).unwrap());
            assert!(!s.exists());
        }
        let mena: Vec<String> =
            cesty.iter().map(|c| c.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(
            mena,
            ["Vymysleny.Film.2021.mkv", "Vymysleny.Film.2021 (2).mkv", "Vymysleny.Film.2021 (3).mkv"]
        );
        assert!(cesty[0].starts_with(d.join("MOVIES").join("Vymyslený film (2021)")));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI bez dočasného priečinka")]
    fn meno_zo_stop_hotoveho_mkv() {
        use crate::mkv::{DruhMkv, PopisStopy, VolbyMkv, ZapisovacMkv};
        let mut v = PopisStopy::novy(DruhMkv::Video, "V_MPEGH/ISO/HEVC");
        (v.sirka, v.vyska) = (Some(3840), Some(1608));
        let mut a = PopisStopy::novy(DruhMkv::Zvuk, "A_EAC3");
        (a.kanalov, a.frekvencia, a.jazyk) = (Some(6), Some(48000.0), Some("eng".into()));
        let mut t = PopisStopy::novy(DruhMkv::Titulky, "S_TEXT/UTF8");
        t.jazyk = Some("slk".into());
        let mut z =
            ZapisovacMkv::novy(std::io::Cursor::new(Vec::new()), VolbyMkv::default(), vec![v, a, t]).unwrap();
        z.zapis_blok(0, 0, Some(40), true, &[0u8; 8]).unwrap();
        let data = z.dokonci().unwrap().into_inner();
        let d =
            (if cfg!(target_family = "wasm") { std::path::PathBuf::from(".") } else { std::env::temp_dir() })
                .join(format!("orchidea-h480-mkv-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let s = d.join("Lipka a Javor S01E02.mkv");
        fs::write(&s, &data).unwrap();
        let diel = TitulKniznice {
            druh: DruhTitulu::Diel { seria: 1, diel: Some(2) },
            nazov: "Lipka a Javor".into(),
            ..TitulKniznice::default()
        };
        let c = uloz_do_kniznice(&s, &d, &diel, &volby()).unwrap();
        assert_eq!(
            c,
            d.join("TVSHOWS")
                .join("Lipka a Javor")
                .join("Season 01")
                .join("Lipka.A.Javor.S01E02.2160p.HEVC.DDP5.1.EN.SK.Sub.mkv")
        );
        let _ = fs::remove_dir_all(&d);
    }
}
